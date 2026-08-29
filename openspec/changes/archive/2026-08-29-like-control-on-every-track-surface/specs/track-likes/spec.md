## MODIFIED Requirements

### Requirement: The control is offered only where a real track and an account are both present

A like control SHALL be rendered on a surface only when that surface holds a service track id, the session is `Authenticated`, and the liked set has loaded — a control that cannot answer or change the account's likes SHALL be absent rather than drawn. It SHALL be offered on every surface that renders a track the service knows: `TrackRow`s in Collection's `Треки` tab, in search results, on the album and playlist screen and in the player's queue panel, and the player bar's NowPlaying zone. It SHALL NOT be offered on a row that stands in for content that does not exist. When the session is `Anonymous` the control SHALL be removed rather than disabled, dimmed or rendered inert.

#### Scenario: Search results offer the toggle

- **WHEN** search results render for an authenticated session
- **THEN** each result row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like

#### Scenario: The album and playlist screen offers the toggle

- **WHEN** an album or a playlist opens for an authenticated session whose liked set has loaded
- **THEN** each track row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like without starting playback

#### Scenario: The queue panel offers the toggle

- **WHEN** the queue panel is open for an authenticated session whose liked set has loaded
- **THEN** each queued row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like without skipping to that track

#### Scenario: The player bar offers the toggle

- **WHEN** a track is loaded in the player for an authenticated session
- **THEN** the NowPlaying zone's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like
- **AND** the same track's control in a visible track list renders the same state in the same frame

#### Scenario: A placeholder row offers nothing to like

- **WHEN** a row stands in for designed placeholder content rather than a service track
- **THEN** its like control carries no callback
- **AND** it shows no pointer cursor and no hover affordance

#### Scenario: An anonymous session sees no like control

- **WHEN** the session is `Anonymous`
- **THEN** no like control is rendered on any surface that offers one to an authenticated session
- **AND** what remains is a removal, not a greyed-out or inert heart
- **AND** no like or unlike request is issued from any surface

#### Scenario: A liked set that has not answered offers no control

- **WHEN** the session is `Authenticated` and the liked set is unloaded, still loading or failed
- **THEN** no like control is rendered on the surfaces that offer one
- **AND** the control appears without a restart once the set loads
- **AND** no click is accepted and silently discarded in the meantime
