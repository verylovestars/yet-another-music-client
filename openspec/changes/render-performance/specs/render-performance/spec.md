## ADDED Requirements

### Requirement: A performance remedy is preceded by a measurement that names its cause

No change to the application SHALL be justified as a performance fix unless a measurement has first identified where the cost is, and unless that measurement distinguishes the proposed cause from the alternatives available to it. A profile taken under one build configuration SHALL NOT be presented as a property of the code, and a share of samples in one subsystem SHALL NOT be presented as a cause without evidence that the share scales with the thing the remedy changes.

The reason is recorded rather than assumed. This application's own diagnosis took four passes and reversed three times. Pass 1 attributed 62% of main-thread samples to `taffy::compute_layout` on a 1370-row list and concluded the element tree was too big; an optimised build of the same scenario put that subsystem at 0.9%. Pass 2 concluded the build profile was the fix; the zero it relied on was a symbolisation artifact and the real cost was nearly build-independent. Pass 3 concluded an unexplained cost dominated the optimised build; that figure was a thread total including parked time, and the running share was 9.0%. Pass 4 found the cause: one container copy inside a row loop, costing 32.70 ms per frame in an optimised build, quadratic in row count, and invisible as a share of anything.

#### Scenario: A profile is attributed to a build configuration before it is attributed to the code

- **WHEN** a profile of the application is used to justify a change
- **THEN** the build profile it was taken under is stated
- **AND** the same scenario has been measured under an optimised build before any architectural remedy is proposed
- **AND** a cost that changes by an order of magnitude between the two is recorded as a property of the build configuration, not of the element tree

#### Scenario: A cost is shown to scale with what the remedy changes

- **WHEN** a remedy is proposed on the grounds that some quantity is too large
- **THEN** a measurement exists comparing at least two scenarios whose value for that quantity differs
- **AND** the proportion of the cost attributable to that quantity is stated as a number
- **AND** if the cost does not scale with the quantity, the remedy is not justified by that measurement

#### Scenario: An unexplained cost is recorded as unexplained

- **WHEN** a measurement narrows where a cost is not, without establishing where it is
- **THEN** the remaining cost is recorded as unexplained
- **AND** no remedy is described as sufficient for it
- **AND** the fact that it is unexplained is stated in the change's own documents rather than left implicit

#### Scenario: Shares are running shares, never thread totals

- **WHEN** a profiler reports per-thread sample counts
- **THEN** blocked and parked samples are separated from running samples before any share is quoted
- **AND** a thread waiting on a display link, a lock or a message port is not counted as occupied
- **AND** any occupancy figure in a change document is a running share

#### Scenario: A subsystem reporting zero is investigated before it is believed

- **WHEN** a profile attributes no samples to a subsystem that must be performing work
- **THEN** inlining and symbol resolution are ruled out before the subsystem is treated as free
- **AND** no conclusion is drawn from the absence until the work is located under another symbol or shown genuinely not to run

#### Scenario: A build-configuration change is never evidence that a cost was worth removing

- **WHEN** a remedy consists of changing optimisation settings
- **THEN** it is not presented as identifying or fixing any particular cost
- **AND** the reasoning records that optimising a build reduces every cost proportionally, so an improvement is guaranteed regardless of what is actually wrong

#### Scenario: A cost that does not vary with the build is diagnosed on its own terms

- **WHEN** a cost is measured under both an unoptimised and an optimised build and differs by a small factor
- **THEN** it is recorded as build-independent
- **AND** it is not explained by, or expected to be remedied by, the build configuration

### Requirement: A route's per-frame layout cost is bounded by its viewport, not by its data

The number of layout nodes a route builds in one frame SHALL be a function of the space available to display them, not of the length of the data behind them. A list whose length is decided by a service response SHALL be windowed, so that only the items within or near the viewport are built. A list whose length is decided by the design or by a constant in the source SHALL NOT be windowed, because its cost is already bounded.

#### Scenario: A service-length list is windowed

- **WHEN** a list's length is determined by a response from the API
- **THEN** the elements built for it in one frame are bounded by the viewport
- **AND** growing the underlying data does not increase the number of elements built per frame

#### Scenario: A design-length list is not windowed

- **WHEN** a list's length is fixed by the design or by a constant in the source
- **THEN** it renders every item directly
- **AND** no windowing machinery is introduced for it

#### Scenario: No surface lays out an item it cannot present

- **WHEN** a surface constrains its own height or clips its own content
- **THEN** it does not build items that fall outside what it can present
- **AND** clipping is never used as a substitute for either bounding the data or providing a scroll container

#### Scenario: A self-scrolling body is never nested inside a scrolling one

- **WHEN** a windowed list that handles its own scroll events is placed in the view tree
- **THEN** no ancestor of it also handles scroll events
- **AND** one scroll gesture moves the content by one gesture's worth rather than twice

### Requirement: Per-frame work is proportional to what is displayed, not to what is held

Data prepared during a frame SHALL NOT be proportional to the size of a collection when only part of that collection is displayed. A collection crossing from a view into a command SHALL be passed by shared reference count rather than by deep copy. A per-frame derived value whose size is proportional to a collection SHALL be cached where the collection changes rather than rebuilt each frame.

A sharing contract established for cost reasons SHALL be pinned by a test that asserts on the sharing itself — pointer identity or reference count — and not on rendered behaviour. A copying implementation and a sharing one produce identical output and differ only in cost, so a behavioural test cannot tell them apart. On this application a whole-collection copy inside a row loop shipped, passed review and passed the entire test suite while costing 32.70 ms per frame in an optimised build.

An accessor that hands out a shared handle SHALL be added alongside any existing read-only accessor rather than replacing it: reading a length or testing membership SHALL NOT require taking a handle.

#### Scenario: A collection is not cloned once per item

- **WHEN** a view builds one element per item of a collection
- **THEN** it does not deep-copy the whole collection inside the per-item loop
- **AND** any whole-collection value an item's handler needs is shared by reference count

#### Scenario: A command takes a shared collection by reference count

- **WHEN** a view hands a collection to a ViewModel command
- **THEN** the command's parameter is a shared, reference-counted container
- **AND** the view does not convert a shared container into an owned one solely to satisfy the signature

#### Scenario: A sharing contract is pinned on the refcount, not on behaviour

- **WHEN** a collection is shared rather than copied for cost reasons
- **THEN** a test asserts pointer identity or reference count across the sharing boundary
- **AND** the test would fail if a deep copy were reintroduced
- **AND** the contract is not left to a behavioural assertion, which a copying implementation would also satisfy

#### Scenario: Taking a handle per item allocates nothing

- **WHEN** a per-item loop takes a handle to a whole-collection value once per item
- **THEN** every handle refers to the same allocation
- **AND** the reference count grows by exactly the number of handles taken

#### Scenario: A shared accessor does not displace a read-only one

- **WHEN** a type gains an accessor returning a shared handle to a collection
- **THEN** the existing borrowing accessor remains for callers that only read
- **AND** a caller needing a length or a membership test is not required to take a handle

#### Scenario: Derived per-frame data proportional to a collection is cached

- **WHEN** a frame needs a derived value whose size grows with a collection
- **THEN** that value is computed where the collection changes and reused across frames
- **AND** it is not rebuilt during render

### Requirement: A build-profile choice is developer comfort and is documented as such

The workspace MAY declare its development build profile explicitly in the root manifest so that dependencies are optimised while the workspace's own crates stay debuggable. Where it does, the choice SHALL be justified by a recorded measurement of both the runtime benefit and the compile-time cost, and overflow checks SHALL remain enabled.

The profile SHALL NOT be described as a fix for any reported performance problem. Measured on this application, it changes frame cost by about 4.3× on a route that already meets its budget, and by about 1.4× on the defect that actually caused the reported stutter — a defect that was 32.70 ms per frame in an optimised build. A build-configuration change reduces every cost proportionally, so it always appears to help and never identifies what was wrong.

#### Scenario: The profile is declared in the root manifest only

- **WHEN** the workspace declares a development build profile
- **THEN** it is declared in the root manifest
- **AND** no crate under `packages/` declares a profile section, because Cargo ignores one there

#### Scenario: The profile's benefit and cost are both measured

- **WHEN** the profile is adopted
- **THEN** the runtime effect on the profiled scenario is recorded as a before and after number
- **AND** the effect on a cold build and on a warm incremental build are each recorded separately
- **AND** the ability to break in workspace code and read a local variable is confirmed rather than assumed

#### Scenario: A faster default is not traded for an opt-in flag

- **WHEN** a build-configuration change is adopted for the speed of the development binary
- **THEN** it applies to the command the developer already runs
- **AND** it is not delivered as an alternative profile or flag that must be typed to take effect

#### Scenario: The profile is not credited with fixing a reported problem

- **WHEN** a build-profile change is recorded in a change document
- **THEN** it is described as developer comfort rather than as a remedy
- **AND** any performance defect that motivated the change is shown to have been diagnosed and addressed independently of it

### Requirement: A row entering a windowed list has a declared, text-independent height

A windowed list lays each item out at the size it was told, so an item whose real height differs from its declared height corrupts the list's scroll extent with no error. Any row rendered through a windowed list SHALL therefore have a height fixed by its own geometry rather than by the length of its text, and its text SHALL be constrained to a single line so that no content can change it.

#### Scenario: Row height is declared and checkable

- **WHEN** a row widget used in a windowed list is defined
- **THEN** its height is an explicit value derived from the geometry the design specifies
- **AND** that value is asserted against the design's geometry by a test rather than measured from a screenshot

#### Scenario: Text cannot change a row's height

- **WHEN** a row is rendered with text longer than its available width
- **THEN** the text is truncated on one line
- **AND** the row's height is identical to that of a row with short text

#### Scenario: A row-height change is caught rather than discovered

- **WHEN** a future change alters a windowed row's padding, its content height or its type scale
- **THEN** the test tying the declared height to the geometry fails
- **AND** the failure is a build-time signal rather than a corrupted scroll extent at runtime

### Requirement: Performance claims are verified against stated targets

A change made for performance SHALL state, before it is implemented, the measurement that would show it worked and the target that measurement must reach. The target SHALL be justified rather than chosen for roundness. A measurement of element counts SHALL be preferred to a measurement of time shares where both are available, because a count is exact and is independent of the build configuration. When a target is missed, the miss SHALL be recorded rather than the target adjusted.

#### Scenario: Targets are stated with their justification

- **WHEN** a performance target is set
- **THEN** the reasoning that produced the number is recorded beside it
- **AND** the measurement method is specific enough for another person to repeat

#### Scenario: A count is preferred to a time share

- **WHEN** a change bounds the number of elements built per frame
- **THEN** the before and after element counts are recorded as exact numbers
- **AND** the claim rests on those counts rather than only on a profiler's percentage

#### Scenario: A missed target is reported, not moved

- **WHEN** a measurement after the change misses its stated target
- **THEN** the result is recorded as a miss
- **AND** the remaining cost is described as unaddressed rather than the target being revised to fit
