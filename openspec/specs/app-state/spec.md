# app-state Specification

## Purpose
TBD - created by archiving change app-state-mvvm. Update Purpose after archive.
## Requirements
### Requirement: Three layers with distinct responsibilities

The application SHALL separate state into three layers. The **Model** layer holds plain domain types and domain logic. The **ViewModel** layer holds observable application state and the commands that mutate it. The **View** layer renders a ViewModel and forwards user intent to it. Each layer SHALL have exactly one responsibility and SHALL NOT absorb another's.

#### Scenario: Model layer is framework-free

- **WHEN** a module in the model layer is compiled
- **THEN** it does not import `gpui` or `gpui_component`
- **AND** its types can be constructed and exercised in a plain unit test with no `App`, `Window` or `Context`

#### Scenario: View layer holds no domain state

- **WHEN** a view struct is defined
- **THEN** its fields contain only render-local state — element ids, scroll handles, focus handles, hover and open/closed flags
- **AND** any value that would survive the view being destroyed and recreated lives on a ViewModel instead

#### Scenario: ViewModel is renderless

- **WHEN** a ViewModel type is defined
- **THEN** it does not implement `Render`
- **AND** it produces no elements

### Requirement: ViewModels are the observation boundary

Observable application state SHALL live on ViewModel entities. A View SHALL read that state through the ViewModel entity rather than holding a copy of it. Multiple unrelated Views SHALL be able to observe one ViewModel and each re-render when it changes.

#### Scenario: Two views observe one ViewModel

- **WHEN** two views in different parts of the tree observe the same ViewModel
- **AND** that ViewModel's state changes once
- **THEN** both views re-render
- **AND** neither view is required to know the other exists

#### Scenario: View does not cache ViewModel state

- **WHEN** a view renders a value owned by a ViewModel
- **THEN** it reads the value from the ViewModel during render
- **AND** it does not hold a stale duplicate of that value in its own fields

### Requirement: Reading in render is the default subscription mechanism

Reading an entity during `render` registers that entity as a dependency of the window, so a later `cx.notify()` on it re-renders the reading view. A View that reads its ViewModel in `render` SHALL NOT additionally register an explicit observation solely to trigger a redraw.

#### Scenario: Redraw without explicit observation

- **WHEN** a view reads its ViewModel during `render`
- **AND** the ViewModel later mutates and notifies
- **THEN** the view re-renders
- **AND** no explicit observation was needed to achieve it

#### Scenario: Explicit observation is redundant for redraw

- **WHEN** an observation is registered whose callback only requests a redraw
- **AND** the observing view already reads that entity in `render`
- **THEN** the observation is redundant and SHALL be omitted

#### Scenario: Observation is required when the view caches

- **WHEN** a view derives and stores a value instead of reading the ViewModel in `render`
- **THEN** it registers an explicit observation to recompute that cached value
- **AND** the observation callback both updates the cache and requests a redraw

#### Scenario: Observation alone does not redraw

- **WHEN** an observation callback runs without requesting a redraw
- **THEN** no re-render occurs
- **AND** observation is understood as a mechanism for reacting, not for painting

### Requirement: Globals are not automatically tracked

Values held as a GPUI `Global` SHALL NOT be assumed to trigger re-render when mutated. A view depending on global state SHALL register an explicit global observation that requests a redraw.

#### Scenario: Global mutation without observation

- **WHEN** a view reads a global during `render`
- **AND** that global is mutated
- **THEN** the view does not re-render on its own
- **AND** relying on the entity auto-tracking behaviour here is a defect

#### Scenario: Global observation requests redraw

- **WHEN** a view depends on global state
- **THEN** it registers a global observation whose callback requests a redraw
- **AND** the returned subscription is retained

### Requirement: Mutation flows one way

A View SHALL NOT mutate ViewModel state directly. It SHALL invoke a named command on the ViewModel, and the ViewModel SHALL perform the mutation. State changes SHALL therefore always originate inside the layer that owns the state.

#### Scenario: User interaction routes through a command

- **WHEN** a user activates a control in a view
- **THEN** the view calls a named method on the ViewModel
- **AND** the view does not assign to the ViewModel's fields

#### Scenario: Commands are the mutation surface

- **WHEN** a ViewModel's state needs to change
- **THEN** the change happens inside a ViewModel method
- **AND** that method is the only place the invariant for that state is enforced

### Requirement: Notification is the mutating layer's duty

GPUI does not redraw on mutation. Whichever ViewModel method mutates observable state SHALL call `cx.notify()` before returning. A View SHALL NOT call `cx.notify()` on another entity's behalf to compensate for a missing notification.

#### Scenario: Mutation notifies

- **WHEN** a ViewModel command changes observable state
- **THEN** it calls `cx.notify()` in the same method
- **AND** observing views re-render on the next frame

#### Scenario: Silent mutation is a defect

- **WHEN** a ViewModel mutates observable state without notifying
- **THEN** this is a defect in that ViewModel
- **AND** it is not worked around by having the view notify or poll

#### Scenario: Render-local state notifies locally

- **WHEN** a view changes its own render-local state
- **THEN** it notifies its own context
- **AND** no ViewModel is involved

### Requirement: Render is a pure function of state

`render` SHALL read state and produce elements. It SHALL NOT mutate observable state, and it SHALL NOT request a redraw. A redraw requested while a frame is being drawn is not reliably honoured, so a mutation made during render can be silently lost.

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

### Requirement: Architecture is not contorted for render granularity

A notification re-renders the window's view tree rather than only the entity that changed. Designs SHALL NOT be complicated in pursuit of finer-grained redraw, because narrowing observation does not narrow what is repainted.

#### Scenario: Splitting state for redraw scope is not a justification

- **WHEN** a design proposes splitting a ViewModel solely to reduce how much re-renders
- **THEN** that reason is rejected as ineffective
- **AND** ViewModels are split on ownership and responsibility instead

#### Scenario: Cost is controlled in render, not in observation

- **WHEN** re-rendering proves expensive
- **THEN** the remedy is making `render` cheaper or opting into explicit element caching
- **AND** the remedy is not adding observation layers

### Requirement: Async results re-enter state through the ViewModel

Asynchronous work SHALL be started by a ViewModel command and its result SHALL be applied back onto that ViewModel. A View SHALL NOT spawn a task that awaits a result and then writes it into state. Views never await.

#### Scenario: Command spawns and applies

- **WHEN** a ViewModel command needs data from the network
- **THEN** the command spawns a task
- **AND** the task's result is applied to the ViewModel
- **AND** the ViewModel notifies once the result is applied

#### Scenario: In-flight work is observable

- **WHEN** async work is in flight
- **THEN** that fact is representable in the ViewModel's state
- **AND** views can render a pending form without inspecting the task

#### Scenario: Failure is a state, not a panic

- **WHEN** async work fails
- **THEN** the failure is recorded as a state on the ViewModel
- **AND** the task does not unwrap or panic on the error path

#### Scenario: Task handles outlive the await

- **WHEN** a spawned task's handle would be dropped before the work completes
- **THEN** the handle is retained by the ViewModel so the work is not cancelled

### Requirement: Long-lived state is rooted in one declared place

The application SHALL declare a single rooting strategy for long-lived ViewModels and apply it consistently. State that outlives any one route SHALL be reachable without threading it manually through every intermediate view.

#### Scenario: Root-scoped state is reachable

- **WHEN** a view deep in the tree needs long-lived application state
- **THEN** it obtains the owning ViewModel through the declared rooting mechanism
- **AND** intermediate views are not required to accept and forward it as a constructor parameter solely to pass it down

#### Scenario: Route-scoped state is not rooted

- **WHEN** state is meaningful only while one route is open
- **THEN** it is owned by that route's ViewModel
- **AND** it is not promoted to root scope

### Requirement: Subscription handles are retained

A `Subscription` returned by an observation SHALL be stored for as long as the observer needs updates. Dropping the handle silently stops delivery, so no observation may be set up and discarded.

#### Scenario: Observation stored on the observer

- **WHEN** a view or ViewModel establishes an observation
- **THEN** the returned `Subscription` is stored on the observing entity
- **AND** the returned value is not discarded

#### Scenario: Discarded subscription fails silently

- **WHEN** a `Subscription` is bound to a discarding pattern rather than a named field
- **THEN** it drops immediately and delivery stops
- **AND** no error, warning or panic reports this
- **AND** such a binding is a defect

#### Scenario: Deliberate leak is explicit

- **WHEN** an observation must outlive the observer's own field storage
- **THEN** it is detached explicitly
- **AND** the intent to leak is visible at the call site rather than implied by a dropped value

#### Scenario: Observation ends with the observer

- **WHEN** the observing entity is dropped
- **THEN** its stored subscriptions drop with it
- **AND** no callback fires against the dropped observer

### Requirement: Nested entity updates do not re-enter

Entity updates SHALL NOT be nested such that an entity is borrowed while already borrowed. A command SHALL complete its own mutation before triggering work that may read or write the same entity.

#### Scenario: Command avoids re-entrant borrow

- **WHEN** a ViewModel command needs to touch a second entity
- **THEN** it does so without holding a mutable borrow that the second entity's handler would need
- **AND** the app does not panic on a double borrow

#### Scenario: Notification does not synchronously re-enter

- **WHEN** a notification causes an observer to run
- **THEN** the observer does not synchronously mutate the entity that is mid-update

### Requirement: The ui package stays free of ViewModels

`packages/ui` SHALL contain stateless widgets and design tokens only. It SHALL NOT depend on, import, or reference any ViewModel type.

#### Scenario: Widget takes data, not a ViewModel

- **WHEN** a widget in `packages/ui` needs a value to render
- **THEN** the value is passed in through its builder API
- **AND** the widget does not accept a ViewModel entity

#### Scenario: Widget reports intent through a callback

- **WHEN** a widget in `packages/ui` needs to report a user interaction
- **THEN** it exposes a callback in its builder API
- **AND** the caller in `packages/desktop` routes that callback to a ViewModel command

### Requirement: Migration preserves observable behavior

Restructuring the existing `AppLayout`, `Player`, `Collection` and `Home` onto this pattern SHALL NOT change what the user sees or can do.

#### Scenario: App is unchanged after migration

- **WHEN** the migrated app is run
- **THEN** the navbar, routes, Collections page and player render identically to before
- **AND** navigation and the play/pause toggle behave identically

#### Scenario: Workspace still builds clean

- **WHEN** `cargo check --workspace` and `cargo clippy --workspace` are run after migration
- **THEN** both succeed with no new warnings

