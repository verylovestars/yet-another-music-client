## MODIFIED Requirements

### Requirement: Results replace the page body while a query is active and the body is restored when it is cleared

While the query is non-empty, the route's scroll area SHALL render the search state in place of the route's own children. When the query becomes empty, the route's own body SHALL be restored. The header, the field and the caret SHALL remain in place throughout.

The results list's length is decided by a service response rather than by the design, so it SHALL be windowed: the rows built in one frame SHALL be bounded by the height available to display them and SHALL NOT grow with the number of results the service returned. The heading above the results, and the pending, empty and failure renderings, SHALL stay outside that window — each is a fixed amount of content and windowing it would add machinery for no bound.

Activating a result from any scroll position SHALL hand the player the track that row represents. A windowed list addresses its rows by index into the result set, so an off-by-one between the built window and the underlying results would silently start the wrong track; the correspondence between a visible row and its result SHALL therefore be exact at every scroll position.

Everything else in this requirement is unchanged: what replaces what, when the body is restored, the treatment of whitespace, the reuse of the designed track row, and the discarding of the query on navigation.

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

#### Scenario: The results list is windowed

- **WHEN** a query returns more results than fit the available height
- **THEN** the rows built in one frame are bounded by that height
- **AND** the bound does not change when the service returns several times as many results

#### Scenario: The non-result states are not windowed

- **WHEN** the search state is pending, empty or failed
- **THEN** that rendering is built directly
- **AND** no windowing machinery is applied to it
- **AND** the results heading is likewise built directly

#### Scenario: Activating a row from any scroll position starts that row's track

- **WHEN** the user scrolls the results and activates a row part-way down the list
- **THEN** the track handed to the player is the one that row displays
- **AND** it is not the track at the same offset within the built window
