## ADDED Requirements

### Requirement: Test-only modular root

The desktop package SHALL compile the headless suite only through `#[cfg(test)] mod headless;` in `packages/desktop/src/main.rs`. That declaration SHALL resolve to `packages/desktop/src/headless/mod.rs`, whose descendants are private implementation details of the desktop crate.

#### Scenario: Production build excludes headless support

- **WHEN** the desktop package is compiled without tests
- **THEN** no headless module, fake backend, GPUI test-support dependency, or test helper is reachable from production code

#### Scenario: Test build resolves modular suite

- **WHEN** the desktop test target is compiled
- **THEN** Rust resolves the `headless/` module tree and runs its existing in-crate GPUI tests without external integration-test visibility requirements

### Requirement: Domain-owned scenarios and narrow support

The headless root SHALL organize scenarios by application domain: reactivity, collection, session, theme, search, player, home, settings, likes, playlists, track rows, liked screen, and library. Shared support SHALL contain only cross-domain GPUI harness helpers or neutral fixture builders. A helper, fake, type alias, or import used by one domain SHALL remain private to that domain.

#### Scenario: Shared helper crosses a module boundary

- **WHEN** two or more domain modules require a common harness or fixture helper
- **THEN** the helper has explicit `pub(super)` visibility from the headless ancestor and each consumer imports it explicitly

#### Scenario: Backend fake has one domain owner

- **WHEN** a fake backend implements a feature-specific application trait
- **THEN** it resides with that feature's scenarios unless multiple domains use the same trait behavior

#### Scenario: Domain module imports application code

- **WHEN** a scenario needs a view, ViewModel, model, or trait
- **THEN** its module declares the dependency explicitly and no catch-all test prelude is introduced

### Requirement: Behavior-preserving scenario migration

Every pre-split headless test SHALL appear exactly once after the split with its existing function name, test macro, fixture control, setup order, and assertions. The split SHALL NOT alter desktop application behavior, test data semantics, backend response semantics, or coverage scope.

#### Scenario: GPUI scenario moves to a domain module

- **WHEN** a `#[gpui::test]` scenario is relocated
- **THEN** it still runs on `TestAppContext` and uses the same `VisualTestContext`, rendered input path, and completion synchronization as before relocation

#### Scenario: Plain unit test moves to a domain module

- **WHEN** a `#[test]` scenario is relocated
- **THEN** it retains its existing assertion behavior and remains runnable by its preserved function name

#### Scenario: Suite inventory is compared

- **WHEN** implementation completes
- **THEN** the test inventory proves no pre-split scenario was silently dropped or duplicated

### Requirement: Deterministic GPUI and fake boundaries

The modular suite SHALL preserve the temporal and ownership behavior of its harness and fakes: single-threaded `Rc<Cell<_>>` and `Rc<RefCell<_>>` state, GPUI executor and timer control, global installation order, entity notifications, subscription lifetimes, rendered hit testing, and `run_until_parked()` synchronization.

#### Scenario: Async fake response is controlled by a test

- **WHEN** a scenario delays, fails, or completes a fake backend response
- **THEN** it uses the same GPUI test executor behavior and observes the same request, timing, and result assertions as before the split

#### Scenario: Rendered interaction is exercised

- **WHEN** a scenario verifies a click or pointer interaction
- **THEN** it continues to locate the rendered element, dispatch the real test input, and wait for the application to park before asserting state

### Requirement: Verifiable modular suite

The implementation SHALL provide a direct, repeatable verification path for desktop test targets and each domain module. Fully-qualified test paths MAY change, but preserved test function names SHALL remain available for targeted execution.

#### Scenario: Desktop test targets compile and lint

- **WHEN** the modular suite is verified
- **THEN** `cargo check -p desktop --tests` and `cargo clippy -p desktop --all-targets -- -D warnings` succeed

#### Scenario: Headless suite executes

- **WHEN** the desktop headless suite is run
- **THEN** all migrated headless tests pass with no display server or audio output device requirement