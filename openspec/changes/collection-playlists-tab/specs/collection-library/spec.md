## ADDED Requirements

### Requirement: The Плейлисты tab renders the designed card grid in one fixed order

The `Плейлисты` tab SHALL render a grid of cards at the design's 128 px card width, laid out in rows
at `space-l` horizontally and `space-l` vertically, in exactly one order that the tab SHALL NOT
re-sort: the `Создать плейлист` card first, then the account's own playlists in the order the service
returned them, then the playlists the account has liked in the order the collection snapshot lists
their refs.

Every playlist SHALL render as the existing `ui::ShelfCard` — its cover, its title, and a second line.
The second line SHALL be the owner's name for a playlist the account does not own, and the playlist's
track count in Russian for one it does own, using the same three-form agreement rule this capability
already states for the track count. A playlist whose owner has no name and whose track count is
unknown SHALL render with no second line rather than with a blank one.

The `Создать плейлист` card SHALL NOT be a `ShelfCard`. It SHALL be the design's own card: a 128 px
square filled `bg-sunken` behind a hairline border holding the `plus` glyph at 26 in `text-secondary`,
over `"Создать плейлист"` at 13/600 `text-primary` and `"Соберите свою подборку"` at 12
`text-tertiary`, the two lines separated by 2 px. It SHALL occupy the first cell of the first row
rather than sitting above or beside the grid.

The same playlist SHALL appear at most once. An entry whose owner-and-kind identity has already been
rendered SHALL be dropped, keeping the first occurrence, and an entry that is the signed-in account's
own liked-tracks playlist SHALL be dropped entirely, because that playlist has its own destination
elsewhere in the app.

#### Scenario: Card order and card kinds

- **WHEN** the `Плейлисты` tab renders for a signed-in account with own playlists and liked playlists loaded
- **THEN** the first cell is the `Создать плейлист` card
- **AND** the account's own playlists follow it in the order the service returned them
- **AND** the liked playlists follow those in the order the snapshot lists their refs
- **AND** every playlist is a `ui::ShelfCard` at 128 px, and none of the three groups is re-sorted

#### Scenario: The Create card is the designed card

- **WHEN** the `Создать плейлист` card renders
- **THEN** its square is 128 × 128 at `radius-l`, filled `bg-sunken` with a hairline border
- **AND** the `plus` glyph renders inside it at 26 in `text-secondary`
- **AND** `"Создать плейлист"` renders at 13/600 `text-primary` above `"Соберите свою подборку"` at 12 `text-tertiary`
- **AND** it is not a `ShelfCard` and draws no cover artwork

#### Scenario: The second line says what it can

- **WHEN** a liked playlist whose owner is named renders
- **THEN** its second line is that owner's name
- **AND** a playlist the account owns instead shows its track count with the noun agreeing in Russian
- **AND** a playlist with neither renders with no second line at all

#### Scenario: One playlist, one card

- **WHEN** a playlist appears both among the account's own playlists and among its liked ones
- **THEN** it renders once, in the owned group, at that group's position
- **AND** the account's own liked-tracks playlist renders no card in this grid
- **AND** no duplicate, greyed or repeated cell is drawn for either case

### Requirement: Liked playlists are hydrated per owner through a wrapped endpoint

The liked playlists' `(owner, kind)` refs SHALL come from the collection snapshot rather than being
fetched by this tab. Hydrating them into cards SHALL group the refs by owner and issue **one** request
per distinct owner, passing that owner's kinds together, rather than one request per playlist. The
results SHALL be reordered into the requested ref order before they are rendered, so the rendered
order is the snapshot's order and not the order the responses resolved in.

No request SHALL be issued against an endpoint that the vendored `yandex-music` crate does not expose,
and no endpoint SHALL be invented. A ref the service returns nothing for SHALL be dropped rather than
rendered as a blank or placeholder card, and its absence SHALL NOT be reported as a failure.

#### Scenario: Many refs, few requests

- **WHEN** the snapshot lists nine liked playlists belonging to three distinct owners
- **THEN** three requests are issued, one per owner, each carrying that owner's kinds together
- **AND** nine requests are not issued
- **AND** the tab issues no request of its own for the refs themselves

#### Scenario: Responses are reordered to the snapshot order

- **WHEN** the per-owner responses resolve in an order that differs from the snapshot's ref order
- **THEN** the union is reordered into the snapshot's ref order before rendering
- **AND** the rendered card order does not depend on which response arrived first

#### Scenario: A ref the service no longer answers for

- **WHEN** one requested playlist is missing from its owner's response
- **THEN** that ref renders no card
- **AND** the remaining cards render normally
- **AND** nothing on screen reports an error for the missing one

### Requirement: Activating a playlist card opens that playlist and plays nothing

Activating a playlist card SHALL navigate to that playlist's own route, carrying its owner and kind as
part of the route value. It SHALL NOT set the player's queue, current track or transport state: the
playlist screen is where playing one is decided. The `Создать плейлист` card SHALL NOT navigate.

A card that stands for a playlist the service has not confirmed yet SHALL NOT be activatable, and SHALL
draw neither a pointer cursor nor a hover fill, because it has no identity to navigate to.

#### Scenario: Opening a playlist

- **WHEN** the user activates a playlist card in the `Плейлисты` tab
- **THEN** the route becomes that playlist's route, carrying its owner and kind
- **AND** the playlist screen renders in place of Collection
- **AND** the player's queue, current track and transport state are unchanged, and no sound is produced

#### Scenario: A card with no identity does nothing

- **WHEN** a card standing for an unconfirmed playlist is clicked
- **THEN** no navigation occurs and no request is issued
- **AND** the card draws no pointer cursor and no hover fill

### Requirement: The Плейлисты grid is windowed in rows of cards

The number of cards is decided by a service response, so the grid SHALL be windowed: only the rows
within the visible range SHALL be built, and only those rows' cards SHALL request cover artwork. The
windowing unit SHALL be a row of cards, and every row SHALL have the same height independent of its
cards' text, so a title that wraps cannot change the row's height.

The number of cards per row SHALL be derived from the available width by a pure function in the
framework-free model layer, unit-testable with no `App`, `Window` or `Context`.

#### Scenario: Only visible rows are built

- **WHEN** an account with several hundred playlists opens the tab and scrolls
- **THEN** only the rows in the visible range are built
- **AND** the number of covers requested does not grow with the number of playlists
- **AND** the row height does not change with a card's title length

#### Scenario: Cards per row follows the width

- **WHEN** the available width changes
- **THEN** the number of cards per row is recomputed by the pure helper
- **AND** the helper returns at least one card per row for any width
- **AND** the helper is exercised by unit tests that construct no `App`, `Window` or `Context`

### Requirement: The Плейлисты tab's loading, empty, failed and anonymous states are distinct

The `Плейлисты` tab SHALL represent in-flight work, a genuinely empty result, a failed fetch and an
anonymous session as four distinct states, each with its own rendering, and none of them SHALL be the
provisional "not ready yet" placeholder.

While loading, the tab SHALL render a pulsing card skeleton in the grid's own shape. On failure it
SHALL render a failure state with the `cloud-off` glyph and an action labelled `"Повторить"` that
re-runs the library load, and SHALL NOT claim the account has no playlists. When the account genuinely
has none, it SHALL render an empty state with the `list-music` glyph and no retry, **with the
`Создать плейлист` card still rendered above it**, because an account with no playlists is exactly who
that card is for. For an anonymous session it SHALL render the same sign-in invitation the `Треки` tab
draws, SHALL render no `Создать плейлист` card, and SHALL issue no account-bound request.

#### Scenario: In-flight work is visible

- **WHEN** the account's playlists are being fetched
- **THEN** the tab renders a pulsing card skeleton laid out as the grid
- **AND** every tab in the tab row is still selectable
- **AND** nothing on screen reports a failure or an empty collection

#### Scenario: A failed fetch stays usable and offers retry

- **WHEN** the fetch fails for any reason
- **THEN** the tab renders the failure state with the `cloud-off` glyph and an action labelled `"Повторить"`
- **AND** activating it re-runs the library load and returns the tab to its loading state
- **AND** the rest of the app remains usable, and the failure is a state on a ViewModel rather than a panic
- **AND** the wording does not state or imply that the account has no playlists

#### Scenario: A genuinely empty result still offers creation

- **WHEN** the fetch succeeds and the account owns and has liked no playlists
- **THEN** the `Создать плейлист` card is still rendered
- **AND** an empty state with the `list-music` glyph renders beside or below it
- **AND** no retry action is offered, because nothing failed
- **AND** nothing on screen reads as an error

#### Scenario: Anonymous session

- **WHEN** an anonymous user selects `Плейлисты`
- **THEN** the same sign-in invitation the `Треки` tab draws is rendered
- **AND** no `Создать плейлист` card is rendered, because creation needs an account
- **AND** no account-bound request is issued
- **AND** signing in fills the grid without a manual refresh or re-navigation

#### Scenario: Signing out clears the grid

- **WHEN** the session returns to `Anonymous` while `Плейлисты` is showing
- **THEN** the loaded playlists are dropped from state and from the screen on the same frame
- **AND** no card from the previous account remains
- **AND** no further request is issued for the previous account

## MODIFIED Requirements

### Requirement: An unimplemented tab is never presented as an empty collection

`Артисты` has no implementation in this change. It SHALL render an explicitly provisional placeholder
that names the tab and states that it is not ready yet. It SHALL NOT issue a content request, SHALL
NOT render an empty list, and SHALL NOT use any wording that reports the user's library as empty. The
placeholder SHALL be identical in both session states, because the tab is unavailable to everyone
rather than gated on an account.

`Плейлисты` SHALL NOT render this placeholder: it has a body, four states of its own, and a create
control. Any tab that acquires a body SHALL leave this requirement, and a tab still listed here SHALL
have no request, no list and no empty-collection wording.

#### Scenario: A provisional tab states what it is

- **WHEN** the user selects `Артисты`
- **THEN** the body renders `"Раздел ещё не готов"` as its title with `"Артисты появятся позже"` beneath it
- **AND** no request is issued for that tab

#### Scenario: Плейлисты is no longer provisional

- **WHEN** the user selects `Плейлисты`
- **THEN** `"Раздел ещё не готов"` and `"Плейлисты появятся позже"` are not rendered
- **AND** the tab renders its grid, or one of its loading, empty, failed or anonymous states

#### Scenario: Not-implemented is never reported as empty

- **WHEN** a provisional tab renders
- **THEN** nothing on screen states or implies that the user has no artists
- **AND** the empty-collection copy used by `Треки` is not reused for it
- **AND** the rendering does not read as a failure either

#### Scenario: The provisional tabs do not depend on the session

- **WHEN** a provisional tab renders for an anonymous session and for an authenticated session
- **THEN** the rendering is identical in both
- **AND** signing in does not change it
- **AND** a guest is not told that a missing feature is a missing account
