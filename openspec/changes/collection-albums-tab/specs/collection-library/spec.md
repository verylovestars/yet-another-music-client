## ADDED Requirements

### Requirement: The Albums tab renders the account's liked albums as a grid of ShelfCards

The `Альбомы` tab SHALL be populated from the signed-in account's liked albums as published by the
library ViewModel of the `collection-sync-library` capability: the ordered `liked_album_ids` of its
`CollectionSnapshot`, and one `AlbumSummary { context: ContextRef::Album { id }, title, artists,
cover_uri }` per id from its album hydration. This capability SHALL issue no request of its own —
not for the ids and not for the summaries — and SHALL NOT invent an endpoint. The order rendered
SHALL be the snapshot's order; this capability SHALL NOT sort, group or otherwise reorder it.

The body SHALL be a grid of `ui::ShelfCard`s, one per liked id, drawn as the same widget Home's
shelves draw (`packages/ui/src/shelf_card.rs`) rather than as a second card type. Each card SHALL be
128 wide — the width `Screen - Collection` gives its own cards — holding a square cover at
`radius-l` above the album's title at 13/600 `text-primary` and its artists line at 12/normal
`text-tertiary`. The artists line SHALL be the summary's artists joined with `", "` by a pure
function in the framework-free model layer, and SHALL be absent when the summary names no artist
rather than rendered as an empty line. Cards SHALL sit in rows laid out `h_flex gap space-l` with
`items_start`, and rows SHALL be separated by `space-l`.

The cover SHALL draw the album's artwork resolved through `ymapi::cover_url` at the smallest named
size that covers 256 device px, cropped to fill the square and clipped to it. With no `cover_uri`,
or while the image has not arrived, or after its fetch or decode failed, the square SHALL draw the
`cover-placeholder` fill alone and the card's geometry SHALL NOT change — the three cases are one
rendering, as the `cover-art` capability requires.

#### Scenario: A loaded library draws one card per liked album, in order

- **WHEN** the snapshot has loaded with liked album ids `[a, b, c]` and every summary has arrived
- **THEN** the `Альбомы` body renders three `ui::ShelfCard`s in the order `a`, `b`, `c`
- **AND** each shows its album's title at 13/600 `text-primary` over its artists line at 12/normal
  `text-tertiary`, under a square cover at `radius-l`
- **AND** the cards sit in rows at gap `space-l` with `items_start`, each card 128 wide
- **AND** no request for ids or summaries is issued by this capability

#### Scenario: The card is the shared widget, not a copy of it

- **WHEN** an album card renders in `Альбомы` and a shelf card renders on Home
- **THEN** both are `ui::ShelfCard` with the same cover treatment and the same two type scales
- **AND** this capability states no colour token, radius or type scale of its own for the card
- **AND** Home's cards are unchanged by anything this change adds to the widget

#### Scenario: A card whose summary has not arrived keeps its place

- **WHEN** the ids have loaded and the summary for `b` has not yet arrived
- **THEN** the grid still holds three cells in the order `a`, `b`, `c`
- **AND** cell `b` draws the placeholder square with no title and no artists line, at the card's full
  height
- **AND** the cells do not shift when `b`'s summary lands

#### Scenario: An album with no artists draws no second line

- **WHEN** a summary names no artist
- **THEN** the card renders its title alone and no empty subtitle line is drawn
- **AND** the card's height is the same as that of a card with an artists line

#### Scenario: The cover is the album's own artwork, or the placeholder

- **WHEN** a summary carries a `cover_uri`
- **THEN** its artwork is requested at the smallest named size covering 256 device px and drawn
  cropped to fill the square, clipped to `radius-l`
- **AND** when a summary has no `cover_uri`, or the image has not arrived, or its fetch or decode
  failed, the square draws the `cover-placeholder` fill alone
- **AND** the card's width and height are the same in all of those cases

#### Scenario: Only the visible window requests covers

- **WHEN** a grid of many liked albums is scrolled
- **THEN** only the cards the windowed list builds for the current range request covers
- **AND** the number of covers requested does not grow with the number of liked albums

### Requirement: Activating an album card opens the album screen and plays nothing

Activating a card in `Альбомы` SHALL navigate to `Route::Context(ContextRef::Album { id })` through
the app ViewModel's navigate command, with the id the card's own `AlbumSummary` carries — the same
one-line wiring Home's recent rail already uses (`packages/desktop/src/views/home.rs:500-527`). The
route exists (`packages/desktop/src/model/route.rs:29`) and the album screen behind it is the
`playlist-screen` capability's; this capability SHALL NOT restate what that screen renders.

Activation SHALL NOT touch the player: no queue SHALL be set, no track SHALL become current and the
transport SHALL NOT change, because the card stands for an album and the screen it opens is where
playing one is decided. `Альбомы` SHALL offer no play control of its own — no per-card play scrim, no
`"Слушать всё"` and no track count — and no dimmed or disabled substitute for one SHALL be drawn.

A card whose summary has not arrived SHALL still be activatable, because its id is known from the
snapshot and the id is the whole of the route.

#### Scenario: Activating a card opens its album

- **WHEN** the user activates the card for album `id`
- **THEN** the app ViewModel's navigate command is called with `Route::Context(ContextRef::Album { id })`
- **AND** the album screen replaces Collection, and the rail keeps lighting `Коллекция` as the origin
- **AND** the player's queue, current track and transport are unchanged

#### Scenario: The tab has no play control

- **WHEN** the `Альбомы` tab renders in any of its states
- **THEN** no `"Слушать всё"` pill, no track count and no per-card play scrim is drawn
- **AND** no greyed or disabled variant of any of them is drawn
- **AND** no player command is issued from this tab

#### Scenario: An unhydrated card still opens

- **WHEN** the user activates a card whose summary has not yet arrived
- **THEN** navigation happens with the id from the snapshot
- **AND** the album screen loads its own detail, as it does when reached from anywhere else

#### Scenario: Liking and unliking an album is not offered

- **WHEN** the pointer enters an album card
- **THEN** no like control and no context menu appears on it
- **AND** the tab offers no way to remove an album from the collection, because no wrapped endpoint
  exists for one

### Requirement: The Albums grid is windowed by row and its column count follows the available width

The grid's length is decided by a service response, so it SHALL be windowed as the
`render-performance` capability requires: the body SHALL be one self-scrolling list whose items are
*rows* of cards, framed by the route rather than nested in a scrolling column, and the number of rows
built in one frame SHALL be bounded by the height available and SHALL NOT grow with the number of
liked albums.

The number of cards per row SHALL be the largest count of 128-wide cards that fits the width
available to the body at `space-l` gaps, and never fewer than one. That count and the partition of
the ordered ids into rows SHALL be pure functions in the framework-free model layer, unit-testable
with no `App`, `Window` or `Context`. The width available SHALL be derived from the window's viewport
and the shell's declared chrome rather than measured after the fact, so the row shape is known before
the list is built.

Every item entering the list SHALL declare a height that its text cannot change: a row's height SHALL
be the card's own height, plus the `space-l` row gap for every row after the first, and the card's
height SHALL be an explicit function of its width — the cover square, the `space-s` gap, and the two
text lines at their declared line heights — asserted against that geometry by a test rather than
measured from a screenshot. Both text lines SHALL therefore be constrained to one line each, clipped
rather than wrapped. The per-item sizes SHALL be memoised on the row count and the row heights and
SHALL NOT be rebuilt on a frame in which neither moved. The horizontal inset and bottom padding of
the scroll area SHALL be carried by the list itself, as the route's other windowed body already does.

#### Scenario: Six columns at the designed window width

- **WHEN** the window is at its designed 1100 × 720 and the `Альбомы` tab shows a loaded grid
- **THEN** each full row holds six cards
- **AND** the first card starts at the scroll area's left inset and the sixth ends inside its right
  inset

#### Scenario: Fewer columns in a narrower window

- **WHEN** the window is resized to its minimum width and the grid re-renders
- **THEN** each full row holds as many 128-wide cards as fit at `space-l` gaps, and at least one
- **AND** no row is wider than the body, so no card is clipped at the right edge
- **AND** the ids are re-partitioned into rows in the same order, with no id dropped or duplicated

#### Scenario: A card's height cannot be changed by its text

- **WHEN** an album's title or artists line is wider than 128 px at its type scale
- **THEN** the line is drawn on one line and clipped at the card's edge
- **AND** the card's height is identical to that of a card with short text, and to the height the
  windowed list declared for its row
- **AND** a change to the card's padding, gap or type scales fails the test that ties its declared
  height to that geometry

#### Scenario: Per-frame work does not grow with the number of albums

- **WHEN** the account has liked enough albums that most rows are out of view
- **THEN** only the rows within or near the viewport are built in a frame
- **AND** the same bound holds when the account has several times as many liked albums
- **AND** scrolling from the first row to the last brings every row into view, none skipped or
  duplicated, and the scrollbar's extent corresponds to the whole grid

#### Scenario: The size vector is shared until its shape moves

- **WHEN** the grid renders twice with the same row count and the same row heights
- **THEN** the second frame reuses the first frame's size vector rather than allocating a new one
- **AND** a change in the row count, from a resize or a changed id list, builds a new one

#### Scenario: One scrolling surface

- **WHEN** the loaded grid is on screen
- **THEN** the body is the route's framing form around the windowed list, and the list is the only
  element that scrolls
- **AND** one wheel notch moves the grid once

### Requirement: The Albums tab represents loading, failure, emptiness and anonymity as distinct states

The `Альбомы` tab SHALL render four states that are not the grid, each with its own rendering and
none of them a windowed list, because each is a fixed amount of content. The tab row SHALL remain
rendered and every tab SHALL remain selectable in all four.

- **Loading** — while the snapshot is loading, or while the snapshot has loaded and no album summary
  has arrived — SHALL render the shared pulsing skeleton as one row of square cover blocks over title
  and subtitle bars, at the column count the grid would use, in the place the first row will land. No
  status sentence SHALL be drawn beside it, and the skeleton SHALL NOT claim a length: it is one row
  however many albums are coming.
- **Failure** — when the snapshot failed, or the album hydration failed — SHALL render the shared
  empty state with the `cloud-off` icon, the title `"Не удалось загрузить альбомы"`, the shared
  connection hint as its detail, and one primary action labelled `"Повторить"` that invokes the
  library ViewModel's retry command. The wording SHALL NOT claim the collection is empty.
- **Empty** — when the snapshot loaded with no liked album id — SHALL render the shared empty state
  with the `album` icon, the title `"В коллекции пока нет альбомов"` and the detail
  `"Отмечайте альбомы сердечком, чтобы они появились здесь"`, with no action, because nothing failed
  and there is nothing to retry.
- **Anonymous** — while the session is `Anonymous` — SHALL render the same sign-in invitation the
  Collection route draws for its other account-bound content, `"Войдите, чтобы увидеть свою
  коллекцию"` with an action labelled `"Войти"`, and SHALL issue no account-bound request.

The tab is account-bound and implemented: `CollectionTab::Albums` SHALL report `requires_account`,
SHALL report `is_implemented`, and SHALL have no provisional subtitle. Transitions between the four
states and the grid SHALL follow the library ViewModel's state alone: selecting the tab asks that
ViewModel to ensure the library is loaded, which is idempotent, so re-selecting the tab issues no
second request.

#### Scenario: In-flight work is the skeleton row

- **WHEN** the `Альбомы` tab shows while the snapshot is loading, or while it has loaded and no album
  summary has arrived
- **THEN** one skeleton row of square cover blocks over title and subtitle bars renders where the
  first row of cards will land, at the grid's column count
- **AND** no status sentence is drawn beside it
- **AND** the tab row still renders and every tab is still selectable

#### Scenario: A failed load offers retry and stays usable

- **WHEN** the snapshot request fails, or the album hydration fails
- **THEN** the empty state renders with the `cloud-off` icon, reading
  `"Не удалось загрузить альбомы"` over the shared connection hint, with a primary action labelled
  `"Повторить"`
- **AND** activating `"Повторить"` invokes the library ViewModel's retry command and the body returns
  to the skeleton row
- **AND** the tab row, the other tabs and the rest of the app remain usable
- **AND** the failure is a state on the ViewModel, never a panic
- **AND** the wording does not claim the collection is empty

#### Scenario: A genuinely empty set of liked albums

- **WHEN** the snapshot loads with no liked album id
- **THEN** the empty state renders with the `album` icon, reading `"В коллекции пока нет альбомов"`
  with the detail `"Отмечайте альбомы сердечком, чтобы они появились здесь"`
- **AND** no retry action is offered and nothing on screen suggests a request failed

#### Scenario: Anonymous user opens the Albums tab

- **WHEN** an anonymous user selects `Альбомы`
- **THEN** the body renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled `"Войти"`
- **AND** no snapshot and no album request is issued
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the tab and signing out clears it

- **WHEN** the session becomes `Authenticated` while `Альбомы` is showing
- **THEN** the skeleton row, then the grid, replace the invitation without a manual refresh and
  without re-navigating
- **AND** when the session returns to `Anonymous`, the invitation replaces the grid on the same frame
  and no album from the previous account remains on screen
- **AND** no further request is issued for the previous account

#### Scenario: The tab is no longer provisional

- **WHEN** `CollectionTab::Albums` is asked whether it is implemented and whether it requires an
  account
- **THEN** both answers are true and its provisional subtitle is `None`
- **AND** `"Раздел ещё не готов"` renders for this tab in no session state
- **AND** the provisional placeholder still renders for whichever of `Плейлисты` and `Артисты` has
  not yet landed

#### Scenario: Re-selecting the tab issues no second request

- **WHEN** the user selects `Альбомы`, moves to another tab and selects it again with the library
  already loaded
- **THEN** the grid renders from the loaded state
- **AND** no snapshot or album request is issued for the second selection

### Requirement: The Albums grid starts at the top and its scroll offset moves only on the tab-selection path

The `Альбомы` grid's scroll offset SHALL be a pixel offset on a handle the view owns, so it survives
navigating away and back, and SHALL be written in exactly one place: the route's existing reset on
the tab-selection path, which a retry and a session change also take. An album summary arriving, a
cover landing and a plain re-render SHALL NOT move it.

#### Scenario: Selecting the tab starts at the top

- **WHEN** the user has scrolled part-way down another tab and selects `Альбомы`
- **THEN** the grid renders from its first row
- **AND** selecting another tab and returning also renders from the first row

#### Scenario: Hydration does not move the grid

- **WHEN** the user has scrolled part-way down the grid and an album summary or a cover arrives
- **THEN** the scroll offset is unchanged
- **AND** the user is not returned to the top

#### Scenario: A retry or a session change returns to the top

- **WHEN** the grid is reloaded after `"Повторить"`, a sign-in or a sign-out
- **THEN** the scroll offset returns to the top through the same reset the tab switch uses
- **AND** the grid rendered is the newly loaded one, not a mixture of the old and the new
