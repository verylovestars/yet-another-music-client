## Context

`packages/ui/src/theme.rs` today is 145 lines of flat `pub const` and `pub fn`, light-only. Its
header comment records the reason for its shape: the Dioxus stylesheet set `html { font-size: 14px }`,
so each `rem` token resolved to a multiple of 14 and was frozen as an absolute pixel value. That is
why the file contains `px(8.4)`, `px(5.25)`, `px(10.5)`, `px(31.5)`, `px(52.5)` and `px(16.1)`.
None of those numbers appears in `design/ym-app-design.md`. There is no `Theme` struct, no dark
palette, no runtime switch. `FONT_FAMILY` is `"Helvetica"`.

125 call sites across `packages/ui` and `packages/desktop` reference `theme::`. Eight of them
bypass the tokens entirely and type a font size inline: `px(11.5)` and `px(12.25)` in
`player_view.rs`, `px(12.)` four times in `account_menu.rs`, `px(11.5)` in `stub_picker.rs`,
`px(12.5)` in `settings.rs`.

`packages/ui/assets/icons` holds 17 files. `AppIcon` has 15 variants, so `backward-step.svg` and
`forward-step.svg` are already unreachable. The design (§10) names 18 icons; nine of them have no
file, and three more exist under a different name than the design uses.

Appearance is a visible stub. `features/account/stub_picker.rs` offers Light and Dark and applies
nothing. `views/settings.rs` has an Appearance dropdown whose setter body is empty. The archived
`guest-mode-and-auth` design justified listing only two options with a fact that this change makes
obsolete: *"`ThemeMode` has exactly two variants — `Light` and `Dark`. There is no `System`/`Auto`
variant, so a three-option Appearance picker would need us to implement 'follow system' ourselves."*
Implementing "follow system" ourselves is exactly what this change does.

### GPUI constraints that shape this design

- **`svg()` rasterises to an alpha mask.** Only the alpha channel survives; the element's own
  computed `text_color` tints it. Colour inside the file is discarded, and an `svg` with no
  `text_color` set *on itself* paints nothing — it does not inherit one. This is why a themed glyph
  needs no light and dark copy of the file, and why every icon element must set a token-derived
  colour explicitly. `tools/icons/extract.py` already rewrites `currentColor` to `#000000` for
  exactly this reason.
- **GPUI cannot resolve `<use href="sprite.svg#id">`.** Every glyph is its own file. This is the
  whole reason `extract.py` exists, and it is why nine new icons means nine new files rather than
  nine new sprite references.
- **A stroked outline rasterises badly into an alpha mask.** `extract.py`'s own comment on
  `INLINE_ICONS` records the requirement: *"GPUI needs a filled alpha mask, not a stroked outline"*.
  This rules out dropping in an icon set drawn as strokes.
- **No z-index, no `position: sticky`, no backdrop filter.** None of these shape the token layer
  directly, but they shape what a token can be asked to do: there is no translucent-blur surface, so
  depth in this design comes only from flat fills, hairlines and shadow. `border-hairline`,
  `divider` and `surface-raise` carry that whole job, which is why they are three separate tokens
  rather than one "border" token.
- **A notify re-renders the window's view tree, not only the entity that changed.** The design
  states the consequence as user-visible copy in Settings: `"GPUI перерисовывает окно целиком при
  смене"`. A theme switch is one full repaint. There is nothing to invalidate selectively and
  nothing to animate across.
- **Globals are not auto-tracked.** A view that reads a `Global` in `render` does not re-render when
  that global mutates. An entity read in `render` does. This forces the shape of the theme's
  plumbing.
- **`render` must not mutate observable state or request a redraw.** A redraw requested during the
  draw phase is silently discarded, so the theme may never be resolved lazily inside `render`.

## Goals / Non-Goals

**Goals:**

- One named token for every value the design names, addressable by that name, in both themes.
- A theme that changes at runtime through a named command, and follows the system while the app runs.
- Whole-pixel numeric tokens taken from the design, with no fractional-pixel token left anywhere.
- Inter as the single family, bundled and loaded from the app's own assets, with a named type scale
  that leaves no reason to type a font size inline.
- Every icon the design names resolving to an embedded file, with exactly one name per glyph.
- `packages/ui` still free of ViewModels afterwards.

**Non-Goals:**

- Any screen layout. The nav rail pill, the fixed header, the player bar, the Home feed, the
  Collection list and the Settings groups belong to their own sibling changes.
- Wiring the Settings segmented control or the account-menu Appearance entry to `set_mode`. Those
  are `settings-screen` and `account-menu-redesign`. This change only defines the command they call.
- Persisting the chosen mode across restarts. There is no preferences store in the workspace, and
  the design specifies no persistence. The app starts in **Системная** every launch.
- Removing `STICKY_HEADER_HEIGHT`, `background_transparent`, `music-logo`, `music-note`, `check` or
  `arrow-right`. Each is still referenced by code a sibling change rewrites, and the change that
  removes the last reference removes the token or the file.
- Audio decode and output, unchanged as a non-goal for the whole set of eight changes.
- Localisation machinery. Copy is Russian, verbatim from the design, with no i18n layer.

## Decisions

### The token set is exactly the design's, and the four documented literals stay literals

`design/ym-app-design.md` §1 lists 21 colour tokens and then, separately, four values it calls
*"Literal colours used inline (not tokens)"*: `#FFFFFF26` (progress and volume track), `#FFFFFF1F`
(guest notice pill), `#1A1A1ACC` (the wave glyph on the hero art), and the hero-art gradient
`#FFD02B → #FFEFA8` at 135°. We mirror that split exactly: 21 tokens, and four values that stay
inline in the one change that draws them, each carrying a comment citing the design section.

*Alternative rejected — promote all four to tokens.* It reads tidier and it is wrong. A token is a
promise that a value is shared and themed. These four are used once each, in one theme, and three of
them are white-over-dark values that mean nothing on the light surfaces. Naming them would invite a
second consumer to reuse a value the designer scoped to one place.

*Alternative rejected — allow consumers to invent tokens as they go.* Rejected because two changes
would name the same hex differently and neither would be wrong. The set is closed here; a sibling
that finds a gap raises it against this spec rather than adding a local constant.

This also settles `notice_overlay()` (`#00000026`), a colour invented by the previous change: the
design gives the guest notice pill `#FFFFFF1F`. `notice_overlay` is deleted and `player_view.rs`
takes the literal.

### Themed tokens carry two values; the resolved snapshot is what consumers see

A `Tokens` struct with one field per token, and two constructors — `Tokens::light()` and
`Tokens::dark()`. Theme-independent tokens (`text-on-dark`, `text-on-dark-dim`, `accent`, `logo`,
`transparent`) get the same value in both, so a consumer never has to know which tokens are themed.

*Alternative rejected — one struct whose fields are `(light, dark)` pairs resolved at the call site.*
Every call site would then need the active appearance in hand, and every call site could get it
wrong. Resolving once, at the point the theme changes, means a consumer reads a plain colour.

*Alternative rejected — keep flat `pub fn` accessors that each branch on the active theme.* 21
functions that each look up the appearance is 21 chances to forget the lookup, and it keeps the
current file's shape, which is the thing we are trying to leave.

### The active theme is a ViewModel, reached through a global that wraps the entity

`ThemeVm` lives in `packages/desktop/src/viewmodel/theme_vm.rs`. It holds the user's `ThemeMode`
(`System` / `Light` / `Dark`), the last-known system appearance, and the resolved `Appearance`.
`ThemeMode` and `Appearance` are plain enums in `packages/desktop/src/model/theme.rs` with no `gpui`
import, so `app-state`'s "Model layer is framework-free" requirement holds.

Rooting follows the strategy the workspace already declared and `SessionVm` already uses: a GPUI
global that *wraps* the entity, so `ThemeVm::global(cx)` returns `Entity<ThemeVm>` and reading it in
`render` is still a real subscription. `app-state` requires a single rooting strategy applied
consistently; introducing a second one here would break that.

Two named commands, both of which mutate and then `cx.notify()` in the same method:

- `set_mode(ThemeMode, cx)` — the command Settings and the account menu call.
- `system_appearance_changed(WindowAppearance, cx)` — the command the window-appearance observation
  calls.

Neither takes a `Window`, because the VM stores the last-known system appearance rather than asking
the window for it. That keeps both commands callable from a headless test.

*Alternative rejected — a bare `Global` holding the mode.* Globals are not auto-tracked; nothing
would repaint. A global observation would be needed at every view that cares, which is the failure
mode `app-state` calls out by name.

*Alternative rejected — a field on `AppLayout`.* The player bar, the rail, the header and three
routes all need it, and none of them is a child of a single owner that could pass it down. It
outlives every route, so it is root-scoped by the same test `AppVm` and `SessionVm` passed.

*Alternative rejected — reuse `gpui_component::Theme` as the source of truth.* Its `ThemeMode` has
exactly two variants and its palette is the widget library's, not ours. Two palettes, one of which
cannot express **Системная**, is not a source of truth. We keep ours authoritative and *push* to
theirs — see below.

### `packages/ui` reads a resolved snapshot from the render context, never a ViewModel

`packages/ui` may not import a ViewModel (`app-state`: "The ui package stays free of ViewModels").
So `packages/ui` owns a plain `Tokens` value published as a GPUI global, with a free accessor
`theme::tokens(cx)` usable from both `Render::render` (`&mut Context<T>` derefs to `App`) and
`RenderOnce::render` (which receives `&mut App`). A widget calls `theme::tokens(cx).bg_surface` and
knows nothing about `ThemeVm`.

The global-is-not-tracked hazard is closed by an invariant, not by an observation: **the token
global is written only inside a `ThemeVm` command, which notifies in the same method.** The root
view reads `ThemeVm` in `render`, so that notify repaints the window's whole view tree, and every
widget re-reads the global on the way through. This is the same "global that wraps an entity"
reasoning `SessionVm` documents, applied one level further out — the entity drives the repaint, the
global carries the value.

The accessor is named `theme::tokens`, not `cx.theme()`, because `gpui_component::ActiveTheme`
already puts `cx.theme()` in scope and a shadowing name would make review guess which palette a call
site meant.

*Alternative rejected — pass `&Tokens` into every widget's builder API.* Explicit, and it changes
the signature of every widget and every call site for a value that is genuinely ambient. It also
makes a widget's builder chain read as configuration when it is not.

*Alternative rejected — leave widgets on hard-coded colours and theme only `packages/desktop`.*
Rejected outright: `navbar.rs`, `avatar.rs`, `icon_button.rs` and `page.rs` draw a large part of the
dark screen.

### **Системная** resolves from `Window::appearance()` and is re-resolved on every change

GPUI exposes the window's OS appearance as `WindowAppearance` with four variants — `Light`,
`VibrantLight`, `Dark`, `VibrantDark` — and offers `observe_window_appearance` both on `Window` and
on `Context<T>`. `VibrantLight` maps to Light and `VibrantDark` to Dark; the vibrancy variants
describe a translucent material we do not use, and mapping them anywhere else would leave the app
light-themed on a dark system.

`AppLayout` registers `cx.observe_window_appearance(window, ..)` in its constructor, which already
receives a `Window`, retains the returned `Subscription` in a named field, and forwards each change
to `ThemeVm::system_appearance_changed`. A view registering an observation and forwarding intent to
a command is the shape `app-state` prescribes; the view itself derives nothing.

The observation runs whatever the mode is, so the VM always holds a current system appearance and a
later switch to **Системная** resolves correctly with no window in hand.

The design's note — `"GPUI перерисовывает окно целиком при смене"` — is user-visible copy in the
Settings row (§6) and it is also the redraw contract. A mode change is one notify, one full repaint
of the window's view tree, no transition and no partial invalidation. `app-state` already forbids
contorting the architecture for redraw granularity, so there is nothing further to build here. It
also means the switch must be cheap enough to be invisible: resolving the palette is a struct
construction, not a per-element lookup.

*Alternative rejected — poll the system appearance on a timer.* An observation exists and fires.

*Alternative rejected — read `window.appearance()` inside `render` and resolve lazily.* `render` may
not mutate observable state, and a lazily-resolved palette would either mutate or recompute on every
frame.

### Our theme pushes to `gpui_component::Theme` rather than reading from it

The widget library's components read `cx.theme()`. If we switch our palette and not theirs, any
gpui-component surface in the app stays light on a dark screen. So both `ThemeVm` commands, after
resolving, call `gpui_component::Theme::change(mode, None, cx)` with the two-variant `ThemeMode`
that matches the resolved appearance. Verified present in gpui-component 0.5.1 as
`Theme::change(mode: impl Into<ThemeMode>, window: Option<&mut Window>, cx: &mut App)` — the window
is optional, which is what lets the command stay window-free.

Direction matters: ours is the source of truth and theirs is a follower. The reverse would cap us at
two modes.

### Whole-pixel numeric tokens, and re-pointing is a decision per call site

The design gives `radius-s 6`, `radius-m 8`, `radius-l 12`, `radius-xl 14` and `space-xs 7`,
`space-s 10`, `space-m 14`, `space-l 21`, `space-xl 28`. Three of the current constants already
match (`SPACE_XS` 7, `SPACE_L` 21, `RADIUS_XL` 14). The rest change value, and `SPACE_XXS`,
`SPACE_XXL` and `RADIUS_XS` have no counterpart at all.

The names are reused rather than freshly invented, so `SPACE_M` changes from `px(10.5)` to `px(14.)`
and `RADIUS_S` from `px(5.25)` to `px(6.)`. That means re-pointing is not a rename: a call site that
keeps its token silently moves. Every current consumer is therefore visited and re-decided against
the design, and the ones with no design answer yet — surfaces a sibling change rewrites — take the
nearest token and are recorded in `tasks.md` as such. `SPACE_XXS` and `RADIUS_XS` collapse into
`SPACE_XS` and `RADIUS_S`.

*Alternative rejected — add the new tokens under new names and leave the old ones in place.* It
would compile with no visual change at all, and it would leave two spacing vocabularies in one file
for seven sibling changes to choose between. The instruction that no fractional-px token survives is
the whole point.

The four layout constants the design confirms stay unchanged: `NAVBAR_WIDTH` 72 (§2), 
`NAVBAR_TOP_INSET` 42 (§2, macOS traffic lights), `PLAYER_BAR_HEIGHT` 70 (§2, §8), and
`NAV_ICON_SIZE` 21 (§2, rail icon 21×21). `AVATAR_SIZE` becomes 32 (§2) and `COVER_SIZE` 52 (§8).
`ICON_SIZE` (35) and `ICON_SIZE_XXS` (17.5) are deleted: the design sizes every glyph at its use
site (13, 14, 15, 16, 17, 18, 21, 28, 52), so a generic icon size token would be a wrong answer
everywhere.

### Inter ships as four static weights, not a variable font

The design sets everything in Inter and the designer's note (§9) gives the reason: *"Inter is closer
to YS Text in proportion and width."* The scale needs 400, 500, 600 and 700. We bundle four static
files under `packages/ui/assets/fonts`, embed them by adding `#[include = "fonts/*"]` to the existing
`RustEmbed` derive, and register them at startup with `cx.text_system().add_fonts(..)` fed from
`Assets.load(..)`.

*Alternative rejected — one variable font file.* Smaller, and weight instancing is resolved by three
different platform text systems (CoreText, fontconfig, DirectWrite). Four static files have one
behaviour everywhere. Size is not a constraint for a desktop binary that already embeds images.

*Alternative rejected — rely on a system-installed Inter.* Inter is not installed by default on any
of the three platforms, and GPUI falls back silently. The app would ship looking correct only on the
developer's machine.

**The fallback must be loud.** `add_fonts` returns a `Result` and GPUI's fallback for a missing
family is silent substitution. The result is checked at startup and a failure is surfaced rather
than discarded, because "the fonts did not load" and "the design is wrong" are indistinguishable on
screen otherwise.

Inter is SIL Open Font License 1.1. The licence file ships in the same directory as the fonts.

### The type scale covers nine entries, not the seven the design tabulates

The design's typography table (§1) lists seven rows, but the screens use more combinations than the
table's rows imply: §5 has an idle Collection tab at 13/normal, §6 has a selected segmented label at
12/600 and a "Выйти" button at 13/normal, §7 has menu items at 13/normal, and §1's last row gives
avatar initials at 12/600 and 13/600 with line-height 1. A scale that omits those forces the sibling
changes to type a size inline, which is the habit this change exists to end. The scale therefore
carries: 26/700, 18/700, 15/700, 13/600, 13/500, 13/normal, 12/600, 12/normal, 11/normal, plus the
two initials entries at line-height 1.

Line-heights are single values. The design records three of them as ranges (13 at 1.3–1.35, 12 at
1.2–1.35, 11 at 1.2–1.3); each scale entry pins one value from inside its stated range. See
Open Questions.

### Icon names follow the design; a glyph gets exactly one name

The design names 18 icons (§10). Reconciled against the 17 files on disk:

| design name | resolution |
| --- | --- |
| `search`, `house`, `repeat`, `volume-2`, `list-music`, `chevron-down`, `user` | new file, extracted from `tools/icons/sprite.svg` |
| `audio-lines`, `audio-waveform` | new file, hand-authored in `INLINE_ICONS` |
| `sun-moon` | replaces `appearance` — same slot in the menu, redrawn to match the name |
| `skip-back`, `skip-forward` | rename of `previous`, `next` |
| `log-out` | rename of `logout` |
| `heart`, `play`, `pause`, `globe`, `settings` | already correct, unchanged |

**Rename, do not alias.** A variant that resolves to two paths, or two files with identical bytes,
means the resolution test passes while one of the two names quietly rots. The old names are deleted
in the same commit and the three `AppIcon` variants are renamed (`Previous` → `SkipBack`,
`Next` → `SkipForward`, `Logout` → `LogOut`, `Appearance` → `SunMoon`), which makes the compiler
find every call site.

**Correction to the design brief.** §9 says *"The gravity-ui sprite already carries equivalents"*.
`tools/icons/gravity_ui.rs` holds six constants — `BackwardStep`, `ForwardStep`, `Heart`,
`MusicNote`, `Pause`, `Play` — and no equivalent for any of the nine. The Yandex sprite,
`tools/icons/sprite.svg`, does: it carries 220 symbols including `search_xs`, `home_m`, `repeat_xs`,
`volume_xs`, `playQueue_xs`, `arrowDown_xs` and `artist_xxs`, which are the candidate sources for
seven of the nine. `sun-moon`, `audio-lines` and `audio-waveform` have no sprite equivalent and are
hand-authored, joining `globe` and the retired `appearance` in `INLINE_ICONS`.

**`volume` versus `volume-2`.** §9 writes `volume`; §8 and §10 write `volume-2`. The two places that
describe the actual usage agree on `volume-2`, so that is the file stem.

**`audio-waveform` is not `music-logo`.** `music-logo` is the Yandex brand mark, extracted from the
sprite's `musicLogo` symbol. The design's rail logo (§2) is a generic `audio-waveform` glyph tinted
with the `logo` token. They are different marks, so `audio-waveform` is a new file rather than a
rename, and `music-logo` stays until `app-shell-redesign` rewrites `navbar.rs`.

**Removal rule.** This change deletes only what is dead *now*: `backward-step.svg` and
`forward-step.svg`, which no `AppIcon` variant references, together with their `GRAVITY_ICONS`
entries. `music-logo`, `music-note`, `check` and `arrow-right` are all still referenced today and go
dead only when a sibling change rewrites their call site; that change removes them. `AppIcon::Play`
and `AppIcon::Pause` are unused today but the design uses both glyphs — the hero play pill (§4.1),
the Collection play-all pill (§5) and the player transport (§8) — so they stay and become used.
`PlayFilled`/`PauseFilled` are the opposite case: used today, unused by the design, and removed by
`player-bar-redesign` rather than here.

### A themed glyph is one file; the token decides the colour

Because `svg()` keeps only the alpha channel and tints it with the element's own `text_color`, an
icon needs no light and dark variant. `sun-moon` in the dark theme is the same bytes as in the
light theme, drawn at `text-secondary`, which resolves to `#666666` light and `#9C978E` dark.

The corollary is a rule the sibling changes have to keep: an icon element must set its own
`text_color` from a token. An `svg` with no `text_color` paints nothing at all — a silent failure
that no test in this workspace can see, because the resolution test proves the *file* exists, not
that a glyph was painted.

## Risks / Trade-offs

- **Re-pointing shifts spacing on surfaces this change is not redesigning.** `SPACE_XXS` doubles to
  `SPACE_XS`, `SPACE_M` grows from 10.5 to 14, `RADIUS_L` from 10.5 to 12. The account menu, the
  stub picker, the Settings dropdown and the player notice all move by a few pixels before their
  sibling change rewrites them. Accepted: the alternative is keeping a second, fractional spacing
  vocabulary alive across seven changes.
- **The dark palette is unexercised until a screen is redesigned.** Every token gets a dark value
  here, but the only way to see it is to switch the theme on the current, pre-redesign screens.
  Mitigated by making the switch itself verifiable in this change — run the app, switch modes,
  confirm every surface changes and nothing keeps a light hard-coded colour.
- **Inter's weight resolution can collapse.** Some Inter builds report family names per weight, in
  which case the platform may resolve 500 and 600 back to 400. Mitigated by a named manual check
  that renders all four weights adjacent and confirms four distinct strokes, rather than assuming
  `FontWeight` works.
- **A sprite symbol may not read as the design's glyph.** `artist_xxs` for `user` and `playQueue_xs`
  for `list-music` are close matches, not the same drawings. If one reads wrong at 16px it moves to
  `INLINE_ICONS`. This is a per-icon judgement made when the file is generated, not a design risk.
- **The token global can be written from outside a command.** Nothing in the type system prevents
  it, and doing so would change colours with no repaint — a silent failure. Mitigated by keeping the
  setter's visibility as narrow as the crate boundary allows and by a grep assertion in `tasks.md`
  that the setter has exactly one call site.
- **The mode is not persisted.** A user who picks **Тёмная** is back on **Системная** after a
  restart. Accepted for this change; the first change to add a preferences store owns it.
- **The design brief and the repo disagree about where the new icons come from.** Recorded above and
  resolved in favour of the repo. If the sprite candidates prove unusable, the fallback is
  hand-authoring, which is a known path — five icons already take it.

## Open Questions

- Three line-heights are ranges in the design (13 at 1.3–1.35, 12 at 1.2–1.35, 11 at 1.2–1.3). Each
  scale entry pins one value from inside its range, but the per-instance value in `ym-app-design.pen`
  was not re-extracted. If a sibling change finds text sitting wrong against a fixed-height row, the
  answer is in the `.pen` file, not in a nudge at the call site.
- Does `vibe_xxs` in the sprite read as the design's `audio-lines`? It is the Yandex "Моя волна"
  wave mark and it is the obvious candidate, but the design draws `audio-lines` at 52×52 on the hero
  art, which is far larger than the sprite symbol was drawn for.
- `hero-a`/`hero-b` and `chip-surface` are consumed only by `home-feed`, and `toggle-off` only by
  `settings-screen`. They are defined here on the design's authority and stay unused until then.
  Should an unused-token check exist, or is the design's word enough? Currently: the design's word.
- The design gives `text-on-dark` and `text-on-dark-dim` one value for both themes, which is right
  for the player bar because it is dark in both. Nothing yet confirms those two hold contrast on the
  dark player background `#0F0E0D` as well as they do on `#1F1D1A`.
