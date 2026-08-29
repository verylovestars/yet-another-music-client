## Why

`"Недавно прослушанное"` is the one section of Home that still shows invented content. Four hardcoded
rows — `DESIGNED_ROWS` (`packages/desktop/src/model/home.rs:75-97`) — sit under a heading that claims
the user listened to them, in both session states, and `views/home.rs:427-431` says why: *"nothing in
this app has been played"* and *"`yandex-music` 0.7.0 has no play-history endpoint"*.

Both halves of that reasoning are now stale.

- Audio output shipped. `packages/audio` decodes and plays, `PlayerVm` advances a queue, and things
  *have* in fact been listened to.
- The service does expose the history. `landing3?blocks=play_contexts` answers HTTP 200 with the
  account's recently played **contexts** — the albums and playlists the user actually opened, newest
  first. Probed against the live account on 2026-08-29: 8 entities, mixed `album` and `playlist`,
  each carrying its own title, cover, owner or artists and track count. The vendor crate already
  names the block (`LandingType::PlayContexts`, `yandex-music-0.7.0/src/model/landing/mod.rs:81`),
  and this crate already owns a hand-written `landing3` model that exists precisely because the
  vendor's `Landing` cannot deserialise the real body (`packages/ymapi/src/shelf.rs:64-108`).

What the service returns is not four tracks in two columns: it is a *stream* of covered entities of
unknown length — 8 today, more for a heavier account. That is a card rail, and a rail whose length
the service decides has to scroll rather than wrap or truncate.

## What Changes

- **`ymapi`** gains `YMApi::recent_contexts()`, reading `landing3?blocks=play_contexts` through the
  same raw-HTTP path `shelf_entries` uses, and a `RecentContext` reduction beside `ShelfEntry`.
  Every wire field is optional and an entity that cannot be read is skipped, exactly as `shelf.rs`
  does — one unexpected shape must not empty the rail. A context carries a `ContextRef`
  (`Playlist { uid, kind }` or `Album { id }`), which is the identity the next change opens.
- **Home** gains `RecentState` beside `ShelfState` — the same four-state enum, the same precedence,
  the same `RequiresAccount`-is-not-a-failure rule — and `HomeVm::load_recent` / `retry_recent`.
- **The section becomes a horizontal rail.** The heading stays put while the cards scroll sideways
  under it, and the rail scrolls to whatever length the service returned rather than wrapping into
  a second line or dropping entities past a fixed count.
- **The designed rows stay** as the anonymous, in-flight and failed rendering, marked provisional as
  they are today. Nothing invented is ever presented as history.
- Activation reports the entity's `ContextRef` through a callback. **This change routes it to the
  player as a no-op-safe intent only**; opening the entity is `playlist-screen`, which lands next
  and replaces the callback body without touching this rail's layout or state.

## Impact

- `packages/ymapi`: `shelf.rs` (or a sibling `recent.rs`), `client.rs`, `lib.rs` exports.
- `packages/desktop`: `model/home.rs`, `viewmodel/home_vm.rs`, `views/home.rs`.
- `packages/ui`: no new widget. `ShelfCard` already takes a title, subtitle, cover, width and an
  activation callback; the rail is a scrolling row of them.
- Capability deltas: `home-feed`.
