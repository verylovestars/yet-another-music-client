## MODIFIED Requirements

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
