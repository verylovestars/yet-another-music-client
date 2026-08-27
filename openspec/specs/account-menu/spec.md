# account-menu Specification

## Purpose
TBD - created by archiving change guest-mode-and-auth. Update Purpose after archive.
## Requirements
### Requirement: Avatar reflects session state

`ymapi::AccountSummary` carries `display_name`, `login`, `has_plus` and `service_available` — it carries no avatar image, so there is no account picture to render. The navbar avatar SHALL therefore render the account's initials when the session is `Authenticated`, and SHALL render the embedded placeholder image when the session is `Anonymous` or when no initial can be derived. The navbar avatar SHALL NOT draw a Plus ring in either state; the rail avatar is a plain circle and the account's Plus standing is surfaced in the account menu instead.

#### Scenario: Anonymous avatar

- **WHEN** the session is `Anonymous`
- **THEN** the avatar renders the embedded placeholder image
- **AND** no initials are drawn
- **AND** no Plus ring is drawn

#### Scenario: Authenticated avatar without a picture

- **WHEN** the session is `Authenticated`
- **THEN** there is no picture to render, because `AccountSummary` carries none
- **AND** the avatar renders the account's initials instead
- **AND** no Plus ring is drawn, whether or not the account holds Plus

#### Scenario: Authenticated account yields no initial

- **WHEN** the session is `Authenticated` and neither the display name nor the login yields a character
- **THEN** the avatar renders the embedded placeholder image
- **AND** this is not reported to the user as an error

#### Scenario: Avatar updates on session change

- **WHEN** the session state changes
- **THEN** the avatar re-renders to match the new state without navigation or restart

### Requirement: Avatar opens the account menu

The avatar SHALL be an interactive control that opens an account popover. It SHALL carry a stable element id and present a hover state, consistent with the app's other interactive controls. The popover SHALL be painted as the last child of the root — GPUI has no z-index, so paint order is the only mechanism available — and SHALL be anchored so that its bottom-left corner meets the rail avatar. Dismissal SHALL return focus to the avatar in every case: Escape, a click outside the popover, and activating an entry that navigates away.

#### Scenario: Opening the menu

- **WHEN** the user clicks the avatar
- **THEN** the account popover opens anchored to the avatar
- **AND** its bottom-left corner meets the rail avatar

#### Scenario: Dismissing the menu

- **WHEN** the account popover is open and the user clicks outside it
- **THEN** the popover closes
- **AND** focus returns to the avatar

#### Scenario: Escape returns focus to the avatar

- **WHEN** the account popover is open and the user presses Escape
- **THEN** the popover closes
- **AND** focus returns to the avatar's focus handle
- **AND** the focus return is driven by the popover's dismissal event rather than by tracking focus on the trigger, which would hold focus on the trigger while the menu is open and stop Escape reaching the popover's key context

#### Scenario: Menu does not obstruct the navbar

- **WHEN** the popover opens from the avatar at the bottom of the navbar rail
- **THEN** the popover is fully visible within the window bounds
- **AND** it does not clip against the navbar or the player bar
- **AND** it is not clipped by the content card, because it is a sibling of the card rather than a descendant of it

#### Scenario: Navigating from the menu closes it

- **WHEN** the user activates an entry that navigates to another route
- **THEN** the popover closes
- **AND** focus returns to the avatar

### Requirement: Anonymous menu prompts for sign-in

When the session is `Anonymous`, the account popover SHALL show the text `"Войдите в аккаунт"` and a **`"Войти"`** button as its first entry, in the header slot the identity block occupies when authenticated. A masked token-paste fallback SHALL remain reachable from the same slot behind a disclosure entry labelled `"Войти по токену"`. When the session is `Failed`, the same block SHALL additionally show the failure reason and the button SHALL read `"Повторить"`.

#### Scenario: Anonymous menu contents

- **WHEN** an anonymous user opens the account popover
- **THEN** the popover shows the text `"Войдите в аккаунт"`
- **AND** a **`"Войти"`** button is present above the remaining entries
- **AND** no identity, no `"Мой профиль"` entry and no sign-out entry are shown

#### Scenario: Login button starts sign-in

- **WHEN** the user activates **`"Войти"`**
- **THEN** the sign-in flow begins
- **AND** the session moves to `Authenticating`
- **AND** the popover shows the signing-in state rather than closing on an unfinished flow

#### Scenario: Token paste stays reachable

- **WHEN** an anonymous user activates `"Войти по токену"`
- **THEN** a masked input and its submit control expand inside the same header slot
- **AND** the value is never rendered in clear text, logged, or echoed back to the user
- **AND** submitting it attempts sign-in with that token

#### Scenario: Failed sign-in keeps the prompt actionable

- **WHEN** the session is `Failed` and the user opens the popover
- **THEN** the failure reason is shown above the button
- **AND** the button reads `"Повторить"`
- **AND** activating it starts sign-in again without reopening the app

### Requirement: Account menu offers Settings, Language and Appearance

The account popover SHALL offer the entries `"Мой профиль"` (icon `user`), `"Язык"` (icon `globe`) and `"Оформление"` (icon `sun-moon`) in a first menu group, and `"Выйти из аккаунта"` (icon `log-out`) in a second. Activating any of the first three SHALL navigate to `Route::Settings`. `"Язык"` and `"Оформление"` SHALL be reachable when the session is `Anonymous` — they are not gated on having an account. `"Мой профиль"` SHALL be present only when the session is `Authenticated`, because an anonymous user has no account to show. The popover SHALL NOT carry a separately labelled `Settings` entry; Настройки is reached through these entries and through its rail destination.

#### Scenario: Entries present when anonymous

- **WHEN** an anonymous user opens the account popover
- **THEN** `"Язык"` and `"Оформление"` entries are present and activatable
- **AND** `"Мой профиль"` is absent
- **AND** the second menu group is absent, because there is no session to sign out of

#### Scenario: Entries present when authenticated

- **WHEN** an authenticated user opens the account popover
- **THEN** the first group shows `"Мой профиль"`, `"Язык"` and `"Оформление"` in that order
- **AND** the second group shows `"Выйти из аккаунта"`

#### Scenario: Settings remains reachable from the menu

- **WHEN** a user in any session state activates `"Язык"` or `"Оформление"`
- **THEN** the app navigates to `Route::Settings`
- **AND** the popover closes
- **AND** the same route value is reached as when the rail's Настройки destination is used

### Requirement: Authenticated menu replaces the sign-in prompt

When the session is `Authenticated`, the account popover SHALL replace the sign-in prompt and **`"Войти"`** button with the designed identity header and a sign-out entry labelled `"Выйти из аккаунта"` carrying the `log-out` icon, placed in its own second menu group beneath a 1 px top `divider`.

#### Scenario: Authenticated menu contents

- **WHEN** an authenticated user opens the account popover
- **THEN** the identity header is shown in place of the `"Войдите в аккаунт"` text
- **AND** `"Выйти из аккаунта"` is present in a second menu group in place of the **`"Войти"`** button
- **AND** no sign-in prompt, token-paste disclosure or failure message is shown

#### Scenario: Sign-out from the menu

- **WHEN** the user activates `"Выйти из аккаунта"` from the popover
- **THEN** the session becomes `Anonymous`
- **AND** the popover contents revert to the anonymous form
- **AND** the persisted token is cleared, as `account-session` requires

### Requirement: Language and Appearance reflect real application state

The `"Язык"` and `"Оформление"` entries SHALL render a trailing value showing the setting's current value, read live from the state that owns it, and activating either SHALL open the real control for that setting on the Настройки screen. No provisional or "not yet applied" indication SHALL be rendered anywhere in the account popover.

#### Scenario: Activating the Language entry

- **WHEN** the user activates `"Язык"`
- **THEN** the app navigates to `Route::Settings`
- **AND** the language select is the control the user is taken to
- **AND** no picker opens inside the popover

#### Scenario: Activating the Appearance entry

- **WHEN** the user activates `"Оформление"`
- **THEN** the app navigates to `Route::Settings`
- **AND** the theme control is the control the user is taken to
- **AND** no picker opens inside the popover

#### Scenario: Trailing values report live state

- **WHEN** the account popover is open
- **THEN** `"Язык"` shows the current interface language as its trailing value, `"Русский"` by default
- **AND** `"Оформление"` shows the current theme mode as its trailing value, `"Системное"` by default
- **AND** both values are read during render from the state that owns them rather than held as a copy on the view

#### Scenario: No provisional indication remains

- **WHEN** the account popover is open in any session state
- **THEN** no "Not applied yet." text or equivalent provisional note is rendered
- **AND** no control in the popover accepts a selection it does not apply

### Requirement: Account popover chrome matches the design

The account popover SHALL be `248` px wide with radius-l `12`, filled `bg-surface`, outlined with a 1 px `border-hairline`, and clipped to its own bounds. Its surface SHALL be flat — GPUI has no backdrop filter, so separation from the shell comes from the hairline and radius alone. Its width SHALL NOT vary with session state.

#### Scenario: Popover metrics

- **WHEN** the account popover is rendered
- **THEN** it is `248` px wide
- **AND** it has radius-l `12`, a `bg-surface` fill and a 1 px `border-hairline`
- **AND** its contents are clipped to its bounds

#### Scenario: Width is constant across states

- **WHEN** the popover is opened while `Anonymous`, `Authenticating`, `Authenticated` or `Failed`
- **THEN** it is `248` px wide in every case
- **AND** content that does not fit on one line wraps rather than widening the popover

#### Scenario: Long values shrink instead of pushing

- **WHEN** the identity or a trailing value is longer than the space available
- **THEN** the text column shrinks, having been given `min_w_0`
- **AND** the popover keeps its designed width

### Requirement: Account popover header shows the account identity

The account popover SHALL open with a header laid out as `h_flex gap 10, padding 14` containing a 36×36 avatar filled `logo` with centred initials at 13/600, followed by an identity column `v_flex gap 1` whose first line is the account name at 13/600 `text-primary` and whose second line is the account login at 11/normal `text-tertiary`. Both lines SHALL be derived from `AccountSummary`, which carries no avatar image and no profile page. No Plus indicator SHALL be drawn in the popover.

#### Scenario: Both name and login are present

- **WHEN** the account has a non-blank `display_name` and a non-blank `login`
- **THEN** the name line shows `display_name`
- **AND** the login line shows `login`

#### Scenario: Only one of the two fields is present

- **WHEN** the account has only one of `display_name` or `login`
- **THEN** the name line shows whichever is present
- **AND** the login line is omitted rather than rendered blank or duplicated

#### Scenario: Neither field is present

- **WHEN** the service returned neither `display_name` nor `login`, or both are blank
- **THEN** the name line reads `"Аккаунт"`
- **AND** the login line is omitted
- **AND** no error is shown, because an unnamed account is not a failure

#### Scenario: Initials agree with the name line

- **WHEN** the header avatar renders initials
- **THEN** they are derived from the same value the name line shows
- **AND** the derivation is the framework-free one the rail avatar uses, at 13/600 rather than 12/600

#### Scenario: Anonymous header

- **WHEN** the session is `Anonymous`, `Authenticating` or `Failed`
- **THEN** the header slot shows that state's block instead of an identity
- **AND** no name, login or initials are invented for a user who has not signed in

### Requirement: Menu groups follow the designed row shape

Menu entries SHALL be laid out in groups of `v_flex padding 6`, each group carrying a 1 px top `divider`. Each entry SHALL be `h_flex gap 10, padding 8, radius-s 6` containing an icon at 16 in `text-secondary`, a label at 13/normal in `text-primary`, and an optional trailing value at 12/normal in `text-tertiary`. Hover SHALL fill the entry with `hover-overlay`. Every icon SHALL set its own text colour, because GPUI rasterises `svg()` to an alpha mask tinted by the colour computed on the svg element itself and inherits nothing.

#### Scenario: Entry metrics

- **WHEN** a menu entry is rendered
- **THEN** it is `h_flex gap 10, padding 8, radius-s 6`
- **AND** its icon is 16 in `text-secondary` and its label is 13/normal in `text-primary`
- **AND** a trailing value, when present, is 12/normal in `text-tertiary`

#### Scenario: Group separation

- **WHEN** a menu group is rendered
- **THEN** it is `v_flex padding 6`
- **AND** it carries a 1 px top `divider`

#### Scenario: Hover state

- **WHEN** the pointer is over a menu entry
- **THEN** the entry fills with `hover-overlay`
- **AND** the fill is confined to the entry's own radius-s `6` bounds

#### Scenario: Icons paint

- **WHEN** the `user`, `globe`, `sun-moon` or `log-out` icon is rendered
- **THEN** the svg element sets its own `text-secondary` colour
- **AND** the icon is visible rather than painting nothing

### Requirement: Profile entry opens the account surface

The `"Мой профиль"` entry SHALL navigate to `Route::Settings` and land on its **Аккаунт** group. It SHALL NOT call a profile endpoint and SHALL NOT open a constructed profile URL, because `yandex-music` 0.7.0 exposes no profile endpoint and no profile URL shape is verified.

#### Scenario: Activating the profile entry

- **WHEN** an authenticated user activates `"Мой профиль"`
- **THEN** the app navigates to `Route::Settings`
- **AND** the **Аккаунт** group is the surface the user arrives at
- **AND** the popover closes

#### Scenario: No endpoint is invented

- **WHEN** the profile entry is activated
- **THEN** no network request is issued
- **AND** no externally constructed profile URL is opened

#### Scenario: Absent without an account

- **WHEN** the session is not `Authenticated`
- **THEN** the `"Мой профиль"` entry is not rendered
- **AND** Настройки remains reachable from the popover through `"Язык"` and `"Оформление"`

### Requirement: Signing in is visible inside the popover

While the session is `Authenticating`, the account popover SHALL show the progress of the device flow in the header slot: a heading, a progress line while the request is being made, and — once a user code has been issued — the verification URL and the user code, both readable inside the popover's `248` px width.

#### Scenario: Contacting the service

- **WHEN** the session is `Authenticating` and no user code has been issued yet
- **THEN** the header slot shows `"Вход…"` and a progress line
- **AND** no entry offers to start sign-in a second time

#### Scenario: Awaiting confirmation

- **WHEN** the session is `Authenticating` and a user code and verification URL have been issued
- **THEN** both are shown in the header slot
- **AND** the verification URL wraps within the popover's width rather than widening it
- **AND** the user code is rendered as a distinguishable chip so it can be transcribed

#### Scenario: Token values are never shown

- **WHEN** any sign-in state is rendered
- **THEN** no access token or refresh token value appears in the popover
- **AND** the pasted-token input stays masked, as `account-session` requires

