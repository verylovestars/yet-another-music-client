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

## REMOVED Requirements

### Requirement: Collections sections are structural placeholders in this change

**Reason**: The requirement froze Collections content for the duration of the `guest-mode-and-auth` change, when no tab had a backing implementation. The `Треки` tab now performs a real request against the account's liked tracks and renders the result, so a blanket freeze on Collections content is false.

**Migration**: The rule that survives — that a tab without an implementation is never dressed up as an empty collection — is carried forward by `### Requirement: An unimplemented tab is never presented as an empty collection` in the `collection-library` capability, which applies it to `Альбомы`, `Плейлисты` and `Артисты` specifically. No behaviour is lost; the scope narrows from every section to the three unimplemented tabs.
