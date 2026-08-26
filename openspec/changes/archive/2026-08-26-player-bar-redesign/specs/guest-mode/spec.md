## MODIFIED Requirements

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
