# guest-mode Specification

## Purpose
TBD - created by archiving change guest-mode-and-auth. Update Purpose after archive.
## Requirements
### Requirement: Main screen is reachable without an account

An anonymous user SHALL reach the main screen and navigate the app's routes without signing in. Navigation SHALL NOT be gated on session state.

#### Scenario: Anonymous navigation

- **WHEN** an anonymous user selects any navbar destination
- **THEN** that route renders
- **AND** no sign-in prompt interrupts the navigation

### Requirement: Playback capability is read from response fields, not error codes

The API does not refuse restricted playback with an error status. It returns success and marks the restriction in the payload. The player SHALL therefore determine what it may play by reading the track's availability fields — at minimum `preview`, `previewDurationMs` and `availableFullWithoutPermission` — and SHALL NOT infer capability from HTTP status or from the absence of an error. The constraint that follows SHALL be shown as a pill occupying the player bar's right-hand cluster, in place of the repeat, volume and queue controls, in Russian.

#### Scenario: Restricted track returns success

- **WHEN** the client requests stream information for a track the current session may not play in full
- **THEN** the response is a success response carrying restriction fields
- **AND** the player reads those fields to decide what it may play
- **AND** the success response is not treated as permission to play the full track

#### Scenario: Anonymous user starts a track

- **WHEN** an anonymous user activates play on a track
- **THEN** the preview window the API grants a token-less client becomes the range the player may play
- **AND** the preview duration is taken from the response rather than hard-coded
- **AND** the constraint is shown in the player bar's right-hand cluster as a pill, replacing repeat, volume and queue rather than sitting beside them
- **AND** the pill's copy is Russian and states the preview length the response reported
- **AND** that pill is itself the route into sign-in

#### Scenario: The preview window bounds seeking, not audio

- **WHEN** a preview-limited track is loaded and the user seeks beyond the preview window
- **THEN** the position is clamped to the end of that window
- **AND** the clamp is derived from the reported preview duration, not from a hard-coded value
- **AND** audio output is specified elsewhere; nothing on this surface claims that sound is produced

#### Scenario: Constraint is shown before playback, not on hitting the limit

- **WHEN** a track is known to be preview-limited for the current session
- **THEN** the limit is visible on the player surface before the preview runs out
- **AND** reaching the end of the preview is not presented as an error or a crash
- **AND** the transport controls remain interactive

#### Scenario: Playback capability re-evaluated after sign-in

- **WHEN** the session transitions from `Anonymous` to `Authenticated`
- **THEN** the player re-evaluates playback capability from fresh response fields
- **AND** the constraint notice is removed if it no longer applies
- **AND** the repeat, volume and queue controls return to the slot the notice vacated

### Requirement: Anonymous browsing uses only token-less endpoints

Content shown to an anonymous user SHALL come only from endpoints that succeed without a token. Endpoints that require a bound account SHALL NOT be called while the session is `Anonymous`, and their unavailability SHALL NOT surface as an error.

#### Scenario: Account-bound endpoint is not called when anonymous

- **WHEN** a surface would normally populate from an endpoint that requires a bound account
- **AND** the session is `Anonymous`
- **THEN** that request is not issued
- **AND** the surface renders its anonymous form instead of an error state

#### Scenario: Token-less endpoints are used freely

- **WHEN** an anonymous user reaches a surface backed by an endpoint that succeeds without a token
- **THEN** that surface may populate normally
- **AND** signing in is not required to view it

#### Scenario: Account-bound surfaces populate after sign-in

- **WHEN** the session transitions to `Authenticated`
- **THEN** surfaces that were withheld because they require a bound account become available
- **AND** they populate without an app restart

### Requirement: Collections renders the same structure minus Favorites

The Collections route SHALL render the same section layout for anonymous and authenticated users, except that the Favorites section SHALL be absent when the session is `Anonymous`. The absence SHALL be a removal of the section, not a disabled or empty-state rendering of it.

#### Scenario: Anonymous user opens Collections

- **WHEN** an anonymous user navigates to Collections
- **THEN** the page header and every non-Favorites section render exactly as they do for an authenticated user
- **AND** the Favorites section is not present in the layout
- **AND** no gap or placeholder is left where Favorites would be

#### Scenario: Favorites appears on sign-in

- **WHEN** the session transitions to `Authenticated` while Collections is open
- **THEN** the Favorites section appears without a manual refresh or re-navigation

### Requirement: Collections sections are structural placeholders in this change

Collections SHALL render its sections as structural placeholders. This change SHALL NOT populate any section with content from the API, for either session state.

#### Scenario: Sections render without content

- **WHEN** Collections renders in either session state
- **THEN** each section renders its heading and layout
- **AND** no section performs a content request
- **AND** the absence of content is not reported to the user as an error

### Requirement: Constrained surfaces offer a route into sign-in

Every surface that is degraded because the session is `Anonymous` SHALL offer a way to reach sign-in from that surface.

#### Scenario: Sign-in reachable from the player constraint notice

- **WHEN** the player shows an anonymous playback constraint
- **THEN** activating the notice opens the sign-in surface

#### Scenario: Anonymous state is never a dead end

- **WHEN** an anonymous user encounters any capability they cannot use
- **THEN** the UI explains why in one sentence
- **AND** offers sign-in as the resolution

