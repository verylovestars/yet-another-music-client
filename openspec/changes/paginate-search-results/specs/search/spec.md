## ADDED Requirements

### Requirement: The search response is paged, and the results list reaches every page the service will return

The search request SHALL carry a page number, and the wrapper SHALL return enough of the response for
a caller to know whether another page exists. `YMApi::search` currently builds
`SearchOptions::new(text).item_type(scope.item_type())` and never calls `.page(..)`
(`packages/ymapi/src/client.rs:243-262`); `SearchOptions::new` sets `page: 0`
(`yandex-music-0.7.0/src/api/search/get_search.rs:17-31`) and `Endpoint::path` interpolates it into
every request (`get_search.rs:45-50`), so every request the application can make is page 0. The
wrapper additionally discards `total` and `per_page`, which `SearchResult<T>` carries
(`yandex-music-0.7.0/src/model/search/search_result.rs:5-12`), and returns a bare
`Vec<TrackSummary>` from which no caller can tell a complete result set from a truncated one.

The wrapper's answer SHALL carry the tracks, the page that was fetched and the `per_page` the service
reported. `per_page` SHALL be read from the per-section `SearchResult<Track>` field and SHALL NOT be
read from `Search::per_page` (`yandex-music-0.7.0/src/model/search/mod.rs:19-36`): measured
2026-08-28, the top-level `page` and `perPage` come back `null` for `type=all` and populated for
`type=track`, while the per-section `perPage` is `20` in both.

The answer SHALL NOT carry `total`. Measured against the live service on 2026-08-28, `total` is
neither a bound on what is reachable nor stable between two requests for the same query: pages 0–99
return 20 tracks and **page 100 and beyond are refused with HTTP 400** — 2000 tracks reachable —
while `total` reported 43,588 for `кино`, 30,514 for `beatles` and 1,199,151 for `любовь`; and three
requests for `кино` inside one minute returned 43,588, 43,460 and 43,152. A page count derived from it
would be wrong by between 15× and 600× and would differ between two frames.

**Termination SHALL be decided by two stated conditions, evaluated in one place.**

The first is the short page: a page returning fewer tracks than `per_page` SHALL be the last page.
That covers a result set that genuinely ends (`хмурый лауд` returns 6 tracks with `total = 6` at page
0 and no `tracks` section at page 1) and a query that matched nothing (the section is absent at page
0), with no page number involved.

The second is the service's own last page. A result set larger than the reachable depth returns a
**full** page at the boundary, so the short-page rule reads it as *not* terminal; measured 2026-08-28,
pages 98 and 99 of `кино` each return 20 tracks and page 100 answers **HTTP 400** with
`{"error":{"name":"validate","message":"100 must be less than 100"}}`, on `type=track` and `type=all`
alike. The last page the service will answer for SHALL therefore be a named constant in the wrapper
layer, justified there by that observation, and a page at that index SHALL be terminal however many
tracks it carries.

**Reaching the deepest page the service will answer SHALL be an ordinary terminal state and SHALL
NOT be a failure.** The refused page SHALL never be requested: the app SHALL stop before it rather
than recover from its answer. A user who scrolls to the end of a large result set SHALL see the list
simply stop, with no loading indicator left up and no retry control offered — a retry there could
never succeed.

The stop SHALL NOT be derived from the error's text. `ApiError::Service` carries vendor prose that
can be reworded without notice, and a paging rule resting on a substring is less trustworthy than a
constant whose provenance is recorded. If the service raises its cap the app under-fetches past the
stated depth, which is accepted; if the service lowers it, the short-page rule still terminates
correctly on the empty page that results.

Once a result set is known to be exhausted, no request SHALL be issued for any later page, however
long the user remains at the end of the list and however many times the trigger fires.

Both wired scopes SHALL use one code path. Measured 2026-08-28, `type=all` and `type=track` returned
identical track ids for pages 0, 1 and 2 of `кино`, so neither scope
(`packages/ymapi/src/search.rs:15-18`) needs a special case.

#### Scenario: A request carries the page it asks for

- **WHEN** the wrapper builds a search request for page N
- **THEN** the built path contains that page number
- **AND** the query is still percent-encoded, and the path still contains exactly the three separators the endpoint declares

#### Scenario: The answer says whether another page exists

- **WHEN** a search page is returned to a caller
- **THEN** the caller receives the tracks, the page that was fetched and the service's `per_page`
- **AND** the caller can distinguish a full page from a short one without a second request

#### Scenario: `total` is not exposed and no page count is computed from it

- **WHEN** the wrapper projects the response
- **THEN** `total` is not carried to any caller
- **AND** no page count, no last-page index and no "N of M" figure is derived from it anywhere in the application

#### Scenario: A short page ends the result set

- **WHEN** a page returns fewer tracks than the service's `per_page`
- **THEN** the result set is treated as exhausted
- **AND** no request is issued for the following page

#### Scenario: An absent section is an empty page, not a failure

- **WHEN** the response contains no `tracks` section
- **THEN** the page is an empty page rather than an error
- **AND** an empty page 0 is the empty-result state, while an empty later page exhausts an existing result set without disturbing its rows

#### Scenario: Reaching the service's last page is a terminal state, not a failure

- **WHEN** the user scrolls to the end of a result set larger than the service will surface, so the last reachable page comes back full
- **THEN** that page is terminal despite being full, and the list simply stops growing
- **AND** the page the service refuses is never requested
- **AND** no failure is reported, no loading indicator is left in place, and no retry control is offered

#### Scenario: The stop is a stated bound, not a recovered error

- **WHEN** the last reachable page is decided
- **THEN** it is read from a named constant in the wrapper layer, justified there by the measured refusal
- **AND** it is not derived from the text of any error the service returns

#### Scenario: A result set shorter than the cap still ends on its own terms

- **WHEN** a result set ends before the service's last page
- **THEN** the short page that ends it is terminal wherever it falls
- **AND** the stated cap changes nothing about that ending

#### Scenario: Both wired scopes page identically

- **WHEN** the same query is paged under the all-types scope and under the tracks scope
- **THEN** the same paging path serves both
- **AND** neither scope carries a special case for its page numbering

### Requirement: The route's body is a scrolling column in its design-length states and a windowed list when it has results

The Search route SHALL render its five design-length states — idle, pending, empty, failure and the
provisional-chip body — in the scrolling-column form of the page body,
`PageContent::new(id, handle)` (`packages/ui/src/page.rs:148`), at the body spacing the page already
defines: gap 19 and padding [0,21,21,21]. Each of those bodies is a chip row, a history list, six
constant cards or a message, so its length is decided by the design and `render-performance` requires
that it SHALL NOT be windowed.

The results list SHALL be **windowed**, on the same rule as any other service-length list. This
supersedes the un-windowed decision on the measurement that decision named as its own trigger. The
response paginates and the list accumulates, so its length is decided by the service: at the 9 layout
nodes per row the designed track row builds, the reachable ceiling of 2000 rows is **18,000 layout
nodes — 1.46× the 12,321 that the Collection route built at 1369 rows when it measured 830.70 ms per
frame and 1.2 fps**. An accumulating un-windowed list would become the slowest surface in the
application.

The route SHALL still contain **exactly one scroll container in every state**, and a windowed list
SHALL NOT be nested inside a scrolling ancestor — GPUI's scroll listener is bubble-phase and does not
stop propagation, so one wheel event would apply its delta twice
(`openspec/changes/render-performance/specs/render-performance/spec.md:57-68`). The results state
SHALL therefore use the framing form of the page body, which takes no scroll handle and installs no
scroll listener (`packages/ui/src/page.rs:177-183`), and the windowed list SHALL own the scrolling.
The route SHALL NOT introduce a scroll container of its own in any state.

The chip row SHALL continue to scroll with the content rather than being pinned above it, in the
results state as in every other. GPUI has no sticky positioning and no backdrop filter, so pinning it
would mean an absolutely positioned element with an opaque fill drawn over scrolling content — the
exact substitute the `page-header` capability was created to delete
(`openspec/specs/page-header/spec.md:24-38`). In the results state this SHALL be achieved by making
the chip row the windowed list's first item, which requires an element admitting per-item heights; a
uniform-height windowed list cannot hold an item that is not row-height and would force the chip row
outside the scroller.

The paging trigger SHALL hang off scrolling the route already has — the windowed list's own visible
range — and SHALL NOT introduce a second scroller, a nested scroller or a control that must be
clicked. It SHALL respond to every way the list can be scrolled, not only to a wheel event, because
the windowed list can also be driven by dragging its scrollbar, which emits no wheel event.

Each row SHALL declare its height in advance, as the designed track row already does
(`packages/ui/src/track_row.rs:22-35`), and so SHALL the chip-row item and the extension footer: a
windowed list lays each item out at the size it is told, and an item whose real height disagrees is
squeezed or gapped while the scroll extent drifts, with no panic and no warning.

The per-item size vector the windowed list consumes SHALL be cached on what it describes rather than
rebuilt each frame, because a vector with one entry per row rebuilt in `render` is a row-count-sized
allocation per frame.

Activating a result from any scroll position SHALL hand the player the track that row represents.

Starting a new search — a query change or a scope change — SHALL return the results to the top,
because the scroll position of a list that no longer exists is meaningless. Extending the list SHALL
NOT move the scroll position: rows appended below the viewport must not disturb what the user is
reading.

#### Scenario: The results list is bounded by the viewport, not by how far the user has scrolled

- **WHEN** the loaded result count grows from one page to many
- **THEN** the number of row elements built in one frame stays bounded by what the viewport can show
- **AND** growing the loaded count does not increase the number of elements built per frame

#### Scenario: The design-length states are not windowed

- **WHEN** the search state is idle, pending, empty, failed or provisional
- **THEN** that body renders in the scrolling-column form and every child is built directly
- **AND** the history list and the card row are likewise built directly, because each is a design-length list

#### Scenario: The route contains exactly one scroll container in every state

- **WHEN** any state of the Search route renders
- **THEN** the route has one scroll container and not two
- **AND** in the results state the page body installs no scrolling of its own and the windowed list owns it
- **AND** one scroll gesture over the results moves them by one gesture's worth

#### Scenario: The chip row scrolls with the content

- **WHEN** the user scrolls the Search route in any state
- **THEN** the chip row moves with the body and leaves the viewport
- **AND** no absolutely positioned overlay is drawn over the scrolling content to keep it visible
- **AND** in the results state this is achieved without moving the chip row outside the scroll area

#### Scenario: The paging trigger fires however the list was scrolled

- **WHEN** the user reaches the end of the loaded rows by wheel, by dragging the scrollbar, or by any other means the list offers
- **THEN** the next page is requested
- **AND** no control had to be clicked to request it
- **AND** no scroll container was added to produce the trigger

#### Scenario: Every item's height is declared and pinned

- **WHEN** the windowed list is given its per-item sizes
- **THEN** each row's declared height is the designed row height, and the chip-row item's and footer's declared heights are the geometry they are drawn from
- **AND** a test fails if a declared height and its geometry drift apart

#### Scenario: The size vector is not rebuilt each frame

- **WHEN** two consecutive frames render the same number of results
- **THEN** the same per-item size allocation is reused
- **AND** no allocation proportional to the row count occurs inside `render`

#### Scenario: Activating a row from any scroll position starts that row's track

- **WHEN** the user scrolls the results and activates a row part-way down the list
- **THEN** the track handed to the player is the one that row displays
- **AND** it is not the track at the same offset within any subrange

#### Scenario: A new search returns to the top and an extension does not move

- **WHEN** the user has scrolled deep into one query's results and then changes the query or the chip
- **THEN** the new results are shown from the top
- **AND** when instead a further page is appended to the same results, the scroll position is unchanged

## MODIFIED Requirements

### Requirement: Typing schedules one debounced search, and superseded requests are cancelled

The query SHALL be owned by a ViewModel, and a search request SHALL be issued only after typing pauses, never once per keystroke. A request made obsolete by further typing SHALL be cancelled, and its result SHALL NOT be rendered.

The selected chip SHALL be part of the request, not a filter applied afterwards. Changing the chip while a query is active SHALL re-issue through the **same** debounce path the query change uses, so the two knobs cannot race: there SHALL be one scheduled search at a time describing the current pair of query and scope, and a result computed for a superseded pair SHALL NOT be rendered. Selecting a chip whose scope the wrapper cannot answer SHALL issue no request at all and SHALL set the provisional state instead.

Pressing Enter SHALL issue no additional request. The debounced search for that exact text has already run or is already scheduled, and `SearchVm::query_changed` early-returns on an identical query (`viewmodel/search_vm.rs:120`); Enter's only effect is the history commit.

**A request for a further page SHALL be governed by the same single-task rule.** It SHALL be held in the same slot as the debounced search, so that assigning a new search drops it and dropping it cancels it (`viewmodel/search_vm.rs:98-100`). A page request in flight when the query or the chip changes SHALL be cancelled and SHALL NOT complete, which is what makes it impossible for a page computed for one query to be appended to another's results. This SHALL be a structural property of there being one task, not a check comparing a response against the current query: no sequence number, no generation counter and no discarded-response branch SHALL be required.

**A page request SHALL NOT take the debounce.** The debounce exists because typing emits an event per keystroke; scrolling to the end of a list is a single intent already made, and delaying the next page behind a 250 ms timer would be a visible gap at the bottom of the results. **A page request SHALL NOT set the pending state**, which represents having no results to show and would blank the rows the user is looking at.

**A page request SHALL be issued at most once per extension.** While one is in flight, or once the result set is exhausted, the trigger SHALL be a no-op — so a burst of scroll events costs one request rather than one per event.

#### Scenario: A burst of keystrokes issues one request

- **WHEN** the user types several characters faster than the debounce interval
- **THEN** at most one search request is issued
- **AND** it carries the query as it stood after the last keystroke, with the selected scope

#### Scenario: A superseded result never reaches the screen

- **WHEN** a request is in flight and the user types again
- **THEN** the in-flight request is cancelled
- **AND** its result cannot replace the results of the newer query, whichever order they would have completed in

#### Scenario: The query lives on a ViewModel

- **WHEN** the query changes
- **THEN** the change is applied by a named command on the ViewModel that also notifies
- **AND** the view neither assigns the query directly nor awaits the request itself

#### Scenario: Changing the chip re-issues the active query

- **WHEN** a query is active and the user selects a different wired chip
- **THEN** the search is re-issued for the same text at the new scope
- **AND** it travels the same debounce path a typed change travels
- **AND** the previous request is cancelled and its result is not rendered

#### Scenario: A scope change cannot race a query change

- **WHEN** the user changes the chip and the query within one debounce interval, in either order
- **THEN** exactly one request is issued
- **AND** it carries the query and the scope as they stood after the last of the two changes
- **AND** no result computed for the earlier pair is rendered

#### Scenario: Enter issues nothing new

- **WHEN** the field holds a query whose debounced search has run or is scheduled, and the user presses Enter
- **THEN** no additional request is issued
- **AND** the state on screen is left as the debounced search produced it

#### Scenario: A page in flight is cancelled by a new query

- **WHEN** a request for a further page is in flight and the user changes the query
- **THEN** that page request is cancelled and does not complete
- **AND** no track from it appears among the new query's results, whichever order the two would have completed in

#### Scenario: A page in flight is cancelled by a chip change

- **WHEN** a request for a further page is in flight and the user selects a different wired chip
- **THEN** that page request is cancelled and does not complete
- **AND** the re-issued search starts from the first page

#### Scenario: A page request is neither debounced nor treated as pending

- **WHEN** the trigger asks for the next page
- **THEN** the request is issued without waiting for the debounce interval
- **AND** the results already on screen remain visible throughout, rather than being replaced by the pending state

#### Scenario: A burst of triggers costs one request

- **WHEN** the paging trigger fires several times before the page it asked for has arrived
- **THEN** exactly one request is issued
- **AND** further triggers are no-ops until that request settles

### Requirement: Pending, results, empty and failure are four distinct observable states

The search state SHALL be representable on the ViewModel and SHALL distinguish work in progress, a non-empty result set, a successful search that matched nothing, and a failed search. A failure SHALL be recorded as a state; the task SHALL NOT unwrap or panic on the error path.

A fifth observable state SHALL join them: **idle**, the route's discovery body — the chip row, the search history and `"Часто ищут"`. Idle SHALL be distinguishable from every other state and SHALL NOT be presented as an empty result or as a failure: it is the state of a route nobody has typed into yet, not the state of a search that found nothing. Idle SHALL NOT be an empty `Vec` of children the way it was before this change (`features/search/search_bar.rs:102`).

Emptying the query SHALL return to that idle body. It SHALL NOT return another route's content, because search no longer borrows one. Whitespace SHALL be treated as empty (`model/search.rs:51`), and no request SHALL be issued for an empty query.

**Fetching a further page SHALL NOT be a sixth top-level state.** It SHALL be a sub-state of the results state, which SHALL carry the accumulated tracks together with whether a further page is available, being fetched, exhausted, or was refused. All five states above are mutually exclusive with having rows; a sixth that carried rows would oblige every branch that renders the route to build the results list twice.

**A refused page SHALL NOT destroy results already shown.** A failure while extending SHALL leave every accumulated track in place and in order, SHALL be reported at the end of the list rather than in place of it, and SHALL offer a control that re-requests the same page. The state SHALL NOT transition from results to the top-level failure state on an extension; the top-level failure state SHALL continue to mean that the first page of a query failed and there is nothing to show.

**The exhausted sub-state SHALL be sticky.** Once a result set is known to be complete, no later page SHALL return it to the available sub-state; only a new query or a new scope SHALL reset it.

#### Scenario: Work in progress is visible

- **WHEN** the query has changed and no result has yet been applied
- **THEN** the pending state is shown, reading `"Ищем…"`
- **AND** the pending state covers the debounce wait as well as the request, so it does not flicker between keystrokes

#### Scenario: A search that matched nothing

- **WHEN** the search succeeds and returns no tracks
- **THEN** the empty state is shown, reading `"Ничего не нашлось"` with the detail `"Попробуйте другой запрос"`
- **AND** it is not presented as a failure

#### Scenario: A search that failed

- **WHEN** the request fails for any reason, including an unreachable network
- **THEN** the failure state is shown, reading `"Не удалось выполнить поиск"` with the detail `"Проверьте подключение и попробуйте ещё раз"`
- **AND** a control labelled `"Повторить"` re-runs the same query
- **AND** the application does not panic, and the rest of the app remains usable

#### Scenario: Results reuse the designed track row

- **WHEN** results are shown
- **THEN** they are listed under a 15/700 heading reading `"Треки"`
- **AND** each result renders with the designed track row — cover 40, title 13/500, artist 12/normal and duration
- **AND** this capability defines no second track row of its own

#### Scenario: The idle body is a state of its own

- **WHEN** the route is open and no query has been entered
- **THEN** the chip row, the search history and `"Часто ищут"` are shown
- **AND** neither `"Ничего не нашлось"` nor a failure message appears
- **AND** no request has been issued

#### Scenario: Emptying the query returns to the idle body

- **WHEN** the query is emptied, by deletion or by any clear action
- **THEN** the idle body is shown again
- **AND** no request is issued for the empty query
- **AND** no other route's content is shown, because the route has a body of its own

#### Scenario: Whitespace is not a query

- **WHEN** the field contains only whitespace
- **THEN** it is treated as empty
- **AND** the idle body is shown

#### Scenario: Fetching more is visible without replacing what is shown

- **WHEN** a further page is being fetched
- **THEN** the accumulated results remain on screen and scrollable throughout
- **AND** the fetch is indicated at the end of the list
- **AND** the pending state is not shown

#### Scenario: A refused page leaves the shown results intact

- **WHEN** a request for a further page fails
- **THEN** every track already accumulated remains on screen, in order
- **AND** the failure is reported at the end of the list with a control that re-requests the same page
- **AND** the state is not the top-level failure state

#### Scenario: A completed result set shows no further-fetch affordance

- **WHEN** the result set is exhausted
- **THEN** no fetching indicator and no further-page control is shown at the end of the list
- **AND** a result set shorter than one page shows none from the moment it arrives

#### Scenario: Exhaustion is not undone by a later page

- **WHEN** a result set has been marked exhausted
- **THEN** no subsequent response returns it to the available sub-state
- **AND** only a new query or a new scope resets it

## REMOVED Requirements

### Requirement: The route's body is one scrolling column and the results list is neither paged nor windowed

**Reason**: The requirement's central premise is measured false, and it named this measurement as the
condition for its own replacement. It states that the results list *"SHALL remain **un-paged and
un-windowed**"* because *"the response is a single un-paged page — measured at roughly 20 tracks
against the live service — so its cost is already bounded"*, and its scenario **"A larger page would
change the decision"** provides: *"WHEN the search response is observed to paginate ... THEN the
results list is windowed on the same rule as any other service-length list, AND the change is
justified by the new measurement rather than by the presence of a service call."*

The response paginates. `SearchOptions` carries a `page` the wrapper never sets
(`packages/ymapi/src/client.rs:243-262`, `yandex-music-0.7.0/src/api/search/get_search.rs:17-31`,
`:45-50`), and anonymous requests on 2026-08-28 returned 20 distinct tracks per page for pages 0
through 99 on `кино`, `beatles` and `любовь` — 2000 reachable tracks against a first page of 20. The
requirement is therefore removed on exactly the evidence it asked for, and not on the presence of a
service call.

It is removed rather than amended because three separate parts of it assert the opposite of what
replaces it: its **header** says *"neither paged nor windowed"*, its **body** says the list *"SHALL
remain un-paged and un-windowed"*, and its scenario **"The results list is bounded by the response,
not by a window"** requires that *"every result is built directly, with no windowing machinery"* and
that *"the row count is bounded because the response is a single un-paged page"*. A `MODIFIED` entry
cannot rename a header, and a requirement whose title contradicts its own rules cannot be amended into
truth. This follows the precedent set at
`openspec/changes/archive/2026-08-28-search-screen/specs/search/spec.md:499` for a requirement whose
mechanism was deleted and one of whose scenarios asserted the opposite of the new behaviour.

**Migration**: Nothing this requirement guaranteed is lost. `### Requirement: The route's body is a
scrolling column in its design-length states and a windowed list when it has results` carries every
surviving guarantee, in most cases verbatim:

- The **scrolling-column form and the body spacing** — `PageContent::new(id, handle)`
  (`packages/ui/src/page.rs:148`), gap 19 and padding [0,21,21,21] — are kept for the five
  design-length states, which is every state this requirement's rule still fits.
- The **no-nested-scroll rule** is kept and strengthened. Where this requirement forbade the route a
  scroll container of its own inside its scrolling body, its replacement requires exactly one scroll
  container in every state and names how the results state achieves that — the framing form of the
  page body (`packages/ui/src/page.rs:177-183`), which takes no handle and installs no listener. The
  citation to `openspec/changes/render-performance/specs/render-performance/spec.md:57-68` and the
  bubble-phase reasoning behind it are carried over unchanged.
- The scenario **"The route introduces no nested scroll container"** is superseded by **"The route
  contains exactly one scroll container in every state"**, which keeps its guarantee that one scroll
  gesture moves the content by one gesture's worth.
- The **chip row scrolling with the content** is kept in full, including the reason — no sticky
  positioning, no backdrop filter, and the `page-header` citation
  (`openspec/specs/page-header/spec.md:24-38`) — and gains the rule that the results state achieves it
  without moving the chip row outside the scroll area, which is what makes the windowing decision
  compatible with it. Its scenario **"The chip row scrolls with the content"** is carried over with
  that clause added.
- The scenario **"Activating a row from any scroll position starts that row's track"** is carried over
  **verbatim**, including its `AND` that the track is not the one at the same offset within any
  subrange — the guarantee windowing most endangers.
- The scenario **"The non-result states are built directly too"** is carried over as **"The
  design-length states are not windowed"**, with the same list of bodies and the same reason.

The only guarantees deliberately not carried are the three the measurement contradicts: that the list
is un-paged, that it is un-windowed, and that its row count is bounded by a single response. The
scenario **"The results list is bounded by the response, not by a window"** is replaced by **"The
results list is bounded by the viewport, not by how far the user has scrolled"**, and the scenario
**"A larger page would change the decision"** is retired because it has fired — its instruction is
discharged by this change rather than left standing for a future one.

Reconciliation note, because `render-performance` is unarchived: that change has **no `search` delta**
— it was retired on 2026-08-28 and `openspec/changes/render-performance/specs/` contains no `search/`
directory — so nothing here collides with it and no file of its is edited. What is stale there is
prose in its `proposal.md`: the bullet *"Search results are measured and deliberately left alone"* and
the `search` entry under *Modified Capabilities*. Both are falsified by the measurement above and the
correction belongs to whoever archives that change. Its `render-performance` capability needs no
delta: *"A route's per-frame layout cost is bounded by its viewport, not by its data"* already
requires a service-length list to be windowed, and search simply stops being the exception its
proposal names. **`render-performance` SHALL archive before this change**, because the requirement
permitting a route body to frame a self-scrolling child lives in
`openspec/changes/render-performance/specs/page-header/spec.md:10-16` and is absent from
`openspec/specs/page-header/spec.md`; archiving in the other order would leave the main specs
describing a page body that is always one scrolling column.
