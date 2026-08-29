## Why

The heart is drawn everywhere and does almost nothing. `ui::TrackRow` already carries `liked: bool`
and `on_toggle_like` (`packages/ui/src/track_row.rs:46,57`), but only one of the five surfaces that
render it wires the callback: Collection's `Треки` tab, where the heart means *remove*
(`packages/desktop/src/views/collection.rs:372-375`). On Home's rows
(`views/home.rs:382-388`), on search results (`features/search/search_bar.rs:129-155`) and in the
player bar (`features/player/player_view.rs:363-372`) the heart is inert — and on the two `TrackRow`
surfaces it is inert **while still showing a pointer cursor**, because `.cursor_pointer()` is applied
unconditionally (`track_row.rs:211`). A control that looks clickable and is not is a defect, not a
placeholder.

There is also no way to tell the two states apart. `track_row.rs:216-217` says it outright: *"The
design gives no filled heart, so a liked track is the accent colour on the same glyph"* — so a liked
track is the same silhouette in Yandex yellow, the colour the app already uses for the play button,
the active pill and the progress fill. Nothing reads as *liked*.

The reason the button was never built is stale. `openspec/specs/player-bar/spec.md:58-59` justifies
the inert heart with *"because the API client exposes no like or unlike endpoint"*, and
`openspec/changes/archive/2026-08-26-collection-library/design.md:64` left `add_liked_tracks`
unwrapped *"until a surface exists that can reach it"*. `YMApi::unlike_track` has existed since that
change (`packages/ymapi/src/client.rs:305`), the vendored `yandex-music` 0.7.0 crate already exposes
`add_liked_tracks` (`POST /users/{uid}/likes/tracks/add-multiple`), and this change is the surface
that reaches it.

## What Changes

- Add a second heart glyph. `heart` stays the outlined resting state; a new `heart-filled` is
  **generated from `heart`'s own outer contour** so the two share one silhouette and the toggle
  cannot shift a pixel. Both come out of `tools/icons/extract.py`, as every glyph does.
- Add one colour token, `like-active` `#E5342A`, theme-independent. It is the only saturated colour
  in the palette that is not `accent`, and it clears 3:1 against all six surface fills a heart can
  sit on — `bg-surface`, `bg-sunken` and `bg-player` in both appearances — so one value serves every
  surface. **The liked heart is red, not `accent`**: `accent` already means *transport* and *active*.
- Make the like control a real toggle in `ui::TrackRow`: unliked is `heart` in the surface's dim
  text colour, liked is `heart-filled` in `like-active`. The pointer cursor and the hover affordance
  appear **only when a callback is attached**, so an inert heart stops advertising a click it will
  not honour.
- Add a new capability that owns the answer to *"is this track id liked"* — a global `LikesVm` and a
  framework-free `LikedTracks` model holding the account's liked ids once, in order, with a set for
  lookup. One fetch, one truth. `CollectionVm` stops fetching the ids itself and reads them from
  there, so opening Collection no longer issues a second `GET /users/{uid}/likes/tracks`.
- Add `YMApi::like_track`, a copy of `unlike_track` over `add_liked_tracks`. **This retires the
  standing guard** that `add_liked_tracks` must remain unwrapped
  (`archive/2026-08-26-collection-library/tasks.md:7`).
- Toggle optimistically, per track id: flip the glyph and notify before the request, revert that one
  id if the service refuses. Latest-wins per id, so a double-click cannot leave the set inverted.
  **No new notice surface is introduced** — outside Collection the reverted glyph *is* the report,
  which is the same judgement the archived change made about undo.
- Wire the toggle on the two surfaces that hold real tracks and cannot know the answer today: search
  results and the player bar's NowPlaying zone. **BREAKING for `player-bar`**: the requirement that
  the heart *"carries no click handler, no pointer cursor and no hover affordance"* is retired.
- Leave Collection's `Треки` heart meaning *remove*. Every row there is liked by construction, so it
  is always the filled red state, and activating it still removes the row with no undo. Row removal
  and restore-on-failure move from `CollectionVm::unlike` to a subscription on the new capability's
  events, so there is one mutation path rather than two.
- Remove the like control entirely when the session is anonymous, on every surface. A like is
  account-bound, and the project's established treatment is removal rather than a disabled control.
- Leave Home's rows and the player's queue panel without a like control. Home's rows are
  `DESIGNED_ROWS` placeholders with no service track id (`model/home.rs:55-74`); a like on a track
  that does not exist is not a like. Their hearts become plainly inert — no cursor, no hover.
- Update `design/ym-app-design.md` to name the new token and the new glyph, so the design stays the
  source `design-system` checks the code against rather than trailing it.

## Capabilities

### New Capabilities

- `track-likes`: the account's liked-track set as observable state — the single ordered fetch, the
  two wrapped mutations, the per-id optimistic toggle and its revert, the two visual states of the
  heart, which surfaces offer the control, and what an anonymous session sees. Owns the answer to
  *"is this id liked, who may change it, and what happens when the service refuses"*.

### Modified Capabilities

- `player-bar`: *Now Playing shows the current track from the API model* loses the scenario *The
  like control indicates rather than acts* — the heart becomes a live toggle with a cursor and a
  hover state. *The empty state describes itself without reading as a failure* keeps its rule that
  the control is absent with no track and gains the same absence for an anonymous session.
- `collection-library`: *The Tracks tab reads and writes the account's liked tracks through wrapped
  endpoints only* keeps every rule except who issues the id fetch — the ids now come from
  `track-likes`, the removal goes through its command, and the row removal happens on its event.
  *Tracks render as full-width TrackRows identical to Home's* changes the heart from `heart` 16
  `text-tertiary` to `heart-filled` 16 `like-active`, because every row in that tab is liked.
- `home-feed`: *ShelfCard and TrackRow are stateless shared widgets that report intent* gains the
  rule that an intent with no callback attached renders without its affordance — which is what makes
  Home's placeholder hearts plainly inert — and the two-state contract for the like control itself.
- `design-system`: *Every icon the design names resolves to exactly one embedded file* now covers
  `heart-filled` and the rule that it is derived from `heart` rather than drawn independently.
  *Every themed token resolves to one value per appearance* adds `like-active` to the closed list of
  theme-independent tokens.
- `guest-mode`: *Anonymous browsing uses only token-less endpoints* gains the like mutations, and
  the removal-not-disabling rule extends from Collection's body to the like control on every
  surface.

## Impact

**Packages touched:** `packages/ymapi`, `packages/ui`, `packages/desktop`, plus `tools/icons` and
`design/ym-app-design.md`. No new crate, no new dependency, no `Cargo.lock` change.

- `packages/ymapi` — `client.rs` gains `like_track` beside `unlike_track:305`, and one `use` for
  `AddLikedTracksOptions`. The guard test `account_bound_requests_are_refused_without_reaching_the_network`
  (`client.rs:613`) gains the new method. Nothing new is exported from `lib.rs`; it is a method on an
  already-public type.
- `packages/ui` — `assets/icons/heart-filled.svg` is new; `icon.rs` gains `AppIcon::HeartFilled` in
  the enum, in `ALL` and in `path()`, which its three existing tests make mandatory rather than
  optional (`icon.rs:97-129`). `theme.rs` gains `Tokens::like_active` in both palettes and in the
  `shared` array of `the_two_palettes_agree_only_where_the_design_says_they_do:220-226`.
  `track_row.rs` picks the glyph and the colour from `liked`, and moves `cursor_pointer` and the
  hover tint inside the `when_some(on_toggle_like)`.
- `packages/desktop` — `model/likes.rs` is new: `LikedTracks` plus a removal record, `gpui`-free and
  unit-testable, mirroring `model/library.rs:104-186`. `viewmodel/likes_vm.rs` is new: the global,
  the session watch, the ordered fetch, `toggle`, and a typed event so `CollectionVm` can react.
  `viewmodel/collection_vm.rs` loses its own id fetch and its `unlike` command, and gains a
  subscription that removes and restores rows. `features/player/player_view.rs` — `now_playing`
  takes the liked flag and a listener, so its signature changes.
  `features/search/search_bar.rs` — result rows gain `.liked(..)` and `.on_toggle_like(..)`.
  `main.rs` constructs and installs the new global. `headless.rs` gains the toggle, revert,
  anonymous-absence and single-fetch cases.
- `tools/icons/extract.py` — one new inline entry for `heart-filled`, derived from `heart`'s outer
  contour, plus the check that the two silhouettes have not drifted apart.

**Depends on** nothing unlanded. `collection-library` supplied the removal wrapper and the
optimistic-restore pattern this change generalises.

**Out of scope:** dislike (the vendored crate exposes it; no surface asks for it), liking albums,
artists or playlists, a like control on Home's placeholder rows or in the queue panel, any change to
`TrackRow`'s or the player bar's geometry — including enlarging the heart's 16 px hit target, which
would move `ROW_HEIGHT` — undo, a toast or any other new notice surface, and offline queueing of a
like made while the network is down.
