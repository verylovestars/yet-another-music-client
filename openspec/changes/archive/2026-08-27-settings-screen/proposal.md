## Why

Settings is the only screen in the app that is not ours. `packages/desktop/src/views/settings.rs`
hands the whole page to `gpui_component::setting::Settings`, a third-party surface with its own
sidebar, its own group chrome and its own type scale. Three consequences make it the wrong
foundation for the new design:

1. **It cannot lay itself out.** The widget sizes its sidebar and its content pane against its own
   height, and inside a scroll container that height is auto — everything below the first group
   heading collapses. The file works around this with `const SETTINGS_HEIGHT: Pixels = px(460.)`, a
   magic number that has no relationship to how much content the page holds. Add a group and the
   page either clips or leaves a gap.
2. **Nothing on it does anything.** Both pickers are declared stubs: `SettingField::dropdown` is
   given a getter that returns a hard-coded `"light"` / `"en"` and a setter that is literally
   `|_, _| {}`. `stub_picker.rs` prints `"Not applied yet."` under each list. A user who opens
   Settings today can change nothing at all.
3. **It is in English, and it offers the wrong options.** The page reads `General` / `Appearance` /
   `Theme` / `Language` / `Account`. Every string in `design/ym-app-design.md` is Russian. The
   Appearance list offers `Light` and `Dark`; the design specifies three modes — `Системная`,
   `Светлая`, `Тёмная`.

The design (§6) draws Settings as three groups of plain rows on a `bg-sunken` card — a shape we can
build out of `v_flex`, `h_flex` and the tokens `design-tokens-and-theme` provides, with no
third-party layout to fight. Rebuilding it also gives the app its first *working* preference: a
theme the user picks and the app remembers.

## What Changes

- **`gpui_component::setting` is dropped.** `SettingsSurface`, `SettingPage`, `SettingGroup`,
  `SettingItem` and `SettingField` leave `views/settings.rs`; the page becomes a scroll area of
  groups built from `v_flex`/`h_flex` and design tokens. `SETTINGS_HEIGHT` goes with them — the
  explicit height existed only to make the third-party widget lay out, and nothing that replaces it
  needs one.
- **Group and row geometry follow §6 exactly.** Each group is a `v_flex gap 8`: a title at 13/600
  `text-secondary` over a body `v_flex, radius 12, fill bg-sunken, clip`. Each row is an
  `h_flex gap 21, padding [14,16], justify space_between, items center`, and every row after the
  first in its body carries a 1 px top `divider`. Each row's label block is a `v_flex gap 2` —
  Primary 13/500 `text-primary`, optional Secondary 12/normal `text-tertiary`.
- **Group `Аккаунт`** becomes one row: a 36×36 avatar filled `logo` carrying initials at 13/600,
  the real account label as Primary, a Plus line as Secondary, and a `"Выйти"` button on the right
  (padding [8,14], radius 8, 1 px `border-hairline`, 13/normal) wired to the existing
  `SessionVm::sign_out` command. The design draws only the signed-in row, so this change specifies
  the guest variant too, and specifies what the Secondary line says given that
  `ymapi::AccountSummary` carries **no subscription-expiry field**.
- **Group `Внешний вид`** gets `"Тема оформления"` /
  `"GPUI перерисовывает окно целиком при смене"` with a three-way segmented control —
  `Системная` / `Светлая` / `Тёмная`, `h_flex gap 6`, each padding [7,12] radius 8, selected filled
  `accent` at 12/600 and idle filled `bg-surface` with a 1 px `border-hairline` at 12/normal —
  wired to the theme command `design-tokens-and-theme` defines. Selecting a mode repaints the whole
  window and the choice survives a restart. Below it, `"Язык интерфейса"` gets the designed select
  (`h_flex gap 8, padding [8,12], radius 8, fill bg-surface, 1 px border-hairline`, value 13/normal
  `"Русский"`, icon `chevron-down` 14 `text-tertiary`).
- **Group `Воспроизведение`** gets the three designed toggle rows —
  `"Высокое качество звука"` / `"320 kbps, требует Плюс"`,
  `"Плавный переход между треками"`, and `"Продолжать в фоне"` /
  `"Окно можно закрыть, воспроизведение не прервётся"` — with a hand-built 38×22 toggle (radius 11,
  knob 16 radius 8; on: track `accent`, knob `#FFFFFF`, knob right; off: track `toggle-off`, knob
  left). **There is no audio decode or output in this app**, so each toggle does exactly one honest
  thing: it records a persisted preference. The group carries an explicit disclosure row saying so,
  because two of the three secondary lines read as promises about playback that nothing can keep
  yet.
- **The high-quality row is Plus-gated**, and this change specifies what that means for an account
  without Plus and for a guest, rather than letting an ungated toggle imply an entitlement the
  account does not hold.
- **Preferences get somewhere to live.** No preference persistence exists anywhere in the workspace
  — the only thing stored across launches is the OAuth token in the OS keychain, and the keychain
  is for secrets, not settings. This change adds a plain preferences file in the platform
  configuration directory, a framework-free model type for its contents, and a ViewModel that owns
  the observable copy and the commands that mutate it. A missing or corrupt file falls back to
  defaults without crashing, and no credential is ever written to it.
- **The stubs are removed.** `features/account/stub_picker.rs` is deleted — with it go the
  `"Not applied yet."` footer, `appearance_options()`, `language_options()` and
  `theme::text_provisional()`, whose only caller is that footer. The account menu's Language and
  Appearance entries stop opening stub pickers and instead read the state this change owns, as
  trailing values (`"Русский"` and the active theme mode's name). `account-menu-redesign` owns how
  those entries look; this change owns what they read.

Out of scope, owned by siblings: the shell and the nav rail (`app-shell-redesign`), the header row
and search field including the 54 px Settings variant (`page-header-and-search`), the account
popover's layout (`account-menu-redesign`), and the player bar (`player-bar-redesign`).

## Capabilities

### New Capabilities

- `settings`: the Settings screen — its group and row vocabulary, the account group, the theme and
  language rows, the playback preference rows and their honesty constraints, and the preference
  store that everything on the screen reads and writes.

### Modified Capabilities

- `account-menu`: the requirement *"Language and Appearance are stubs in this change"* is
  contradicted the moment Appearance becomes functional. It currently requires that activating
  either entry "SHALL NOT change the application's locale or theme" and that "the UI indicates the
  setting is not yet applied". Appearance now applies immediately and permanently, and there is no
  provisional indication left to show. The requirement is restated as one that describes real
  state: Appearance reflects and sets the active theme mode; Language reports the single language
  the app ships and claims nothing more, because there is no i18n layer to claim it with.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`.

- `packages/desktop` — `views/settings.rs` is rewritten from the `gpui_component::setting` surface
  to design-token groups. `features/account/stub_picker.rs` is deleted and
  `features/account/mod.rs`, `features/mod.rs` and the `AccountMenu` call sites are updated to stop
  importing it. A framework-free `model/preferences.rs` holds the preference values and their
  defaults; a `viewmodel/preferences_vm.rs` holds the observable copy, the commands, and the load
  and save calls. New direct dependencies: `serde` (derive), `serde_json` and `dirs` — all three
  already resolve in `Cargo.lock` today, so nothing new is pulled into the build graph.
- `packages/ui` — the toggle, the segmented control and the settings row become widgets here if
  more than one screen needs them; the Settings page itself stays in `packages/desktop`. Per
  `app-state`, none of them accepts a ViewModel: they take values and report intent through
  callbacks. `theme::text_provisional()` is removed as dead once `stub_picker.rs` is gone.
- `packages/ymapi` — untouched. No endpoint is added and no field is invented. The Plus line is
  derived from `AccountSummary.has_plus`, which already exists; the design's
  `"Плюс активен до 14 марта"` is **not** rendered, because no field carries that date.
- **`gpui-component` remains a required dependency.** Only its `setting` module is dropped, and
  `views/settings.rs` is its only importer in the workspace. `Root`, `TitleBar`, `h_flex`, `v_flex`,
  `popover`, `Icon`, `ActiveTheme` and friends are used throughout `packages/ui` and
  `packages/desktop` and are unaffected.
- **Depends on `design-tokens-and-theme`** for every token named above (`bg-sunken`, `bg-surface`,
  `divider`, `border-hairline`, `accent`, `toggle-off`, `logo`, `text-primary`, `text-secondary`,
  `text-tertiary`), for the type scale entries 13/600, 13/500, 13/normal, 12/600 and 12/normal, for
  the `chevron-down` icon, and for the theme state and its command. Until that lands there is
  nothing to draw with and nothing to wire the segmented control to.
- **Depends on `app-shell-redesign`** for Settings being a nav-rail destination and for the content
  card this page renders inside, and on **`page-header-and-search`** for the header row above it.
- **Interacts with `account-menu-redesign`**: both changes touch the `account-menu` capability
  spec, and both touch the Language and Appearance entries — this change replaces what they read,
  that change replaces how they look. The two deltas must be reconciled before either is archived.
- **Overlaps `design-tokens-and-theme` on one requirement**: that change also rewrites
  *"Language and Appearance are stubs in this change"*, because it replaces the Appearance stub's
  Light/Dark option list with the three Russian mode names. It leaves the entries unwired; this
  change wires them. Whichever archives second must carry the union, not overwrite the first.
