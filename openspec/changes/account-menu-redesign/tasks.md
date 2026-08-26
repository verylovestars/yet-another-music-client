## 1. Prerequisites from sibling changes

- [ ] 1.1 Confirm `design-tokens-and-theme` has landed the tokens this popover draws with — `bg-surface`, `border-hairline`, `divider`, `hover-overlay`, `logo`, `accent`, `text-primary`, `text-secondary`, `text-tertiary` — and radius-s `6` and radius-l `12`; verify with `cargo check -p ui`
- [ ] 1.2 Confirm the `user` and `sun-moon` icons resolve to embedded files and that `globe` and `log-out` still do; verify with `cargo test -p ui every_icon_resolves_to_an_embedded_file`
- [ ] 1.3 Confirm `design-tokens-and-theme` exposes a readable theme mode with a system-follow value, and record the accessor the `"Оформление"` row will call; verify `cargo check -p desktop`
- [ ] 1.4 Confirm `app-shell-redesign` has landed the rail avatar, the framework-free initials derivation in `model/`, and the popover's placement as the last child of the root; verify with `cargo check -p desktop` and by grepping `packages/desktop/src/main.rs` for the popover being a root child rather than a `Navbar::account` child
- [ ] 1.5 Confirm `settings-screen` has landed `Route::Settings` with an **Аккаунт** group and the real language select and theme control; verify by running `cargo run -p desktop`, opening Настройки from the rail and seeing both controls

## 2. Popover chrome

- [ ] 2.1 Change `MENU_WIDTH` in `packages/desktop/src/features/account/account_menu.rs` from `px(268.)` to `px(248.)`; verify `cargo check -p desktop`
- [ ] 2.2 Give the popover content radius-l `12`, a `bg-surface` fill, a 1 px `border-hairline` and clipping to its own bounds, replacing the current `bg(theme::menu_background())` with no border; verify `cargo check -p desktop`
- [ ] 2.3 Keep `Corner::BottomLeft` and `overlay_closable(true)` so the popover's bottom-left corner meets the rail avatar and an outside click still dismisses; verify by running `cargo run -p desktop`, opening the menu and confirming it rises from the avatar and closes on an outside click
- [ ] 2.4 Give the identity column `min_w_0` so a long login shrinks instead of widening the popover; verify by running `cargo run -p desktop` signed in to an account whose login is longer than the header and confirming the popover is still 248 px wide
- [ ] 2.5 Confirm the popover is not clipped by the content card and obstructs neither the rail nor the player bar; verify by a manual check in `cargo run -p desktop` with the menu open over each of Главное, Коллекция and Настройки

## 3. Identity header

- [ ] 3.1 Add an explicit size builder to `Avatar` in `packages/ui` so the popover can request 36 while the rail keeps 32; verify `cargo check -p ui`
- [ ] 3.2 Build the header as `h_flex gap 10, padding 14` with a 36×36 `logo`-filled avatar carrying initials at 13/600, then `v_flex gap 1`; verify `cargo check -p desktop`
- [ ] 3.3 Render the name line at 13/600 `text-primary` from `AccountSummary::label()`, falling back to `"Аккаунт"` when it returns `None`; verify `cargo check -p desktop`
- [ ] 3.4 Render the login line at 11/normal `text-tertiary` only when `login` is present, non-blank and different from the name line; verify with a new headless test `the_login_line_is_omitted_when_it_duplicates_the_name` in `packages/desktop/src/headless.rs` run by `cargo test -p desktop`
- [ ] 3.5 Reuse the framework-free initials derivation from `model/` rather than adding a second one; verify by grepping `packages/desktop/src/features/account/` for any local initials computation and finding zero hits
- [ ] 3.6 Remove the `.plus(session.has_plus())` call from the avatar trigger — no Plus indicator is drawn in the popover; verify by grepping `packages/desktop/src/features/account/account_menu.rs` for `has_plus` and finding zero hits, then `cargo check -p desktop`

## 4. Menu groups and entries

- [ ] 4.1 Replace `fn row` with a group helper (`v_flex padding 6`, 1 px top `divider`) and an entry helper (`h_flex gap 10, padding 8, radius-s 6`, icon 16 `text-secondary`, label 13/normal `text-primary`, optional trailing 12/normal `text-tertiary`, hover `hover-overlay`); verify `cargo check -p desktop`
- [ ] 4.2 Build the first group as `user` `"Мой профиль"`, `globe` `"Язык"`, `sun-moon` `"Оформление"` in that order; verify `cargo clippy -p desktop` passes with no new warnings
- [ ] 4.3 Build the second group as `log-out` `"Выйти из аккаунта"`, rendered only when the session is `Authenticated`; verify `cargo check -p desktop`
- [ ] 4.4 Confirm every icon element sets its own `text_color`, since an svg without one paints nothing; verify by grepping the file for `svg()` and confirming each occurrence is followed by a `text_color` call
- [ ] 4.5 Delete the labelled `Settings` row; verify by grepping `packages/desktop/src/features/account/account_menu.rs` for `"Settings"` and finding zero hits
- [ ] 4.6 Run `cargo run -p desktop` and confirm the menu matches `design/ym-app-design.md` §7 in order, labels, icons and spacing

## 5. Live trailing values and routing

- [ ] 5.1 Read the current theme mode inside the `Popover::content` closure and render it as the `"Оформление"` trailing value, mapping to `"Системное"` / `"Светлое"` / `"Тёмное"`; verify `cargo check -p desktop`
- [ ] 5.2 Read the current interface language inside the same closure and render it as the `"Язык"` trailing value, `"Русский"` by default; verify `cargo check -p desktop`
- [ ] 5.3 Confirm no session, theme or language value is read outside the `content` closure, so an open menu never shows a stale value; verify by review of `account_menu.rs` and by a new headless test `the_menu_reports_the_current_theme_and_language` run by `cargo test -p desktop`
- [ ] 5.4 Wire `"Язык"`, `"Оформление"` and `"Мой профиль"` to `AppVm::navigate(Route::Settings, cx)` and to closing the popover; verify `cargo check -p desktop`
- [ ] 5.5 Confirm `"Мой профиль"` issues no network request and opens no constructed URL; verify by grepping `packages/desktop/src/features/account/` for `open_url` and finding zero hits
- [ ] 5.6 Run `cargo run -p desktop`, change the theme on Настройки, reopen the account menu and confirm the `"Оформление"` trailing value has followed it

## 6. Removing the stubs

- [ ] 6.1 Delete `packages/desktop/src/features/account/stub_picker.rs`'s `StubPicker` type and its "Not applied yet." footer; verify by running `grep -r "Not applied yet." packages/desktop/src/features/account` and getting no matches
- [ ] 6.2 Move `language_options()` and `appearance_options()` into the framework-free model layer so `views/settings.rs` keeps compiling until `settings-screen` takes ownership; verify `cargo check -p desktop`
- [ ] 6.3 Delete the `Picker` enum, the `open_picker` field and `toggle_picker` from `AccountMenu`; verify by grepping `account_menu.rs` for `Picker` and finding zero hits, then `cargo check -p desktop`
- [ ] 6.4 Update the account feature's `mod.rs` re-exports so nothing imports the deleted picker; verify `cargo clippy -p desktop` passes with no unused-import warnings

## 7. The states the design does not draw

- [ ] 7.1 Render the `Anonymous` header slot as `"Войдите в аккаунт"` at 13/600 plus a full-width `accent` `"Войти"` button; verify `cargo check -p desktop`
- [ ] 7.2 Render the `Failed` header slot identically, with the typed failure reason on a 12/normal `text-secondary` line above the button and the button reading `"Повторить"`; verify `cargo check -p desktop`
- [ ] 7.3 Put the masked token input behind a `"Войти по токену"` disclosure row at 12/normal `text-tertiary`, with placeholder `"Вставьте OAuth-токен"` and submit `"Использовать токен"`; verify `cargo check -p desktop`
- [ ] 7.4 Confirm the token input stays masked and that the existing headless test `a_blank_pasted_token_is_ignored` still passes; verify `cargo test -p desktop a_blank_pasted_token_is_ignored`
- [ ] 7.5 Render the `Authenticating` header slot as `"Вход…"` with `"Соединяемся с Яндексом…"` for `SignIn::Starting`, and the wrapped verification URL plus a `hover-overlay` user-code chip for `SignIn::AwaitingConfirmation`; verify `cargo check -p desktop`
- [ ] 7.6 Confirm the verification URL wraps inside 248 px rather than widening the popover; verify by a manual check in `cargo run -p desktop` starting a device-flow sign-in and reading the URL in the open menu
- [ ] 7.7 Add a headless test `the_account_menu_renders_in_every_session_state` covering `Anonymous`, `Authenticating`, `Authenticated` and `Failed`; verify `cargo test -p desktop the_account_menu_renders_in_every_session_state`
- [ ] 7.8 Confirm the anonymous menu shows no `"Мой профиль"` and no second group; verify inside the same headless test

## 8. Keyboard and focus

- [ ] 8.1 Give `AccountMenu` a `FocusHandle` for the avatar trigger; verify `cargo check -p desktop`
- [ ] 8.2 Subscribe to the popover state's `DismissEvent` and focus that handle in the subscription — do not use `Popover::track_focus`, which holds focus on the trigger while the menu is open and stops Escape reaching the popover's key context; verify by grepping `account_menu.rs` for `track_focus` and finding zero hits
- [ ] 8.3 Confirm the same path serves Escape, an outside click and a navigating entry; verify with a headless test `escape_returns_focus_to_the_avatar` run by `cargo test -p desktop`
- [ ] 8.4 Run `cargo run -p desktop`, open the menu, press Escape, and confirm the popover closes and focus is back on the avatar so a second Escape or Enter behaves as it would have before the menu opened

## 9. Verification

- [ ] 9.1 `cargo check -p desktop` and `cargo check -p ui` pass
- [ ] 9.2 `cargo clippy -p desktop -p ui` passes with no new warnings
- [ ] 9.3 `cargo test -p desktop` passes, including `signing_out_reverts_to_the_anonymous_form`, which must still hold with the new second-group sign-out entry
- [ ] 9.4 `grep -r "Not applied yet." packages/desktop/src/features/account` returns no matches; the remaining occurrences in `views/settings.rs` belong to `settings-screen` and are out of scope here
- [ ] 9.5 `grep -rn "Please sign in in account\|Sign out\|Appearance\|Language" packages/desktop/src/features/account` returns no matches — every popover string is Russian
- [ ] 9.6 Run `cargo run -p desktop` anonymously and confirm the menu shows `"Войдите в аккаунт"`, `"Войти"`, `"Войти по токену"`, `"Язык"` and `"Оформление"` and nothing else
- [ ] 9.7 Complete a sign-in against a real account and confirm the header shows the name over the login and that the second group appears with `"Выйти из аккаунта"`
- [ ] 9.8 Sign out from the menu and confirm the session becomes `Anonymous`, the popover reverts to the anonymous form and the token is cleared from the keychain
- [ ] 9.9 Confirm no token value appears in the popover, in a log line, or in any error message; verify by a manual check in `cargo run -p desktop` with the token disclosure open and the log stream visible
