## Context

Every piece of state in the app is a field on a view. `AppLayout` holds `route` alongside the `Home`, `Collection` and `Player` entities. `Player` holds `play_state`. `Collection` holds a `ScrollHandle`. Nothing separates domain data from render data, and the only way to learn that something changed is to be the entity that changed it.

The proposal asked whether a library exists to reduce MVVM boilerplate. Research settled that question empirically — the findings below were verified by compiling and running tests against gpui 0.2.2, not read from documentation.

**GPUI 0.2 already has automatic dependency tracking.** Reading an `Entity<T>` inside `Render::render` registers that entity as a dependency of the window. When the entity later calls `cx.notify()`, the reading view re-renders — with no observation registered anywhere. Measured: a view that reads a ViewModel in `render` went from 1 render to 2 on notify; a view that never read it stayed at 1.

This matters because the single most common piece of GPUI MVVM boilerplate is an observation whose callback does nothing but request a redraw. **That is usually unnecessary.** The library the proposal hoped for would mostly be automating something the framework already does.

Three further findings, all verified:

- **Observation alone does not redraw.** An observation callback fired while the render count stayed at 1. Observation is for *reacting*; only a notify (or a tracked read) paints.
- **Globals are not auto-tracked.** A view reading a global in `render` did not re-render when that global mutated. Globals need an explicit global observation.
- **Re-render scope is the whole window, not the changed view.** After one notify: the reading view, a non-reading sibling, and the root all re-rendered. `Entity<V>`'s element implementation never caches — it calls `render` every layout pass.

That last point kills a whole category of premature optimization. Splitting ViewModels to narrow redraw scope accomplishes nothing.

**How Zed does it** (verified against `zed-industries/zed@55007f5`): the model/view split is enforced *by crate*, not by type. `project` has 0 `impl Render` and 112 `cx.new` calls. `multi_buffer`: 0 and 150. `language`: 0 and 92. Domain crates create hundreds of entities and render nothing. `Editor`, `Workspace`, `Pane` are the views.

For discovery of long-lived state, Zed's dominant idiom is a global that *wraps* an entity rather than holding the data directly — roughly half of its ~50 global newtypes do this. True globals stay narrow: settings, theme, clients, registries.

Worth noting honestly: Zed still writes explicit `observe → notify` in `Editor`. That is not evidence against auto-tracking — `Editor` renders from a cached snapshot rather than reading the entity directly, which is exactly the case where explicit observation *is* required.

## Goals / Non-Goals

**Goals:**

- A layering rule that is mechanical enough to apply without judgement calls.
- Domain logic testable with `cargo test` — no window, no app context.
- One place to put state that outlives a route.
- Codify the failure modes that fail *silently*, because those are what actually cost time.
- Migrate existing views with zero behavior change.

**Non-Goals:**

- Adding a state-management dependency. The evaluation concluded against it.
- A generic store, reducer or action-dispatch abstraction. Four views do not need one.
- Fine-grained reactivity. The framework repaints the window regardless.
- Rewriting `packages/ui`. It holds stateless widgets and stays that way.
- Performance work. This is a structural change; if render cost becomes a problem it gets measured separately.

## Decisions

### Add no dependency

Evaluated and rejected:

- **`gpui-hooks`** (0.1.3, 73 downloads) — **unsound, do not use.** Its `use_state` performs an unchecked pointer cast from `*const dyn Hook` to `*const UseState<T>` with no downcast check; a different `T` at the same hook index across renders is undefined behaviour, not a panic. The returned closure is `'static` while holding a raw pointer into a `RefCell<Vec<Box<dyn Hook>>>` that reallocates on push. Separately, `notify` appears zero times in its `src/` — its React-style "reactivity" never triggers a redraw at all.
- **`gpui_tea`** (0.1.1, 51 downloads) — genuinely well-engineered Elm architecture with one centralized notify. Disqualified for shipping: its manifest pins `gpui` with the `test-support` feature, dragging test-support and leak-detection into the production dependency graph.
- **`gpui-query`**, **`amethystate-gpui`** — near-zero adoption, narrow scope.
- **`gpui-state`, `gpui-store`, `gpui-signals`, `gpui-reactive`, `gpui-mvvm`** — do not exist on crates.io.
- **`futures-signals`** — the only third-party option with real precedent; several GPUI apps hand-rolled the same ~10-line bridge. But it has been frozen since mid-2024, and notification arrives an executor tick late. Given auto-tracking it buys nothing for in-process state. Reconsider only for genuinely external event streams.
- **`dioxus-signals`** — requires Dioxus's runtime. Does not integrate.
- **`leptos_reactive`** — dead crate, superseded. **`reactive_graph`** is beta with one toy user.
- **`salsa`** — demand-driven incremental compute. Wrong shape for push-notify UI.
- **`im`/`im-rc`** — repository archived 2024-08. If persistent collections are ever wanted, `imbl` is the maintained successor. Not needed now.
- **`arc-swap`, `tokio::sync::watch`, `async-broadcast`** — we are single-threaded on the main thread, and `cx.emit`/`cx.subscribe` already covers event broadcast.

`gpui-component` 0.5.1 ships no store abstraction; its `global_state` module is private internal plumbing.

One ecosystem hazard worth recording: crates.io `gpui` 0.2.2 was last published 2025-10-22, and the community has forked around it. Any third-party crate pinning `0.2.2` is incompatible with a git `gpui` without a `[patch.crates-io]` entry. Adding no dependency sidesteps this entirely.

### Enforce the split by module, following Zed

Not by trait, not by naming convention — by where code lives:

- `model/` — plain Rust. No `gpui` import. Unit-testable directly.
- `viewmodel/` — entities that do **not** implement `Render`. `Render` is precisely what distinguishes a view from any other entity; the framework's own documentation says so.
- views — entities that **do** implement `Render`, plus `RenderOnce` structs.

The rule "a ViewModel does not implement `Render`" is checkable by reading one line of a file, which is the point. `Route` stays exactly as it is — it is model data and needs no change beyond moving.

*Alternative considered — marker traits.* Adds ceremony without adding enforcement.

### Views read ViewModels in `render`; observation is the exception

The default is: hold `Entity<Vm>`, read it in `render`, get redraws for free. Register an observation only when the view caches derived state instead of reading through, or needs a one-shot side effect — in which case `subscribe` with a typed event is clearer than `observe`.

This inverts the usual advice, and it is the main boilerplate saving available. Writing `observe(&vm, |_,_,cx| cx.notify())` next to a view that already reads `vm` in `render` is dead code.

Borrow scoping matters in `render`: take what is needed from the ViewModel inside a scope, let the borrow end, then use the context. Holding a read borrow across a context call is how re-entrancy panics happen.

### Commands mutate; commands notify

A view calls a named method on the ViewModel. The ViewModel mutates and notifies in that same method. Views never assign to ViewModel fields.

This keeps the invariant for a piece of state in one place, and it makes "did we notify?" answerable by reading the command rather than auditing call sites.

### Async: command spawns, task applies, ViewModel notifies

The shape is fixed:

1. Command sets a pending state and notifies immediately, so the UI can show progress before anything awaits.
2. Command spawns a foreground task and **stores the handle on the ViewModel**.
3. Genuinely blocking or CPU-bound work goes to the background executor. A background spawn receives no context at all — it is structurally incapable of touching entities, which is a feature.
4. The result comes back to the main thread, is applied to the ViewModel, and the ViewModel notifies.
5. Failure is applied as state. No unwrap on the error path.

Storing the task handle is not optional: **dropping a `Task` cancels the work immediately.** Verified — a kept task produced a value, a dropped one produced nothing. Reassigning the field cancels the previous task, which gives latest-wins semantics for free on things like search-as-you-type.

### Root-scoped state via a global that wraps the entity

Following Zed: a newtype implementing `Global` holds an `Entity<Vm>`, with an associated function to fetch it. State stays in an entity — so it is auto-tracked and observable — while the global provides discovery without threading the entity through every intermediate view as a constructor parameter.

Reserve this for state that genuinely outlives any one route. Session is the motivating case. Route-scoped state stays owned by its route's ViewModel.

*Alternative considered — data directly in a `Global`.* Rejected: globals are not auto-tracked, so every consumer would need an explicit global observation. Wrapping an entity keeps auto-tracking.

*Alternative considered — thread entities through constructors.* Works at four views; becomes parameter-passing noise as the tree deepens.

### Codify the silent failures

Three defects produce no error, no warning and no panic. They are specified because review is the only thing that catches them:

1. **Mutation without notify** — the state changes, the screen does not. The most common GPUI bug.
2. **Dropped `Subscription`** — delivery stops silently. Store in a named field; a discarding binding drops it immediately.
3. **Dropped `Task`** — work is cancelled mid-flight.

A fourth is loud but confusing: **re-entrant entity access panics** with `cannot update <T> while it is already being updated`. Reading an entity inside its own update panics too, because the underlying lease physically removes the value from the map for the duration. Nesting updates on a *different* entity is fine. The rule: always use the inner context from a closure, never the outer one.

A fifth is silent and order-dependent: **a redraw requested during the draw phase is dropped.** Hence the requirement that `render` stay pure.

## Risks / Trade-offs

- **"Add no dependency" could read as under-delivering** → The evaluation is documented above with specific reasons per crate, including a soundness defect in the closest match. The recommendation is a finding, not an omission.
- **Auto-tracking is undocumented behaviour we are now depending on** → It was verified empirically against the pinned version, and it is load-bearing in Zed. But it is not a stability contract. Pin `gpui`, and re-verify on upgrade. If it ever regresses, the fallback is mechanical: add explicit observations.
- **Contributors will write redundant observations out of habit** → Specified as a requirement so it surfaces in review rather than accumulating.
- **Migration touches every existing view at once** → Behavior-preserving by construction, verified by `cargo check --workspace`, `cargo clippy --workspace` and a manual run. Migrate one view per commit so a regression bisects cleanly.
- **Module-boundary enforcement is a convention, not a compiler check** → Accepted. The "no `Render` on a ViewModel" rule is cheap to check by eye. A test asserting the model layer does not import `gpui` could be added if it ever drifts.
- **Global-wrapping-entity can become a dumping ground** → Requirement states route-scoped state is not promoted to root scope. Review against it.
- **This change is invisible to the user**, so there is no user-facing signal that it worked → Verification is explicitly "the app behaves identically", which means the manual run is a real gate, not a formality.

## Migration Plan

1. Create `model/` and `viewmodel/` modules in `packages/desktop`. Move `Route` and `PlayState` into `model/` unchanged.
2. Introduce `PlayerVm` holding `play_state`; `Player` keeps only view-local state and reads the ViewModel in `render`. Smallest possible first migration — it exercises the whole pattern on one toggle.
3. Introduce the root ViewModel owning `route`; `AppLayout` reads it. Navigation becomes a command.
4. Move `Collection`'s domain state (none today, but its sections will have some) behind a ViewModel; leave `ScrollHandle` on the view — it is render-local by definition.
5. Add the global-wrapping-entity accessor once there is a second consumer of root state. Not before — one consumer does not justify it.

Each step is independently revertible. Nothing here changes what the user sees, so rollback at any step leaves a working app.

## Open Questions

- Does `guest-mode-and-auth` land first or second? Session is the first genuine multi-consumer ViewModel and the first real user of root-scoped state. Landing this change first means session has somewhere to live; landing it second means session gets written twice. Recommend this first.
- Should the model layer become its own workspace crate to make the "no gpui import" rule compiler-enforced rather than conventional? Zed enforces it by crate. Deferred — at four views, a module is enough, and the crate split can happen later without touching call sites.
- `Collection`'s `ScrollHandle` is render-local, but scroll *position* may later need to survive navigation. If it does, position moves to the ViewModel while the handle stays on the view. Not decided now because nothing requires it.
