## 1. Probe the one decision the rest depends on

- [ ] 1.1 On a scratch branch, add a `group_hover(TRACK_ROW_GROUP, |s| s.opacity(1.))` child to the
  cover box in `packages/ui/src/track_row.rs` and run `cargo run -p desktop`. Confirm by eye that the
  child is invisible at rest and fully visible on hover, and that hovering does **not** repaint the
  list (the row's own `.hover()` fill already proves paint-only hover works; this proves opacity does
  too). Discard the scratch commit either way.
- [ ] 1.2 Record the answer in `design.md` under decision 1. If the probe fails, switch to the stated
  fallback — a `hovered: bool` on the builder driven by `on_hover` — before starting section 3, and
  amend the decision text rather than leaving it describing an approach the code does not take.

## 2. Tokens and assets

- [x] 2.1 Add `cover_scrim` (`#00000059`, identical in both appearances, like `like_active`) to
  `theme::Tokens` in `packages/ui/src/theme.rs`, in the struct and both palettes. `cargo check -p ui`.
- [x] 2.2 Add the menu's shadow values as tokens beside it — colour `#00000033`, offset `(0, 10)`, blur
  28 — and remove the corresponding literals from `theme.rs:8-11`'s untokenised list if they are
  named there. `cargo check -p ui`.
- [x] 2.3 Extract `ellipsis`, `heart-off`, `list-start`, `list-plus`, `disc-3`, `mic-vocal` and
  `share-2` from `tools/icons/sprite.svg` via `tools/icons/extract.py` into
  `packages/ui/assets/icons/`. For any the sprite does not carry, draw the glyph to the existing set's
  24-box / 2 px-stroke geometry and record its source in a comment beside the `AppIcon` variant.
- [x] 2.4 Add the seven `AppIcon` variants and their paths in `packages/ui/src/icon.rs`.
  `cargo test -p ui icon` — `every_embedded_file_has_a_name` and the no-two-share-a-file test are the
  gate.
- [x] 2.5 Review the 35 icons together in one screenshot before wiring any of them; a foreign-looking
  glyph is cheapest to fix now.

## 3. The row's hover form

- [x] 3.1 Add the cover overlay to `TrackRow::render`: an absolutely positioned child filling the cover
  box at `bg(cover_scrim)` with a centred white `AppIcon::Play` at 20 px, built at `opacity(0.)` and
  raised by `group_hover(TRACK_ROW_GROUP, ..)`. Build it only when `on_activate` is some, so an
  unactivatable row draws no affordance. `cargo check -p ui`.
- [x] 3.2 Brighten the trailing control on group hover: `text_tertiary` → `text_secondary` for the
  unliked `heart` and for `Remove`; leave `HeartFilled`/`like_active` and `Absent` untouched.
  `cargo check -p ui`.
- [x] 3.3 Rebuild the trailing cell as a `relative()` box of width `DURATION_SLOT` holding the duration
  text and a 16 px `AppIcon::Ellipsis`, absolutely positioned over each other and right-aligned; flip
  their opacities under `group_hover`. Draw the ellipsis only when the row was given a menu callback.
  `cargo check -p ui`.
- [x] 3.4 Add `menu_open: bool` to the builder. When set, apply 3.1–3.3's refinements unconditionally
  instead of under `group_hover`, and draw the ellipsis in `text_primary` rather than
  `text_secondary`. `cargo check -p ui`.
- [x] 3.5 Add `on_menu(impl Fn(Point<Pixels>, &ClickEvent, &mut Window, &mut App))` to the builder,
  fired from the ellipsis with the trigger's window-space right edge. It must not fire the row's
  activate callback. `cargo clippy -p ui`.
- [x] 3.6 Extend `packages/ui/src/track_row.rs`'s test module: the row's height is `ROW_HEIGHT` in all
  three states; the trailing control's x is identical in all three; a row with no menu callback builds
  no ellipsis; a row with no activate callback builds no scrim. `cargo test -p ui`.
- [ ] 3.7 Run `cargo run -p desktop` and hover a row in Collection's `Треки`. The scrim, the play glyph,
  the brightened heart and the ellipsis all appear; nothing moves.

## 4. The menu widget

- [x] 4.1 Add `packages/ui/src/track_row_menu.rs`: `TrackMenuItem { icon, label, group, on_click }` and
  a `TrackRowMenu` `RenderOnce` taking `Vec<TrackMenuItem>`. Export both from `lib.rs`.
  `cargo check -p ui`.
- [x] 4.2 Render the popup per spec: 240 wide, `bg_surface`, `RADIUS_XL`, 1 px inset `border_hairline`,
  the 2.2 shadow, `v_flex` gap 2, padding `SPACE_XS`. `cargo check -p ui`.
- [x] 4.3 Render each item: `h_flex` gap `SPACE_S`, padding `[SPACE_XS, SPACE_S]`, `RADIUS_M`, full
  width, a 16 px glyph in `text_secondary` (colour set on the `svg()` element itself) and a
  `TEXT_BODY` label in `text_primary`; `hover` fills `hover_overlay`. `cargo check -p ui`.
- [x] 4.4 Derive dividers from group boundaries present in the passed list — a 1 px `divider` rule
  inset `SPACE_S` horizontally and 3 px vertically — so an absent item cannot leave a dangling rule.
  `cargo check -p ui`.
- [x] 4.5 Test in `track_row_menu.rs`: a full list yields three dividers; a list missing a whole group
  yields two; a single-group list yields none; every item's glyph sets its own colour.
  `cargo test -p ui`.

## 5. Opening, anchoring and dismissing

- [x] 5.1 Add `menu: Option<TrackMenu>` (track identity + window-space point) to `CollectionView` in
  `packages/desktop/src/views/collection.rs`, with named `open_menu`/`close_menu` methods that
  `cx.notify()`. Opening on a second row replaces the first. `cargo check -p desktop`.
- [x] 5.2 Render the menu from inside the row's trailing cell, in
  `deferred(anchored().anchor(Corner::TopRight).snap_to_window_with_margin(SPACE_S))` placed at the
  cell's bottom-right corner — see design decision 2, revised during implementation. `cargo check -p ui`.
- [x] 5.3 Dismiss on outside click: `.occlude()` on the popup plus `.on_mouse_down_out(..)` on a
  wrapper around it, following `features/player/player_view.rs:1026-1080`. The dismissing press must
  not activate what is under it. `cargo check -p ui`.
- [x] 5.4 Dismiss on Esc: take a focus handle on open, bind a named close action while open, return
  focus on close. `cargo check -p desktop`.
- [x] 5.5 ~~Dismiss on scroll~~ — not needed. Decision 2's anchor is the trigger's own rendered
  location rather than a captured point, and the windowed list rebuilds the row every frame, so the
  menu follows the row instead of being stranded by it.
- [ ] 5.6 Run `cargo run -p desktop`: open a menu on a row near the bottom of a long `Треки` list and
  confirm it is fully visible; close it three ways; scroll with it open.

## 6. Wiring the surfaces

- [x] 6.1 Add one constructor that builds the item list for a track — `track_menu_items(track, ctx)` in
  `packages/desktop/src/` — so five call sites do not each assemble a builder chain. Items whose
  destination does not exist are simply not pushed. `cargo check -p desktop`.
- [x] 6.2 Wire Collection `Треки` (`views/collection.rs:495`): `Нравится`/`Не нравится` to the same
  `LikesVm` command the heart uses, `Слушать далее` and `Добавить в плейлист` where the player and
  playlist commands exist. `cargo check -p desktop`.
- [x] 6.3 Wire search results (`views/search.rs:728`) and the playlist/album rows
  (`views/playlist.rs:369`) with the same constructor, gated on the row being likeable exactly as the
  heart already is. `cargo check -p desktop`.
- [x] 6.4 Leave Home's rows (`views/home.rs:555`), search **history** rows (`views/search.rs:556`,
  `:565`) and the queue panel rows (`features/player/player_view.rs:1091`) without a menu callback, per
  the specs and design decision. Assert this rather than assume it. `cargo check -p desktop`.
- [x] 6.5 `cargo clippy --workspace` clean.

## 7. Behaviour tests

- [x] 7.1 In `packages/desktop/src/headless.rs`: a resting row's trailing cell is not a menu trigger —
  clicking where the ellipsis will be, with the pointer not over the row, opens nothing.
- [x] 7.2 Activating a menu item fires that item's callback and not the row's activate callback, and
  closes the menu.
- [x] 7.3 `Нравится` and the row's heart route to the same `LikesVm` command, and the heart reflects the
  result without a second request.
- [x] 7.4 Opening a menu on a second row closes the first.
- [x] 7.5 A Home row and a search-history row draw no ellipsis on hover and keep their trailing cell as
  it is today.
- [x] 7.6 `cargo test --workspace`.

## 8. Close out

- [x] 8.1 Re-read `openspec/changes/track-row-states/specs/track-row/spec.md` against the built widget
  and fix whichever of the two is wrong — the spec if the design was misread, the code otherwise.
- [x] 8.2 The board is corrected: `MENU OPEN`'s `⋯` was `$text-secondary` against its own spec note 5,
  and is now `$text-primary`. Screenshotting the **built** app beside it is still outstanding — this
  session has neither Accessibility nor Screen Recording permission, so it cannot see the window.
  See 1.1.
- [ ] 8.3 `openspec validate track-row-states`, then `/opsx:archive` when the change is merged.
