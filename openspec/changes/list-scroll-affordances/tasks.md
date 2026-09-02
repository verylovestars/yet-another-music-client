## 1. Design

- [x] 1.1 In `ym-app-design.pen`: add `scrollbar-thumb` / `scrollbar-thumb-hover` variables; add
      the reusable `ScrollToTop` component (`UbeiB`); add `Screen - Liked (Scrolled)` (`Zd9CE`)
      with the thumb (`zSEUR`) and the button (`KkZWB`) placed. Verify by screenshot.
- [x] 1.2 Record all of it in `design/ym-app-design.md`: the two tokens in §1, and a new §13
      *Scroll affordances* naming the component, the placement and the visibility rule.

## 2. `packages/ui`

- [x] 2.1 `theme.rs`: add `scrollbar_thumb` and `scrollbar_thumb_hover` to `Tokens`, both
      palettes, and to the themed list in `the_two_palettes_agree_only_where_the_design_says_they_do`.
      Verify `cargo test -p ui`.
- [x] 2.2 `tools/icons/extract.py`: add `arrow-up` to `INLINE_ICONS`; regenerate; add
      `AppIcon::ArrowUp` and its path and `ALL` entry. Verify `cargo test -p ui` (file-resolution
      tests) and `git status` shows exactly one new svg.
- [x] 2.3 `page.rs`: `PageContent::framed(id, &ScrollHandle)`; wrap the body in a `relative()`
      frame; add the `vertical_scrollbar` layer and the `ScrollToTop` overlay; add
      `to_top_visible(offset_y, viewport_height)` with tests for zero, below, at and beyond one
      viewport, and a zero-height viewport. Keep `scrolls_itself` and its test. Verify
      `cargo test -p ui`, `cargo clippy -p ui`.

## 3. `packages/desktop`

- [x] 3.1 `theme_vm.rs`: after `Theme::change`, write the three scrollbar colours into
      `gpui_component::Theme::global_mut(cx)`. Verify `cargo check -p desktop`.
- [x] 3.2 Hand the handle to every framed body: `views/page.rs` (`windowed_crumb_page`),
      `liked.rs`, `playlist.rs` (both forms), `search.rs`, `collection.rs` (artists, playlists —
      add a `scroll_handle()` accessor on `CollectionPlaylists`), `collection_albums.rs`.
      Update the two `PageContent::framed` assertions in `headless.rs`. Verify
      `cargo clippy --workspace` clean and `cargo test -p desktop`.
- [ ] 3.3 Manual run (`cargo run -p desktop`): open `Мне нравится` with a long library, wheel down
      a screen, confirm the thumb and the button; click the button; confirm the top and no button;
      flip the theme in Settings and confirm the thumb recolours.
