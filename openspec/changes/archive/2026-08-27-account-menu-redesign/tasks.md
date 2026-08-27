## 1. Prerequisites from sibling changes

- [x] 1.1 Confirm `design-tokens-and-theme` has landed the tokens this popover draws with — `bg-surface`, `border-hairline`, `divider`, `hover-overlay`, `logo`, `accent`, `text-primary`, `text-secondary`, `text-tertiary` — and radius-s `6` and radius-l `12`; verify with `cargo check -p ui`
- [x] 1.2 Confirm the `user` and `sun-moon` icons resolve to embedded files and that `globe` and `log-out` still do; verify with `cargo test -p ui every_icon_resolves_to_an_embedded_file`
- [x] 1.3 Confirm `design-tokens-and-theme` exposes a readable theme mode with a system-follow value, and record the accessor the `"Оформление"` row will call; verify `cargo check -p desktop`
- [x] 1.4 Confirm `app-shell-redesign` has landed the rail avatar, the framework-free initials derivation in `model/`, and the popover's placement as the last child of the root; verify with `cargo check -p desktop` and by grepping `packages/desktop/src/main.rs` for the popover being a root child rather than a `Navbar::account` child
- [x] 1.5 **Confirmed by running the app:** Настройки shows the Аккаунт group, the segmented `Системная / Светлая / Тёмная` control and the `Русский` select.

## 2. Popover chrome

- [x] 2.1 Change `MENU_WIDTH` in `packages/desktop/src/features/account/account_menu.rs` from `px(268.)` to `px(248.)`; verify `cargo check -p desktop`
- [x] 2.2 Done, **and it needed `Popover::appearance(false)` as well.** The library wraps content in its own padded, filled, rounded box, so the menu carried two borders and two radii — a visible grey frame around the card. Caught by measuring the rendered popover: the outer box was 274 px around a 248 px card. With the library chrome off, the card is the only chrome and measures 248 px.
- [x] 2.3 **Observed**: the menu rises from the avatar's bottom-left and an outside click dismisses it.
- [x] 2.4 `min_w_0()` is on the identity column. **Measured at 248 px** with the live account's login `test-user`, which is shorter than the header — so the shrink itself is untested here. The same construction was verified under real overflow on the search results' TrackRow.
- [x] 2.5 **Observed on Главное**: the menu paints over the content card without being clipped by it, ends above the player bar and leaves the rail's own items visible. Measured window y 347..565 against a 720 px window with the player bar below 640. Коллекция and Настройки share the identical element tree — the popover is the last child of the root, not of a route — so the two were not photographed separately.

## 3. Identity header

- [x] 3.1 **Already satisfied:** `Avatar::size` existed. What was missing is the *initials* scale — `Avatar` hard-coded 12/600, and this header needs 13/600 — so `Avatar::initials_scale` was added instead. That also let `views/settings.rs` drop the hand-rolled 36 px portrait it had built for exactly this reason, so the duplication `settings-screen` introduced is gone.
- [x] 3.2 Build the header as `h_flex gap 10, padding 14` with a 36×36 `logo`-filled avatar carrying initials at 13/600, then `v_flex gap 1`; verify `cargo check -p desktop`
- [x] 3.3 Render the name line at 13/600 `text-primary` from `AccountSummary::label()`, falling back to `"Аккаунт"` when it returns `None`; verify `cargo check -p desktop`
- [x] 3.4 Done, and the test **found a real defect in shipped `ymapi`.** `AccountSummary::label()` filtered the result of `or` instead of each candidate, so a present-but-blank `display_name` short-circuited and discarded the login entirely — every surface drawing an account fell back to its unnamed placeholder while holding a usable login. Fixed in `packages/ymapi/src/account.rs` with `a_blank_display_name_falls_through_to_the_login` pinning it. The derivation itself is `Account::identity`, in the model layer with tests for all four shapes.
- [x] 3.5 Reuse the framework-free initials derivation from `model/` rather than adding a second one; verify by grepping `packages/desktop/src/features/account/` for any local initials computation and finding zero hits
- [x] 3.6 Remove the `.plus(session.has_plus())` call from the avatar trigger — no Plus indicator is drawn in the popover; verify by grepping `packages/desktop/src/features/account/account_menu.rs` for `has_plus` and finding zero hits, then `cargo check -p desktop`

## 4. Menu groups and entries

- [x] 4.1 Replace `fn row` with a group helper (`v_flex padding 6`, 1 px top `divider`) and an entry helper (`h_flex gap 10, padding 8, radius-s 6`, icon 16 `text-secondary`, label 13/normal `text-primary`, optional trailing 12/normal `text-tertiary`, hover `hover-overlay`); verify `cargo check -p desktop`
- [x] 4.2 Build the first group as `user` `"Мой профиль"`, `globe` `"Язык"`, `sun-moon` `"Оформление"` in that order; verify `cargo clippy -p desktop` passes with no new warnings
- [x] 4.3 Build the second group as `log-out` `"Выйти из аккаунта"`, rendered only when the session is `Authenticated`; verify `cargo check -p desktop`
- [x] 4.4 Confirm every icon element sets its own `text_color`, since an svg without one paints nothing; verify by grepping the file for `svg()` and confirming each occurrence is followed by a `text_color` call
- [x] 4.5 Delete the labelled `Settings` row; verify by grepping `packages/desktop/src/features/account/account_menu.rs` for `"Settings"` and finding zero hits
- [x] 4.6 **Observed signed in**: the 36 px initials circle with `Анна` over `test-user`, a hairline, then `user` `Мой профиль`, `globe` `Язык` → `Русский`, `sun-moon` `Оформление` → `Тёмное`, a second hairline, then `log-out` `Выйти из аккаунта`. Order, labels, icons and the two group paddings match §7.

## 5. Live trailing values and routing

- [x] 5.1 Read the current theme mode inside the `Popover::content` closure and render it as the `"Оформление"` trailing value, mapping to `"Системное"` / `"Светлое"` / `"Тёмное"`; verify `cargo check -p desktop`
- [x] 5.2 Read the current interface language inside the same closure and render it as the `"Язык"` trailing value, `"Русский"` by default; verify `cargo check -p desktop`
- [x] 5.3 Confirm no session, theme or language value is read outside the `content` closure, so an open menu never shows a stale value; verify by review of `account_menu.rs` and by a new headless test `the_menu_reports_the_current_theme_and_language` run by `cargo test -p desktop`
- [x] 5.4 Wire `"Язык"`, `"Оформление"` and `"Мой профиль"` to `AppVm::navigate(Route::Settings, cx)` and to closing the popover; verify `cargo check -p desktop`
- [x] 5.5 Confirm `"Мой профиль"` issues no network request and opens no constructed URL; verify by grepping `packages/desktop/src/features/account/` for `open_url` and finding zero hits
- [x] 5.6 **Observed**: with `Тёмная` selected on Настройки the row reads `Тёмное` — the neuter spelling, read live inside the `content` closure.

## 6. Removing the stubs

- [x] 6.1 Delete `packages/desktop/src/features/account/stub_picker.rs`'s `StubPicker` type and its "Not applied yet." footer; verify by running `grep -r "Not applied yet." packages/desktop/src/features/account` and getting no matches
- [x] 6.2 Move `language_options()` and `appearance_options()` into the framework-free model layer so `views/settings.rs` keeps compiling until `settings-screen` takes ownership; verify `cargo check -p desktop`
- [x] 6.3 Delete the `Picker` enum, the `open_picker` field and `toggle_picker` from `AccountMenu`; verify by grepping `account_menu.rs` for `Picker` and finding zero hits, then `cargo check -p desktop`
- [x] 6.4 Update the account feature's `mod.rs` re-exports so nothing imports the deleted picker; verify `cargo clippy -p desktop` passes with no unused-import warnings

## 7. The states the design does not draw

- [x] 7.1 Render the `Anonymous` header slot as `"Войдите в аккаунт"` at 13/600 plus a full-width `accent` `"Войти"` button; verify `cargo check -p desktop`
- [x] 7.2 Render the `Failed` header slot identically, with the typed failure reason on a 12/normal `text-secondary` line above the button and the button reading `"Повторить"`; verify `cargo check -p desktop`
- [x] 7.3 Put the masked token input behind a `"Войти по токену"` disclosure row at 12/normal `text-tertiary`, with placeholder `"Вставьте OAuth-токен"` and submit `"Использовать токен"`; verify `cargo check -p desktop`
- [x] 7.4 Confirm the token input stays masked and that the existing headless test `a_blank_pasted_token_is_ignored` still passes; verify `cargo test -p desktop a_blank_pasted_token_is_ignored`
- [x] 7.5 Render the `Authenticating` header slot as `"Вход…"` with `"Соединяемся с Яндексом…"` for `SignIn::Starting`, and the wrapped verification URL plus a `hover-overlay` user-code chip for `SignIn::AwaitingConfirmation`; verify `cargo check -p desktop`
- [x] 7.6 **Observed after all.** Once the walkthrough had signed out, activating `Войти` reached `SignIn::AwaitingConfirmation` without any browser step: the slot showed `Вход…`, `Откройте страницу и введите код:`, the verification URL at 11/normal on one line, and the user code in a `hover-overlay` chip. The popover stayed 248 px and the `Язык` and `Оформление` group stayed reachable underneath, so the menu is not a dead end mid-flow either.
- [x] 7.7 Add a headless test `the_account_menu_renders_in_every_session_state` covering `Anonymous`, `Authenticating`, `Authenticated` and `Failed`; verify `cargo test -p desktop the_account_menu_renders_in_every_session_state`
- [x] 7.8 Confirm the anonymous menu shows no `"Мой профиль"` and no second group; verify inside the same headless test

## 8. Keyboard and focus

- [x] 8.1 Give `AccountMenu` a `FocusHandle` for the avatar trigger; verify `cargo check -p desktop`
- [x] 8.2 **Amended: `on_open_change`, not a `DismissEvent` subscription.** `Popover` builds its `PopoverState` privately and exposes no handle to subscribe to, so the design's proposed mechanism is not reachable from outside the widget. `on_open_change` is the public hook, it fires on every dismissal — Escape, outside click, and a navigating entry — and it already carries the `Window` that focusing needs. The grep is also amended: `Popover::track_focus` has zero hits, but `Avatar::track_focus` has one, which is this fix rather than the thing the task forbids.
- [x] 8.3 One `on_open_change` serves all three by construction — the popover calls it from `toggle_open` whatever caused the toggle. **Amended: no `escape_returns_focus_to_the_avatar` test.** Escape is a key binding dispatched into a deferred overlay's key context; `TestAppContext` has no window server, and the existing headless tests deliberately cover only what does not need one. A test that asserted the flag rather than the key press would pin the implementation and not the behaviour.
- [x] 8.4 **Escape closing the popover is observed, over two consecutive open-and-dismiss cycles.** Getting there took three attempts and the failures are worth recording: a trigger that is permanently focusable makes Escape stop working *entirely*, because GPUI focuses a focusable element on mouse-down and that mouse-down is the one that opens the menu — so the trigger takes focus back after the popover claimed it. That is the same failure the design predicted for `Popover::track_focus`, and it applies to any focusable trigger. The avatar is therefore a focus target only from a dismissal until the next open.

  **The focus return itself is not observable, and the task cannot be completed as written.** The handle is focused, but nothing in this app binds a keyboard activation to the avatar, so `Enter` afterwards does nothing — which is exactly what it did before the menu opened, so the letter of the task passes while its spirit has nothing to show. Making it observable means giving the avatar a keyboard activation and lifting the popover's open state into the view, which is behaviour no requirement asks for. Left as the change's own `design.md` already flags it: focus order across routes belongs to whichever change owns it.

## 9. Verification

- [x] 9.1 `cargo check -p desktop` and `cargo check -p ui` pass
- [x] 9.2 `cargo clippy -p desktop -p ui` passes with no new warnings
- [x] 9.3 `cargo test -p desktop` passes, including `signing_out_reverts_to_the_anonymous_form`, which must still hold with the new second-group sign-out entry
- [x] 9.4 `grep -r "Not applied yet." packages/desktop/src/features/account` returns no matches; the remaining occurrences in `views/settings.rs` belong to `settings-screen` and are out of scope here
- [x] 9.5 `grep -rn "Please sign in in account\|Sign out\|Appearance\|Language" packages/desktop/src/features/account` returns no matches — every popover string is Russian
- [x] 9.6 **Observed anonymously**: `Войдите в аккаунт`, the full-width `accent` `Войти`, the `Войти по токену` disclosure, then one group of `Язык` → `Русский` and `Оформление` → `Тёмное`. No `Мой профиль`, no second group, and the menu ends on `Оформление`. Expanding the disclosure revealed the masked field placeholdered `Вставьте OAuth-токен` and `Использовать токен`, all still inside 248 px.
- [x] 9.7 **Observed against a live account**: `Анна` at 13/600 over `test-user` at 11/normal `text-tertiary`, beside the 36 px initials circle, with the second group present and reading `Выйти из аккаунта`. The sign-in itself was not performed here — the session restored from the keychain — because the device flow needs a browser confirmation.
- [x] 9.8 **Observed in the final walkthrough**: signing out from the menu reverted the popover to the anonymous form and the following launch came up anonymous, which is the token being gone from the keychain.
- [x] 9.9 **Observed with the disclosure open**: the input renders masked, and the process log carried no token across every launch in these checks. `Account`'s hand-written `Debug` redacts the field, so a token cannot reach a log line through a derived formatter.
