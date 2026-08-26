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

The avatar SHALL be an interactive control that opens an account popover. It SHALL carry a stable element id and present a hover state, consistent with the app's other interactive controls.

#### Scenario: Opening the menu

- **WHEN** the user clicks the avatar
- **THEN** the account popover opens anchored to the avatar

#### Scenario: Dismissing the menu

- **WHEN** the account popover is open and the user clicks outside it or presses Escape
- **THEN** the popover closes
- **AND** focus returns to the avatar

#### Scenario: Menu does not obstruct the navbar

- **WHEN** the popover opens from the avatar at the bottom of the navbar rail
- **THEN** the popover is fully visible within the window bounds
- **AND** it does not clip against the navbar or the player bar

### Requirement: Anonymous menu prompts for sign-in

When the session is `Anonymous`, the account popover SHALL show the text "Please sign in in account" and a **Login** button as its first entry.

#### Scenario: Anonymous menu contents

- **WHEN** an anonymous user opens the account popover
- **THEN** the popover shows the text "Please sign in in account"
- **AND** a **Login** button is present above the remaining entries

#### Scenario: Login button starts sign-in

- **WHEN** the user activates **Login**
- **THEN** the sign-in flow begins
- **AND** the session moves to `Authenticating`
- **AND** the popover closes or yields to the sign-in surface

### Requirement: Account menu offers Settings, Language and Appearance

The account popover SHALL contain **Settings**, **Language** and **Appearance** entries in both session states. These entries SHALL be reachable when the session is `Anonymous` — they are not gated on having an account.

#### Scenario: Entries present when anonymous

- **WHEN** an anonymous user opens the account popover
- **THEN** **Settings**, **Language** and **Appearance** entries are present and activatable

#### Scenario: Entries present when authenticated

- **WHEN** an authenticated user opens the account popover
- **THEN** the same **Settings**, **Language** and **Appearance** entries are present

### Requirement: Language and Appearance are stubs in this change

The **Language** and **Appearance** entries SHALL render and respond to activation, but SHALL NOT
change the application's locale or theme until a later change wires them. Activating either SHALL
produce a visible, non-error response that communicates the setting is not yet applied.

The Appearance stub SHALL offer exactly the theme modes the app can deliver, named as the design
names them — **Системная**, **Светлая** and **Тёмная**. It SHALL NOT offer a mode the theme system
cannot resolve, and it SHALL NOT withhold a mode the theme system does resolve. The earlier reason
for listing only two options — that no follow-the-system mode existed — no longer holds, so the
stub's list is now three.

#### Scenario: Activating the Language picker

- **WHEN** the user activates **Language**
- **THEN** a picker surface opens listing selectable options
- **AND** choosing an option does not change the application's locale
- **AND** no error is raised

#### Scenario: Activating the Appearance picker

- **WHEN** the user activates **Appearance**
- **THEN** a picker surface opens listing exactly **Системная**, **Светлая** and **Тёмная**
- **AND** choosing an option does not change the application's theme
- **AND** no error is raised

#### Scenario: The stub lists only deliverable modes

- **WHEN** the Appearance stub is open
- **THEN** every mode it lists is one the theme system can resolve to an appearance
- **AND** no mode the theme system resolves is missing from the list

#### Scenario: Stubs are visibly provisional

- **WHEN** either stub picker is open
- **THEN** the UI indicates the setting is not yet applied
- **AND** the indication does not read as a failure
- **AND** the indication is rendered in the supporting-copy colour rather than a warning colour

### Requirement: Authenticated menu replaces the sign-in prompt

When the session is `Authenticated`, the account popover SHALL replace the sign-in prompt and **Login** button with the account identity and a sign-out action.

#### Scenario: Authenticated menu contents

- **WHEN** an authenticated user opens the account popover
- **THEN** the account identity is shown in place of the "Please sign in in account" text
- **AND** a sign-out action is present in place of the **Login** button
- **AND** no sign-in prompt is shown

#### Scenario: Sign-out from the menu

- **WHEN** the user activates sign-out from the popover
- **THEN** the session becomes `Anonymous`
- **AND** the popover contents revert to the anonymous form

