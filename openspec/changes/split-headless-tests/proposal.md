## Why

`packages/desktop/src/headless.rs` is a single test-only module with more than 17,000 lines and more than 330 GPUI tests. It combines reusable GPUI harness code, fake backends, and unrelated feature scenarios in one private namespace, which makes ownership, review, test discovery, and safe local change needlessly difficult.

## What Changes

- Replace the monolithic `packages/desktop/src/headless.rs` test module with a `headless/` module tree rooted at `headless/mod.rs`; `main.rs` remains the sole `#[cfg(test)]` entry point.
- Separate common test support from feature scenarios. Keep shared GPUI window/input helpers, fixture constructors, fake backends, and model builders behind the narrowest practical ancestor visibility; keep feature-specific fixtures private to their owning module.
- Group scenarios by application domain and preserve every existing test case, `#[gpui::test]` runtime, fake timing/control behavior, global installation order, and assertion semantics.
- Preserve the test-only dependency boundary: no production code gains a dependency on headless support, no scenario becomes an external integration test, and no new runtime, blocking path, or test-only production API is introduced.
- Update test commands and filters affected by the new module paths. The feature remains behavior-preserving; no user-facing desktop behavior changes.

## Capabilities

### New Capabilities

- `headless-test-suite`: A modular, test-only GPUI headless suite with explicit support ownership and domain-local scenarios.

### Modified Capabilities

- None.

## Impact

**Packages touched:** `packages/desktop` only.

- `packages/desktop/src/main.rs` retains `#[cfg(test)] mod headless;` and resolves it through `headless/mod.rs`.
- `packages/desktop/src/headless.rs` is replaced by the test-only `packages/desktop/src/headless/` tree.
- Cargo dependencies, production module boundaries, application behavior, and the `packages/ui`, `packages/ymapi`, and `packages/audio` packages remain unchanged.