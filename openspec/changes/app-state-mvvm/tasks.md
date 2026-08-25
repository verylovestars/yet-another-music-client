## 1. Module scaffolding

- [ ] 1.1 Create a `model` module in `packages/desktop` with no `gpui` or `gpui_component` import; verify with `cargo check -p desktop`
- [ ] 1.2 Move `Route` from `main.rs` into `model` unchanged; verify `cargo check -p desktop` and that the enum gained no framework dependency
- [ ] 1.3 Move `PlayState` from `features/player/player_view.rs` into `model`; verify `cargo check -p desktop`
- [ ] 1.4 Add a plain unit test constructing a `model` type with no `App`, `Window` or `Context`; verify it passes under `cargo test -p desktop`
- [ ] 1.5 Create an empty `viewmodel` module and wire it into `main.rs`; verify `cargo check -p desktop`

## 2. Player migration (pilot)

- [ ] 2.1 Add `PlayerVm` in `viewmodel` holding `play_state`, with no `Render` implementation; verify `cargo check -p desktop`
- [ ] 2.2 Add a `toggle_play` command on `PlayerVm` that mutates and calls `cx.notify()` in the same method
- [ ] 2.3 Change `Player` to hold `Entity<PlayerVm>` and read `play_state` from it inside `render`, scoping the borrow so it ends before the context is used again
- [ ] 2.4 Remove `play_state` from `Player`'s own fields; verify `cargo check -p desktop` fails on any remaining direct field access
- [ ] 2.5 Route the play/pause click through `PlayerVm::toggle_play` instead of mutating a field; verify `cargo clippy -p desktop` is clean
- [ ] 2.6 Confirm no explicit observation was added for redraw — the `render` read is the subscription
- [ ] 2.7 Run the app and confirm the play/pause button toggles exactly as before

## 3. Navigation and root state

- [ ] 3.1 Add `AppVm` in `viewmodel` owning `route`, with no `Render` implementation
- [ ] 3.2 Add a `navigate` command on `AppVm` that sets the route and notifies
- [ ] 3.3 Change `AppLayout` to hold `Entity<AppVm>` and read `route` in `render`; remove the `route` field from `AppLayout`
- [ ] 3.4 Route navbar link clicks through `AppVm::navigate`; verify `cargo clippy -p desktop` is clean
- [ ] 3.5 Run the app and confirm Home/Collection navigation and the active-link highlight behave identically

## 4. Collection and Home

- [ ] 4.1 Add `CollectionVm` in `viewmodel` for Collection's domain state
- [ ] 4.2 Leave `ScrollHandle` on the `Collection` view — confirm by review that it is render-local and not promoted to the ViewModel
- [ ] 4.3 Change `Collection` to read its ViewModel in `render`; verify `cargo check -p desktop`
- [ ] 4.4 Run the app and confirm the Collections page, sticky header and scroll behaviour are unchanged

## 5. Async pattern

- [ ] 5.1 Document the command-spawns-task pattern in `AGENTS.md`: pending state set and notified before awaiting, task handle stored on the ViewModel, result applied on the main thread, failure recorded as state
- [ ] 5.2 Document that dropping a `Task` cancels it, and that reassigning the handle field gives latest-wins cancellation
- [ ] 5.3 Document that a background spawn receives no context and cannot touch entities, so results must cross back through a foreground task
- [ ] 5.4 Confirm no async work is introduced by this change — the first real use arrives with `guest-mode-and-auth`

## 6. Boundary enforcement

- [ ] 6.1 Grep `packages/ui` for any ViewModel import or reference; confirm zero hits
- [ ] 6.2 Confirm every `packages/ui` widget takes data through its builder API and reports interaction through a callback, accepting no entity
- [ ] 6.3 Grep the `model` module for `gpui`; confirm zero hits
- [ ] 6.4 Confirm no type in `viewmodel` implements `Render`

## 7. Silent-failure audit

- [ ] 7.1 Audit every ViewModel command that mutates observable state and confirm each calls `cx.notify()` before returning
- [ ] 7.2 Audit every `Subscription` and confirm it is stored in a named field or explicitly detached — no discarding bindings
- [ ] 7.3 Audit every `Task` and confirm the handle is stored or explicitly detached
- [ ] 7.4 Audit every `render` and confirm it performs no mutation and requests no redraw
- [ ] 7.5 Audit for observations whose callback only requests a redraw where the view already reads that entity in `render`; remove them as redundant
- [ ] 7.6 Confirm no entity is read or updated inside its own update closure

## 8. Verification

- [ ] 8.1 `cargo check --workspace` passes
- [ ] 8.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 8.3 `cargo test --workspace` passes
- [ ] 8.4 Run the app and confirm the navbar, both routes, the Collections page and the player bar render identically to the pre-migration build
- [ ] 8.5 Confirm navigation and play/pause behave identically, with no visible change of any kind
