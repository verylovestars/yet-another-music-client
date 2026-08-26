## MODIFIED Requirements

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

### Requirement: Collections sections are structural placeholders in this change

Collections SHALL NOT render account-bound content as a structural placeholder once that content has a working implementation. The `Треки` tab performs a real content request against the account's liked tracks and renders the result, so the original blanket freeze on Collections content no longer holds.

Placeholder rendering SHALL be confined to the tabs that have no implementation — `Альбомы`, `Плейлисты` and `Артисты`. Each of those SHALL render an explicitly provisional placeholder that names the tab and states that it is not ready yet, SHALL NOT perform a content request, and SHALL NOT be presented as an empty collection or as a failure. A tab whose backing endpoint is simply unwrapped SHALL NOT be made to look like a library the user has not filled.

#### Scenario: The Tracks tab renders real content

- **WHEN** Collections renders with `Треки` selected and the session `Authenticated`
- **THEN** the account's liked tracks are requested and rendered as rows
- **AND** the tab is not a structural placeholder
- **AND** the absence of content, when the account has liked nothing, is reported as an empty collection and not as an error

#### Scenario: Unimplemented tabs render as provisional, not as empty

- **WHEN** Collections renders `Альбомы`, `Плейлисты` or `Артисты`, in either session state
- **THEN** each renders a provisional placeholder that names the tab and says it is not ready yet
- **AND** no content request is performed for that tab
- **AND** the placeholder is not worded as an empty collection
- **AND** the absence of content is not reported to the user as an error
