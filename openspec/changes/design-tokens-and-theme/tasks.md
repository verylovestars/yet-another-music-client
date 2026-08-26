## 1. Colour tokens

- [x] 1.1 Define a `Tokens` struct in `packages/ui/src/theme.rs` with one field per design token: `bg_shell`, `bg_surface`, `bg_sunken`, `bg_player`, `text_primary`, `text_secondary`, `text_tertiary`, `text_on_dark`, `text_on_dark_dim`, `accent`, `logo`, `border_hairline`, `divider`, `hover_overlay`, `cover_placeholder`, `surface_raise`, `chip_surface`, `toggle_off`, `hero_a`, `hero_b`, `transparent`; verify `cargo check -p ui`
- [x] 1.2 Add the light constructor with the design's §1 light column: `#E6E6E6`, `#FFFFFF`, `#F4F4F4`, `#1F1D1A`, `#1A1A1A`, `#666666`, `#8A8A8A`, `#F2F0EC`, `#9C978E`, `#FED42B`, `#D3C417`, `#0000001A`, `#00000014`, `#0000000D`, `#DCDCDC`, `#00000014`, `#FFFFFF99`, `#00000026`, `#FFE6A0`, `#F3F1EC`, `#00000000`; verify `cargo check -p ui`
- [x] 1.3 Add the dark constructor with the design's §1 dark column: `#141312`, `#1C1B19`, `#232220`, `#0F0E0D`, `#F2F0EC`, `#9C978E`, `#75716A`, `#F2F0EC`, `#9C978E`, `#FED42B`, `#D3C417`, `#FFFFFF1F`, `#FFFFFF14`, `#FFFFFF0D`, `#2A2926`, `#FFFFFF1A`, `#00000059`, `#FFFFFF29`, `#4A3F14`, `#1C1B19`, `#00000000`; verify `cargo check -p ui`
- [x] 1.4 Add a `theme::tokens(cx)` accessor callable from both `Render::render` and `RenderOnce::render`, and a setter used only by the theme command; confirm the accessor name does not shadow `gpui_component::ActiveTheme::theme` with `cargo clippy -p ui`
- [x] 1.5 Delete every old colour function — `background`, `content_background`, `outline_disabled`, `primary`, `logo`, `text_primary`, `nav_link_idle`, `nav_link_active`, `player_background`, `player_title`, `player_artist`, `cover_placeholder`, `hover_overlay`, `active_overlay`, `text_secondary`, `text_provisional`, `menu_background`, `divider`, `notice_overlay` — keeping only `background_transparent`, re-expressed over `bg_shell`; verify `grep -c "pub fn " packages/ui/src/theme.rs` counts only the retained helpers
- [x] 1.6 Re-point every call site to the equivalent token: `background`→`bg_shell`, `content_background`/`menu_background`→`bg_surface`, `outline_disabled`→`border_hairline`, `primary`→`accent`, `nav_link_idle`/`text_secondary`→`text_secondary`, `nav_link_active`→`text_primary`, `active_overlay`→`surface_raise`, `text_provisional`→`text_tertiary`, `player_background`→`bg_player`, `player_title`→`text_on_dark`, `player_artist`→`text_on_dark_dim`; verify `cargo check --workspace`
- [x] 1.7 Replace `notice_overlay()` in `packages/desktop/src/features/player/player_view.rs` with the design's guest-notice literal `#FFFFFF1F` (§8) and a comment citing that section; verify `grep -n "FFFFFF1F\|ffffff1f" packages/desktop/src/features/player/player_view.rs` finds exactly one hit
- [x] 1.8 Confirm no hex that a token names is written at a call site; verify `grep -rniE "0x(e6e6e6|f4f4f4|1f1d1a|1a1a1a|666666|8a8a8a|f2f0ec|9c978e|fed42b|d3c417|dcdcdc|141312|1c1b19|232220|0f0e0d|75716a|2a2926|ffe6a0|f3f1ec|4a3f14)" packages --include="*.rs"` returns hits only inside `packages/ui/src/theme.rs`

## 2. Numeric tokens

- [x] 2.1 Set the radius tokens to the design's values — `RADIUS_S` 6, `RADIUS_M` 8, `RADIUS_L` 12, `RADIUS_XL` 14 — and delete `RADIUS_XS`; verify `cargo check -p ui`
- [x] 2.2 Set the spacing tokens to the design's values — `SPACE_XS` 7, `SPACE_S` 10, `SPACE_M` 14, `SPACE_L` 21, `SPACE_XL` 28 — and delete `SPACE_XXS` and `SPACE_XXL`; verify `cargo check -p ui`
- [x] 2.3 Re-point the 12 `SPACE_XXS` call sites in `account_menu.rs`, `stub_picker.rs` and `player_view.rs` to `SPACE_XS`, and the 4 `RADIUS_XS` call sites in `icon_button.rs`, `account_menu.rs` and `stub_picker.rs` to `RADIUS_S`; verify `cargo check --workspace`
- [x] 2.4 Set `AVATAR_SIZE` to 32 (§2) and `COVER_SIZE` to 52 (§8); verify `cargo check --workspace`
- [x] 2.5 Delete `ICON_SIZE` and `ICON_SIZE_XXS` and give each of their 4 call sites in `navbar.rs` and `player_view.rs` the design's size for that glyph; verify `grep -rn "ICON_SIZE" packages --include="*.rs"` returns only `NAV_ICON_SIZE` hits
- [x] 2.6 Keep `NAVBAR_WIDTH` 72, `NAVBAR_TOP_INSET` 42, `PLAYER_BAR_HEIGHT` 70, `NAV_ICON_SIZE` 21 and `STICKY_HEADER_HEIGHT` 112 unchanged, since the design confirms the first four and `page-header-and-search` removes the fifth; verify `cargo check -p ui`
- [x] 2.7 Confirm no fractional-pixel token survives; verify `grep -nE "px\([0-9]+\.[0-9]" packages/ui/src/theme.rs` returns nothing

## 3. Theme modes and runtime switching

- [x] 3.1 Add `packages/desktop/src/model/theme.rs` with a framework-free `ThemeMode` (`System`/`Light`/`Dark`) and `Appearance` (`Light`/`Dark`); verify `grep -n "gpui" packages/desktop/src/model/theme.rs` returns nothing
- [x] 3.2 Add the Russian display names — **Системная**, **Светлая**, **Тёмная** — as a method on `ThemeMode`; verify `cargo test -p desktop` covers the mapping in a plain unit test that constructs no `App`
- [x] 3.3 Add `packages/desktop/src/viewmodel/theme_vm.rs` holding the mode, the last-known system appearance and the resolved appearance, with no `Render` implementation; verify `grep -n "impl Render" packages/desktop/src/viewmodel/theme_vm.rs` returns nothing
- [x] 3.4 Add the `set_mode(ThemeMode, cx)` command that resolves, publishes the resolved tokens and calls `cx.notify()` in the same method; verify `cargo check -p desktop`
- [x] 3.5 Add the `system_appearance_changed(WindowAppearance, cx)` command mapping `Light`/`VibrantLight` to light and `Dark`/`VibrantDark` to dark, which re-resolves only when the mode is `System` but always records the system appearance; verify `cargo check -p desktop`
- [x] 3.6 Root `ThemeVm` through a global that wraps the entity, matching `SessionVm::set_global`/`global`; verify `grep -n "set_global\|fn global" packages/desktop/src/viewmodel/theme_vm.rs` shows the same pair
- [x] 3.7 Resolve the initial appearance from `window.appearance()` in `AppLayout::new` so the first frame is already correct; verify by running `cargo run -p desktop` with the system set to dark and confirming the first painted frame is dark
- [x] 3.8 Register `cx.observe_window_appearance(window, ..)` in `AppLayout::new`, forward each change to `system_appearance_changed`, and store the returned `Subscription` in a named field; verify `grep -n "observe_window_appearance" -A 6 packages/desktop/src/main.rs` shows the result bound to a field and not to `_`
- [x] 3.9 Have both commands call `gpui_component::Theme::change(mode, None, cx)` so widget-library surfaces follow our palette; verify `cargo check -p desktop`
- [x] 3.10 Add a headless test in `packages/desktop/src/headless.rs` that sets each mode and asserts the resolved appearance, including that `System` follows a simulated system change; verify `cargo test -p desktop`
- [x] 3.11 Confirm the resolved token snapshot is written from exactly one place; verify the setter from task 1.4 has one call site with `grep -rn "<setter name>" packages --include="*.rs"`
- [x] 3.12 Run `cargo run -p desktop`, switch the macOS system appearance from light to dark while the app is open, and confirm every surface — rail, content card, player bar, account popover — repaints in one step with no half-light frame

## 4. Typography

- [x] 4.1 Add `packages/ui/assets/fonts` holding Inter at 400, 500, 600 and 700 plus the SIL OFL 1.1 licence file; verify `ls packages/ui/assets/fonts` lists five files
- [x] 4.2 Add `#[include = "fonts/*"]` to the `RustEmbed` derive in `packages/ui/src/assets.rs`; verify `cargo test -p ui` with an assertion that `Assets.load` returns `Some` for each font path
- [x] 4.3 Load the fonts at startup through `cx.text_system().add_fonts(..)` fed from `Assets`, and surface a load failure instead of discarding the `Result`; verify `grep -n "add_fonts" -A 3 packages/desktop/src/main.rs` shows the result handled and not `.ok()`d
- [x] 4.4 Set `FONT_FAMILY` to `"Inter"`; verify `grep -n "Helvetica" packages --include="*.rs" -r` returns nothing
- [x] 4.5 Add the type scale entries with the design's §1 values — 26/700/1.15, 18/700/1.2, 15/700/1.2, 13/600/1.35, 13/500/1.35, 13/normal/1.35, 12/600/1.35, 12/normal/1.35, 11/normal/1.3, initials 12/600/1 and 13/600/1 — each entry carrying size, weight and line-height together; verify `cargo check -p ui`
- [x] 4.6 Delete `FONT_SIZE_BASE`, `FONT_SIZE_HEADLINE_XL`, `FONT_SIZE_HEADLINE_S` and `FONT_SIZE_HEADLINE_XS` and re-point their 5 call sites in `main.rs`, `page.rs`, `favorites/mod.rs`, `account_menu.rs` and `player_view.rs` to scale entries; verify `grep -rn "FONT_SIZE_" packages --include="*.rs"` returns nothing
- [x] 4.7 Replace the 8 ad-hoc sizes — `px(11.5)` in `stub_picker.rs` and `player_view.rs`, `px(12.)` four times in `account_menu.rs`, `px(12.25)` in `player_view.rs`, `px(12.5)` in `settings.rs` — with scale entries; verify `grep -rn "text_size(px(" packages --include="*.rs"` returns nothing
- [x] 4.8 Run `cargo run -p desktop` and confirm 400, 500, 600 and 700 render as four visibly distinct stroke weights, so no weight silently resolved back to Regular. **Observed:** 400 (menu items, notice), 600 (`Login`, player title) and 700 (page title) render as three distinct weights. 500 has no call site until `home-feed`'s TrackRow, so it is verified there; CoreText reports all four bundled files under family `Inter` with faces Regular/Medium/SemiBold/Bold, which is what `font-kit`'s in-memory source groups on.

## 5. Icons

- [x] 5.1 Add `search`, `repeat`, `volume-2`, `list-music` and `chevron-down` to `SPRITE_ICONS` in `tools/icons/extract.py`, sourced from the sprite's `search_xs`, `repeat_xs`, `volume_xs`, `playQueue_xs` and `arrowDown_xs` symbols; verify `python3 tools/icons/extract.py` runs clean and writes five new files. **Amended:** `home_m` draws a music note and `artist_xxs` draws a microphone, so neither reads as the glyph the design names; `house` and `user` moved to task 5.2 under the rule the design already states for a sprite symbol that reads wrong.
- [x] 5.2 Hand-author `audio-lines`, `audio-waveform`, `sun-moon`, `house` and `user` in `INLINE_ICONS` as filled paths, since the alpha mask discards strokes; verify `python3 tools/icons/extract.py` writes all five and `grep -L "stroke" packages/ui/assets/icons/{audio-lines,audio-waveform,sun-moon,house,user}.svg` lists all five
- [x] 5.3 Rename the outputs the design renames — `previous`→`skip-back`, `next`→`skip-forward` in `SPRITE_ICONS`, `logout`→`log-out` and `appearance`→`sun-moon` in `INLINE_ICONS` — and delete the old files; verify `ls packages/ui/assets/icons | grep -cE "^(previous|next|logout|appearance)\.svg$"` returns 0
- [x] 5.4 Remove `BackwardStep` and `ForwardStep` from `GRAVITY_ICONS` and delete `backward-step.svg` and `forward-step.svg`, which no `AppIcon` variant reaches; verify `ls packages/ui/assets/icons | grep -cE "^(backward-step|forward-step)\.svg$"` returns 0
- [x] 5.5 Add the nine new `AppIcon` variants — `Search`, `House`, `Repeat`, `Volume2`, `ListMusic`, `ChevronDown`, `User`, `AudioLines`, `AudioWaveform` — and rename `Previous`→`SkipBack`, `Next`→`SkipForward`, `Logout`→`LogOut`, `Appearance`→`SunMoon`, giving 24 variants; verify `cargo check -p ui`
- [x] 5.6 Re-point the renamed variants at their call sites in `player_view.rs` and `account_menu.rs`; verify `cargo check --workspace`
- [x] 5.7 Keep `AppIcon::Play` and `AppIcon::Pause`, which the design uses in §4.1, §5 and §8, and keep `MusicLogo`, `MusicNote`, `Check`, `ArrowRight`, `PlayFilled` and `PauseFilled`, which are still referenced today; verify `cargo clippy --workspace` reports no dead variant
- [x] 5.8 Extend `every_icon_resolves_to_an_embedded_file` to list all 24 variants; verify `cargo test -p ui`
- [x] 5.9 Confirm one file per glyph and no orphan file; verify `ls packages/ui/assets/icons | wc -l` returns 24, matching the `AppIcon` variant count
- [x] 5.10 Run `cargo run -p desktop` and confirm every glyph in the rail, the account popover and the player bar paints, since an `svg` with no `text_color` on itself paints nothing at all

## 6. Appearance stub

- [x] 6.1 Change the Appearance stub in `packages/desktop/src/features/account/stub_picker.rs` to list **Системная**, **Светлая** and **Тёмная**, leaving the setter unwired for `account-menu-redesign`; verify `cargo check -p desktop`
- [x] 6.2 Render the provisional note in `text_tertiary` rather than a warning colour, replacing the deleted `text_provisional`; verify `cargo check -p desktop`
- [x] 6.3 Run `cargo run -p desktop`, open the Appearance stub, and confirm it lists exactly the three Russian mode names, that choosing one changes nothing, and that the provisional note does not read as an error

## 7. Verification

- [x] 7.1 `cargo check --workspace` passes
- [x] 7.2 `cargo clippy --workspace` passes with no new warnings
- [x] 7.3 `cargo test --workspace` passes
- [x] 7.4 Confirm `packages/ui` still holds no ViewModel; verify `grep -rn "Vm\b" packages/ui/src` returns nothing
- [x] 7.5 Run `cargo run -p desktop` in each of the three modes and confirm no surface keeps a light colour while the resolved appearance is dark
- [x] 7.6 `openspec validate design-tokens-and-theme --strict` passes
