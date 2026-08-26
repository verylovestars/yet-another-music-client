## Why

`packages/ui/src/theme.rs` is a flat list of light-only constants ported from a stylesheet
that set `html { font-size: 14px }`. Every `rem` was resolved at 14px, so the file is full of
values no designer ever chose: `SPACE_S = px(8.4)`, `RADIUS_S = px(5.25)`, `RADIUS_L = px(10.5)`,
`AVATAR_SIZE = px(31.5)`, `COVER_SIZE = px(52.5)`, `FONT_SIZE_HEADLINE_S = px(16.1)`. There is no
`Theme` struct, no dark palette, and no way to change appearance at runtime — the Appearance
picker in Settings and in the account menu is a stub whose setter is empty.

The new design (`design/ym-app-design.md` §1) specifies a complete token set with a light **and**
a dark value for every themed colour, whole-pixel radii (6/8/12/14) and spacing (7/10/14/21/28),
a single type family (Inter, replacing Helvetica) with a named scale, and eighteen named icons of
which nine do not exist as files. Seven of the eight design changes that follow this one consume
these tokens. None of them can start against a palette that has one theme, fractional pixels,
missing glyphs and font sizes typed inline as `px(12.25)`.

This change lays that foundation and nothing else. It changes no screen layout.

## What Changes

- Replace the flat light-only palette with the design's full colour token set, carrying a light
  and a dark value for every themed token and one value for the theme-independent ones
  (`text-on-dark`, `text-on-dark-dim`, `accent`, `logo`, `transparent`).
- Add a runtime theme with three user-facing modes — **Системная**, **Светлая**, **Тёмная** —
  each resolving to one of two appearances. **Системная** follows the operating system, including
  when the system appearance changes while the app is running.
- Root the active theme in a `ThemeVm` ViewModel reached through a global that wraps the entity,
  the rooting strategy `app-state` already declares and `SessionVm` already uses. Mode changes go
  through a named command that notifies. `packages/ui` gains no ViewModel: widgets read a resolved
  token snapshot from the render context.
- Replace the rem-derived fractional numeric constants with the design's whole-pixel
  `radius-s/m/l/xl` = 6/8/12/14 and `space-xs/s/m/l/xl` = 7/10/14/21/28. Every existing consumer of
  `SPACE_XXS`, `SPACE_S`, `SPACE_M`, `SPACE_XL`, `SPACE_XXL`, `RADIUS_XS`, `RADIUS_S`, `RADIUS_L`,
  `ICON_SIZE`, `ICON_SIZE_XXS`, `AVATAR_SIZE`, `COVER_SIZE` and the `FONT_SIZE_*` family is
  re-pointed. No fractional-pixel token survives.
- Bundle Inter under `packages/ui/assets/fonts`, embed it through the existing `AssetSource`, and
  load it at startup. `FONT_FAMILY` becomes `"Inter"`.
- Add a named type scale covering 26/700, 18/700, 15/700, 13/600, 13/500, 13/normal, 12/600,
  12/normal and 11/normal with the design's line-heights. Every ad-hoc `text_size(px(..))` in the
  workspace — `px(11.5)`, `px(12.)`, `px(12.25)`, `px(12.5)` — is replaced by a scale entry.
- Add nine files for glyphs the design names and nothing provides — `search`, `house`, `repeat`,
  `volume-2`, `list-music`, `chevron-down`, `user`, `audio-lines`, `audio-waveform`. Rename the four
  files whose glyph the design keeps under a different name: `previous` → `skip-back`,
  `next` → `skip-forward`, `logout` → `log-out`, `appearance` → `sun-moon`. Each flows through
  `tools/icons/extract.py`, gains an `AppIcon` variant, and is covered by
  `every_icon_resolves_to_an_embedded_file`, taking the set to 24 files and 24 variants.
- Delete the two files no `AppIcon` variant references today, `backward-step` and `forward-step`.
- Change the Appearance stub's option list from Light/Dark to the three Russian mode names this
  change makes real. The stub stays unwired — `account-menu-redesign` and `settings-screen` wire it.

## Capabilities

### New Capabilities

- `design-system`: the token vocabulary, the theme modes and their resolution, the type scale and
  its bundled family, and the icon inventory. Owns the answer to "what value should this be" for
  every other change.

### Modified Capabilities

- `account-menu`: the requirement *"Language and Appearance are stubs in this change"* is rewritten.
  Appearance is still not wired to the theme here, but the reason it listed only Light and Dark —
  that no follow-the-system mode existed — stops being true the moment this change lands. The
  rewritten requirement pins the stub to the three modes the theme system actually offers, keeps
  Language a stub with no further constraint, and keeps the provisional indication that must not
  read as a failure. The complete rewritten requirement is in
  `specs/account-menu/spec.md` under `## MODIFIED Requirements`.

## Impact

**Packages touched:** `packages/ui`, `packages/desktop`, `tools/icons`.

- `packages/ui` — `theme.rs` is rewritten: a `Tokens` struct with a light and a dark constructor,
  a resolved-token accessor, the numeric tokens, the type scale, and `FONT_FAMILY = "Inter"`.
  `assets.rs` gains `#[include = "fonts/*"]`. `icon.rs` gains ten variants and three renames.
  `avatar.rs`, `navbar.rs`, `icon_button.rs` and `page.rs` are re-pointed off the deleted constants.
  New asset directory `packages/ui/assets/fonts` holding four Inter weights and the SIL OFL licence.
- `packages/desktop` — new framework-free `model::ThemeMode` and `model::Appearance`; new
  `viewmodel::ThemeVm` with the `set_mode` command; the window-appearance observation registered
  from `AppLayout`; font loading at startup; every call site re-pointed off the deleted constants
  and off the four ad-hoc `text_size(px(..))` values; the Appearance stub's option list.
- `tools/icons` — `extract.py` gains the new stems in `SPRITE_ICONS` and `INLINE_ICONS`, renames
  three outputs, and drops `BackwardStep`/`ForwardStep` from `GRAVITY_ICONS`.
- No new crate dependency. Inter ships as bundled font files under the SIL Open Font License 1.1;
  the licence file ships beside them.
- **Sibling changes depend on this one.** `app-shell-redesign`, `page-header-and-search`,
  `player-bar-redesign`, `home-feed`, `collection-library`, `settings-screen` and
  `account-menu-redesign` all consume these tokens and should land after it.
  `settings-screen` and `account-menu-redesign` call the `set_mode` command this change defines.
- **Not here:** any screen layout, the nav rail pill, the header, the player bar, and wiring the
  Settings segmented control or the account-menu Appearance entry to `set_mode`.
