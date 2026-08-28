## MODIFIED Requirements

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
