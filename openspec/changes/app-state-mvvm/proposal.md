## Why

All application state currently lives as plain fields on view entities. `AppLayout` owns `route` plus the `Home`, `Collection` and `Player` entities; `Player` owns `play_state`; `Collection` owns its `ScrollHandle`. Rendering, domain logic and transient view state sit in the same struct, and the only way to observe a change is to be the entity that made it.

That holds for a player with two buttons. It stops holding the moment state has to outlive a view or be read by two of them at once — which is exactly what the session, the playback queue and the current track all require. `guest-mode-and-auth` needs the navbar avatar, the Collections route and the player to all react to one session value. There is no place to put it today that isn't "a field on whichever view happens to be the parent".

Establishing the layering now is cheap. Retrofitting it after three features have each invented their own answer is not.

## What Changes

- Introduce an explicit three-layer split: **Model** (plain Rust domain types, no GPUI imports), **ViewModel** (GPUI entities holding observable state and the commands that mutate it), **View** (GPUI entities and `RenderOnce` structs that render a ViewModel and forward user intent to it).
- Domain types move out of view structs into a model layer that does not depend on `gpui`. This makes the domain testable with a plain `cargo test`, no window or app context required.
- ViewModels become the observation boundary. Views subscribe to a ViewModel rather than owning its data, so several unrelated views can react to one state change.
- Define the notification discipline explicitly: which layer is allowed to call `cx.notify()`, and what a View is forbidden from mutating directly.
- Define how async work flows: a command on a ViewModel spawns a task, the task's result lands back on the ViewModel, the ViewModel notifies, observing Views re-render. Views never await.
- Establish where long-lived state lives — a root-owned ViewModel graph versus GPUI's `Global` — and state the rule rather than leaving it to case-by-case judgement.
- Require that `Subscription` handles are stored for the lifetime of the observer, since a dropped handle silently stops updates.
- Migrate the existing `AppLayout`, `Player`, `Collection` and `Home` to the pattern. This is a refactor with no user-visible behavior change — the app must look and behave identically before and after.

Adopting a third-party crate to reduce boilerplate is evaluated in `design.md`, not assumed here. GPUI already ships `Entity<T>`, `cx.observe`, `cx.subscribe`, `EventEmitter` and `Global`; the design decides whether anything is worth adding on top, and the honest answer may be "nothing".

## Capabilities

### New Capabilities

- `app-state`: the MVVM layering contract — what each layer may hold, who may mutate, who may notify, how async results re-enter state, where state is rooted, and how observation lifetimes are managed.

### Modified Capabilities

None. `openspec/specs/` is empty; this change and `guest-mode-and-auth` are the first to define behavior.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`.

- `packages/desktop` — new model and viewmodel modules; `AppLayout`, `Player`, `Collection` and `Home` restructured to separate domain state from render state. `Route` moves out of `AppLayout`'s fields into navigation state.
- `packages/ui` — unaffected in principle. `ui` holds stateless widgets and design tokens, and this change reinforces that boundary: `ui` must not gain a dependency on any ViewModel.
- No new dependency is committed to by this proposal. Any crate added is justified in `design.md` against what GPUI already provides.
- Ordering with `guest-mode-and-auth`: that change's `account-session` is the first real ViewModel. Landing this change first means session has a place to live. Landing it second means session is written twice. Prefer this change first; its requirements are written so that either order is workable.
- Verification is `cargo check --workspace`, `cargo clippy --workspace`, and a manual run confirming the app is visually and behaviorally unchanged.
