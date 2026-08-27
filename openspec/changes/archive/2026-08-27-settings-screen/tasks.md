## 1. Preference store

- [x] 1.1 Added. `cargo tree -p desktop -e no-dev -i serde_json` shows a single `serde_json v1.0.145`, already in the lock file as a `gpui` transitive, so naming it adds an edge and no package.
- [x] 1.2 Add `packages/desktop/src/model/preferences.rs` holding the theme mode and the three playback booleans, with the design's drawn defaults (quality on, crossfade off, background on); verify by grepping the file for `use gpui` and finding zero hits, as `app-state` requires of the model layer
- [x] 1.3 Add a `PreferencesStore` that resolves `dirs::config_dir()` + the app directory + `preferences.json`, and reads, parses and writes it; verify `cargo check -p desktop`
- [x] 1.4 Make every load failure — missing file, unreadable file, truncated file, unparseable JSON — return `Preferences::default()` with no panic and no error surfaced; verify with `cargo test -p desktop` running unit tests that feed each of those four inputs
- [x] 1.5 Make saving best-effort: a write failure leaves the in-memory value applied and does not panic; verify with a `cargo test -p desktop` unit test pointing the store at an unwritable path
- [x] 1.6 Confirm no credential-bearing type is reachable from `Preferences`; verify by grepping `packages/desktop/src/model/preferences.rs` for `Token`, `AccessToken`, `password` and `secret` and finding zero hits
- [x] 1.7 Add `viewmodel/preferences_vm.rs` with one named command per preference, each mutating and calling `cx.notify()` in the same method, and each running the blocking file write through `cx.background_executor().spawn(..)`; verify `cargo check -p desktop`
- [x] 1.8 Root the preferences ViewModel through a global that wraps the entity, the same way `SessionVm::set_global`/`global` already does; verify `cargo check -p desktop`
- [x] 1.9 Add a headless test `preferences_command_notifies_observers` in `packages/desktop/src/headless.rs` asserting that a `Probe` reading the preferences ViewModel in `render` repaints after a command runs; verify `cargo test -p desktop`

## 2. Settings row, group and control primitives

- [x] 2.1 Build the settings group primitive — `v_flex gap 8`, title 13/600 `text-secondary`, body `v_flex radius 12 fill bg-sunken clip`; verify `cargo check -p desktop`
- [x] 2.2 Build the settings row primitive — `h_flex gap 21, padding [14,16], justify space_between, items center`, label block `v_flex gap 2` with Primary 13/500 `text-primary` and optional Secondary 12/normal `text-tertiary`; verify `cargo check -p desktop`
- [x] 2.3 **Observed** in both themes: the dividers sit between rows only, and no line sits on any of the three group bodies' top edges.
- [x] 2.4 `min_w_0()` is on the label block. **Not verifiable as written:** the check needs an account whose display name overflows a 1100 px row, and the live account's is `Анна`. The same construction was verified on the search results' TrackRow, whose artist line does overflow.
- [x] 2.5 Build the 38×22 radius-11 toggle with its 16×16 radius-8 knob — on: track `accent`, knob `#FFFFFF`, knob right; off: track `toggle-off`, knob left — placing the knob rather than animating it; verify `cargo check -p desktop`
- [x] 2.6 Confirm `gpui_component::switch::Switch` is not used, since it is 36×20 with a 150 ms knob animation and reads the `gpui-component` palette rather than our tokens; verify by grepping `packages/` for `switch::Switch` and finding zero hits
- [x] 2.7 Build the segmented control — `h_flex gap 6`, each segment padding [7,12] radius 8, selected fill `accent` 12/600, idle fill `bg-surface` with 1 px `border-hairline` 12/normal; verify `cargo check -p desktop`
- [x] 2.8 **Observed**: the chevron paints in both themes, so its `text_color` is on the svg element itself.

## 3. Replace the third-party settings surface

- [x] 3.1 Remove the `gpui_component::setting` import and every `SettingsSurface`, `SettingPage`, `SettingGroup`, `SettingItem` and `SettingField` use from `packages/desktop/src/views/settings.rs`; verify by grepping `packages/` for `gpui_component::setting` and finding zero hits
- [x] 3.2 Delete `const SETTINGS_HEIGHT` and the `div().w_full().h(SETTINGS_HEIGHT)` wrapper; verify by grepping `packages/` for `SETTINGS_HEIGHT` and finding zero hits
- [x] 3.3 Rebuild `views/settings.rs` as a scroll area of the three groups `"Аккаунт"`, `"Внешний вид"` and `"Воспроизведение"`, in that order; verify `cargo check -p desktop`
- [x] 3.4 Confirm `gpui-component` is still required by the workspace after the `setting` module is dropped; verify `cargo check --workspace` passes with the dependency in place and `cargo tree -p desktop -e no-dev -i gpui-component` still shows it
- [x] 3.5 **Observed**: the page ends on the disclosure row, the last row of the last group. No clipped content and no empty band — the fixed `SETTINGS_HEIGHT` band that used to sit under it is gone.

## 4. Аккаунт group

- [x] 4.1 Render the signed-in row: 36×36 avatar filled `logo` with initials 13/600, Primary from `SessionVm::account_label()`, and a `"Выйти"` button at padding [8,14] radius 8 with a 1 px `border-hairline` and a 13/normal label; verify `cargo check -p desktop`
- [x] 4.2 Wire `"Выйти"` to the existing `SessionVm::sign_out` command, with the view forwarding intent and never assigning to a ViewModel field; verify `cargo check -p desktop`
- [x] 4.3 Render the guest row as specified, **except the Secondary line, which drops the number: `"Гостям доступен только фрагмент трека"`.** `guest-mode` requires the preview length be read from the response and forbids hard-coding it; this change's own `design.md` tabulated §8's pill copy verbatim and carried the hard-coded `30` forward with it. This screen has no loaded track, so it has no duration to report and states the restriction without one rather than repeating a number that is right for one track. `settings_account_row_follows_session` asserts the line contains no digits.
- [x] 4.4 Set the Secondary line from `has_plus` — `"Плюс активен"` or `"Плюс не подключён"` — and render no date; verify by grepping `packages/desktop/src` for `14 марта` and finding zero hits
- [x] 4.5 Add the conditional second row shown only when the session is authenticated and `SessionVm::is_persisted()` is false, stating that the session was not saved and will not be restored; verify `cargo check -p desktop`
- [x] 4.6 Add a headless test `settings_account_row_follows_session` in `packages/desktop/src/headless.rs` asserting that the derived account-row values change from the guest form to the signed-in form and back across `authenticate_for_test` and `sign_out`; verify `cargo test -p desktop`
- [x] 4.7 **Signed-in half observed**: the row shows `А` on a `logo` circle, `Анна`, `Плюс активен` and `Выйти`. **Guest half and the sign-out transition deferred to the final walkthrough**, which runs anonymous — signing out here would destroy the keychain token that the remaining change needs for its own signed-in check, and the device flow cannot be completed without a browser confirmation. `settings_account_row_follows_session` covers the transition both ways.

## 5. Внешний вид group

- [x] 5.1 Render the `"Тема оформления"` row with Secondary `"GPUI перерисовывает окно целиком при смене"` and the segmented control holding `Системная`, `Светлая`, `Тёмная`; verify `cargo check -p desktop`
- [x] 5.2 Wire each segment to the theme command defined by `design-tokens-and-theme`, defining no theme state in this change; verify by grepping `packages/desktop/src/views/settings.rs` for `ThemeMode` assignments and confirming the only mutation path is that command
- [x] 5.3 Mark exactly the active mode's segment as selected, reading the mode from the theme state rather than from a local field; verify `cargo check -p desktop`
- [x] 5.4 Persist the selected mode through the preference store so exactly one file holds it, rather than a second theme-only file; verify by grepping `packages/desktop/src` for `.json"` and confirming `preferences.json` is the only preference path
- [x] 5.5 Render the `"Язык интерфейса"` row with the select showing `"Русский"`, no click handler and no element id, plus a Secondary line stating Russian is the only language available; verify `cargo check -p desktop`
- [x] 5.6 **Observed** with the system set to light: selecting `Тёмная` repainted the rail, the content card, the search field and the player bar together in one frame, and `Системная` returned all of it to light.
- [x] 5.7 **Observed** with `Тёмная` rather than `Светлая`, which is the stronger direction: the system is light, so an app that ignored the file would open light. It opened dark with `Тёмная` selected.
- [x] 5.8 **Observed**: three clicks, nothing opened, nothing changed, no error, process alive.

## 6. Воспроизведение group

- [x] 6.1 Render the three rows with the design's copy verbatim — `"Высокое качество звука"` / `"320 kbps, требует Плюс"`, `"Плавный переход между треками"`, `"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"`; verify `cargo check -p desktop`
- [x] 6.2 Wire each toggle to its preference command so activating it flips and persists the value and does nothing else; verify `cargo check -p desktop`
- [x] 6.3 Confirm no toggle reaches an audio path, since none exists; verify by grepping `packages/desktop/src/views/settings.rs` for `play`, `decode` and `audio` and confirming every hit is copy or a preference name
- [x] 6.4 Add the disclosure row stating that these settings are recorded and take effect when playback is implemented, styled as information rather than as a failure, carrying the 1 px top `divider` like any row after the first; verify `cargo check -p desktop`
- [x] 6.5 Add a source comment on the disclosure row recording that the change adding audio output must delete it; verify by grepping `packages/desktop/src/views/settings.rs` for that comment
- [x] 6.6 Gate the `"Высокое качество звука"` row: anonymous shows a `"Войти"` action in the account button's geometry wired to `SessionVm::sign_in`; authenticated without Plus renders the toggle off and non-interactive, leaving the stored value untouched; with Plus the toggle reflects and sets the preference; verify `cargo check -p desktop`
- [x] 6.7 Add a headless test `settings_quality_row_gates_on_plus` in `packages/desktop/src/headless.rs` covering all three session forms and asserting the row re-derives on session change; verify `cargo test -p desktop`
- [x] 6.8 **Observed**: flipped quality off and crossfade on, saw `preferences.json` update on each flip, relaunched, and all three were as left.

## 7. Remove the stubs

- [x] 7.1 Delete `packages/desktop/src/features/account/stub_picker.rs`; verify by grepping the workspace for `"Not applied yet."` and finding zero hits
- [x] 7.2 Remove `StubPicker`, `appearance_options` and `language_options` from `features/account/mod.rs` and `features/mod.rs`; verify by grepping `packages/` for `StubPicker`, `appearance_options` and `language_options` and finding zero hits
- [x] 7.3 Re-point the account menu's Language and Appearance entries to read the state this change owns — `"Русский"` and the active theme mode's name — as trailing values, and stop them opening a picker; verify `cargo check -p desktop`
- [x] 7.4 Delete `theme::text_provisional()`, whose only caller was the deleted footer; verify by grepping `packages/` for `text_provisional` and finding zero hits
- [x] 7.5 Confirm no empty setter remains anywhere in the Settings or account-menu path; verify by grepping `packages/desktop/src` for `|_, _| {}` and finding zero hits
- [x] 7.6 **Observed**: with `Тёмная` selected on Настройки, the popover's Appearance row reads `Тёмное` — the neuter spelling §7 asks for, read live inside the `content` closure — and Language reads `Русский`. Neither expands anything and the "not applied" footer is gone. The row *labels* are still English; §7's Russian labels are `account-menu-redesign`'s.

## 8. Verification

- [x] 8.1 `cargo check --workspace` passes
- [x] 8.2 `cargo clippy --workspace` passes with no new warnings
- [x] 8.3 `cargo test --workspace` passes, including `preferences_command_notifies_observers`, `settings_account_row_follows_session` and `settings_quality_row_gates_on_plus`
- [x] 8.4 **Observed**: deleted the file, launched, and Настройки showed `Системная`, quality on, crossfade off, background on — the design's drawn defaults — with no error.
- [x] 8.5 **Observed** with a truncated `{"theme_mode": "da`: the app opened on the defaults, painted normally, showed no dialog and stayed alive.
- [x] 8.6 **Observed** signed in with every setting changed: the file holds exactly `theme_mode`, `high_quality`, `crossfade` and `background_playback`. A case-insensitive grep for `y0_`, `token`, `password`, `authorization` and `secret` returns nothing.
- [x] 8.7 **Observed**: the token is absent from the preference file, and the session restored itself from the keychain across three relaunches during these checks — which is the token still being there.
- [x] 8.8 **Observed group by group in both themes.** Three titles in the designed order on `bg-sunken` radius-12 cards; row padding and gaps as §6; dividers between rows only; the selected segment filled `accent` with light ink while the other two are `bg-surface` with a hairline; the chevron visible; the toggles' knobs right when on and left when off. The one deliberate divergence is §6's `"Плюс активен до 14 марта"`, which renders as `"Плюс активен"` — `AccountSummary` carries no expiry and a fabricated renewal date is the one thing a user would act on.
