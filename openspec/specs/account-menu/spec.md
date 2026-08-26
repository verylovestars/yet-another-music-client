# account-menu Specification

## Purpose
TBD - created by archiving change guest-mode-and-auth. Update Purpose after archive.
## Requirements
### Requirement: Avatar reflects session state

The navbar avatar SHALL render the embedded placeholder image when the session is `Anonymous`, with no Plus ring. When the session is `Authenticated`, it SHALL render the account's image, falling back to the placeholder when no image is available, and SHALL show the Plus ring only when the account actually holds a Plus subscription.

#### Scenario: Anonymous avatar

- **WHEN** the session is `Anonymous`
- **THEN** the avatar renders the embedded placeholder image
- **AND** no Plus ring is drawn

#### Scenario: Authenticated avatar without a picture

- **WHEN** the session is `Authenticated` and the account has no image
- **THEN** the avatar renders the placeholder image
- **AND** the Plus ring is drawn only if the account holds Plus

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

The **Language** and **Appearance** entries SHALL render and respond to activation, but SHALL NOT change the application's locale or theme in this change. Activating either SHALL produce a visible, non-error response that communicates the feature is not yet wired.

#### Scenario: Activating the Language picker

- **WHEN** the user activates **Language**
- **THEN** a picker surface opens listing selectable options
- **AND** choosing an option does not change the application's locale
- **AND** no error is raised

#### Scenario: Activating the Appearance picker

- **WHEN** the user activates **Appearance**
- **THEN** a picker surface opens listing selectable options
- **AND** choosing an option does not change the application's theme
- **AND** no error is raised

#### Scenario: Stubs are visibly provisional

- **WHEN** either stub picker is open
- **THEN** the UI indicates the setting is not yet applied
- **AND** the indication does not read as a failure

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

