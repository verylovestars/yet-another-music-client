## Context

`packages/desktop/src/headless.rs` is a private `#[cfg(test)]` sibling module selected by `main.rs`. It runs GPUI integration tests on `TestAppContext` and `VisualTestContext`, not external integration tests. The file combines more than 330 scenarios with GPUI repaint/input probes, deterministic executor control, fake implementations of application backends, fixture builders, and feature-specific test helpers.

The split must preserve test execution behavior. In particular, `Rc<Cell<_>>` and `Rc<RefCell<_>>` fakes intentionally remain single-threaded; fake futures use the GPUI executor; test setup installs globals in the application context; and UI tests exercise rendered handlers through bounds, clicks, pointer movement, and `run_until_parked()`.

GPUI view constraints do not change: no z-index, sticky positioning, backdrop filter, or alpha-mask SVG behavior is added or modified. This change moves test code only; it does not change rendered application code.

```mermaid
graph TD
  Main["main.rs\n#[cfg(test)] mod headless"] --> Root["headless/mod.rs\nprivate test root"]
  Root --> Support["support\nGPUI harness + neutral fixtures"]
  Root --> Domains["domain scenario modules"]
  Domains --> Support
  Domains --> App["existing desktop views, VMs, models"]
  Support --> GPUI["TestAppContext / VisualTestContext"]
```

## Goals / Non-Goals

**Goals:**

- Give every headless scenario a clear feature owner and a small review surface.
- Keep shared support explicitly small, ancestor-visible only, and independent of feature policy.
- Preserve every test case and its GPUI scheduling, input, global-installation, fake-backend, and assertion behavior.
- Keep the production dependency graph and user-visible behavior unchanged.

**Non-Goals:**

- Changing desktop, audio, API, UI, ViewModel, model, or backend behavior.
- Converting scenarios to `tests/` integration crates, adding a general test prelude, or sharing desktop test support with another package.
- Renaming tests for style, replacing fakes, making fakes `Send`/`Sync`, adding Tokio/blocking execution, or reducing coverage while moving code.

## Decisions

### ADR-1: Use `headless/mod.rs` as the single test-only root

**Decision:** Replace `src/headless.rs` with `src/headless/mod.rs`; keep `main.rs` as `#[cfg(test)] mod headless;`. The root declares private domain modules and no production module imports test support.

**Rationale:** This preserves the existing in-crate private access and test runtime while giving Rust's module system a directory boundary for focused files. `main.rs` remains the one compilation gate.

**Alternatives considered:**

- Keep `headless.rs` as a thin root with sibling `headless_*.rs` files — rejected because module ownership stays scattered in `src/` and the root remains an unclear grab bag.
- Move scenarios to `packages/desktop/tests/` — rejected because external integration tests cannot use the current private view, ViewModel, and model seams without widening production visibility.

### ADR-2: Split by application domain; keep support narrow

**Decision:** Create private scenario modules for `reactivity`, `collection`, `session`, `theme`, `search`, `player`, `home`, `settings`, `likes`, `playlists`, `track_rows`, `liked`, and `library`. Keep each module's feature fixtures, fake implementations, type aliases, and imports local. Use a `support` ancestor module only for domain-neutral GPUI helpers and canonical fixture builders that multiple domains actually need.

**Rationale:** Existing section boundaries already follow these domains. Feature-local support prevents the next unrelated scenario from coupling to a global test utility. The root and `support` expose helpers with `pub(super)` only when a sibling module needs them; no glob-imported prelude is created.

**Alternatives considered:**

- Split into equal-sized files — rejected because line count is not an ownership boundary and would mix unrelated behavior.
- Put every fake backend in `support` — rejected because trait behavior is domain policy, not generic harness infrastructure.

### ADR-3: Preserve test semantics, not source text

**Decision:** Move each existing test exactly once with its existing test function name, macro (`#[gpui::test]` or `#[test]`), setup order, executor timing, input path, and assertions. Move a helper with its sole domain unless it has proven multi-domain callers.

**Rationale:** The suite protects temporal GPUI contracts that can silently regress if subscriptions, notifications, task lifetimes, or `run_until_parked()` placement change. Retaining names keeps targeted developer invocation useful even though fully-qualified module paths change.

**Alternatives considered:**

- Rewrite tests while moving them — rejected because it combines structural migration with behavioral change and makes regressions ambiguous.
- Use a shared `use super::*` import surface — rejected because it hides ownership and expands accidental dependencies.

### ADR-4: Validate in layers

**Decision:** First compare the pre- and post-split test inventory; then compile and lint desktop test targets; finally run the desktop headless suite. Run targeted modules while moving them to localize errors.

**Rationale:** Rust privacy and imports fail at compile time, while GPUI task lifetime and rendering behavior fail only under the test runtime. The inventory check catches accidental dropped or duplicated cases before result-only test runs can mask them.

## Risks / Trade-offs

| Risk | Mitigation |
| --- | --- |
| A moved helper becomes inaccessible to a sibling module. | Keep helper private by default; promote only the exact shared item to `pub(super)` and use explicit imports. |
| Import lists grow when the monolith loses its shared root imports. | Keep imports per module; remove unused imports with `cargo clippy -p desktop --all-targets`. Do not add a prelude. |
| Moving async tests changes task, timer, subscription, or global lifetime. | Preserve setup/teardown order and `run_until_parked()` calls; run affected GPUI tests after each domain move. |
| A fake backend is made thread-safe or replaced during relocation. | Preserve `Rc`, `Cell`, `RefCell`, fake response control, and trait contracts; do not introduce runtime or synchronization changes. |
| Module-qualified test filters change. | Preserve function names and record the new domain paths in the implementation change notes; use inventory and targeted test commands to prove reachability. |
| Test-only support leaks into shipping code. | Keep `main.rs` gate; add no public production re-export, production dependency, or Cargo dependency change. |