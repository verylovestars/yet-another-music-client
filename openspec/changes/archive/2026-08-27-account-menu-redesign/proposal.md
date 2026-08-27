## Why

The account popover is the only place in the app where identity lives, and it is the surface furthest from the redesign in both shape and language. Four things are wrong with it, and none is cosmetic:

1. **It is an English menu in a Russian app.** Every string it renders — "Please sign in in account", "Login", "Try again", "Signing in…", "Contacting Yandex…", "or paste an OAuth token", "Use this token", "Settings", "Language", "Appearance", "Sign out" — is English. The design in `design/ym-app-design.md` §7 is Russian throughout: `"Мой профиль"`, `"Язык"`, `"Оформление"`, `"Выйти из аккаунта"`.
2. **It shows an account label and calls it identity.** `identity()` renders `account.summary().label()` — one line, `display_name` falling back to `login` — while `ymapi::AccountSummary` carries *both*. The design §7 draws a two-line identity: name 13/600 above login 11/normal `text-tertiary`, next to a 36×36 `logo` circle of initials. The data to draw it is already in hand and is being thrown away.
3. **Язык and Оформление lie about themselves.** `StubPicker` opens, lists options, applies nothing, and prints **"Not applied yet."** underneath. That footer was the honest thing to do when nothing was wired. Once `design-tokens-and-theme` owns a theme mode and `settings-screen` owns preference storage, a menu that still says "not applied yet" is no longer honest — it is stale. The design replaces both pickers with a row carrying the *current value* as a trailing label: `"Язык"` → `"Русский"`, `"Оформление"` → `"Системное"`.
4. **Escape closes the popover but focus does not come back.** Recorded as an open item in the archived `guest-mode-and-auth` change: `PopoverState::toggle_open` focuses `tracked_focus_handle` when one is set, so wiring `Popover::track_focus` to the avatar would hold focus on the trigger while the menu is open and stop Escape reaching the popover's key context. The requirement **Avatar opens the account menu** already says focus returns to the avatar. It does not. This change closes that.

Alongside those, the popover is 268 px because the device-flow verification URL needed the room. The design says `w 248`. The width is a design token, not a text-fitting accident, and the states that were driving it — the sign-in prompt, the device code, the token-paste fallback — are exactly the states the design does not draw. They still have to live somewhere, and nothing specified may vanish.

## What Changes

- **The popover takes its designed chrome.** `w 248` (from 268), radius-l `12`, fill `bg-surface`, 1 px `border-hairline`, clipped. It is anchored so its bottom-left corner meets the rail avatar and it is painted as the last child of the root, because GPUI has no z-index. It must obstruct neither the rail nor the player bar, and must not be clipped by the content card.
- **A designed identity header replaces the one-line label.** `h_flex gap 10, padding 14`: a 36×36 circle filled `logo` carrying initials at 13/600, then `v_flex gap 1` with the name at 13/600 `text-primary` and the login at 11/normal `text-tertiary`. Both lines are derived from `AccountSummary`; the change specifies exactly what each shows when `display_name` or `login` is `None`, and what the header shows for an anonymous user — a state the design does not draw.
- **The entry list becomes two designed groups.** Group: `v_flex padding 6` with a 1 px top `divider`. Item: `h_flex gap 10, padding 8, radius-s 6`, icon 16 `text-secondary`, label 13/normal `text-primary`, optional trailing value 12/normal `text-tertiary`, hover fill `hover-overlay`. First group: `user` `"Мой профиль"`, `globe` `"Язык"` → `"Русский"`, `sun-moon` `"Оформление"` → `"Системное"`. Second group: `log-out` `"Выйти из аккаунта"`.
- **The trailing values become live state.** `"Оформление"` reports the current theme mode owned by `design-tokens-and-theme`; `"Язык"` reports the current interface language owned by `settings-screen`. The menu reads both and owns neither.
- **`StubPicker` and its "Not applied yet." footer are deleted.** Activating `"Язык"` or `"Оформление"` closes the popover and navigates to `Route::Settings`, where `settings-screen` draws the real segmented theme control and the language select. One control per setting, not two.
- **`"Мой профиль"` navigates to `Route::Settings` and its **Аккаунт** group.** There is no profile screen and `yandex-music` 0.7.0 wraps no profile endpoint, so the row points at the only account surface the app actually has. No URL is guessed and no endpoint is invented.
- **The labelled `Settings` row is removed from the popover.** The design does not draw it, and `app-shell-redesign` makes Настройки a rail destination. Настройки stays reachable from the menu — `"Мой профиль"`, `"Язык"` and `"Оформление"` all route there, and the latter two are present in every session state.
- **The four states the design does not draw are kept, in the header slot.** Anonymous and Failed show `"Войдите в аккаунт"`, the failure reason when there is one, and a full-width `accent` `"Войти"` button; below it a disclosure row `"Войти по токену"` expands the masked token input and its submit. Authenticating shows the progress line, and in the confirmation phase the verification URL and the user-code chip. All of it inside 248 px; none of it moved to another surface, so the avatar is never a dead end for an anonymous user.
- **Escape closes the popover and returns focus to the avatar.** Implemented by subscribing to the popover's `DismissEvent` and focusing the avatar's own focus handle, not by `Popover::track_focus`.

Out of scope, owned by siblings: the rail and the rail avatar's frame (`app-shell-redesign`), the Settings screen's contents and preference storage (`settings-screen`), theme state and the theme command (`design-tokens-and-theme`), the colour and type tokens and the `user` and `sun-moon` icons (`design-tokens-and-theme`).

## Capabilities

### New Capabilities

None. This change rewrites an existing capability rather than adding one.

### Modified Capabilities

- `account-menu`: the popover's chrome, header, groups, copy, entry semantics and dismissal behaviour. Five requirements are restated:
  - **Avatar opens the account menu** — gains the designed chrome and anchor, the last-child-of-root paint order, and a scenario that pins Escape returning focus to the avatar, which is the defect on record.
  - **Anonymous menu prompts for sign-in** — the English prompt and Login button become `"Войдите в аккаунт"` and `"Войти"`, and the masked token-paste fallback becomes a named disclosure inside the same block instead of two always-visible controls.
  - **Account menu offers Settings, Language and Appearance** — the three entries become `"Мой профиль"`, `"Язык"` and `"Оформление"` with the designed icons; each routes to `Route::Settings`; `"Язык"` and `"Оформление"` stay reachable when anonymous, `"Мой профиль"` does not exist without an account.
  - **Language and Appearance are stubs in this change** — no longer true. The rows report the live current value and route to the real control. The requirement is restated with that truth, and "Not applied yet." is deleted.
  - **Authenticated menu replaces the sign-in prompt** — the identity block becomes the designed two-line header, and sign-out becomes `"Выйти из аккаунта"` in its own second group.

  **Avatar reflects session state** is deliberately *not* restated here — it describes the rail avatar, and `app-shell-redesign` owns and rewrites it. This change's 36×36 header avatar is new behaviour and is specified as an addition.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`.

- `packages/desktop` — `features/account/account_menu.rs` is rewritten: `MENU_WIDTH` 268 → 248, the designed header and two groups replace `identity()` and `row()`, the `Picker` enum and `open_picker` field go, a `FocusHandle` and a `DismissEvent` subscription arrive. `features/account/stub_picker.rs` is deleted; `language_options()` and `appearance_options()` move into the framework-free model layer so `views/settings.rs` keeps compiling until `settings-screen` takes ownership of them. `headless.rs` gains cases for the new states.
- `packages/ui` — `Avatar` needs an explicit size builder so the popover can draw it at 36 while the rail draws it at 32. `app-shell-redesign` adds the initials rendering and moves the default size to 32; this change adds nothing else to `packages/ui`.
- `packages/ymapi` — untouched. The header is drawn from `AccountSummary::display_name` and `AccountSummary::login`, which already exist. No profile endpoint is added and none is invented: `yandex-music` 0.7.0 exposes none.
- **Depends on `design-tokens-and-theme`** for `bg-surface`, `border-hairline`, `divider`, `hover-overlay`, `logo`, `accent`, `text-primary`, `text-secondary`, `text-tertiary`, radius-s 6 and radius-l 12, the 11/12/13 type steps, the `user` and `sun-moon` icons, and — critically — the theme mode value the `"Оформление"` row reports. Until it lands there is no three-valued theme mode to read and the row has nothing true to say.
- **Depends on `app-shell-redesign`** for the rail avatar that triggers the popover, for the popover's placement as the last child of the root, and for the framework-free initials derivation this change reuses at 13/600.
- **Depends on `settings-screen`** for the destination all three first-group rows navigate to, for the **Аккаунт** group `"Мой профиль"` lands on, for the real language select and theme segmented control, and for the stored language preference the `"Язык"` row reports.
- **Reconcile with `app-shell-redesign` before archiving.** Both changes carry an `account-menu` delta. That change restates **Avatar reflects session state**; this one restates five other requirements and adds four. The two sets are disjoint by construction, but the deltas must be applied in a known order.
