## Context

The defect is one missing builder call, but the remedy is not one line, because the shipped spec
made a decision on a measurement that has now been contradicted and the surrounding rules pull
against each other. Three of them, all live:

1. `render-performance` requires that **a list whose length is decided by a service response SHALL be
   windowed** (`openspec/changes/render-performance/specs/render-performance/spec.md`, *"A route's
   per-frame layout cost is bounded by its viewport, not by its data"*).
2. The same capability requires that **a self-scrolling body is never nested inside a scrolling one**
   (`.../render-performance/spec.md:57-68`), because GPUI's scroll listener is bubble-phase with no
   `stop_propagation` — one wheel event applies its delta twice.
3. `search` requires that **the chip row scrolls with the body rather than being pinned above it**
   (`openspec/specs/search/spec.md:475`), because GPUI has no `position: sticky` and the absolutely
   positioned substitute is what `page-header` was created to delete
   (`openspec/specs/page-header/spec.md:24-38`).

Windowing satisfies (1) and violates (2) naively; the obvious way to satisfy (2) — put the chip row
outside the scroller — violates (3). All three are satisfiable, and the resolution is already in the
tree. This document records which decision resolves which, and what was rejected.

### GPUI constraints that shape everything below

- **No reactivity graph.** Mutating state paints nothing; the mutating method must call `cx.notify()`
  (`openspec/specs/app-state/spec.md:107`). Every rule below about "the rows stay" is a rule about
  what a command assigns before it notifies.
- **Bubble-phase scroll listeners, no `stop_propagation`.** Stated in `PageContent`'s own doc comment
  (`packages/ui/src/page.rs:164-168`). This is why the framing form exists and why it takes no handle:
  the absence of the handle *is* the mode, so there is no second flag to keep in step with it
  (`page.rs:176-178`).
- **No `position: sticky`, no z-index, no backdrop filter.** A pinned chip row would be an absolutely
  positioned element with an opaque fill drawn over scrolling content. Not available and not wanted.
- **Element state is dropped for an element not rendered last frame.** The scroll offset therefore
  lives on the route's own view, not in the element — which is why `PageContent` takes a handle
  rather than owning one (`page.rs:147-152`), and why swapping body form between states is safe only
  if one handle survives both forms.
- **A windowed list is told each item's height in advance.** `v_virtual_list` lays each item out at
  `AvailableSpace::Definite` from the declared size; a row whose real height disagrees is squeezed or
  gapped and the scroll extent drifts silently, with no panic and no warning. `ROW_HEIGHT`
  (`packages/ui/src/track_row.rs:22-35`) was declared for precisely this, and its doc comment says so.
- **`cx.notify()` repaints the window's view tree**, not one entity, so there is no redraw-scope
  argument anywhere below. Every split here is decided by ownership or by correctness.

---

## Decision 1 — The results list is windowed, and this is not a judgement call

**Decision: window it, through `v_virtual_list`.**

The shipped requirement left an explicit escape clause and the clause has fired: *"If the search
response ever gains paging, or its page grows past the bound the `render-performance` capability
sets, the results list SHALL be windowed on the same rule as any other service-length list"*
(`openspec/specs/search/spec.md:475`). Paging is measured. The rule applies.

Backed by the capability's numbers rather than by taste:

| surface | rows | layout nodes (9/row) | measured |
| --- | --- | --- | --- |
| Home | 4 | ~36 | 10.08 ms/frame, 99.2 fps |
| Search today, one page | 20 | ~180 | (the basis of the shipped decision) |
| Collection, un-windowed | 1369 | 12,321 | **830.70 ms/frame, 1.2 fps** |
| Search accumulated to the service's ceiling | **2000** | **18,000** | — |

The reachable ceiling is **1.46× the row count that produced 830.70 ms per frame**, on a surface a
user reaches by doing nothing more unusual than scrolling. The node-per-row figure and the Collection
measurement are both from `openspec/changes/render-performance/design.md`; the 2000-row ceiling is the
page-100 cap measured in `proposal.md`.

*Alternative considered — keep the list built-directly and cap it at N pages.* Rejected on two counts.
It re-introduces exactly the truncation this change exists to remove, only at a larger and equally
arbitrary N; and any N large enough to be worth having is large enough to be slow — at 9 nodes per
row, even 5 pages is 900 nodes and 20 pages is 3,600, on a route that must stay responsive while the
user types. There is no N that is both useful and cheap.

*Alternative considered — window only past a threshold, building directly below it.* Rejected: two
rendering paths for one list, and the threshold crossing would move the scroll offset between two
different scroll mechanisms mid-gesture. One path, always.

## Decision 2 — The nested-scroll conflict, resolved rather than papered over

**Decision: results render through `windowed_route_page` / `PageContent::framed`; the five
design-length states keep `PageContent::new`. Nothing is ever nested.**

The conflict is real and must be named: `v_virtual_list` handles its own scroll events, and rule (2)
above forbids putting it inside `PageContent`'s `overflow_y_scroll`. It is not resolved by hoping the
delta is small — it is resolved by the second body form, which exists for this and is already built:

- `PageContent::framed(id)` (`packages/ui/src/page.rs:177-183`) takes **no** `ScrollHandle` and
  therefore installs no `overflow_y_scroll` and no `track_scroll`. Its `scrolls_itself()` predicate
  (`page.rs:187-189`) exists so a test can assert the absence.
- `windowed_route_page` (`packages/desktop/src/views/page.rs:34-45`) is its route-level constructor,
  already shipping for Collection (`views/collection.rs:236`).

So the Search route holds **one** scroller in every state — `PageContent`'s in the column states, the
virtual list's in the results state — and never two.

**The form is chosen per state, and that is a deviation worth naming.** `views/page.rs:28-33` says
*"Which form a route uses is now a property of the route, not of the frame"*, written when search
stopped replacing other routes' bodies. Search is the one route where it goes back to being a
property of the frame, for a reason that is not the old one: its idle, pending, empty, failure and
provisional bodies are design-length — a chip row, a history list and six constant cards — and
`render-performance` requires that a design-length list is **not** windowed. Forcing them through a
windowed list to keep one form would violate the rule in the other direction. The comment at
`views/page.rs:28-33` is amended by a task rather than left to contradict the code.

**One handle serves both forms.** The route's `scroll_handle` (`views/search.rs:94`) becomes a
`VirtualListScrollHandle`, which has `Deref<Target = ScrollHandle>` plus `From` and `AsRef`
(`gpui-component-0.5.1/src/virtual_list.rs:74`, recorded in `render-performance`'s design as reason 3
for choosing the element). `PageContent::new(id, &handle)` therefore compiles unchanged by deref
coercion, resetting to the top stays one `set_offset` call rather than becoming an item-index
operation, and the offset survives a form swap because it lives on the view either way.

## Decision 3 — `v_virtual_list`, not `gpui::uniform_list`, and the reason is the chip row

**Decision: `gpui_component::v_virtual_list`, per-item sizes, chip row as item 0.**

This is the decision that keeps rule (3). `uniform_list` force-lays every item at the one height it
measured; the chip row and the `"Треки"` heading are not `ROW_HEIGHT`. Keeping them inside the
scroller with a uniform-height element is impossible, so `uniform_list` would force them **outside**
it as a pinned sibling — which is the pinned-header shape `openspec/specs/search/spec.md:475` forbids
and `page-header` deleted. `v_virtual_list` takes one `Size<Pixels>` per item
(`virtual_list.rs:132-143`), so item 0 carries its own height and the shipped requirement survives
untouched.

Two further reasons, both inherited from the Collection decision and both still load-bearing here:
its builder closure receives `&mut Context<V>` rather than `&mut App`, so the result rows keep
routing their two callbacks through `cx.listener` exactly as they do today
(`views/search.rs:485-500`) instead of moving to `cx.processor`; and `VirtualListScrollHandle`'s
pixel access is what Decision 2 rests on, where `UniformListScrollHandle`'s public API is item-index
only and its inherited index readers are actively broken for a uniform list because `child_bounds` is
never populated.

*`uniform_list` is the fallback and its price is written down*, matching `render-performance`'s
treatment: the chip row leaves the scroll area and becomes pinned, `search`'s chip-row scenario
changes, and the row callbacks move to `cx.processor`. It is the better-tested element with O(1)
visible-range maths, and it loses on the chip row alone.

**The item list is `[chip row + heading] + rows + [footer]`.** The per-item `Vec<Size<Pixels>>` is
memoised on what it describes, mirroring `ItemSizes` (`viewmodel/collection_vm.rs`) exactly: one
`Size` per item rebuilt in `render` would be a row-count-sized allocation every frame, and that is
the class of defect `render-performance` was written about. `ROW_HEIGHT` supplies the row size; item
0's and the footer's heights are declared as constants and pinned by a test the way
`the_declared_row_height_is_the_designed_geometry` pins `ROW_HEIGHT`, because a declared height that
disagrees with the drawn one corrupts the scroll extent silently.

## Decision 4 — Where "is there more" lives: `SearchPage`, and no `total`

**Decision:** `pub struct SearchPage { pub tracks: Vec<TrackSummary>, pub page: u32, pub per_page: u32 }`.

`Vec<TrackSummary>` cannot express it, and something must. Three fields, and the omission is the
interesting part.

**`total` is deliberately absent.** `SearchResult<T>` carries it (`search_result.rs:5-12`) and the
temptation is to pass it through and compute a page count. The measurement forbids it:

- It is **not a bound on reachable results.** The service stops returning a `tracks` section after
  page 99 whatever `total` says — 2000 reachable against 43,588 claimed for `кино`, 30,514 for
  `beatles`, 1,199,151 for `любовь`. A page count derived from `total` would be wrong by 15× to 600×
  and would drive the app to issue thousands of requests that all come back empty.
- It is **not stable.** Three requests for `кино` inside a minute returned 43,588, 43,460 and 43,152.
  Two consecutive frames could compute two different last pages.

*Alternative considered — carry `total` and show "20 из 43 588".* Rejected: it would be a number the
app cannot honour. The user can reach 2000 of them. Displaying the larger figure is a promise the
service does not keep, and it is new Russian copy for a claim we know to be false.

**`per_page` comes from `SearchResult<Track>.per_page`, never from `Search::per_page`.** Both exist
(`search_result.rs:5-12`, `model/search/mod.rs:19-36`), and the measurement separates them: for
`type=all` the top-level `page` and `perPage` came back `null` while the per-section `perPage` was
`20`; for `type=track` both were populated. The per-section field is present whenever the section is,
so reading it is total.

**When the numbers are absent or inconsistent.** The section's `total` and `per_page` are non-`Option`
`u32` in the vendored model, so a section that arrives without them fails to deserialise and the
request is already an `ApiError` — no new path. The section being absent entirely is the ordinary
case (a query that matched nothing, or a page past the cap) and the existing `unwrap_or_default()`
already maps it to an empty vector; `SearchPage` reports `per_page` as the value the request assumed
and the page as empty, which the termination rule reads as terminal. If `per_page` arrives as `0`,
the page is treated as terminal rather than used as a divisor — there is no arithmetic on it anywhere,
which is what makes that safe.

## Decision 5 — Termination is a short page, or the service's stated last page

**Decision: a page returning fewer than `per_page` tracks is the last page, and page 99 is the last
page. `Exhausted` is sticky.**

Two conditions, and neither is an exception to the other. The first covers where a result set ends;
the second covers where the *service* ends, which the first cannot see.

| ending | what the service does | what the rule sees |
| --- | --- | --- |
| result set genuinely ends (`хмурый лауд`, 6 tracks) | page 0 returns 6, page 1 omits the section | 6 < 20 → terminal at page 0 |
| query matched nothing | section absent at page 0 | 0 < 20 → terminal, and `Empty` as today |
| service's hard cap (`кино`, 43,588 matches) | pages 98 and 99 return **20 each**; page 100 answers **HTTP 400**, `{"error":{"name":"validate","message":"100 must be less than 100"}}` | page == 99 → terminal at page 99 |

### Why the short page alone is not enough, and this is a defect not a tidying

The third row was originally recorded as *"section absent from page 100 → 0 < 20 → terminal at page
99"*. **That was mis-measured.** Re-measured on 2026-08-28 against `type=track` and `type=all` alike:
page 100 and page 101 both return HTTP 400 with the message above. The section is not absent — the
request is refused.

The consequence is user-visible and specific. A query with more than 2000 matching tracks returns a
**full** page at 99, which the short-page rule correctly reads as *not* terminal. The next extension
would therefore issue page 100, receive the 400, and land in `MoreState::Failed` — so the user who
scrolled to the end of a popular query would be shown `"Не удалось загрузить ещё"` and a
`"Повторить"` control that fails every time it is pressed. The one thing paging most has to get
right is reaching the end, and it would have reported a permanent failure there.

So the stop is stated: `ymapi::LAST_SEARCH_PAGE = 99`, declared in the layer that already owns every
other fact about this endpoint's shape, justified in its own doc comment by the observation above,
and read — never re-derived — by `MoreState::after`.

**Stated, never sniffed.** The rule deliberately does not match on the error text. `ApiError::Service`
carries vendor prose that can be reworded without notice, and a paging rule resting on a substring is
worse than a constant whose provenance is written down.

**The trade-off, stated rather than hidden.** If the service ever *raises* its cap, the app
under-fetches past 2000 tracks. That is an acceptable loss against a guaranteed error at the end of
every large result set. If the service ever *lowers* it, the short-page rule still terminates
correctly, because a page past a lower cap comes back empty and 0 is shorter than `per_page`. The
constant is therefore a floor on correctness rather than a load-bearing assumption, and the two
conditions are independent: a short page ends a small result set wherever it falls, and the cap ends
a large one.

**Terminality still has one home.** Both conditions are evaluated in `MoreState::after`, so the first
page and the hundredth cannot disagree about what an ending is. Once `more` is `Exhausted` the
`extend` command is a no-op and no request is ever issued for page N+1 — so a user parked at the true
end costs nothing, however long they sit there or however many times the trigger fires. `Exhausted`
is never cleared by an extension; only a new query or scope resets the whole state.

*Alternative considered — keep only the short-page rule and let the 400 become a failed extension.*
Rejected: it is exactly the defect above. The rows would survive, which is something, but the footer
would offer a retry that cannot work and the app would issue one doomed request per attempt.

*Alternative considered — detect the cap at runtime from the error.* Rejected on the substring
argument above. It would also cost one guaranteed failed request per query that reaches the end, to
learn a bound the service already states.

*Alternative considered — stop at `page * per_page >= total`.* Rejected on both measurements in
`proposal.md`, and it would additionally never fire for `любовь`, whose `total` implies 59,957 pages
against 100 reachable.

## Decision 6 — Superseded requests: reuse the one task field, add nothing

**Decision: the page request goes in the existing `task: Option<Task<()>>`
(`viewmodel/search_vm.rs:98-100`). No sequence numbers, no generation counter, no comparison of a
response against the current query.**

That field's doc comment already states the mechanism: *"Assigning it drops the previous task, and
dropping a GPUI task cancels it. That single fact buys the debounce, latest-wins cancellation, and
the guarantee that a stale response cannot overwrite a newer query."* Putting the page request there
extends the same guarantee to pages for free. `query_changed`, `scope_changed` and `retry` all reach
`run_query`, which assigns the field — so an in-flight page 2 is **cancelled** by a query change or a
chip change and can never complete. **A late page cannot append onto a different query's results
because it cannot land at all.** This is a structural impossibility rather than a checked condition,
which is why no check is specified.

Two rules `extend` must not inherit from `spawn_search`:

- **No debounce.** `spawn_search` awaits `DEBOUNCE` before the request (`search_vm.rs:224`). A scroll
  is not typing; a 250 ms stall before the next page would be a visible gap at the bottom of the
  list. `extend` spawns the request directly.
- **No `Pending`.** `run_query` sets `SearchState::Pending` before spawning (`search_vm.rs:212`),
  which is correct for a new query and catastrophic for an extension — it would blank the rows the
  user is looking at. `extend` leaves `Results` in place and sets `more = Loading`.

`extend` is a no-op unless the state is `Results` with `more == Available`, so a burst of scroll
events costs one request rather than one per event — the same guard the queue panel's `extend_queue`
relies on (`features/player/player_view.rs:757-761`).

`self.page` is reset to 0 by `run_query`, in the same place that sets `Pending`, so there is one
place where a new search forgets where the old one had got to.

## Decision 7 — Loading-more is a flag on `Results`, not a sixth state

**Decision:** `Results { tracks: Rc<[TrackSummary]>, more: MoreState }`, with
`MoreState = Available | Loading | Exhausted | Failed(Rc<ApiError>)`.

`SearchState`'s five variants are mutually exclusive with *having rows* — `Idle`, `Pending`, `Empty`,
`Failed` and `Provisional` all render bodies with no result list in them
(`packages/desktop/src/model/search.rs:14-34`). A sixth variant carrying rows would mean
`views/search.rs` matched two variants that both render the list, and the windowed builder would have
to handle both. The distinction that matters — *are we fetching more* — is a property of a results
list, not a peer of not having one.

**A failed page 2 must not destroy page 1, and the type is what enforces it.** The failure is
`MoreState::Failed`, reachable only from inside `Results`, so there is no assignment that discards
`tracks`. The existing top-level `Failed` state is left for what it means today: the *first* page of
a query failed and there is nothing to show. Concretely, the footer shows the failure with a
`"Повторить"` control that re-requests **the same page**, and the rows above it do not move — the
scroll offset is untouched, because nothing above the footer changed.

*Alternative considered — reuse the existing top-level `Failed` for an extension failure.* Rejected
outright: it throws away rows the user can see, on a network blip, at the bottom of a long scroll.

**Accumulation cost.** `Rc<[TrackSummary]>` is immutable, so appending rebuilds it. That is one
allocation **per page** — at most 100 per query, and never in `render`. It is not a per-frame cost
and `app-state`'s *"render stays cheap"* is untouched. The `Rc` still does the job it was chosen for:
the view takes a refcount bump per frame, not a copy of up to 2000 tracks.

## Decision 8 — The trigger hangs off the visible range, not off a wheel listener

**Decision: the `v_virtual_list` builder closure compares its `range.end` against the loaded item
count and dispatches `extend` through `cx.defer` when it comes within one viewport of the end.**

The queue panel implements the wheel-listener form of this today and it was read closely before being
rejected here: `QUEUE_EXTEND_MARGIN = px(60.)`
(`packages/desktop/src/features/player/player_view.rs:54`), the closure comparing `-scroll.offset().y`
against `scroll.max_offset().height - MARGIN` (`:750-763`), wired via
`.track_scroll(scroll).on_scroll_wheel(extend)` (`:828-829`).

**Search should not reuse it, and the reason is specific rather than stylistic.** `on_scroll_wheel`
fires on a wheel event and on nothing else. The queue panel can afford that because it is a small
`overflow_y_scroll` div with no scrollbar and no keyboard target. Search's results become a
`v_virtual_list`, and `gpui_component::scroll::Scrollbar` is implemented for
`VirtualListScrollHandle` (`src/scroll/scrollbar.rs:58-68`, `virtual_list.rs:60`) — so the list can be
driven by dragging the scrollbar to the bottom, which emits no wheel event. The user would arrive at
the end of the loaded rows and nothing would fetch. A trigger that only some scroll gestures fire is
worse than no trigger, because the failure is intermittent.

The visible range is the right signal because it is what the windowing element already computes, for
every way of scrolling, and it is expressed in items rather than pixels — so no margin constant needs
tuning and `QUEUE_EXTEND_MARGIN` gets no Search-flavoured twin.

**Dispatching from a builder closure needs care and gets it.** The closure runs during prepaint, so
it must not spawn a task inline; `cx.defer` runs the command after the current update cycle, which is
the mechanism this decision specifies. Writing from that closure is already established in the
codebase — Collection's builder writes its `built_rows` `Cell` (`views/collection.rs:250-252`) — but
that is a `Cell` write, and a task spawn is not, which is why the deferral is stated as part of the
decision rather than left to the implementer. `extend`'s own guard makes a duplicate dispatch from
two consecutive frames harmless.

*Alternative considered — a `"Показать ещё"` button as the last item.* Rejected: it is new Russian
copy for an interaction the app already expresses by scrolling in the queue panel, and it puts a
click between the user and the rest of their results.

## Decision 9 — Scroll position on a new query

**Decision: `run_query` resets the offset to the top.**

The handle survives a form swap by design (Decision 2), so without this a user scrolled 400 rows into
`кино` who then types `любовь` would land 400 rows into a list that is 20 rows long. `set_offset` is
available directly through the `Deref`, so this is one call in the one place that already resets
`page` and `state`. `extend` never touches the offset — appending below the viewport must not move
what the user is reading.

## What was measured, in one place

All figures from anonymous `GET https://api.music.yandex.net/search/`, 2026-08-28:

- `tracks.perPage = 20` on every query and every page observed.
- `tracks.total` for `кино` returned **43,588 / 43,460 / 43,152** across three requests in one minute.
- Pages **0–99 return 20 tracks**, on `кино` (total 43,588), `beatles` (30,514) and `любовь`
  (1,199,151). Reachable depth is **2000 tracks**, independent of `total`.
- **Corrected on re-measurement, 2026-08-28.** Page 100 does *not* omit the `tracks` section, as this
  document first recorded — it answers **HTTP 400**,
  `{"error":{"name":"validate","message":"100 must be less than 100"}}`, on `type=track` and
  `type=all` alike, and page 101 answers the same. Pages 98 and 99 still return 20 each, so the
  reachable depth is unchanged and only the *shape of the ending* was wrong. Decision 5 records what
  that cost and what replaced it.
- `кино` re-measured at **43,470** at page 0 against **43,588** at page 1 in the same minute, which
  re-confirms that `total` is an estimate.
- `type=all` and `type=track` returned **identical track ids** for pages 0, 1 and 2 of `кино`.
- Top-level `Search::page` / `Search::per_page` were **`null` for `type=all`** and **populated for
  `type=track`**; the per-section `SearchResult<Track>.perPage` was `20` in both.
- `хмурый лауд` returned **6 tracks with `total = 6`** at page 0 and no `tracks` section at page 1.
- A query matching nothing omits the `tracks` section at page 0.
