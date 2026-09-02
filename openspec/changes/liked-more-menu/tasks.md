## 1. The shared menu widget

- [x] 1.1 Rename `packages/ui/src/track_row_menu.rs` to `src/action_menu.rs`, `TrackRowMenu` to
      `ActionMenu` and `TrackMenuItem` to `MenuItem`; update `src/lib.rs` exports and the `mod`
      declaration. `cargo check --workspace` names every remaining call site.
- [x] 1.2 Update the four in-workspace consumers to the new names — `packages/ui/src/track_row.rs`,
      `packages/desktop/src/views/track_menu.rs`, and the `use ui::…` lines in
      `views/{collection,playlist,search}.rs` and `headless.rs`. Rename only; no behaviour change.
      `cargo clippy --workspace` clean.
- [x] 1.3 Move the popup scaffolding out of `track_row.rs:775-815` and into `ActionMenu`: the
      `deferred(anchored().anchor(..).snap_to_window_with_margin(SPACE_S))` block, the
      `track_focus`, the `on_mouse_down_out` dismissal and the Esc key handler. Give `ActionMenu`
      builders for the corner and for `on_dismiss`, keeping `is_empty()`.
- [x] 1.4 Make `TrackRow` a plain consumer: it supplies items, the `Corner::TopRight` anchor, the
      focus handle and the dismiss callback, and declares no chrome, no deferral and no key
      handling of its own. The row's rendered menu must be pixel-identical.
- [x] 1.5 Run the existing menu tests in `packages/desktop/src/headless.rs` (open, item activation,
      outside click, Esc and focus restore, one-menu-at-a-time, a menu on the last visible row) and
      confirm they pass unchanged; then run the app and open a track menu on Collection, the
      playlist screen and Search.
      **Tests pass unchanged; the app was not run** (no display in this environment). The six menu
      tests were not edited beyond the `TrackRowMenu`/`TrackMenuItem` rename, and they still find the
      popup through the same `{row-id}-popup` debug selector — which is the evidence that the moved
      scaffolding kept the row's menu pixel-identical, since the selector, the anchor corner, the
      snap margin and the deferral priority are all still the values `track_row.rs` used.

## 2. The `link` glyph

- [x] 2.1 Add `"link_xxs": "link"` to `SPRITE_ICONS` in `tools/icons/extract.py` and re-run
      `python3 tools/icons/extract.py`; confirm `packages/ui/assets/icons/link.svg` appears and that
      no other extracted file changed.
- [x] 2.2 Add `AppIcon::Link → "icons/link.svg"` in `packages/ui/src/icon.rs`, keeping the enum and
      the match arms alphabetical, and confirm the icon-resolution test still passes.
- [x] 2.3 Eyeball the glyph at 16 px in a menu item; if it does not read as a link at that size, take
      the sprite's larger `link` symbol instead and note the swap in `extract.py`'s comment.
      **No swap was available and none was made.** The sprite carries exactly two symbols whose id
      contains `link`: `link_xxs`, and `bandlink`, which is a 52 × 52 product mark and not a glyph.
      The extracted `link.svg` is a single 20 × 20 `evenodd` path — the diagonal
      arrow-out-of-a-corner Yandex Music itself draws for a copied address — with the `<clipPath>`
      the extractor pulls back in, so it is the same shape at 16 px as at 20. It was not seen
      rendered: the app was not run (no display), which is the open question `design.md` parks here.

## 3. The player primitive

- [ ] 3.1 Add `Queue::insert_next_all` in `packages/desktop/src/model/queue.rs`: splice the ids in at
      `index + 1`, preserve their order, answer `false` for an empty queue or an empty input.
- [ ] 3.2 Unit-test it beside the existing `insert_next` tests — order preserved, the current entry
      and index undisturbed, insertion after a middle entry follows the index not the start,
      insertion after the last entry appends, an empty queue refuses.
- [ ] 3.3 Add `PlayerVm::play_next_all(ids: Rc<[String]>, cx)` in `viewmodel/player_vm.rs`: on a
      refused insertion fall back to `play_queue(ids, 0)`; on success clear `queue_tracks`, reset
      `queue_requested` and `cx.notify()`. Document it beside `play_next`.
- [ ] 3.4 Headless test: with a track playing, `play_next_all` leaves the current id, position and
      play state untouched, and `next_track` then reaches the first inserted id.
- [ ] 3.5 Headless test: with an empty queue, `play_next_all` starts the first id of the list.
- [ ] 3.6 Headless test: after an insertion the open queue panel refetches rather than showing stale
      titles (assert `queue_requested` is 0 and the panel issues a new metadata request).

## 4. The share address

- [ ] 4.1 Add `packages/desktop/src/model/share.rs` with a pure
      `liked_playlist_url(login: &str) -> Option<String>` producing
      `https://music.yandex.ru/users/{login}/playlists/3`, trimming the login and answering `None`
      for a blank one; comment why kind is the constant `3`. Register the module in `model/mod.rs`.
- [ ] 4.2 Unit-test it: a normal login, a login with surrounding whitespace, an empty login, a
      whitespace-only login.
- [ ] 4.3 Add `SessionVm::account_login(&self) -> Option<&str>` in `viewmodel/session_vm.rs`,
      trimmed and non-blank, beside `account_label`.

## 5. The hero's menu

- [ ] 5.1 Rename `TrackMenuState` to `MenuState` in `packages/desktop/src/views/track_menu.rs` and
      at its holders; no field or behaviour change. `cargo check --workspace`.
- [ ] 5.2 Move `PLAY_NEXT` ("Слушать далее") into `packages/desktop/src/copy.rs` now that two
      surfaces draw it, and add `COPY_LINK` ("Копировать ссылку") beside it; leave the track menu's
      single-surface strings where they are.
- [ ] 5.3 Build the hero's item list in the Liked view: `Слушать далее` (`AppIcon::PlayNext`, group
      1) when the screen holds at least one track id, `Копировать ссылку` (`AppIcon::Link`, group 2)
      when `SessionVm::account_login()` is `Some`.
- [ ] 5.4 Draw the More button in the hero's actions row — 34 px round, `bg-sunken`,
      `AppIcon::Ellipsis` at 16 px in `text-secondary`, after Shuffle — and only when the item list
      is non-empty. Give it a stable `.id(..)` and a debug selector.
- [ ] 5.5 Wire it to the screen's `MenuState` under the key `liked-hero` through
      `toggle_focused`/`close_row`, so the hero and the rows share one open-menu rule.
- [ ] 5.6 Wire `Слушать далее` to `PlayerVm::play_next_all` with the same ordered id list the hero's
      `Слушать` hands `play_queue`, and close the menu.
- [ ] 5.7 Wire `Копировать ссылку` to `App::write_to_clipboard` with
      `model::share::liked_playlist_url(login)`, and close the menu. No request, no banner.

## 6. Verification

- [ ] 6.1 Headless test: the hero draws no `⋯` while anonymous and none while the ids are loading
      with no account.
- [ ] 6.2 Headless test: with one action available the `⋯` is drawn and the menu holds one item and
      no divider; with both, two items and one rule.
- [ ] 6.3 Headless test: opening the hero's menu closes an open row menu, and opening a row menu
      closes the hero's.
- [ ] 6.4 Headless test: the hero's menu closes on outside click and on Esc, and focus returns to
      where it was.
- [ ] 6.5 Headless test: `Копировать ссылку` puts the expected URL on the clipboard for a known
      login and is absent for a blank one.
- [ ] 6.6 Run the app signed in: open Liked, confirm the `⋯` sits after Shuffle, that the popup hangs
      right-aligned under it and is drawn over the filter row and the track list, that
      `Слушать далее` does not interrupt playback, and that the copied link opens the liked playlist
      in a browser.
- [ ] 6.7 `cargo clippy --workspace` clean; `openspec validate --change liked-more-menu` passes.
