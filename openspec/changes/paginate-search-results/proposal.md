## Why

**Search shows the first 20 tracks of a result set and there is no way to reach the rest.** Not by
design and not by a decision anyone recorded — by an omitted builder call.

`YMApi::search` (`packages/ymapi/src/client.rs:243-262`) builds
`SearchOptions::new(text).item_type(scope.item_type())` and never calls `.page(..)`.
`SearchOptions::new` sets `page: 0` (`yandex-music-0.7.0/src/api/search/get_search.rs:17-31`) and
`Endpoint::path` already interpolates it into
`search/?text={}&page={}&type={}&nocorrect={}` (`get_search.rs:45-50`). So the parameter is built,
formatted and sent on every request the application can make, always as `0`. There is no second page
because nothing ever asks for one.

The wrapper then throws away the evidence that a second page exists. It projects
`results.tracks.map(|tracks| tracks.results.iter().map(TrackSummary::from).collect())` and discards
`total` and `per_page`, both of which `SearchResult<T>` carries as non-`Option` `u32`
(`yandex-music-0.7.0/src/model/search/search_result.rs:5-12`). The signature returns a bare
`Vec<TrackSummary>`, so **no caller can distinguish a complete result set from a truncated one**.

### The measurement, and it is worse than "there is a page 2"

Anonymous `GET https://api.music.yandex.net/search/`, taken 2026-08-28. Every figure below was
observed directly, not inferred.

| query | `page=0` returned | `tracks.total` | `tracks.perPage` |
| --- | --- | --- | --- |
| `кино` | 20 | 43,588 | 20 |
| `любовь` | 20 | 1,199,151 | 20 |
| `beatles` | 20 | 30,514 | 20 |

For `кино` the sibling sections are albums 1735/10, artists 46/10, playlists 319/4, podcasts
1375/10 — recorded for context only; this change does not touch them.

**Paging works, and `type=all` pages identically to `type=track`.** Track ids for `кино`:

| page | `type=all` | `type=track` |
| --- | --- | --- |
| 0 | 64072310, 145486974, 124904044, 153779151 | *identical* |
| 1 | 133162326, 40581645, 123912832, 134887057 | *identical* |
| 2 | 132985695, 143222314, 135581457, 148330570 | *identical* |

Both wired scopes (`packages/ymapi/src/search.rs:15-18`) page the same way, so one code path serves
both and no scope needs a special case.

**`total` is not a bound on anything.** Two independent findings, and each on its own disqualifies it:

1. **The service caps reachable depth at page 99 — 2000 tracks — regardless of `total`.** Pages 0–99
   return 20 tracks; **page 100 and beyond are refused with HTTP 400**,
   `{"error":{"name":"validate","message":"100 must be less than 100"}}`, on `type=track` and
   `type=all` alike. Verified on all three queries above, whose totals span 30,514 to 1,199,151.
   `total` overstates what is reachable by 15× (`beatles`) to 600× (`любовь`).
2. **`total` is not even stable for one query within one minute.** Repeated requests for `кино`
   returned 43,588, 43,460 and 43,152. It is an estimate, and arithmetic on it — "page
   `ceil(total / per_page)`" — would compute a different last page each time it was asked.

**Termination is observable without it.** A query with few matches ends in a short page and then an
absent section: `хмурый лауд` returns 6 tracks with `total = 6` at page 0, and no `tracks` section at
page 1. A query with no matches omits the section at page 0. One rule — a page shorter than
`per_page` is the last page — covers both, with no special case and no page number.

The service's own cap is the one ending that rule cannot see, because a result set larger than the
reachable depth returns a **full** page at 99 and then a refusal at 100. So it is a second stated
condition beside the short page: `ymapi::LAST_SEARCH_PAGE`, declared where the rest of this
endpoint's shape is declared and justified there by the 400 above. `design.md` Decision 5 records why
it is a constant rather than a match on the error text, and what is traded away if the service ever
moves the bound.

### The spec this supersedes predicted exactly this

`openspec/specs/search/spec.md:475`, *"The route's body is one scrolling column and the results list
is neither paged nor windowed"*, is not merely permissive here. Its scenario **"A larger page would
change the decision"** states: when the search response is *observed to paginate*, the results list
SHALL be windowed on the same rule as any other service-length list, **"justified by the new
measurement rather than by the presence of a service call"**. The measurement above is that
justification. The requirement wrote down its own falsification condition and the condition has been
met.

That requirement rests on the arithmetic *"at ~20 rows the list builds on the order of 180 layout
nodes, fewer than the Home route builds"*. Once the list accumulates, that arithmetic inverts. At the
9 nodes per row `packages/ui/src/track_row.rs` builds
(`openspec/changes/render-performance/design.md`), the reachable ceiling of 2000 rows is **18,000
layout nodes — 1.46× the 12,321 that Collection built at 1369 rows when it measured 830.70 ms per
frame and 1.2 fps**. An accumulating un-windowed search list would become the worst-performing
surface in the application. `render-performance`'s rule — *a list whose length is decided by a
service response SHALL be windowed* — is not a judgement call here; it is the rule, and search now
falls under it.

## What Changes

- **`YMApi::search` takes a page and returns one.** The signature becomes
  `search(&self, text: &str, scope: SearchScope, page: u32) -> Result<SearchPage, ApiError>`, where
  `SearchPage { tracks: Vec<TrackSummary>, page: u32, per_page: u32 }`. **`total` is deliberately not
  carried** — the measurement above shows it is neither a bound on reachable results nor stable
  between two requests for the same query, so exposing it would only invite a caller to compute a
  false page count or draw a false "20 of 43,588". `per_page` is read from the per-section
  `SearchResult<Track>` field, never from `Search::per_page`, which the measurement found `null` for
  `type=all` and populated only for `type=track`.
- **Termination is a short page or the service's stated last page, never arithmetic on `total`.** A
  page returning fewer than `per_page` tracks is the last page. An absent `tracks` section — which
  the wrapper already maps to an empty vector through `unwrap_or_default()` — is a zero-length page
  and therefore terminal. That covers the natural end of a small result set and a query that matched
  nothing. It cannot cover the service's cap, because a large result set returns a full page at 99
  and a 400 at 100, so `ymapi::LAST_SEARCH_PAGE` is a second terminal condition beside it. Both are
  evaluated in one place, and **no request is ever issued for a page after a terminal one** — in
  particular the refused page is never asked for, so reaching the true end is an ordinary terminal
  state and never a failure.
- **`SearchState::Results` accumulates and carries the state of the extension.** It becomes
  `Results { tracks: Rc<[TrackSummary]>, more: MoreState }` with `more` one of `Available`,
  `Loading`, `Exhausted` or `Failed(Rc<ApiError>)`. **Loading-more is a flag on `Results`, not a
  sixth top-level state**, because all five existing states are mutually exclusive with having rows
  and a sixth would make every `match` in `views/search.rs` render rows twice. **A failed page 2
  SHALL NOT destroy page 1**: the rows stay, the footer reports the failure and offers a retry, and
  the state never transitions from `Results` to `Failed` on an extension.
- **`SearchVm` gains one command, `extend`.** It reuses the single `task: Option<Task<()>>` field
  (`viewmodel/search_vm.rs:98-100`) that already buys the debounce and latest-wins cancellation.
  Assigning that field drops the previous task and dropping a GPUI task cancels it, so a page request
  in flight when the query or the chip changes is cancelled by `query_changed`, `scope_changed` and
  `retry` with no sequence numbers and no comparing a response against the current query. **A late
  page cannot append onto a different query's results because it cannot complete.** `extend` does
  **not** take the 250 ms debounce — a scroll is not typing — and it does **not** set
  `SearchState::Pending`, which would blank the rows already shown.
- **The results list is windowed, and the route swaps body form by state.** Results render through
  `windowed_route_page` + `gpui_component::v_virtual_list` — the landed pattern from
  `views/collection.rs:233-275` — so the per-frame element count is bounded by the viewport rather
  than by how far the user has scrolled. The five design-length states (idle, pending, empty, failure,
  provisional) keep `PageContent::new` exactly as they have it.
- **The no-nested-scroll rule is honoured, not papered over.** A windowed list scrolls itself, and
  `openspec/changes/render-performance/specs/render-performance/spec.md:57-68` forbids nesting one
  inside a scrolling ancestor. The resolution already exists in the code: `PageContent::framed`
  (`packages/ui/src/page.rs:177-183`) takes no handle and installs no scroll listener, and
  `windowed_route_page` (`packages/desktop/src/views/page.rs:34-45`) is its route-level constructor.
  Results use the framing form; nothing is nested.
- **The chip row stays inside the scroll area as item 0 of the windowed list**, the same device that
  keeps Collection's toolbar scrolling with its content (`views/collection.rs`). The shipped
  requirement that the chip row scrolls with the body rather than being pinned survives untouched,
  which is the decisive reason `v_virtual_list` is chosen over `gpui::uniform_list` — a uniform-height
  element cannot hold an item that is not row-height.
- **The paging trigger hangs off the windowed list's own visible range**, not off a new scroller and
  not off the queue panel's wheel listener. Details and the rejected alternative are in `design.md`.

## Capabilities

### Modified Capabilities

- `search`: one requirement is **removed** and three are **added or modified**. *"The route's body is
  one scrolling column and the results list is neither paged nor windowed"* is removed rather than
  amended — its header, its central rule and its *"bounded by the response, not by a window"*
  scenario each assert the opposite of what is now measured, and a `MODIFIED` entry cannot rename a
  header. Its surviving guarantees — no nested scroll container, the chip row scrolling with the
  content, activation from any scroll position — are re-homed verbatim into the requirement that
  replaces it, following the precedent
  `openspec/changes/archive/2026-08-28-search-screen/specs/search/spec.md:499` set for a requirement
  whose premise was contradicted. *"Typing schedules one debounced search, and superseded requests
  are cancelled"* gains the rules governing an in-flight page request. *"Pending, results, empty and
  failure are four distinct observable states"* gains the extension's sub-state and the rule that a
  failed page never destroys a shown one.

## Impact

**Packages touched:** `packages/ymapi` and `packages/desktop`. **`packages/ui` is untouched** —
`PageContent::framed` (`page.rs:177`) and `TrackRow`'s declared `ROW_HEIGHT` (`track_row.rs:22-35`)
both already exist and both were written for exactly this; no widget, token, icon or geometry
changes. No new crate and no `Cargo.lock` change: `gpui_component::v_virtual_list` is already a
dependency and already used.

- **`packages/ymapi`** — `search.rs` gains the `SearchPage` struct beside `SearchScope`; `client.rs`
  gains the `page` parameter, the `.page(page)` builder call and the projection that keeps
  `per_page`. `lib.rs` gains one re-export, `SearchPage`. The existing offline test
  `the_scope_reaches_the_request` (`search.rs`) gains a sibling asserting the page number reaches the
  path, which needs no network because `Endpoint::path` is public.
- **`packages/desktop`** —
  - `model/search.rs`: `Results` gains its payload; `for_result` is replaced by a constructor that
    takes a `SearchPage` and derives `more` from the short-page rule, plus an `extended` that appends.
  - `viewmodel/search_vm.rs`: a `page: u32` field, the `extend` command, and the terminal/in-flight
    guards. `SearchBackend`'s closure signature gains the page and returns a `SearchPage`.
  - `views/search.rs`: `render` picks `route_page` or `windowed_route_page` by state; the results arm
    becomes a `v_virtual_list` with the chip row and the `"Треки"` heading as item 0 and the extension
    footer as the last item. The doc comment at `:465-471` — *"the response is a single un-paged page
    of roughly 20 tracks"* — is deleted; it is now false. The route's `scroll_handle` (`:94`) becomes
    a `VirtualListScrollHandle`, which `Deref`s to `ScrollHandle`, so the column states pass it to
    `PageContent::new` unchanged.
  - `headless.rs`: the paging, superseded-page, terminal-page and failed-extension cases. All four
    run against the injectable `SearchBackend` (`viewmodel/search_vm.rs:29`) with no network.

**Depends on `render-performance` archiving first, at the spec level only.** The code this change
builds on has already landed — `PageContent::framed`, `windowed_route_page`, `v_virtual_list` and
`ItemSizes` are all in the working tree — but the requirement that *permits* a route body to be a
frame around a self-scrolling child lives in
`openspec/changes/render-performance/specs/page-header/spec.md:10-16` and is **not** yet in
`openspec/specs/page-header/spec.md`. Until it archives, the main specs describe a page body that is
always one scrolling column.

**No file-level conflict with `render-performance`.** Its `search` delta was retired on 2026-08-28
and `openspec/changes/render-performance/specs/` contains no `search/` directory, so nothing this
change writes collides with anything it writes. What is stale is prose in its `proposal.md`: the
bullet *"Search results are measured and deliberately left alone"* and the `search` entry under
*Modified Capabilities*. Both are now falsified by the measurement above. **Neither file is edited
here** — the correction belongs to whoever archives that change, and this paragraph is the record
that it is needed. Its `render-performance` capability needs no delta: *"A route's per-frame layout
cost is bounded by its viewport, not by its data"* already requires exactly what this change does,
and search simply stops being an exception to it.

**No conflict with `pin-track-row-trailing` either.** That change also carries a `search` delta, but
it modifies *"History rows are the designed track row with a remove control"* — a requirement this
change does not touch — and it states that it makes no change to `ROW_HEIGHT`, which is the only
thing about `TrackRow` the windowing here depends on. The two are independent in either archive
order.

**Out of scope, explicitly:** this change does **not** wire the four unwired chips
(`openspec/specs/search/spec.md:249`) — paging a scope the wrapper cannot answer for is not a thing
that can be tested. It does **not** touch the albums, artists, playlists or podcasts projection; the
reasons `client.rs:230-240` records for keeping them unread are unaffected by paging. It adds no
"load more" button (the trigger is the scroll), no result count, no jump-to-page control, no Russian
copy beyond the extension footer's own two strings, and no change to what activating a result does.
