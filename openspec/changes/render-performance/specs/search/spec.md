## MODIFIED Requirements

### Requirement: Results replace the page body while a query is active and the body is restored when it is cleared

While the query is non-empty, the route's scroll area SHALL render the search state in place of the route's own children. When the query becomes empty, the route's own body SHALL be restored. The header, the field and the caret SHALL remain in place throughout.

The results list's length is decided by a service response, but that response is a **single un-paged page** — measured at roughly 20 tracks against the live service — so its cost is already bounded and it SHALL NOT be windowed. At ~20 rows the list builds on the order of 180 layout nodes, fewer than the Home route builds from its own design-fixed content.

The reason this is stated rather than left implicit: the search surface renders **inside** the route's scrolling body. A windowed list there would have to move that body to the non-scrolling framing form for every route, and a self-scrolling list inside a scrolling ancestor is the bubble-phase double-scroll this capability's sibling requirements forbid. Bounding 180 nodes is not worth introducing that.

If the search response ever gains paging, or its page grows past the bound the `render-performance` capability sets, the results list SHALL be windowed on the same rule as any other service-length list. The condition is the page size, not the presence of a service call.

Activating a result from any scroll position SHALL hand the player the track that row represents.

#### Scenario: Body is replaced, not pushed down

- **WHEN** a query is active
- **THEN** the scroll area shows the search state and none of the route's own content
- **AND** the header keeps its position, and the field keeps its text and its focus

#### Scenario: Clearing restores the original body

- **WHEN** the query is emptied, by deletion or by any clear action
- **THEN** the route's own body is shown again, unchanged
- **AND** no request is issued for the empty query

#### Scenario: Whitespace is not a query

- **WHEN** the field contains only whitespace
- **THEN** it is treated as empty
- **AND** the route's own body is shown

#### Scenario: Results reuse the designed track row

- **WHEN** results are shown
- **THEN** they are listed under a 15/700 heading reading `"Треки"`
- **AND** each result renders with the designed track row — cover 40, title 13/500, artist 12/normal and duration
- **AND** this capability defines no second track row of its own

#### Scenario: Leaving the route discards the search

- **WHEN** the user navigates to another route
- **THEN** the query and its results are discarded with that route
- **AND** the destination route shows its own body and an empty field

#### Scenario: The results list is bounded by the response, not by a window

- **WHEN** a query returns a full page of results
- **THEN** every result is built directly, with no windowing machinery
- **AND** the row count is bounded because the response is a single un-paged page
- **AND** the measured page size is recorded so the decision can be revisited if it changes

#### Scenario: The search surface is never nested inside a scrolling ancestor as a self-scrolling list

- **WHEN** the search surface replaces a route's body
- **THEN** it renders inside that route's scrolling body as ordinary children
- **AND** it introduces no scroll container of its own
- **AND** one scroll gesture over the results moves them by one gesture's worth

#### Scenario: A larger page would change the decision

- **WHEN** the search response is observed to paginate, or to return a page beyond the per-frame element budget
- **THEN** the results list is windowed on the same rule as any other service-length list
- **AND** the change is justified by the new measurement rather than by the presence of a service call

#### Scenario: The non-result states are built directly too

- **WHEN** the search state is pending, empty or failed
- **THEN** that rendering is built directly
- **AND** the results heading is likewise built directly

#### Scenario: Activating a row from any scroll position starts that row's track

- **WHEN** the user scrolls the results and activates a row part-way down the list
- **THEN** the track handed to the player is the one that row displays
- **AND** it is not the track at the same offset within any subrange
