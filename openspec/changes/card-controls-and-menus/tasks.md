# Tasks

Six commits, in landing order. Each is independently reviewable and leaves the app running.
`cargo clippy --workspace --all-targets` and `cargo test --workspace` must pass at every boundary.

## 1. The glyph the menus need

- [x] 1.1 Extract `shuffle_xxs` from the sprite as `shuffle.svg`; register `AppIcon::Shuffle`.
- [x] 1.2 Do **not** extract `pin_xxs`, `download_xxs`, `pencil_xxs` or `bucket_xxs`. Record in
      `extract.py` that the sprite carries all four and that none is taken, because no action behind
      them is wired.
- [x] 1.3 `cargo test -p ui --lib icon` — every variant resolves, no two share a file.

## 2. `ymapi`: the four things the actions need

- [ ] 2.1 `set_album_liked(id, liked)` / `set_playlist_liked(uid, kind, liked)` on `YMApi`, over
      `users/{uid}/likes/{albums,playlists}/{add,remove}-multiple`.
- [ ] 2.2 `share_url(ContextRef) -> String` in a new `share.rs`, with tests for both variants.
- [ ] 2.3 `LibraryEntry::owned`, set true for the own-playlists request and false for saved ones and
      for every album.
- [ ] 2.4 Unit tests: the like calls build the documented paths; `owned` survives the dedup in
      `playlists()`; an unreadable entry is still skipped rather than fatal.

## 3. `ui`: the popup is the app's context menu

- [ ] 3.1 Rename `track_row_menu.rs` to `context_menu.rs`, `TrackRowMenu` to `ContextMenu`,
      `TrackMenuItem` to `ContextMenuItem`. Update `lib.rs` and `track_row.rs`.
- [ ] 3.2 `ContextMenuItem::danger()` — the destructive form, `danger` text and glyph. Nothing wires
      it yet; it exists because the design names the colour and the token has to be defined once.
- [ ] 3.3 `danger`, `card_control`, `card_control_open` tokens in `theme.rs`, light and dark.
- [ ] 3.4 Existing menu tests keep passing under the new names.

## 4. `ui::ShelfCard`: the rest of the hover cluster

- [ ] 4.1 `on_menu`, `menu`, `menu_open`, `on_like`, `liked` builders.
- [ ] 4.2 The cluster: «⋯» 28 px lower-right, heart 28 px 4 px to its right, both `card_control`,
      glyph 13 px, inset 8 px. Siblings of the activate target, `stop_propagation` on mouse-down.
- [ ] 4.3 Opacity `0` → `1` on `group_hover`, and `1` unconditionally while `menu_open`.
- [ ] 4.4 The popup, anchored under the «⋯» by its right edge, `occlude`d, deferred.
- [ ] 4.5 Tests: each control reports its own intent and no other; the cluster is inside the cover's
      bounds; an open menu's «⋯» is opaque with no pointer over the card; a card with no menu draws
      no «⋯».

## 5. `desktop`: the card menu on Collection, Home and Search

- [ ] 5.1 `TrackMenuState` → `MenuState`; keys become surface-prefixed entity keys.
- [ ] 5.2 `PlayerVm::play_next_all(tracks)` and the seeded shuffle in `model/shuffle.rs`.
- [ ] 5.3 `CollectionVm`: `play_next_entity`, `shuffle_entity`, `unlike_entity`, `share_entity`;
      `LibraryBackend` gains `set_entity_liked`.
- [ ] 5.4 Collection wires the full cluster and the four items; Home and Search wire «⋯» with the
      three items they can back (decision 6).
- [ ] 5.5 Tests: unliking removes the card; sharing writes the URL and raises the notice; «Слушать
      далее» queues the whole entity in order; a failed action raises a notice and leaves the grid.

## 6. `desktop`: the playlist hero's «⋯»

- [ ] 6.1 The 34 px control beside the hero's play-all, `bg_sunken` → `surface_raise` on hover,
      `text_secondary` → `text_primary`, `surface_raise` while its menu is open.
- [ ] 6.2 Its menu: «Слушать далее», «Перемешать», «Поделиться» — the three the screen can back.
- [ ] 6.3 Tests: the control paints, the menu opens and closes, Escape closes it, and the items act.

## 7. Sync and archive

- [ ] 7.1 Delta specs for `entity-card`, `collection-library`, `playlist-screen`, `track-likes`.
- [ ] 7.2 `openspec validate --strict`, sync into `openspec/specs/`, archive.

## Not verified

- Nothing in this change has been looked at in a running app.
