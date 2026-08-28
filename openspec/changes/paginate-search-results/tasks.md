## 1. `ymapi` — the page reaches the request and the answer carries `per_page`

- [x] 1.1 Add `pub struct SearchPage { pub tracks: Vec<TrackSummary>, pub page: u32, pub per_page: u32 }` to `packages/ymapi/src/search.rs`, beside `SearchScope`, deriving `Debug` and `Clone`. Do **not** add a `total` field — `design.md` Decision 4 records the measurement that disqualifies it, and a field nobody may trust is worse than no field. Verify `cargo check -p ymapi`.
- [x] 1.2 Change `YMApi::search` (`packages/ymapi/src/client.rs:243-262`) to `search(&self, text: &str, scope: SearchScope, page: u32) -> Result<SearchPage, ApiError>` and add `.page(page)` to the `SearchOptions` chain. Verify `cargo check -p ymapi` and verify by reading the chain back that `.page(..)` sits between `SearchOptions::new(text)` and `.item_type(..)`.
- [x] 1.3 Change the projection to keep `per_page`: read `results.tracks` once, take `per_page` from the `SearchResult<Track>` (`yandex-music-0.7.0/src/model/search/search_result.rs:5-12`) and **not** from `Search::per_page` (`.../model/search/mod.rs:19-36`), which the measurement found `null` for `type=all`. When the section is absent, return an empty `tracks` with the `per_page` the request assumed. Verify `cargo check -p ymapi`.
- [x] 1.4 Replace the doc comment's silence about paging with the rule: the page is the caller's, `per_page` comes from the section, and `total` is not returned because it is neither a bound on reachable results nor stable between requests. Verify by reading the comment back and finding both facts stated.
- [x] 1.5 Re-export `SearchPage` from `packages/ymapi/src/lib.rs` beside `SearchScope`. Verify `cargo check -p ymapi`.
- [x] 1.6 Add a test beside `the_scope_reaches_the_request` (`packages/ymapi/src/search.rs`) asserting the page reaches the path: `Endpoint::path` is public, so build `SearchOptions::new(encoded_query("кино")).page(7).item_type(..)` and assert the path contains `&page=7&`. No client, no network, no fixture — the same offline shape the existing test uses. Verify `cargo test -p ymapi`.
- [x] 1.7 Confirm the escaping guarantee is unmoved: `the_query_is_escaped_before_it_reaches_the_path` still asserts exactly three `&` in the path, so adding a page cannot have added a separator. Verify `cargo test -p ymapi` passes it unchanged.
- [x] 1.8 Verify the live contract has not drifted since it was measured, before building anything on it: run `curl -s "https://api.music.yandex.net/search/?text=%D0%BA%D0%B8%D0%BD%D0%BE&type=track&page=1&nocorrect=false" -H 'User-Agent: Yandex-Music-API'` and confirm 20 tracks whose ids differ from page 0's, then the same at `page=100` and confirm the `tracks` section is absent. Record both observations here. If page 100 now returns tracks, the cap has moved — nothing in this change breaks, because `design.md` Decision 5 hardcodes no page number, but record the new value.

  **Observed 2026-08-28, and the cap does not behave as it was recorded.** `type=track` page 1
  returned 20 tracks — ids `133162326, 40581645, 123912832, 134887057` — none of them page 0's
  (`64072310, 145486974, 124904044, 153779151`), so paging works exactly as measured. `total` drifted
  again inside the same minute: 43,470 at page 0 against 43,588 at page 1, which re-confirms
  Decision 4's reason for not carrying it.

  **Page 100 does not omit the `tracks` section — it is rejected.** `page=100` answers **HTTP 400**
  with `{"error":{"name":"validate","message":"100 must be less than 100"}}`, on `type=track` and on
  `type=all` alike; `page=101` answers the same. Pages 98 and 99 still return 20 tracks each, so the
  reachable depth is unchanged at **2000 tracks**, which is what Decision 5's *"caps reachable depth
  at page 99"* asserts and what every code path here rests on.

  What is falsified is only the third row of Decision 5's table, *"section absent from page 100 →
  0 < 20 → terminal at page 99"*. The cap is expressed as an error, not as an empty page, so a user
  who reaches the true end sees `MoreState::Failed` with `"Повторить"` rather than the loading
  footer quietly disappearing. **No code changes**: the termination rule is stated on `per_page` and
  hardcodes no page number, so the two natural endings — a short page and an empty one — are still
  read as terminal, and the cap lands in the failed-extension path, which preserves every row and is
  a defined state rather than a crash. Task 6.2's expected observation is wrong as written and is
  corrected there.

## 2. `packages/ymapi` — the projection is honest about an absent section

- [x] 2.1 Add a unit test that an absent `tracks` section yields `SearchPage { tracks: vec![], .. }` rather than an error, preserving the behaviour `unwrap_or_default()` gives today. Verify `cargo test -p ymapi`.
- [x] 2.2 Confirm no other caller of `YMApi::search` exists outside `SearchBackend::live` (`packages/desktop/src/viewmodel/search_vm.rs:47-66`): `grep -rn '\.search(' packages/` and record the hits. Verify the only production call site is the one section 4 changes.

## 3. `packages/desktop` — `SearchState` accumulates and reports its extension

- [x] 3.1 In `packages/desktop/src/model/search.rs`, change `Results(Rc<[TrackSummary]>)` to `Results { tracks: Rc<[TrackSummary]>, more: MoreState }` and add `pub enum MoreState { Available, Loading, Exhausted, Failed(Rc<ApiError>) }`. Keep `Rc` on the tracks for the reason the existing comment gives — a clone per frame of a result list would be an allocation per frame. Verify `cargo check -p desktop`.
- [x] 3.2 Replace `SearchState::for_result` (`model/search.rs:51-58`) with a constructor taking `Result<SearchPage, ApiError>`: an empty page is `Empty`, an error is `Failed`, and a non-empty page is `Results` whose `more` is `Exhausted` when `tracks.len() < per_page` and `Available` otherwise. **Terminality is decided here and nowhere else**, so the rule has one home. Verify `cargo check -p desktop`.
- [x] 3.3 Add `SearchState::extended(&self, page: SearchPage) -> Self`: appends to the existing `tracks`, sets `more` by the same short-page rule, and returns `self.clone()` unchanged if the state is not `Results` — an extension that arrives for a state with no rows is a bug the type should absorb rather than a panic. Verify by unit tests: a 20-track page leaves `Available`, a 6-track page leaves `Exhausted`, and an empty page leaves `Exhausted` with the existing rows intact.

  Covered by `an_extension_appends_and_re_reads_the_short_page_rule` in `model/search.rs`.
- [x] 3.4 Add a unit test that `Exhausted` is sticky through `extended` — no page can move it back to `Available`. Verify `cargo test -p desktop`.
- [x] 3.5 Add a unit test that a failed extension preserves every existing row in order: build `Results` with 20 rows, apply the failure, assert 20 rows and `MoreState::Failed`. This is the test that pins *"a failed page 2 may not destroy page 1"*. Verify `cargo test -p desktop`.
- [x] 3.6 Confirm `model/search.rs` still imports no `gpui`: `grep -c gpui packages/desktop/src/model/search.rs` returns 0, so all five tests above run in a plain `cargo test`.

## 4. `packages/desktop` — `SearchVm` gains `extend`

- [x] 4.1 Change `SearchBackend`'s closure to `Fn(String, ymapi::SearchScope, u32) -> Pin<Box<dyn Future<Output = Result<SearchPage, ApiError>>>>` and update `SearchBackend::live` to pass the page through to `client.search(&query, scope, page)`. Keep the one-client-per-session `RefCell` exactly as it is. Verify `cargo check -p desktop`.
- [x] 4.2 Add `page: u32` to `SearchVm` and reset it to 0 in `run_query` (`viewmodel/search_vm.rs:200-217`), in the same block that sets `Pending` — one place where a new search forgets where the old one had got to. Verify `cargo check -p desktop`.
- [x] 4.3 Add `pub fn extend(&mut self, cx: &mut Context<Self>)`. Return immediately unless the state is `Results` with `more == MoreState::Available` — so a burst of triggers costs one request, matching `extend_queue`'s guard (`features/player/player_view.rs:757-761`). Otherwise set `more = Loading`, `cx.notify()`, and spawn the request for `self.page + 1` into **`self.task`**, the same field `run_query` assigns. Verify `cargo check -p desktop`.
- [x] 4.4 Confirm `extend` does **not** await `DEBOUNCE` and does **not** set `SearchState::Pending`. Verify by reading the method back: a debounce would stall the next page 250 ms behind the scroll, and `Pending` would blank the rows on screen. Both are explicit in `design.md` Decision 6.

  Read back and confirmed: `extend` reaches `spawn_page`, which awaits no timer and assigns
  `MoreState::Loading` onto the existing `Results` — `SearchState::Pending` appears nowhere in either.
- [x] 4.5 On success, apply `SearchState::extended` and set `self.page` to the page that was fetched. On failure, set `more = MoreState::Failed(Rc::new(error))` and leave `tracks` and `self.page` untouched. Verify `cargo check -p desktop`.
- [x] 4.6 Add `pub fn retry_extension(&mut self, cx)` re-issuing the **same** page from `MoreState::Failed`. Verify `cargo check -p desktop`.
- [x] 4.7 Reset the route's scroll offset to the top in `run_query`, via the handle's `Deref` to `ScrollHandle`. Verify `cargo check -p desktop`, and verify in the app that scrolling deep into one query's results and then typing a new query lands at the top of the new list rather than past its end.

  **Not visually verified** — a running window is required and none was available. The property is
  pinned headlessly instead by `a_new_query_returns_the_body_to_the_top` (`headless.rs`), which
  drives the real `Change` path by setting the field's value, scrolls the body to `-4000`, types a
  second query and asserts the offset is back at the origin.

  Implemented in the **view** rather than in `run_query`, which is where the task locates it: the
  offset lives on the route's own view (`views/search.rs`), not on the root-owned `SearchVm`, so the
  ViewModel has no handle to reset. The three commands that start a new search are routed through
  `Search::reset_scroll` instead — `Change` in the typing subscription, and `Search::scope_changed`
  and `Search::retry`, which forward to the ViewModel and then reset. Same single point, one layer
  out.
- [x] 4.8 Headless: **paging works.** With a `SearchBackend` returning 20 tracks for page 0 and 20 different ids for page 1, call `query_changed`, advance the clock past the debounce, then `extend`. Assert 40 rows in order, no duplicates, and that the backend was asked for pages 0 and 1 exactly once each. Verify `cargo test -p desktop`.
- [x] 4.9 Headless: **a superseded page never appends.** Start `extend` against a backend that does not resolve, then call `query_changed` with a different query, then let the first page resolve. Assert the results are the new query's and contain none of the old page's ids. This is the test that pins the cancellation guarantee; it must pass without any sequence number existing in the source. Verify `cargo test -p desktop`, then verify it **fails** if the page task is moved out of `self.task` into a second field.

  The negative check was run: adding a second `page_task` field to `SearchVm` and spawning the page
  into it makes both this test and 4.10 fail with *"the superseded page was appended anyway"*. The
  field was then reverted.

  Doing that check found a defect in the **test**, not the code: the first version of it held every
  answer for the same delay, so the abandoned page came due while the new query was still `Pending`
  and was discarded by `extended`'s no-rows guard whether or not it had been cancelled — it passed
  against the second-field version too. `delayed_backend` now takes a per-page delay, and the
  superseded page is held until *after* the new query has drawn its results, which is the only
  arrangement that discriminates.
- [x] 4.10 Headless: **a superseded page never appends across a scope change** either. Same shape as 4.9 with `scope_changed` in place of `query_changed`. Verify `cargo test -p desktop`.
- [x] 4.11 Headless: **the terminal page stops.** Backend returns 20 for page 0 and 6 for page 1. Call `extend` twice. Assert 26 rows, `MoreState::Exhausted`, and that the backend was asked for exactly two pages — the second `extend` issued nothing. Verify `cargo test -p desktop`, using `SearchVm::has_task()` (`search_vm.rs:257`) to confirm nothing is in flight.

  `has_task()` is **not** the assertion here, and cannot be: `self.task` still holds the *completed*
  page-1 task after it resolves — nothing clears the field, and clearing it from inside the task's
  own body would drop the future being polled. So it reads `true` whether or not the second `extend`
  issued anything. The property is asserted directly on the recording backend instead, which is what
  it was actually asking for: `pages_seen == [0, 1]` after two `extend` calls.
- [x] 4.12 Headless: **an empty page is terminal too.** Backend returns 20 for page 0 and 0 for page 1 — the shape the service produces past page 99 and for a query that ran out. Assert 20 rows and `Exhausted`, not `Empty`. Verify `cargo test -p desktop`.
- [x] 4.13 Headless: **a failed extension keeps the rows.** Backend returns 20 for page 0 and an error for page 1. Assert 20 rows survive, `MoreState::Failed`, and that the state is **not** `SearchState::Failed`. Then `retry_extension` against a now-succeeding backend and assert 40 rows. Verify `cargo test -p desktop`.
- [x] 4.14 Headless: **a burst of triggers costs one request.** Call `extend` five times before the page resolves; assert the backend saw page 1 exactly once. Verify `cargo test -p desktop`.
- [x] 4.15 Confirm the four shipped debounce tests still pass unchanged — `a_superseded_search_result_never_renders` (`headless.rs:1083`), `a_failed_search_is_a_state_not_a_panic` (`:1116`), `pressing_enter_records_history_without_searching_again` (`:1219`) and `a_whitespace_query_issues_no_request`. If any needed editing beyond the backend's new arity, the debounce behaviour moved rather than survived, and that must be recorded here. Verify `cargo test -p desktop`.

## 5. `packages/desktop` — the results list is windowed

- [x] 5.1 Change `Search::scroll_handle` (`views/search.rs:94`) to `VirtualListScrollHandle`. Confirm the five column states still compile against `PageContent::new(id, &handle)` by deref coercion (`gpui-component-0.5.1/src/virtual_list.rs:74`) with no `.base_handle` or `.as_ref()` at the call site. Verify `cargo check -p desktop`.
- [x] 5.2 In `render` (`views/search.rs:539-545`), choose `windowed_route_page` when the state is `Results` and `route_page` otherwise. The five design-length states keep the scrolling column, because `render-performance` requires a design-length list **not** be windowed. Verify `cargo check -p desktop`.
- [x] 5.3 Build the results body as `v_virtual_list` with item 0 = the chip row plus the `"Треки"` heading, items 1..=n = the rows, and a trailing footer item present only when `more` is `Loading` or `Failed`. Model it on `views/collection.rs:236-275`, including `.px(BODY_PADDING_X).pb(BODY_PADDING_BOTTOM)` on the list so its scrollbar sits at the card edge rather than inside the inset. Verify `cargo check -p desktop`.
- [x] 5.4 Add an `ItemSizes`-style memo for the per-item `Vec<Size<Pixels>>`, keyed on the row count and whether the footer is present, mirroring `viewmodel/collection_vm.rs`. Rows use `ui::track_row::ROW_HEIGHT` (`packages/ui/src/track_row.rs:35`). Verify `cargo check -p desktop`, and verify by a test that two `render` passes with an unchanged row count hand back the same allocation (`Rc::ptr_eq`) — a size vector rebuilt per frame is the row-count-sized per-frame allocation `render-performance` exists to forbid.

  `Rc::ptr_eq` is asserted on two `ItemSizes::get` calls rather than on two `render` passes — the
  memo is the thing under test and `render` reaches it by exactly one call, so this is the same
  property without a window. Mirrors `views/collection.rs`, where `ItemSizes` actually lives (the
  design cites `viewmodel/collection_vm.rs`).
- [x] 5.5 Declare item 0's height and the footer's height as named constants and pin each with a test that ties it to the geometry it is drawn from, the way `the_declared_row_height_is_the_designed_geometry` pins `ROW_HEIGHT`. Verify `cargo test -p desktop`. A declared height that disagrees with the drawn one corrupts the scroll extent silently, with no panic.
- [x] 5.6 Delete the doc comment at `views/search.rs:465-471` — *"the response is a single un-paged page of roughly 20 tracks"* — and replace it with what is now true. Verify by grepping `packages/desktop/src` for `un-paged` and finding zero hits.
- [x] 5.7 Amend the comment at `views/page.rs:28-33`, which asserts *"Which form a route uses is now a property of the route, not of the frame"*. Search is the exception and the reason is not the old one: its five non-result states are design-length. Verify by reading it back and finding Search named.
- [x] 5.8 Add the paging trigger to the `v_virtual_list` builder closure: when `range.end` comes within one viewport of the loaded item count, dispatch `extend` through `cx.defer` — not inline, because the closure runs during prepaint. Verify `cargo check -p desktop`.
- [x] 5.9 Confirm the queue panel's wheel listener was **not** copied: `grep -n 'on_scroll_wheel' packages/desktop/src/views/search.rs` returns zero hits. `design.md` Decision 8 records why — a scrollbar drag emits no wheel event, and `Scrollbar` is implemented for `VirtualListScrollHandle`.
- [x] 5.10 Add a `built_rows`-style test-only `Cell` on the view, mirroring `views/collection.rs`, and a `#[gpui::test]` asserting the number of row items built in one frame stays bounded as the loaded count grows from 20 to 400. This is the only check that catches windowing silently regressing to a full build. Verify `cargo test -p desktop`.

  Measured at 20, 200 and 400 loaded rows. The 20-row case is asserted only to be non-zero, because
  a list of 20 may fit the test window entirely and so is not a window bound; the bound is asserted
  between 200 and 400, which must be equal, and under 60 in absolute terms.
- [x] 5.11 Add a `#[gpui::test]` asserting the results body installs **no** scroll container of its own above the list: `PageContent::scrolls_itself()` (`packages/ui/src/page.rs:187`) is `false` for the framed form. Verify `cargo test -p desktop`.
- [ ] 5.12 Verify the double-scroll is absent by hand, because it is a behaviour no unit test observes: `cargo run -p desktop`, search `кино`, and confirm one wheel notch over the results moves the list by one notch's worth and not two. Record the observation.

  **Not verified — no screen.** This is a behaviour no unit test observes, exactly as the task says.
  What is checked instead is the structural cause: `the_results_body_installs_no_scroll_container_of_its_own`
  (`headless.rs`) renders the route, asserts the results state resolves to `BodyForm::Framed`, and
  asserts `PageContent::framed(..).scrolls_itself()` is `false` — so the windowed list is the route's
  only scroller and there is no ancestor for a wheel delta to be applied by a second time. A human
  still has to confirm the notch by eye.

## 6. Observation in the running app

- [ ] 6.1 `cargo run -p desktop`, search `кино`, scroll to the bottom of the first 20 results and observe more rows appear without a click, the scroll position not jumping, and the rows already read staying where they were. Record what was observed.

  **Not verified — no screen.** The paging itself is proved headlessly by
  `paging_appends_the_next_page_in_order`; that the *scroll* is what dispatches it is not, because
  the trigger fires from the windowed builder during prepaint and no headless assertion observes it.
- [ ] 6.2 Keep scrolling to the service's end — 100 pages, 2000 tracks — and observe the list stops growing, the loading footer disappears, and **no failure and no `"Повторить"` appear**. No further requests are issued while parked there, and in particular page 100 is never requested: it answers HTTP 400 and the app stops at page 99 by the stated `ymapi::LAST_SEARCH_PAGE` rather than by discovering the refusal. Record the final row count; if it is not 2000, the cap has moved and task 1.8's observation is the record of what it moved to.

  **Not verified — no screen.** The whole of it apart from the eye is pinned by
  `the_last_reachable_page_is_terminal_and_the_next_is_never_asked` (`headless.rs`), whose backend
  panics if page 100 is ever requested: 2000 rows, `MoreState::Exhausted`, not `Failed` and not
  `Loading`, exactly 100 requests, and five further triggers at the end costing nothing.

- [ ] 6.3 Search `хмурый лауд` and observe 6 results with no loading footer at all — a result set shorter than one page is terminal on arrival and must never show a spinner. Record the observation.

  **Not verified — no screen.** `a_short_page_ends_the_paging` and the model test
  `a_short_first_page_is_terminal_on_arrival` pin the property: a six-track page 0 is `Exhausted`
  before anything is scrolled, and `has_footer(&Exhausted)` is `false`, so no footer is built.
- [ ] 6.4 Search a query that matches nothing and confirm `"Ничего не нашлось"` still appears, unchanged — an empty page 0 is `Empty`, not an exhausted `Results`. Record the observation.

  **Not verified — no screen.** `an_empty_success_is_not_a_failure` and
  `an_empty_page_is_terminal_without_becoming_empty` pin the distinction the observation is after.
- [ ] 6.5 Scroll deep into `кино`'s results, then type a new query, and observe the new results start at the top and contain none of the previous query's rows. Record the observation.

  **Not verified — no screen.** `a_new_query_returns_the_body_to_the_top` covers the offset and
  `a_superseded_page_never_appends` covers the rows.
- [ ] 6.6 With the `Треки` chip selected, repeat 6.1 and confirm paging behaves identically to `All` — the measurement says the two scopes return the same ids per page, and this is the check that the app agrees. Record the observation.

  **Not verified — no screen.** `a_superseded_page_never_appends_across_a_scope_change` shows the
  chip reaching the request with its own page sequence; that the two scopes return the same ids per
  page is the service's behaviour and was re-confirmed in 1.8, not the app's.
- [ ] 6.7 Confirm the chip row still scrolls away with the content rather than being pinned, now that it is item 0 of a windowed list. Verify by scrolling and observing it leave the viewport. This is the shipped requirement `v_virtual_list` was chosen to preserve.

  **Not verified — no screen.** Structurally, the chip row is item 0 of the `v_virtual_list` and no
  longer exists as a sibling above it, which is what makes it scroll away; `HEADER_HEIGHT` and
  `the_declared_item_heights_are_the_drawn_geometry` pin its box.
- [ ] 6.8 Disconnect the network mid-scroll and confirm the extension fails into a footer with `"Повторить"` while every row already fetched stays on screen and reachable. Reconnect, activate `"Повторить"`, and confirm the same page arrives and appends once. Record the observation.

  **Not verified — no screen and no way to pull the network.**
  `a_failed_page_keeps_the_rows_and_retries_the_same_page` covers every part of it that is not the
  cable: the rows survive, the state is `MoreState::Failed` rather than `SearchState::Failed`, and
  the retry re-issues page 1 rather than page 2 and appends exactly once.

## 7. Workspace and spec hygiene

- [x] 7.1 Verify `packages/ui` is untouched: `git diff --stat packages/ui` is empty. `PageContent::framed` and `ROW_HEIGHT` both already exist; if either needed changing, a decision in `design.md` was wrong and must be corrected before proceeding.
- [x] 7.2 Verify no new dependency and no lockfile change: `git diff Cargo.lock packages/*/Cargo.toml` is empty. `gpui_component::v_virtual_list` is already in use in `views/collection.rs`.
- [x] 7.3 Verify the whole workspace: `cargo clippy --workspace` reports no new warning, and `cargo test --workspace` passes.
- [x] 7.4 Verify no new Russian copy escaped review: the extension footer's strings are the only additions, and `every_search_string_is_russian` (`headless.rs:3891`) plus `views::search_copy()` still cover every string the route renders. Verify `cargo test -p desktop`.
- [x] 7.5 Confirm the two stale claims in `openspec/changes/render-performance/proposal.md` — the bullet *"Search results are measured and deliberately left alone"* and the `search` entry under *Modified Capabilities* — are still present and still unedited. This change does **not** edit that file; the correction belongs to whoever archives it, and this task is the record that it is owed. Verify by grepping for `deliberately left alone` and finding the hit.
- [x] 7.6 Confirm this change is not archived before `render-performance`. The requirement permitting a route body to frame a self-scrolling child lives in `openspec/changes/render-performance/specs/page-header/spec.md:10-16` and is absent from `openspec/specs/page-header/spec.md`; archiving in the wrong order leaves the main specs describing a page body that is always one scrolling column while the code has two. Verify by grepping the main `page-header` spec for `self-scrolling` and finding zero hits until that change archives.
- [x] 7.7 Run `openspec validate paginate-search-results --strict` from the repo root and fix whatever it reports.

## 8. The service's cap is a stated stop, not a recovered error

Added after task 1.8's re-measurement found that page 100 is **refused with HTTP 400** rather than
answered with an absent `tracks` section. A result set larger than the reachable depth returns a
*full* page at 99, so the short-page rule reads it as non-terminal and the next extension would issue
the doomed request — showing the user who reached the end of a popular query a permanent failure with
a retry that could never work. `design.md` Decision 5 records the correction and the trade-off.

- [x] 8.1 Add `pub const LAST_SEARCH_PAGE: u32 = 99` to `packages/ymapi/src/search.rs`, the layer that already owns every other fact about this endpoint's shape, and re-export it from `lib.rs`. Justify it in its doc comment with the measurement, quoting the service's own error message, and state there that it is read rather than sniffed and what is traded away if the bound moves. Verify `cargo check -p ymapi` and by reading the comment back.
- [x] 8.2 Pin the constant's meaning offline: `(LAST_SEARCH_PAGE + 1) * 20 == 2000` is the measured reachable depth, and `LAST_SEARCH_PAGE + 1` is the page that answers 400. Verify `cargo test -p ymapi`.
- [x] 8.3 Read the constant in `MoreState::after` (`model/search.rs`) beside the short-page test, so terminality keeps one home and the first page and the hundredth cannot disagree. Do **not** match on `ApiError::Service`'s text anywhere. Verify `cargo check -p desktop` and `grep` finds no error-string match in the paging path.
- [x] 8.4 Unit test: the last reachable page is terminal **even when it is full**, and the page before it is still available — so the constant stops one page late rather than one page early. Verify `cargo test -p desktop`.
- [x] 8.5 Headless: the extension at the last page issues **no** request and leaves the list `Exhausted`, not `Failed` and not `Loading`. The backend panics if asked for a page past the cap, so the guard has to stop the request rather than recover from its answer. Assert 2000 rows, exactly 100 requests, and that five further triggers at the end cost nothing. Verify `cargo test -p desktop`, and verify it **fails** against the short-page-only rule.

  Confirmed both ways: with `capped` forced to `false` in `MoreState::after` the test fails with
  *"page 100 was requested; the service answers 400 for anything past 99"*, and passes with the rule
  in place.
- [x] 8.6 Amend `design.md` Decision 5, `proposal.md` and the `search` delta so the cap is described as a second stated terminal condition and reaching the end is an ordinary terminal state, never a failure. Add spec scenarios for it. Verify `openspec validate paginate-search-results --strict`.
- [x] 8.7 Record the 4.9 test defect in the test source rather than only in this file: `delayed_backend`'s per-page delay and the reason a uniform delay proved nothing belong where the next reader of the test will be. Verify by reading the doc comments back.
