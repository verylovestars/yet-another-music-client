## 1. Inventory and module root

- [ ] 1.1 Capture the pre-split desktop headless test inventory (fully-qualified names, macros, and count) with `cargo test -p desktop -- --list`; use it as the no-drop/no-duplicate baseline.
- [ ] 1.2 Replace `packages/desktop/src/headless.rs` with `packages/desktop/src/headless/mod.rs`; retain `main.rs`'s `#[cfg(test)] mod headless;` gate and declare only private domain modules. Verify with `cargo check -p desktop --tests`.
- [ ] 1.3 Move only proven cross-domain GPUI harness helpers and neutral builders into `headless/support.rs`; give shared items explicit `pub(super)` visibility and preserve their executor, input, and `run_until_parked()` behavior. Verify with `cargo check -p desktop --tests`.

## 2. Move domain scenarios

- [ ] 2.1 Move reactivity, session, theme, settings, and account-menu scenarios with their local fixtures into dedicated domain modules. Keep imports explicit and run each module's targeted desktop tests.
- [ ] 2.2 Move collection, library, home, and playlist scenarios into dedicated domain modules. Keep `LibraryBackend`, playlist-create, route, and navigation fixtures with their owning domain unless a caller proves them shared; run targeted desktop tests.
- [ ] 2.3 Move search, search-history, paging, and track-row context-menu scenarios into dedicated domain modules. Preserve controlled backend timing, rendered input paths, request assertions, and `run_until_parked()` placement; run targeted desktop tests.
- [ ] 2.4 Move player core, queue, shuffle, player-bar, layout, seek-hover, like-control, and dislike/transport scenarios into dedicated domain modules. Keep `FakeEngine`, player activation fakes, and player-only fixtures private unless cross-domain use requires `pub(super)`; run targeted desktop tests.
- [ ] 2.5 Move likes, liked-screen, and genre-chip scenarios into dedicated domain modules. Preserve `Rc<Cell<_>>`/`Rc<RefCell<_>>` fake state, GPUI executor/timer behavior, global installation order, and notification assertions; run targeted desktop tests.

## 3. Preserve reachability and verify

- [ ] 3.1 Scan repository test commands, scripts, and documentation for fully-qualified headless test paths; update only references made stale by the new module paths, while retaining every test function name. Verify with `cargo test -p desktop -- --list`.
- [ ] 3.2 Compare the post-split inventory to the captured baseline; resolve every missing, duplicated, or changed test macro before proceeding. Verify with the inventory comparison and targeted test runs.
- [ ] 3.3 Prove test-only boundaries and Rust hygiene: `cargo check -p desktop`, `cargo check -p desktop --tests`, `cargo fmt --check`, and `cargo clippy -p desktop --all-targets -- -D warnings` pass without Cargo dependency changes.
- [ ] 3.4 Run `cargo test -p desktop` and the migrated headless suite's domain filters; confirm all scenarios pass without a display server or real audio output device.