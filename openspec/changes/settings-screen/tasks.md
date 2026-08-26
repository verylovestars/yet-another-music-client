## 1. Preference store

- [ ] 1.1 Add `serde` (with `derive`), `serde_json` and `dirs` to `packages/desktop/Cargo.toml`; verify `cargo check -p desktop` passes and `cargo tree -p desktop -e no-dev -i serde_json` shows a single version
- [ ] 1.2 Add `packages/desktop/src/model/preferences.rs` holding the theme mode and the three playback booleans, with the design's drawn defaults (quality on, crossfade off, background on); verify by grepping the file for `use gpui` and finding zero hits, as `app-state` requires of the model layer
- [ ] 1.3 Add a `PreferencesStore` that resolves `dirs::config_dir()` + the app directory + `preferences.json`, and reads, parses and writes it; verify `cargo check -p desktop`
- [ ] 1.4 Make every load failure — missing file, unreadable file, truncated file, unparseable JSON — return `Preferences::default()` with no panic and no error surfaced; verify with `cargo test -p desktop` running unit tests that feed each of those four inputs
- [ ] 1.5 Make saving best-effort: a write failure leaves the in-memory value applied and does not panic; verify with a `cargo test -p desktop` unit test pointing the store at an unwritable path
- [ ] 1.6 Confirm no credential-bearing type is reachable from `Preferences`; verify by grepping `packages/desktop/src/model/preferences.rs` for `Token`, `AccessToken`, `password` and `secret` and finding zero hits
- [ ] 1.7 Add `viewmodel/preferences_vm.rs` with one named command per preference, each mutating and calling `cx.notify()` in the same method, and each running the blocking file write through `cx.background_executor().spawn(..)`; verify `cargo check -p desktop`
- [ ] 1.8 Root the preferences ViewModel through a global that wraps the entity, the same way `SessionVm::set_global`/`global` already does; verify `cargo check -p desktop`
- [ ] 1.9 Add a headless test `preferences_command_notifies_observers` in `packages/desktop/src/headless.rs` asserting that a `Probe` reading the preferences ViewModel in `render` repaints after a command runs; verify `cargo test -p desktop`

## 2. Settings row, group and control primitives

- [ ] 2.1 Build the settings group primitive — `v_flex gap 8`, title 13/600 `text-secondary`, body `v_flex radius 12 fill bg-sunken clip`; verify `cargo check -p desktop`
- [ ] 2.2 Build the settings row primitive — `h_flex gap 21, padding [14,16], justify space_between, items center`, label block `v_flex gap 2` with Primary 13/500 `text-primary` and optional Secondary 12/normal `text-tertiary`; verify `cargo check -p desktop`
- [ ] 2.3 Apply the 1 px top `divider` to every row after the first and to no other row, as a border on the row rather than a separate child; verify by manual check in `cargo run -p desktop`: open Настройки and confirm no line sits on a group body's top edge
- [ ] 2.4 Add `min_w_0()` to the label block so a long Primary line truncates instead of pushing the row's control out; verify by manual check in `cargo run -p desktop` with an account whose display name overflows the row
- [ ] 2.5 Build the 38×22 radius-11 toggle with its 16×16 radius-8 knob — on: track `accent`, knob `#FFFFFF`, knob right; off: track `toggle-off`, knob left — placing the knob rather than animating it; verify `cargo check -p desktop`
- [ ] 2.6 Confirm `gpui_component::switch::Switch` is not used, since it is 36×20 with a 150 ms knob animation and reads the `gpui-component` palette rather than our tokens; verify by grepping `packages/` for `switch::Switch` and finding zero hits
- [ ] 2.7 Build the segmented control — `h_flex gap 6`, each segment padding [7,12] radius 8, selected fill `accent` 12/600, idle fill `bg-surface` with 1 px `border-hairline` 12/normal; verify `cargo check -p desktop`
- [ ] 2.8 Build the select display — `h_flex gap 8, padding [8,12], radius 8, fill bg-surface, 1 px border-hairline`, value 13/normal, `chevron-down` 14 with `text-tertiary` set on the `svg` element itself; verify `cargo check -p desktop` and a manual check in `cargo run -p desktop` that the chevron is visible rather than blank

## 3. Replace the third-party settings surface

- [ ] 3.1 Remove the `gpui_component::setting` import and every `SettingsSurface`, `SettingPage`, `SettingGroup`, `SettingItem` and `SettingField` use from `packages/desktop/src/views/settings.rs`; verify by grepping `packages/` for `gpui_component::setting` and finding zero hits
- [ ] 3.2 Delete `const SETTINGS_HEIGHT` and the `div().w_full().h(SETTINGS_HEIGHT)` wrapper; verify by grepping `packages/` for `SETTINGS_HEIGHT` and finding zero hits
- [ ] 3.3 Rebuild `views/settings.rs` as a scroll area of the three groups `"Аккаунт"`, `"Внешний вид"` and `"Воспроизведение"`, in that order; verify `cargo check -p desktop`
- [ ] 3.4 Confirm `gpui-component` is still required by the workspace after the `setting` module is dropped; verify `cargo check --workspace` passes with the dependency in place and `cargo tree -p desktop -e no-dev -i gpui-component` still shows it
- [ ] 3.5 Manual check in `cargo run -p desktop`: open Настройки, scroll to the bottom, and confirm the page ends where the last group ends — no clipped content and no empty band below it

## 4. Аккаунт group

- [ ] 4.1 Render the signed-in row: 36×36 avatar filled `logo` with initials 13/600, Primary from `SessionVm::account_label()`, and a `"Выйти"` button at padding [8,14] radius 8 with a 1 px `border-hairline` and a 13/normal label; verify `cargo check -p desktop`
- [ ] 4.2 Wire `"Выйти"` to the existing `SessionVm::sign_out` command, with the view forwarding intent and never assigning to a ViewModel field; verify `cargo check -p desktop`
- [ ] 4.3 Render the guest row: bundled `images/default-avatar.webp`, Primary `"Гость"`, Secondary `"Гостям доступно 30 секунд трека"`, and a `"Войти"` button in the same geometry wired to `SessionVm::sign_in`; verify `cargo check -p desktop`
- [ ] 4.4 Set the Secondary line from `has_plus` — `"Плюс активен"` or `"Плюс не подключён"` — and render no date; verify by grepping `packages/desktop/src` for `14 марта` and finding zero hits
- [ ] 4.5 Add the conditional second row shown only when the session is authenticated and `SessionVm::is_persisted()` is false, stating that the session was not saved and will not be restored; verify `cargo check -p desktop`
- [ ] 4.6 Add a headless test `settings_account_row_follows_session` in `packages/desktop/src/headless.rs` asserting that the derived account-row values change from the guest form to the signed-in form and back across `authenticate_for_test` and `sign_out`; verify `cargo test -p desktop`
- [ ] 4.7 Manual check in `cargo run -p desktop`: with no account, confirm the guest row and `"Войти"`; sign in, confirm the row switches to initials, the account label and `"Выйти"` without leaving Настройки; sign out and confirm it switches back

## 5. Внешний вид group

- [ ] 5.1 Render the `"Тема оформления"` row with Secondary `"GPUI перерисовывает окно целиком при смене"` and the segmented control holding `Системная`, `Светлая`, `Тёмная`; verify `cargo check -p desktop`
- [ ] 5.2 Wire each segment to the theme command defined by `design-tokens-and-theme`, defining no theme state in this change; verify by grepping `packages/desktop/src/views/settings.rs` for `ThemeMode` assignments and confirming the only mutation path is that command
- [ ] 5.3 Mark exactly the active mode's segment as selected, reading the mode from the theme state rather than from a local field; verify `cargo check -p desktop`
- [ ] 5.4 Persist the selected mode through the preference store so exactly one file holds it, rather than a second theme-only file; verify by grepping `packages/desktop/src` for `.json"` and confirming `preferences.json` is the only preference path
- [ ] 5.5 Render the `"Язык интерфейса"` row with the select showing `"Русский"`, no click handler and no element id, plus a Secondary line stating Russian is the only language available; verify `cargo check -p desktop`
- [ ] 5.6 Manual check in `cargo run -p desktop`: select `Тёмная` and confirm the whole window repaints dark including the nav rail and player bar, not just the Settings page; select `Системная` and confirm it follows the system appearance
- [ ] 5.7 Manual check in `cargo run -p desktop`: select `Светлая`, quit, relaunch, and confirm the app opens light with `Светлая` selected
- [ ] 5.8 Manual check in `cargo run -p desktop`: click the language select repeatedly and confirm nothing opens, nothing changes and no error appears

## 6. Воспроизведение group

- [ ] 6.1 Render the three rows with the design's copy verbatim — `"Высокое качество звука"` / `"320 kbps, требует Плюс"`, `"Плавный переход между треками"`, `"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"`; verify `cargo check -p desktop`
- [ ] 6.2 Wire each toggle to its preference command so activating it flips and persists the value and does nothing else; verify `cargo check -p desktop`
- [ ] 6.3 Confirm no toggle reaches an audio path, since none exists; verify by grepping `packages/desktop/src/views/settings.rs` for `play`, `decode` and `audio` and confirming every hit is copy or a preference name
- [ ] 6.4 Add the disclosure row stating that these settings are recorded and take effect when playback is implemented, styled as information rather than as a failure, carrying the 1 px top `divider` like any row after the first; verify `cargo check -p desktop`
- [ ] 6.5 Add a source comment on the disclosure row recording that the change adding audio output must delete it; verify by grepping `packages/desktop/src/views/settings.rs` for that comment
- [ ] 6.6 Gate the `"Высокое качество звука"` row: anonymous shows a `"Войти"` action in the account button's geometry wired to `SessionVm::sign_in`; authenticated without Plus renders the toggle off and non-interactive, leaving the stored value untouched; with Plus the toggle reflects and sets the preference; verify `cargo check -p desktop`
- [ ] 6.7 Add a headless test `settings_quality_row_gates_on_plus` in `packages/desktop/src/headless.rs` covering all three session forms and asserting the row re-derives on session change; verify `cargo test -p desktop`
- [ ] 6.8 Manual check in `cargo run -p desktop`: flip each of the three toggles, quit, relaunch, and confirm all three are where they were left

## 7. Remove the stubs

- [ ] 7.1 Delete `packages/desktop/src/features/account/stub_picker.rs`; verify by grepping the workspace for `"Not applied yet."` and finding zero hits
- [ ] 7.2 Remove `StubPicker`, `appearance_options` and `language_options` from `features/account/mod.rs` and `features/mod.rs`; verify by grepping `packages/` for `StubPicker`, `appearance_options` and `language_options` and finding zero hits
- [ ] 7.3 Re-point the account menu's Language and Appearance entries to read the state this change owns — `"Русский"` and the active theme mode's name — as trailing values, and stop them opening a picker; verify `cargo check -p desktop`
- [ ] 7.4 Delete `theme::text_provisional()`, whose only caller was the deleted footer; verify by grepping `packages/` for `text_provisional` and finding zero hits
- [ ] 7.5 Confirm no empty setter remains anywhere in the Settings or account-menu path; verify by grepping `packages/desktop/src` for `|_, _| {}` and finding zero hits
- [ ] 7.6 Manual check in `cargo run -p desktop`: open the account popover, confirm the Appearance entry shows the mode Settings shows and the Language entry shows `"Русский"`, and confirm neither opens a list with a "not applied" note

## 8. Verification

- [ ] 8.1 `cargo check --workspace` passes
- [ ] 8.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 8.3 `cargo test --workspace` passes, including `preferences_command_notifies_observers`, `settings_account_row_follows_session` and `settings_quality_row_gates_on_plus`
- [ ] 8.4 Delete `preferences.json`, launch the app, and confirm it opens with the default preferences, paints normally and shows no error
- [ ] 8.5 Overwrite `preferences.json` with invalid JSON, launch the app, and confirm it opens with the default preferences, does not panic and shows no dialog
- [ ] 8.6 Sign in, change every setting, then inspect `preferences.json` and confirm it contains no token, password or authorization header value
- [ ] 8.7 Confirm the OAuth token is still in the OS keychain and not in the preference file; verify by grepping the preference file for the token value and finding zero hits
- [ ] 8.8 Manual check in `cargo run -p desktop`: compare the rendered Настройки screen against `design/ym-app-design.md` §6 group by group — three group titles, the row padding and gaps, the divider placement, the segmented control's selected fill, the select's chevron, and the three toggles' on/off sides
