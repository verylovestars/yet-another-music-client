## Why

`track-likes` names three surfaces that offer the like control: Collection's `Треки` tab, search
results and the player bar's NowPlaying zone. It also states outright that the control is **not**
offered in the player's queue panel. Both statements were true when the capability landed and are
not true now.

The album and playlist screen (`views/playlist.rs`) arrived from a later change. It builds its own
`TrackRow`s from real `TrackSummary` values and never read the liked set, so a track the user had
already liked drew the outlined heart there and activating it did nothing — the defect the user
hit, on Yung Lean's `Robotboy`. The queue panel (`player_view.rs`) draws real service tracks too;
excluding it was a scoping decision made before the control existed anywhere, and it reads now as
an inconsistency rather than as a rule.

## What Changes

- Extend the surfaces rule to **every surface that renders a `TrackRow` from a real service track**:
  the album and playlist screen and the queue panel join the three that already offer it. The
  precondition is unchanged — authenticated session, loaded set, otherwise absent.
- **BREAKING for `track-likes`**: the sentence *"SHALL NOT be offered in the player's queue panel"*
  is retired.
- Keep the one carve-out: Home's `DESIGNED_ROWS` placeholders carry no service track id, so they
  stay without a working control.

## Capabilities

### Modified Capabilities

- `track-likes`: *The control is offered only where a real track and an account are both present* names the two
  new surfaces and drops the queue-panel exclusion.

## Impact

**Packages touched:** `packages/desktop` only. No API change, no new dependency.

- `views/playlist.rs` — `row` takes the liked flag and whether the control is offerable; a new
  `like_state` reads the set once per frame outside the row builder, and `ensure_likes_loaded`
  mirrors search's.
- `features/player/player_view.rs` — `queue_panel` takes the same two values, which `render`
  already reads for the NowPlaying heart, so the panel costs no extra global read.
- `viewmodel/playlist_vm.rs` — a `#[cfg(test)]` seam, so a test can render a loaded album.
- `headless.rs` — six tests, each proven to fail with the wiring removed.

**Out of scope:** covers in the queue panel, a like control on Home's placeholder rows, and liking
an album or playlist as a whole (the album header's own heart is a different control).
