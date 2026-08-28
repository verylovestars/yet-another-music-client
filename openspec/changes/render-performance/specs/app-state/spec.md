## MODIFIED Requirements

### Requirement: Render is a pure function of state

`render` SHALL read state and produce elements. It SHALL NOT mutate observable state, and it SHALL NOT request a redraw. A redraw requested while a frame is being drawn is not reliably honoured, so a mutation made during render can be silently lost.

`render` SHALL also be cheap in a way that can be checked rather than asserted. "Avoid expensive computation and unnecessary allocation" is not falsifiable on its own, so three specific rules apply:

- A view SHALL NOT deep-copy a whole collection inside a loop that builds one element per item of that collection. Where each item's handler needs a whole-collection value, that value SHALL be shared by reference count.
- A collection crossing from a view into a ViewModel command SHALL be passed as a shared, reference-counted container. A view SHALL NOT convert a shared container into an owned one solely to satisfy a command's signature; the signature SHALL be the thing that changes.
- A derived value whose size is proportional to a collection SHALL be computed where the collection changes and reused, not rebuilt during render.

A sharing contract adopted for these rules SHALL be pinned by a test asserting pointer identity or reference count, not by a behavioural assertion. A copying implementation renders identically and differs only in cost, so behaviour cannot distinguish them — which is how a whole-collection copy inside a row loop shipped in this application, passed review, passed the whole suite, and cost 32.70 ms per frame in an optimised build.

The original requirement is unchanged in substance — render reads and produces, and does not mutate or notify. What is added is that its cheapness is now stated as three checkable rules rather than as an adjective, and that a windowed list's builder closure is explicitly inside the requirement's scope.

#### Scenario: No mutation during render

- **WHEN** a view's `render` runs
- **THEN** it does not mutate its ViewModel
- **AND** it does not mutate its own observable state

#### Scenario: Work discovered during render is deferred

- **WHEN** rendering reveals that state must change
- **THEN** the change is performed in an event handler, an observation callback, or deferred to after the frame
- **AND** it is not performed inline in `render`

#### Scenario: Render stays cheap

- **WHEN** a view's `render` runs
- **THEN** it avoids expensive computation and unnecessary allocation
- **AND** derived values that are costly to compute are cached on the entity and recomputed on change instead

#### Scenario: A collection is not deep-copied per item

- **WHEN** a view builds one element per item of a collection
- **THEN** no whole-collection container is deep-copied inside that loop
- **AND** a whole-collection value an item's handler needs is captured as a reference-counted share

#### Scenario: A command's signature takes the shared container

- **WHEN** a view needs to hand a collection to a ViewModel command
- **THEN** the command accepts a reference-counted container
- **AND** the view does not build an owned copy at the call site to match an owned parameter

#### Scenario: Collection-proportional derived data is cached

- **WHEN** a frame needs a derived value whose length grows with a collection
- **THEN** that value is produced where the collection changes and shared into the frame
- **AND** it is not reconstructed inside `render`

#### Scenario: A windowed list's builder closure obeys the same rule

- **WHEN** a windowed list element invokes the closure that builds its visible rows
- **THEN** that closure mutates no observable state and requests no redraw
- **AND** it forwards user intent by registering handlers, exactly as `render` does
