## Context

`packages/desktop/src/features/account/account_menu.rs` is 350 lines holding one `Render` impl and two free functions. `AccountMenu { app: Entity<AppVm>, token_input: Entity<InputState>, open_picker: Option<Picker> }` wraps a `gpui_component::popover::Popover` anchored `Corner::BottomLeft` with `overlay_closable(true)`, triggered by `Avatar::new("account-avatar").plus(session.has_plus())`. The content is `w(MENU_WIDTH = px(268.))` over `bg(theme::menu_background())`: an identity block, a 1 px divider, then three rows — Settings, Language, Appearance — with `StubPicker` expanding inline under the latter two.

`identity()` branches on `Session`:

- `Anonymous | Failed` → "Please sign in in account", the failure message when present, a `primary()`-filled button reading "Login" or "Try again", then a masked `Input` placeholdered "or paste an OAuth token" and a "Use this token" row.
- `Authenticating(SignIn::Starting)` → "Signing in…" / "Contacting Yandex…".
- `Authenticating(SignIn::AwaitingConfirmation { user_code, verification_url })` → "Open {url} and enter this code:" plus a bold code chip.
- `Authenticated(account)` → `account.summary().label().unwrap_or("Signed in")` and a "Sign out" row.

`features/account/stub_picker.rs` holds `StubPicker` — options, a tick on the selected one, and a `text_provisional()` footer reading **"Not applied yet."** — plus `language_options()` and `appearance_options()`, which `views/settings.rs` also imports.

Facts this design rests on, each verified against the tree:

- **`ymapi::AccountSummary { display_name: Option<String>, login: Option<String>, has_plus: bool, service_available: bool }`.** `label()` returns `display_name` → `login` → `None`, trimming blanks. There is **no avatar image URL and no profile page field**. `packages/ymapi/src/account.rs` unit tests already pin the fallback order and the blank-label case.
- **`yandex-music` 0.7.0 wraps no profile endpoint.** The design's `"Мой профиль"` row therefore has no API to call and no page to render.
- **`gpui::App::open_url(&str)` exists** (`gpui-0.2.2/src/app.rs:1078`), so opening a web page is available — but it needs a URL, and no URL shape for a Yandex Music profile is verified anywhere in this repo.
- **`Route` has exactly three variants** — `Home`, `Collection`, `Settings` — and `Route::IN_NAVBAR` is `&[Home, Collection]`. `app-shell-redesign` grows `IN_NAVBAR` to three. `views/settings.rs` is the only account-adjacent screen that exists.
- **The defect on record.** From the archived change's §10: Escape dismisses the popover but focus does not return to the avatar, because `PopoverState::toggle_open` focuses `tracked_focus_handle` when one is set — wiring `Popover::track_focus` to the avatar would hold focus on the *trigger* while the menu is open and stop Escape reaching the popover's key context. Also on record: the `refresh_token` path is unexercised.
- **`packages/desktop/src/headless.rs`** runs `#[gpui::test]` cases against `TestAppContext` with no display and no window server. Existing coverage includes `a_blank_pasted_token_is_ignored` and `signing_out_reverts_to_the_anonymous_form`.

GPUI constraints that shape every decision below:

- **No z-index.** Later siblings paint over earlier ones. The popover must be the last child of the root — `app-shell-redesign` owns that placement — rather than a child of the rail, which is where `Navbar::account` puts it today.
- **No `position: sticky`.** The popover is a fixed-size box anchored once; nothing inside it pins on scroll. If the content ever exceeds the window it scrolls as a whole, it does not pin a header.
- **No backdrop filter.** The popover is a flat `bg-surface` fill. Its separation from the shell comes entirely from the 1 px `border-hairline` and the radius, exactly as §9 describes for every other surface.
- **`svg()` rasterises to an alpha mask** tinted by the `text_color` computed *on the svg element itself*; colour inside the file is discarded and nothing is inherited. Every one of the four menu icons sets its own `text_color(text-secondary)` or it paints nothing.
- **A flex child that must shrink needs `min_w_0`.** The identity column holds a login like `a.kovaleva@yandex.ru` inside a 248 px box with a 36 px avatar and 14 px padding — 184 px of usable width. Without `min_w_0` a long login pushes the popover wider than its designed width.
- **`Popover::content` takes a closure.** State read *outside* the closure is captured at the time the trigger renders, not when the content renders. Every session, theme and language read must happen inside the closure, or the trailing values go stale the moment the popover is open while state changes underneath it.

## Goals / Non-Goals

**Goals:**

- The popover in `design/ym-app-design.md` §7, at its designed metrics, in Russian, drawn from data the app actually holds.
- Every behaviour the current `account-menu` and `account-session` specs guarantee stays reachable — the sign-in prompt, the Login action, the device-flow user code and verification URL, and the masked token-paste fallback — inside 248 px, with none of it relocated to a surface a signed-out user would have to discover.
- Trailing values that report the truth: the live theme mode and the live language, not a hard-coded label and not a stub footer.
- Escape closes the popover *and* returns focus to the avatar, closing the defect on record.
- One control per setting. The menu points at the real control; it does not grow a second one.

**Non-Goals:**

- The rail, the rail avatar's frame and size, and the popover's placement in the element tree. `app-shell-redesign`.
- The Settings screen's groups, rows, segmented theme control, language select, and where a preference is stored. `settings-screen`.
- Owning theme state or the command that changes it. `design-tokens-and-theme`.
- A profile screen. None is designed and no endpoint backs one.
- Audio. Nothing in this change plays anything.
- Fixing the unexercised `refresh_token` path. It stays recorded as open; this change neither exercises nor removes it.
- Changing the session state machine. `Anonymous | Authenticating | Authenticated | Failed` and its five legal transitions are `account-session`'s and are untouched.

## Decisions

### The four undrawn session states live in the header slot, inside 248 px

The design draws one state: signed in. The app has four, and the current spec guarantees behaviour in three of them. The header is therefore not "the identity block" — it is a **slot** whose content is chosen by the session, occupying the same `padding 14` box the design gives the identity:

- **`Authenticated`** — the design as drawn: 36×36 avatar, name, login.
- **`Anonymous`** — `"Войдите в аккаунт"` at 13/600 `text-primary`, then a full-width `accent` button `"Войти"`, then a disclosure row `"Войти по токену"` at 12/normal `text-tertiary`. Activating the disclosure expands the masked input (placeholder `"Вставьте OAuth-токен"`) and a `"Использовать токен"` submit inside the same slot.
- **`Failed`** — as `Anonymous`, with the typed failure reason on a 12/normal `text-secondary` line above the button and the button reading `"Повторить"`.
- **`Authenticating`** — `"Вход…"` at 13/600, then `"Соединяемся с Яндексом…"` for `SignIn::Starting`; for `SignIn::AwaitingConfirmation`, the wrapped verification URL at 11/normal `text-tertiary` and the user code in a `hover-overlay` chip at 13/600.

Below the slot, the groups adapt: when there is no account there is no `"Мой профиль"` and no second group, so the anonymous menu is the header slot plus one group of `"Язык"` and `"Оформление"`.

The token-paste fallback is behind a disclosure rather than always visible because it is the *fallback* — device flow is the primary path, and a masked input sitting under the primary button in a 248 px box reads as two competing ways to sign in. Collapsed, it is one 12/normal line; expanded, it is the same two controls it is today.

*Rejected — move sign-in to the Settings screen and leave the popover a menu.* This makes the avatar a dead end for exactly the user who most needs it. `guest-mode`'s **Constrained surfaces offer a route into sign-in** requires every degraded surface to offer sign-in from that surface, and `account-menu`'s **Anonymous menu prompts for sign-in** requires the prompt in the popover. Both would have to be weakened to buy tidiness.

*Rejected — a separate sign-in dialog or modal.* GPUI has no z-index, so a second overlay competes with the popover for last-child-of-root; and `account-session`'s **App launches anonymous without blocking** deliberately established that this app does not put a modal in front of the user. Introducing one for a flow that fits in the popover reverses that for no gain.

*Rejected — widen the popover to 268 when anonymous.* `w 248` is a designed value, and a popover whose width changes with session state reads as a rendering bug. The one thing that drove 268 — the verification URL on one line — is solved by letting it wrap across the 220 px of content width, which is legible at 11/normal.

*Rejected — keep the token-paste controls always visible.* Costs three lines of vertical space in every anonymous open, and puts a masked secret field in front of a user who will almost always use the button above it.

### `"Мой профиль"` navigates to `Route::Settings` and its **Аккаунт** group

There is no profile screen, and `yandex-music` 0.7.0 wraps no profile endpoint. What the app *does* have is the **Аккаунт** group the design puts in Настройки §6: the 36×36 avatar, `"Анна Ковалёва"`, `"Плюс активен до 14 марта"` and a `"Выйти"` button. That is the account surface. The row closes the popover, navigates to `Route::Settings`, and the **Аккаунт** group is the first thing shown there.

The row exists only when the session is `Authenticated`. An anonymous user has no profile, and a row that navigates to a group describing an account they do not have is worse than its absence — Настройки stays reachable for them through `"Язык"` and `"Оформление"`, and through the rail item `app-shell-redesign` adds.

*Rejected — `cx.open_url` to a Yandex Music profile page.* `App::open_url` exists and works, but it needs a URL, and the shape of a Yandex Music profile URL is not verified anywhere in this repo or in `yandex-music`'s surface. Constructing one from `login` would be exactly the invention the project decision forbids, one level up from the endpoint. It also sends the user out of the app to a page that may require a browser session they do not have.

*Rejected — render the row disabled or "unavailable".* The design draws it as a live row alongside two live rows. A permanently dead entry in a four-entry menu is worse than not drawing it, and there is a real destination available.

*Rejected — a new profile screen.* Nothing is designed and nothing backs it. `AccountSummary` has four fields; a screen built on them would be the Настройки **Аккаунт** group with different chrome.

### `"Язык"` and `"Оформление"` route to Настройки; the trailing value reports live state

The design's item shape — icon, label, trailing value 12/normal `text-tertiary` — is a drill-in showing its current setting. `settings-screen` already draws the real controls for both: the segmented `Системная / Светлая / Тёмная` and the `"Русский"` select with its `chevron-down`. Activating the menu row closes the popover and navigates there.

The trailing value is read live, inside the `content` closure: `"Оформление"` from the theme mode `design-tokens-and-theme` owns, `"Язык"` from the language preference `settings-screen` stores. The menu reads both and owns neither, which is what `app-state`'s **ViewModels are the observation boundary** asks for — the view reads the ViewModel in `render` and holds no copy.

Label mapping for the theme mode is `Системное` / `Светлое` / `Тёмное`. Only `"Системное"` is drawn in the design; the other two are the neuter forms that agree with `"Оформление"`, as against the feminine `Системная / Светлая / Тёмная` the Настройки segmented control uses to agree with `"тема"`. This is flagged as an open question, not asserted as designed copy.

*Rejected — keep an inline picker in the popover.* Two controls for one setting, in two places, both needing to stay consistent with each other and with the stored value. The design draws no expanded state for these rows, and a three-option segmented control does not sit comfortably in the 236 px a `padding 6` group leaves.

*Rejected — make the rows non-interactive labels.* `account-menu`'s **Account menu offers Settings, Language and Appearance** requires the entries to be activatable in both session states. A read-only row is a regression from what exists today.

*Rejected — apply the setting directly from the menu, e.g. cycling the theme on click.* Hides a three-valued choice behind a click count, and puts a theme command in a view that does not own theme state.

### The labelled `Settings` row goes; Настройки stays reachable

The design's first group is `"Мой профиль"`, `"Язык"`, `"Оформление"` — no `"Настройки"`. Removing it is safe only because every remaining first-group row navigates to `Route::Settings`, and because `app-shell-redesign` promotes Настройки to a rail destination with its own `settings` icon. Both entry points drive the same route value and the same active rail item.

The requirement **Account menu offers Settings, Language and Appearance** is restated rather than dropped: its real content — *these entries are reachable when anonymous, they are not gated on having an account* — survives intact for `"Язык"` and `"Оформление"`, and Настройки itself becomes more reachable than before, not less.

### Escape returns focus to the avatar via `DismissEvent`, not `track_focus`

The archived change diagnosed this precisely: `PopoverState::toggle_open` focuses `tracked_focus_handle` when one is set, so `Popover::track_focus(avatar_handle)` would put focus on the trigger *while the menu is open*, and the popover's key context would never see Escape. The fix is the one that change named and did not take: `AccountMenu` holds its own `FocusHandle` for the avatar, subscribes to the popover state's `DismissEvent`, and focuses that handle in the subscription. Dismissal is dismissal — the same path serves Escape, an outside click with `overlay_closable(true)`, and a row that navigates away.

This is a fix, not a redesign, and it is specified as its own scenario so a regression is visible.

*Rejected — `Popover::track_focus(avatar)`.* Trades Escape for focus return. Escape is worth more; the archived change said so and was right.

*Rejected — leaving it open.* It is a written requirement that has been false since it was written. A delta that restates the requirement without fixing it would be restating a lie.

### The header avatar is `packages/ui`'s `Avatar` at an explicit size

`app-shell-redesign` gives `Avatar` an initials rendering and moves its default size to 32 for the rail. The popover needs 36. Rather than a second avatar type, `Avatar` gains an explicit size builder and the popover calls it with 36 and the initials at 13/600. The initials derivation itself is the framework-free one `app-shell-redesign` puts in the model layer — reused, not reimplemented.

The Plus ring does not come back. `app-shell-redesign` establishes that the designed avatar for a Plus account draws no ring, and §7 draws no Plus indicator in the popover either. `has_plus` stops being read by this view entirely; Plus status surfaces in the Настройки **Аккаунт** row as `"Плюс активен до 14 марта"`, which is `settings-screen`'s.

### Name and login derivation, including the cases the design does not draw

The design draws `"Анна Ковалёва"` over `"a.kovaleva@yandex.ru"` — the case where both fields are present and different. `AccountSummary` allows three others:

| `display_name` | `login` | name line 13/600 | login line 11/normal |
| --- | --- | --- | --- |
| present | present | `display_name` | `login` |
| absent/blank | present | `login` | *omitted* |
| present | absent/blank | `display_name` | *omitted* |
| absent/blank | absent/blank | `"Аккаунт"` | *omitted* |

The name line reuses `AccountSummary::label()`, which already implements display-name-then-login with blank trimming and is unit-tested in `packages/ymapi/src/account.rs`. The login line is drawn only when `login` is present, non-blank, **and not equal to the name line** — otherwise a login-only account prints the same string twice at two sizes, which reads as a rendering fault rather than as data. The `"Аккаунт"` fallback is reached only when the service returned neither field, which is the same condition under which `label()` returns `None`.

Initials follow the same source as the name line, so the circle and the text never disagree.

*Rejected — always draw both lines, blank when absent.* A 12 px empty strip under the name in a box whose height is otherwise content-driven.

*Rejected — fall back to `"Пользователь"` or an email-shaped placeholder.* Invents identity. `"Аккаунт"` states the fact — there is an account, and the service did not name it.

### The popover reads state inside `content`, not outside it

`Popover::content` takes a closure invoked when the content renders. The current code reads the session *before* building the popover and clones it into the closure, which works only because the trigger and the content re-render together today. With three live reads — session, theme mode, language — a stale capture means the menu showing yesterday's theme while the Настройки screen shows today's. Every read moves inside the closure, which is also what makes the read a subscription under `app-state`'s **Reading in render is the default subscription mechanism**.

## Risks / Trade-offs

- **248 px is tight for the verification URL.** The content width is 220 px and the URL wraps to two lines at 11/normal. → Accepted: it is displayed for transcription, not for clicking, and sign-in also opens it in the browser automatically. If it proves unreadable in the running app, the mitigation is a `chip-surface` block around it, not a wider popover.
- **Four states of Russian copy are not in the design.** `"Войдите в аккаунт"`, `"Войти"`, `"Повторить"`, `"Войти по токену"`, `"Вставьте OAuth-токен"`, `"Использовать токен"`, `"Вход…"`, `"Соединяемся с Яндексом…"`, `"Аккаунт"` and the theme labels `"Светлое"` / `"Тёмное"` are all this change's, because §7 draws only the signed-in state. → Every one is listed in Open Questions for the designer to overrule. They are placed in the spec so they are reviewable, not so they are final.
- **`"Мой профиль"` navigating to Настройки may read as mislabelled.** The row says profile and lands on settings. → Mitigated by landing on the **Аккаунт** group specifically, which is a profile in everything but name. If the designer intends a real profile surface, this row is the first thing to revisit — and it needs an endpoint that does not exist yet.
- **The trailing values depend on two sibling changes that may land after this one.** → Specified as a read through an accessor with a defined fallback: absent an owner, the rows render the designed defaults `"Русский"` and `"Системное"`. The menu never blocks on a dependency and never invents a value it cannot read.
- **Deleting `StubPicker` touches a file this change does not own.** `views/settings.rs` imports `language_options()` and `appearance_options()` from it. → The two functions move to the framework-free model layer in the same commit, so `cargo check -p desktop` stays green and `settings-screen` inherits them from a layer where they belong.
- **"Not applied yet." survives in `views/settings.rs`.** It appears there as `SettingGroup` descriptions as well as in `stub_picker.rs`. → This change removes it from `features/account/` only; the Настройки occurrences are `settings-screen`'s to remove, and the verification task is scoped accordingly so it does not fail for the wrong reason.
- **The `DismissEvent` focus fix depends on `gpui-component` 0.5.x internals.** `PopoverState` emits `DismissEvent` today; a future version could change the event or start managing focus itself. → Pinned by a headless test that asserts focus is on the avatar handle after dismissal, so an upgrade that breaks it fails a test rather than silently regressing.
- **Sign-in remains untestable end-to-end headlessly.** A real device flow needs a live account and a browser. → Headless tests cover what is reachable: which state renders which block, that a blank pasted token is ignored, that sign-out reverts. The full flow stays a named manual check in `cargo run -p desktop`, as it was for the archived change.
- **The popover grows a fourth reason to re-render.** Session, theme, language and disclosure state all drive it. → All four are reads or render-local flags; none is cached on the view, so `app-state`'s **View layer holds no domain state** holds. The only view-local field left is the token disclosure's open flag.

## Open Questions

- **The Russian copy for the states §7 does not draw.** `"Войдите в аккаунт"`, `"Войти"`, `"Повторить"`, `"Войти по токену"`, `"Вставьте OAuth-токен"`, `"Использовать токен"`, `"Вход…"`, `"Соединяемся с Яндексом…"` and the `"Аккаунт"` fallback are proposed here, not extracted from the `.pen` file. The designer may already have these on a board this extraction did not cover.
- **The non-system theme labels.** §7 draws only `"Системное"`. `"Светлое"` and `"Тёмное"` are inferred to agree in gender with `"Оформление"`, as against §6's `Системная / Светлая / Тёмная` which agree with `"тема"`. If the trailing value should instead mirror §6 verbatim, the row would read `"Оформление"` → `"Системная"`, which is grammatically odd but internally consistent.
- **Is `"Мой профиль"` meant to be a real profile surface?** If so it needs an endpoint. `yandex-music` 0.7.0 exposes none, and no profile URL shape is verified. Routing to Настройки → **Аккаунт** is the honest answer available today; a real profile is a change of its own with research attached.
- **Does the design intend a Plus indicator anywhere in the popover?** §7 draws none, and the rail avatar drops its ring. Plus status then appears only in Настройки. That may be deliberate or may be an omission in the extraction.
- **Should the anonymous menu keep the second group?** It has no `"Выйти из аккаунта"` to hold, so it is dropped — but the divider above it is part of what makes the menu look like the design. Drawn without a second group, the anonymous menu ends on the `"Оформление"` row.
- **What happens to the popover when a row navigates?** It closes, which is unambiguous. Whether the route change should also move focus to the Настройки screen rather than back to the avatar is not specified and is left to whichever change owns focus order across routes.
