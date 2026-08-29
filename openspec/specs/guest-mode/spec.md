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

Content shown to an anonymous user SHALL come only from endpoints that succeed without a token. Endpoints that require a bound account SHALL NOT be called while the session is `Anonymous`, and their unavailability SHALL NOT surface as an error. This SHALL hold for account-bound **mutations** as well as reads: the liked-track fetch and both like mutations are account-bound, so while the session is `Anonymous` none of them is issued, and the control that would issue them is removed from every surface rather than disabled, dimmed or left inert.

Everything else in this requirement is unchanged: token-less endpoints are still used freely, an account-bound surface still renders its anonymous form instead of an error, and withheld surfaces still populate after sign-in without a restart.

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

#### Scenario: The like control is removed, not disabled

- **WHEN** the session is `Anonymous` and a surface that offers a like control for an authenticated user renders — a search result row or the player bar's NowPlaying zone
- **THEN** the like control is absent from the layout
- **AND** it is not a greyed-out heart, an inert heart or a heart that opens sign-in
- **AND** no gap or placeholder is left where it would have been

#### Scenario: No like state is fetched while anonymous

- **WHEN** the session is `Anonymous`
- **THEN** the liked track ids are not requested
- **AND** the liked-track state stays in its unloaded form, which is not rendered as a failure

#### Scenario: Signing out drops the like state and the controls

- **WHEN** the session returns to `Anonymous` while a search result list or a loaded track is on screen
- **THEN** the liked-track state is cleared and every like control is removed in the same frame
- **AND** no track's liked state from the previous account remains visible

### Requirement: Collections renders the same structure minus Favorites

The Collections route SHALL render the same toolbar and tab layout for anonymous and authenticated users — the same four tabs, in the same order, with the same active and idle styling. The account-bound content of the `Треки` tab SHALL be absent when the session is `Anonymous`, together with the track count and the Play-All action that describe it. The absence SHALL be a removal of that content, not a disabled or empty-state rendering of it: the anonymous body SHALL NOT be a greyed-out list, a dimmed pill, or a list rendered as though the collection were empty. What takes its place SHALL be a sign-in invitation carrying a route into sign-in, so the surface satisfies "Anonymous state is never a dead end" rather than leaving a hole where the list would be.

The section model this requirement was originally written against no longer exists: `Треки`, `Альбомы`, `Плейлисты` and `Артисты` replace it, and the single `Favorites` section is the `Треки` tab's body. The rule is unchanged in substance — account-bound content is removed rather than disabled — and it now applies to a tab body instead of a whole section, because the tab row itself is designed structure that must render identically in both states.

#### Scenario: Anonymous user opens Collections

- **WHEN** an anonymous user navigates to Collections
- **THEN** the page header and the whole toolbar render exactly as they do for an authenticated user, including all four tabs and their labels
- **AND** the account's liked-tracks list is not present in the layout
- **AND** the track count and the Play-All pill are not present either
- **AND** no gap, dimmed control or empty-list placeholder is left where the liked-tracks list would be
- **AND** a sign-in invitation with a route into sign-in occupies that body instead

#### Scenario: Favorites appears on sign-in

- **WHEN** the session transitions to `Authenticated` while Collections is open
- **THEN** the account's liked tracks are fetched and the list appears in the `Треки` tab without a manual refresh or re-navigation
- **AND** the track count and the Play-All pill appear with it
- **AND** the sign-in invitation is removed

#### Scenario: Signing out removes the account-bound content again

- **WHEN** the session returns to `Anonymous` while Collections is open
- **THEN** the liked-tracks list, the count and the Play-All pill are removed from state and from the screen
- **AND** the sign-in invitation returns in their place
- **AND** no track from the previous account remains visible

### Requirement: Constrained surfaces offer a route into sign-in

Every surface that is degraded because the session is `Anonymous` SHALL offer a way to reach sign-in from that surface.

#### Scenario: Sign-in reachable from the player constraint notice

- **WHEN** the player shows an anonymous playback constraint
- **THEN** activating the notice opens the sign-in surface

#### Scenario: Anonymous state is never a dead end

- **WHEN** an anonymous user encounters any capability they cannot use
- **THEN** the UI explains why in one sentence
- **AND** offers sign-in as the resolution

