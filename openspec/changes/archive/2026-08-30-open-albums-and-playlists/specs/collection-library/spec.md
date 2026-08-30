## MODIFIED Requirements

### Requirement: An unimplemented tab is never presented as an empty collection

`Артисты` has no implementation. It SHALL render an explicitly provisional placeholder that names
the tab and states that it is not ready yet, SHALL issue no content request, SHALL NOT render an
empty list, and SHALL NOT use any wording that reports the user's library as empty. The placeholder
SHALL be identical in both session states, because the tab is unavailable to everyone rather than
gated on an account.

`Альбомы` and `Плейлисты` are implemented by this change and SHALL NOT render that placeholder. They
are covered by the requirements below, including the rule that an empty library and a failed fetch
are different states which never render alike — so removing their placeholder does not weaken the
guarantee this requirement exists for. The tab count does not change: there are still four tabs, in
the same order, with the same labels.

#### Scenario: A provisional tab states what it is

- **WHEN** the user selects `Артисты`
- **THEN** the body renders `"Раздел ещё не готов"` as its title with `"Артисты появятся позже"` beneath it
- **AND** no request is issued for that tab

#### Scenario: Not-implemented is never reported as empty

- **WHEN** `Артисты` renders
- **THEN** nothing on screen states or implies that the user has no artists
- **AND** the empty-collection copy used by `Треки` is not reused for it
- **AND** the rendering does not read as a failure either

#### Scenario: The provisional tab does not depend on the session

- **WHEN** `Артисты` renders for an anonymous session and for an authenticated session
- **THEN** the rendering is identical in both
- **AND** a guest is not told that a missing feature is a missing account

#### Scenario: An implemented tab no longer apologises

- **WHEN** the user selects `Альбомы` or `Плейлисты` with an account bound
- **THEN** neither `"Раздел ещё не готов"` nor `"появятся позже"` appears
- **AND** the tab shows its loading, loaded, empty or failed state instead

### Requirement: Collection is coherent without an account and clears when the account goes away

The Collection route SHALL render a coherent screen for an anonymous session: the same toolbar and
the same four tabs, with the body of every account-bound tab replaced by a sign-in invitation and a
route into sign-in. No account-bound request SHALL be issued while the session is anonymous. When
the session becomes `Authenticated`, the selected tab's content SHALL fill without a manual refresh
or re-navigation. When the session returns to `Anonymous`, all account-bound content SHALL be dropped
from state and from the screen.

`Альбомы` and `Плейлисты` are account-bound exactly as `Треки` is: the endpoints behind them are
addressed by user id and refuse without one. They SHALL therefore show the same invitation, issue no
request while anonymous, and be dropped on sign-out in the same frame as the tracks are.

#### Scenario: Anonymous user opens Collection

- **WHEN** an anonymous user opens Collection
- **THEN** the toolbar renders with all four tabs styled exactly as they are for a signed-in user
- **AND** the body of `Треки`, `Альбомы` and `Плейлисты` renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled `"Войти"`
- **AND** no liked-tracks, liked-albums or liked-playlists request is issued
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the selected tab

- **WHEN** the session transitions to `Authenticated`, whether from this screen's `"Войти"` action or from anywhere else in the app
- **THEN** the load command for the selected tab runs
- **AND** the loading state, then the loaded content, replace the invitation without a manual refresh and without re-navigating

#### Scenario: Signing out clears account-bound content

- **WHEN** the session returns to `Anonymous` while Collection is open
- **THEN** the loaded ids, rows and library entries are dropped from the ViewModel's state
- **AND** the sign-in invitation replaces the body on the same frame
- **AND** no track, album or playlist from the previous account remains on screen
- **AND** no further request is issued for the previous account

## ADDED Requirements

### Requirement: `Альбомы` and `Плейлисты` read the account's library through wrapped endpoints only

Both tabs SHALL obtain their content through `ymapi` methods. No view and no ViewModel SHALL build a
URL, name a host, name a path segment, or hold the account's user id. The user id these endpoints are
addressed by SHALL stay inside `ymapi`; it SHALL NOT be added to the account summary and SHALL NOT be
exposed by any accessor.

Each tab's content SHALL be obtained in the smallest number of requests the service permits. The
number of requests SHALL NOT grow with the number of entries: an endpoint that returns only ids
SHALL NOT be used where the same endpoint can return the entries whole.

Each entry SHALL reduce to exactly four things — the entity's identity, a title, an optional subtitle
and an optional cover URI — and SHALL be the same reduced type for an album as for a playlist. The
subtitle's wording is decided where the entry is reduced, not where it is drawn.

#### Scenario: No URL leaves the API crate

- **WHEN** either tab loads
- **THEN** every request is issued by a `ymapi` method
- **AND** no string containing a host, a path segment or a user id exists in `packages/desktop`
- **AND** the account summary carries no user id

#### Scenario: A library loads without a fan-out per card

- **WHEN** a library of many albums or playlists loads
- **THEN** the number of requests does not grow with the number of entries
- **AND** no request is issued per entry
- **AND** no second request is issued to turn an id into something drawable

#### Scenario: One reduced type

- **WHEN** an album entry and a playlist entry are both loaded
- **THEN** both are the same reduced type carrying an identity, a title, an optional subtitle and an optional cover URI
- **AND** neither carries a field the other does not

### Requirement: Both library tabs have the same four states, and empty is not failure

Each of `Альбомы` and `Плейлисты` SHALL have four distinct observable states — nothing asked for yet,
in flight, loaded, and failed — and SHALL render each differently. A loaded-but-empty library SHALL
NOT render as a failure and SHALL offer no retry; a failure SHALL say the content could not be loaded
and SHALL offer a retry that can be activated repeatedly without accumulating notices.

The two tabs' states SHALL be independent: a failure in one SHALL NOT be shown in the other, and
loading one SHALL NOT discard the other's loaded content.

Selecting a tab whose content is already loaded SHALL issue no request.

#### Scenario: In flight

- **WHEN** a tab's content has been requested and has not returned
- **THEN** the pending state is readable from the ViewModel and rendered
- **AND** it is distinguishable from an empty result and from a failure
- **AND** the toolbar and the tabs stay usable

#### Scenario: An empty library

- **WHEN** the account has liked no albums
- **THEN** `Альбомы` says so in its own words
- **AND** it does not read as a failure and offers no retry
- **AND** it does not reuse the not-implemented wording

#### Scenario: A failed load

- **WHEN** the request for a tab fails
- **THEN** the failure is recorded as a state for that tab alone
- **AND** the tab says the content could not be loaded and offers a retry
- **AND** activating a retry that fails again returns to the failed state rather than adding a second notice
- **AND** the other tab's content is unaffected

#### Scenario: Re-selecting a loaded tab

- **WHEN** the user leaves a loaded tab and returns to it
- **THEN** the content is still there
- **AND** no request is issued

### Requirement: Both library tabs render cards, and every card opens its entity

Each entry SHALL render as a `ui::ShelfCard` — whose anatomy, states and intents are the
`entity-card` capability's and SHALL NOT be restated here — laid out as rows of cards in the tab's
scrolling body, one scrolling surface for the screen.

Activating a card SHALL navigate to that entity's route, carrying its identity. Collection SHALL NOT
decide what that screen shows.

The row's cards-per-row count SHALL be a fixed number rather than one measured from the resolved
width of the content card during render, and the last row SHALL be allowed to be short rather than
padded with empty cards.

Each card's element id SHALL be derived from the entity's identity with a Collection-specific prefix.

#### Scenario: Opening an album

- **WHEN** a card in `Альбомы` is activated
- **THEN** the route becomes that album's route carrying its identity
- **AND** the playlist/album screen renders in the content card
- **AND** the rail gains no destination

#### Scenario: Back returns to Collection

- **WHEN** an entity opened from Collection is closed with the back control
- **THEN** the route returns to Collection
- **AND** while the entity was showing, the `Коллекция` rail pill carried the showing rendering

#### Scenario: The last row is short

- **WHEN** the number of entries is not a multiple of the cards-per-row count
- **THEN** the final row holds fewer cards
- **AND** no empty or placeholder card is drawn to fill it

#### Scenario: Two entities with the same title

- **WHEN** two entries in a tab have identical titles
- **THEN** their cards have different element ids
- **AND** hovering one does not change the other

### Requirement: A card's play control plays the whole entity without leaving Collection

Activating a card's play control SHALL fetch that entity's tracks and hand them to the player as one
ordered queue starting at the first, and SHALL NOT change the route. It SHALL NOT be a shortcut that
opens the entity and then plays it: what plays SHALL be identical to what the entity's own screen
would play.

While that fetch is in flight the originating card SHALL show its pending form, and no other card
SHALL. A failure SHALL be reported on the screen rather than swallowed, SHALL leave the player's
current queue untouched, and SHALL leave the card usable.

Activating a second card's play control while a fetch is in flight SHALL supersede the first: at most
one such fetch SHALL be outstanding, and a superseded response SHALL NOT reach the player.

#### Scenario: Playing from a card

- **WHEN** a card's play control is activated
- **THEN** the player's queue becomes that entity's full ordered track list starting at the first track
- **AND** the route is still Collection
- **AND** the transport advances to the second track when the first ends

#### Scenario: While it is fetching

- **WHEN** the fetch behind a card's play control has not returned
- **THEN** that card shows its pending form
- **AND** no other card does
- **AND** the tab stays scrollable and the other cards stay activatable

#### Scenario: The fetch fails

- **WHEN** the fetch behind a card's play control fails
- **THEN** the screen says so
- **AND** the player's current queue and playback are unchanged
- **AND** the card returns to its resting form and can be activated again

#### Scenario: A second play supersedes the first

- **WHEN** a second card's play control is activated before the first fetch returns
- **THEN** the first response does not reach the player
- **AND** only the second card shows the pending form
- **AND** the queue that plays is the second entity's

#### Scenario: Play does not open

- **WHEN** a card's play control is activated
- **THEN** the route does not change
- **AND** the entity's screen is not shown
