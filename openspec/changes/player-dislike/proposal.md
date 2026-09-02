## Why

The redesigned player bar draws a Dislike button in the transport — `heart-off` 19 in a 32 × 32 hit
frame, left of Shuffle (`Board - Player States`, component `PlayerBar` id QMoHy) — and the app has
nothing to put behind it. `packages/ymapi` wraps only the *like* half of the pair
(`client.rs:344` `liked_track_ids`, `:400` `like_track`, `:427` `unlike_track`), even though the
vendored `yandex-music` 0.7.0 crate carries all three dislike endpoints already
(`api/track/get_disliked_tracks.rs`, `add_disliked_tracks.rs`, `remove_disliked_tracks.rs`).
`LikesVm` (`packages/desktop/src/viewmodel/likes_vm.rs`) holds one set and knows one opinion.

The `Не нравится` item that every `TrackRow` context menu already lists
(`views/track_menu.rs:35`, wired at `:251-268`) is wired to `LikesVm::set_liked(id, false)` — it
*un-likes*. In the reference app that item is the dislike, and the two are different operations: an
un-like leaves the service with no opinion, a dislike records a negative one and takes the track out
of the recommendations. The menu currently promises the reference app's word and performs a weaker
action, which is the same defect as an unwired item, only quieter.

Yandex applies the pair as one exclusive state: adding a dislike removes the like, and adding a like
removes the dislike. Nothing in this app models that, so a bar that toggled a second heart without
it would light both at once and be wrong about the account within one frame.

## What Changes

- **`packages/ymapi` gains the dislike trio** — `disliked_track_ids`, `dislike_track`,
  `undislike_track` — each the mirror image of its like counterpart at `client.rs:344`, `:400`,
  `:427`: `require_account()` first, then `Auth::Account { uid: Some(uid) }` or `RequiresAccount`,
  then the detached client on this crate's own runtime, then the revision discarded. No endpoint is
  invented; each maps to a method the vendored crate exposes.
- **The disliked set joins the liked one on `LikesVm`.** One ViewModel, one global, one session
  watch, two independently-guarded sets. `LikesBackend` gains `disliked_ids` and `set_disliked`;
  `LiveLikes` implements them; the headless `FakeLikes` records them the way it records likes.
  `model::LikedTracks` / `RemovedLike` are renamed `model::TrackIdSet` / `RemovedId` (a mechanical,
  compiler-checked rename with no behaviour change) so one set type can honestly hold either
  opinion. See `design.md` §1 for why this rather than a second `DislikesVm`.
- **Mutual exclusion is an invariant of that one owner.** `set_disliked(id, true)` drops the id from
  the liked set in the same command, before the first await, and emits the existing
  `LikeChanged { liked: false }` — which is what already makes the Liked screen take the row out
  (`viewmodel/liked_vm.rs:651`). A refusal reverts both halves and emits
  `LikeRefused { attempted: false }`, which is what already puts it back (`liked_vm.rs:668`).
  `set_liked(id, true)` drops the dislike symmetrically.
- **`PlayerVm` gains the two commands the surfaces call** — `toggle_track_disliked` and
  `set_track_disliked` — because disliking the *playing* track also skips to the next queue entry,
  and the queue is the player's knowledge, not the likes'. Both surfaces route through them, so the
  skip rule is written once.
- **The bar's Dislike button becomes live.** `heart-off` 19 in `text-on-dark-dim` when the loaded
  track is not disliked and in `text-on-dark` when it is — the same "active mode" signal Repeat
  already uses in this cluster. Absent when no track is loaded, when the session is `Anonymous`, or
  before the disliked set has answered, exactly as the like control is.
- **The menu's `Не нравится` is rewired** to `set_track_disliked(id, true)`. It still leaves the
  track not liked — mutual exclusion guarantees that — and now also records the dislike, so the menu
  performs what its label says.
- **Not here.** The glyph, the 32 × 32 hit frame and the transport's geometry are
  `player-bar-layout`'s (see *Impact*). No dislike control appears in a `TrackRow`'s heart position,
  on entity cards, or in the queue panel: the design draws one, in the transport.

## Capabilities

### New Capabilities

- `track-dislikes` — the account's disliked track ids: one fetched-once observable set, the two
  wrapped endpoints, the optimistic toggle with its per-id revert, mutual exclusion with
  `track-likes`, where the control is offered, and the skip-on-dislike rule.

### Modified Capabilities

- `track-likes` — the requirement *The track menu's like pair agrees with the row's heart* is
  MODIFIED: `Не нравится` becomes the dislike rather than the un-like, and the pair's conditions
  gain the disliked set. Every other requirement of that capability is untouched; the liked set's
  fetch, its optimistic toggle and its two glyphs are unchanged.
- `player-bar` — one ADDED requirement, *The transport's dislike control acts on the loaded track*,
  carrying the handler, the two colours and the absence condition. Nothing is MODIFIED: the
  transport's geometry, order and 32 × 32 frames are `player-bar-layout`'s
  (`openspec/changes/player-bar-layout/specs/player-bar/spec.md:107`), whose *The bar names actions
  it does not yet perform* (`:319`) explicitly defers dislike's behaviour to "the changes that own
  it, each by adding a handler to one existing call site without altering any geometry this
  specification fixes". An ADDED delta is what makes that composition true rather than a rewrite
  that would clobber it — and it leaves `player-shuffle-mode`, which does the same for the shuffle
  glyph, free to land in any order.
- `track-row` is **not** modified. Its menu requirement lists `Не нравится` with the `dislike`
  glyph and says nothing about which command the item routes to
  (`openspec/specs/track-row/spec.md:220`), so the rewiring changes no sentence in it.

## Impact

**Packages touched:** `packages/ymapi`, `packages/desktop`. `packages/ui`, `packages/audio` and
`tools/icons` are **not** modified by this change.

- `packages/ymapi` — `src/client.rs` gains three methods beside their like counterparts and two
  unit tests pinning the vendored endpoints' paths (the dislike removal address is
  `dislikes/tracks/remove`, **not** `remove-multiple` —
  `yandex-music-0.7.0/src/api/track/remove_disliked_tracks.rs:36`, asymmetric with every other
  endpoint in this family, which is exactly why it is pinned).
- `packages/desktop` — `model/likes.rs` is renamed `model/track_id_set.rs` with its two types;
  `viewmodel/likes_vm.rs` gains a second state, a second load task, two commands and two events;
  `viewmodel/player_vm.rs` gains the two forwarding commands and the skip; `views/track_menu.rs`
  rewires one item and takes the player it already holds (`track_menu.rs:240`) into that callback;
  `features/player/player_view.rs` wires the Dislike button `player-bar-layout` drew;
  `headless.rs` gains the fake's two methods and the cases §4 of `tasks.md` names.

**Depends on `player-bar-layout`**, which lands the transport's seven 32 × 32 hit frames, the
`heart-off` glyph and the Dislike button as an inert element with a stable id. This change supplies
that button's handler and its two colours and nothing else about it. If `player-bar-layout` has not
landed, §5 of `tasks.md` cannot be started; §1-§4 and §6 can.
