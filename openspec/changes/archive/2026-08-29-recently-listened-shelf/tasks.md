## 1. `ymapi` — the play-history endpoint

- [x] 1.1 Generalise the landing envelope in `packages/ymapi/src/shelf.rs` so `{result, error}`,
      error-wins, and the `MissingResult` case are written once and reused by both reductions.
      Verify `cargo test -p ymapi` still passes every existing `shelf.rs` test unchanged.
- [x] 1.2 Add `packages/ymapi/src/recent.rs` with `ContextRef` (`Playlist { uid, kind }`,
      `Album { id }`), `RecentContext { context, title, subtitle, cover_uri }`, and a private wire
      model in which every field is `Option`/`#[serde(default)]` and nothing is
      `#[serde(untagged)]`. Verify `cargo check -p ymapi`.
- [x] 1.3 Reduce per kind: album → `payload.coverUri`, subtitle from `artists`; playlist →
      `payload.cover.uri`, subtitle from `owner.name`. Parse `contextItem` into `ContextRef`
      (`"43481949"`, `"1000000001:3"`). Verify by unit tests covering both shapes, a blank title, an
      unknown `context` value, and a `contextItem` that will not parse — each skipping one entity and
      leaving the rest.
- [x] 1.4 Add `YMApi::recent_contexts()` to `client.rs` beside `shelf_entries`, using the same
      `self.http()` client, `require_account()?` first, and the same status-after-body error rule.
      Verify `cargo test -p ymapi` covers the anonymous refusal in
      `account_bound_requests_are_refused_without_reaching_the_network`.
- [x] 1.5 Capture the live body to `packages/ymapi/fixtures/landing3_play_contexts.json`, redacting
      `invocationInfo` and `contentId`, and add a regression test in `packages/desktop`
      (which has `serde_json`; `ymapi` deliberately does not) driving it end to end: it deserialises,
      reduces to the expected titles and `ContextRef`s, and every `cover_uri` resolves through
      `ymapi::cover_url` to a `400x400` URL. Verify `cargo test -p desktop`.
- [x] 1.6 Export `ContextRef` and `RecentContext` from `packages/ymapi/src/lib.rs`. Verify
      `cargo clippy --workspace` is clean.

## 2. `packages/desktop` — state

- [x] 2.1 Add `RecentState` to `model/home.rs` mirroring `ShelfState`: `Placeholder`, `Loading`,
      `Loaded(Vec<RecentContext>)`, `Failed`, with `for_result` mapping `RequiresAccount` and an
      empty answer to `Placeholder`. Verify by unit tests for all four, in the same style as
      `ShelfState`'s.
- [x] 2.2 Add `HomeVm::load_recent`, `retry_recent` and a retained `recent_task`, following
      `load_shelf` exactly — including dropping the task on sign-out so a previous account's history
      cannot land after the session went. Verify `cargo test -p desktop`.
- [x] 2.3 Call `load_recent` where `load_shelf` is called in `views/home.rs`: once at construction
      and again on every session change. Verify with a headless test that a session transition
      re-issues both, not just the shelf.

## 3. `packages/desktop` — the rail

- [ ] 3.1 Replace `recent_section`'s two columns with a heading plus a horizontal rail of
      `ShelfCard`s when `RecentState` has entities; keep the two-column designed rows, marked
      provisional, in every other state. Verify by running the app signed in and signed out.
- [ ] 3.2 Give the rail its own `ScrollHandle` on the view (render-local state is dropped by GPUI
      between frames), `.overflow_x_scroll()`, and `restrict_scroll_to_axis = Some(true)` through
      `Styled::style()` — `gpui-0.2.2` ships no fluent setter. Verify by wheeling vertically over the
      rail: the page scrolls and the rail does not travel.
- [x] 3.3 Resolve each card's cover with `ymapi::cover_url(uri, CoverSize::Card)` and pass the
      entity's path through unmodified. Verify covers draw for a signed-in account.
- [x] 3.4 Add the section's own loading and failed status text plus its own retry, wired to
      `retry_recent`, matching the shelf's. Verify a forced failure shows one notice and one retry
      and leaves the shelf untouched.
- [ ] 3.5 Attach no activation callback in this change, so the cards render inert without a pointer
      cursor. Verify by hovering a card and observing no pointer and no hover fill.

## 4. Verification

- [x] 4.1 `cargo clippy --workspace --all-targets` clean, `cargo test --workspace` green.
- [ ] 4.2 Run the app signed in: the rail shows the real recently played albums and playlists with
      covers, scrolls horizontally, and the heading does not move.
- [ ] 4.3 Run the app signed out: the four designed rows render, marked provisional, with no request
      issued and no retry offered.

> **Not verified in this session.** The tasks left unchecked above are the ones whose only
> check is looking at the running app. The app builds and launches (`cargo run -p desktop` was
> started and exited cleanly, no output), but the machine's screen was locked for the whole run,
> so no screenshot could be taken and nothing was observed. Everything else is verified by
> `cargo clippy --workspace --all-targets` (clean) and `cargo test --workspace` (402 tests, green).
