## ADDED Requirements

### Requirement: The Artists tab renders the account's liked artists as a grid of inert artist cards

The `Артисты` tab SHALL be populated from the signed-in account's liked artists as published by the
library ViewModel of the `collection-sync-library` capability: the ordered `liked_artist_ids` of its
`CollectionSnapshot`, and one `ArtistSummary { id, name, cover_uri }` per id from its artist
hydration. This capability SHALL issue no request of its own for either — not for the ids and not
for the summaries — and SHALL NOT invent an endpoint.

The body SHALL be a grid of `ArtistCard`s, one per liked id, in the snapshot's order. Rows SHALL be
`h_flex gap space-l` with `items_start`, and rows SHALL be separated by `space-l`. Each card SHALL
be a `v_flex gap space-s` column 142 wide with `items_center`, holding a round cover 88 × 88 at
radius 44 above the artist's name at 12/500 `text-primary`, centred, on one line that clips rather
than wraps or widens the card. The cover SHALL draw the artist's artwork resolved through
`ymapi::cover_url` at a size that covers 176 device px, cropped to fill the circle and clipped to
it; with no `cover_uri`, or while the image has not arrived, or after its fetch failed, the circle
SHALL draw the `cover-placeholder` fill alone and the card's geometry SHALL NOT change.

A card SHALL be inert: no pointer cursor, no hover response, no click handler, and no activation
API on the widget through which one could be attached. The reason is recorded, not implied: the app
has no artist screen — `Route` has no artist variant and `ContextRef` names only playlists and
albums — and a control is drawn as a control exactly when it does something. A future
`artist-screen` capability is what adds the activation, and it adds it to the widget rather than
around it.

#### Scenario: A loaded library draws one card per liked artist, in order

- **WHEN** the snapshot has loaded with liked artist ids `[a, b, c]` and every summary has arrived
- **THEN** the `Артисты` body renders three `ArtistCard`s in the order `a`, `b`, `c`
- **AND** each shows its artist's name at 12/500 `text-primary` under an 88 px round cover
- **AND** the cards sit in rows at gap `space-l`, each card 142 wide with `items_center`
- **AND** no request for ids or summaries is issued by this capability

#### Scenario: A card whose summary has not arrived keeps its place

- **WHEN** the ids have loaded and the summary for `b` has not yet arrived
- **THEN** the grid still holds three cells in the order `a`, `b`, `c`
- **AND** cell `b` draws the placeholder circle with an empty name line at the card's full height
- **AND** the cells do not shift when `b`'s summary lands

#### Scenario: The cover is the artist's own artwork, or the placeholder

- **WHEN** a summary carries a `cover_uri`
- **THEN** its artwork is requested at the size covering 176 device px and drawn cropped to fill the
  circle, clipped to radius 44
- **AND** when a summary has no `cover_uri`, or the image has not arrived, or its fetch or decode
  failed, the circle draws the `cover-placeholder` fill alone
- **AND** the card's width and height are the same in both cases

#### Scenario: A card does nothing when clicked

- **WHEN** the pointer enters or presses an artist card
- **THEN** no pointer cursor is shown, no hover fill or opacity change is drawn, and no navigation,
  playback or request occurs
- **AND** `ArtistCard` exposes no `on_activate` or equivalent through which a caller could attach one

#### Scenario: A long name clips inside the card

- **WHEN** an artist's name is wider than 142 px at 12/500
- **THEN** the name is drawn on one line and clipped at the card's edge
- **AND** the card stays 142 wide and the row's other cards do not move

### Requirement: The Artists grid is windowed by row and its column count follows the available width

The grid's length is decided by a service response, so it SHALL be windowed as the
`render-performance` capability requires: the body SHALL be one self-scrolling list whose items are
*rows* of cards, framed by the route rather than nested in a scrolling column, and the number of
rows built in one frame SHALL be bounded by the height available and SHALL NOT grow with the number
of liked artists.

The number of cards per row SHALL be the largest count of 142-wide cards that fits the width
available to the body at `space-l` gaps, and never fewer than one. That count and the partition of
the ordered ids into rows SHALL be pure functions in the framework-free model layer, unit-testable
with no `App`, `Window` or `Context`. The width available SHALL be derived from the window's
viewport and the shell's declared chrome rather than measured after the fact, so the row shape is
known before the list is built. The per-item sizes SHALL be memoised on the row count and the row
heights, and SHALL NOT be rebuilt on a frame in which neither moved.

Every row item SHALL declare its own height — the card's height, plus the `space-l` row gap for
every row after the first — and the horizontal inset and bottom padding of the scroll area SHALL be
carried by the list itself, as the route's other windowed body already does.

#### Scenario: Six columns at the designed window width

- **WHEN** the window is at its designed 1100 × 720 and the `Артисты` tab shows a loaded grid
- **THEN** each full row holds six cards, which is what `Screen - Collection` draws
- **AND** the first row starts at the scroll area's left inset and the sixth card ends inside its
  right inset

#### Scenario: Fewer columns in a narrower window

- **WHEN** the window is resized to its minimum width and the grid re-renders
- **THEN** each full row holds as many 142-wide cards as fit at `space-l` gaps, and at least one
- **AND** no row is wider than the body, so no card is clipped at the right edge
- **AND** the ids are re-partitioned into rows in the same order, with no id dropped or duplicated

#### Scenario: Per-frame work does not grow with the number of artists

- **WHEN** the account has liked enough artists that most rows are out of view
- **THEN** only the rows within or near the viewport are built in a frame
- **AND** the same bound holds when the account has several times as many liked artists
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

### Requirement: The Artists tab represents loading, failure, emptiness and anonymity as distinct states

The `Артисты` tab SHALL render four states that are not the grid, each with its own rendering and
none of them a windowed list, because each is a fixed amount of content. The tab row above the body
SHALL remain rendered and selectable in every one of them.

- **Loading** — while the snapshot is loading, or while the snapshot has loaded and the artist
  hydration has not finished for any id — SHALL render the shared pulsing skeleton as one row of
  round 88 px cover blocks over name bars, at the column count the grid would use, in the place the
  first row will land. No sentence SHALL be drawn beside it, and the row SHALL NOT claim a length:
  it is one row however many artists are coming.
- **Failure** — when the snapshot failed, or the artist hydration failed — SHALL render the shared
  empty state with the `cloud-off` icon, the title `"Не удалось загрузить исполнителей"`, the
  shared connection hint as its detail, and one primary action labelled `"Повторить"` that invokes
  the library ViewModel's retry command. The wording SHALL NOT claim the collection is empty.
- **Empty** — when the snapshot loaded with no liked artist id — SHALL render the shared empty
  state with the `artist` icon, the title `"В коллекции пока нет исполнителей"` and the detail
  `"Отмечайте исполнителей сердечком, чтобы они появились здесь"`, with no action, because
  nothing failed and there is nothing to retry.
- **Anonymous** — while the session is `Anonymous` — SHALL render the same sign-in invitation the
  Collection route draws for its other account-bound content, `"Войдите, чтобы увидеть свою
  коллекцию"` with an action labelled `"Войти"` that invokes the session's sign-in command, and
  SHALL issue no account-bound request. The tab is account-bound: `CollectionTab::Artists` SHALL
  report `requires_account`, and `is_implemented`, and SHALL have no provisional subtitle.

The transitions between the four and the grid SHALL follow the library ViewModel's state alone:
selecting the tab asks the ViewModel to ensure the library is loaded, which is idempotent, and a
sign-in fills the tab without a manual refresh while a sign-out clears it on the same frame.

#### Scenario: In-flight work is the skeleton row

- **WHEN** the `Артисты` tab shows while the snapshot is loading, or while it has loaded and no
  artist summary has arrived
- **THEN** one skeleton row of round cover blocks over name bars renders where the first row of
  cards will land, at the grid's column count
- **AND** no status sentence is drawn beside it
- **AND** the tab row still renders and every tab is still selectable

#### Scenario: A failed snapshot offers retry and stays usable

- **WHEN** the snapshot request fails, or the artist hydration fails
- **THEN** the empty state renders with the `cloud-off` icon, reading
  `"Не удалось загрузить исполнителей"` over the shared connection hint, with a primary action
  labelled `"Повторить"`
- **AND** activating `"Повторить"` invokes the library ViewModel's retry command and the body
  returns to the skeleton row
- **AND** the tab row, the other tabs and the rest of the app remain usable
- **AND** the failure is a state on the ViewModel, never a panic

#### Scenario: A genuinely empty set of liked artists

- **WHEN** the snapshot loads with no liked artist id
- **THEN** the empty state renders with the `artist` icon, reading
  `"В коллекции пока нет исполнителей"` with the detail
  `"Отмечайте исполнителей сердечком, чтобы они появились здесь"`
- **AND** no retry action is offered and nothing on screen suggests a request failed

#### Scenario: Anonymous user opens the Artists tab

- **WHEN** an anonymous user selects `Артисты`
- **THEN** the body renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled
  `"Войти"`
- **AND** no snapshot or artist request is issued
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the tab and signing out clears it

- **WHEN** the session becomes `Authenticated` while `Артисты` is showing
- **THEN** the skeleton row, then the grid, replace the invitation without a re-navigation
- **AND** when the session returns to `Anonymous`, the invitation replaces the grid on the same
  frame and no card from the previous account remains on screen

#### Scenario: The tab is no longer provisional

- **WHEN** `CollectionTab::Artists` is asked whether it is implemented and whether it requires an
  account
- **THEN** both answers are true and its provisional subtitle is `None`
- **AND** `"Раздел ещё не готов"` renders for this tab in no session state

### Requirement: Selecting the Artists tab starts at the top and its scroll offset moves only on the tab-selection path

The `Артисты` grid's scroll offset SHALL be a pixel offset on a handle the view owns, so it
survives navigating away and back, and SHALL be written in exactly one place: the route's existing
reset on the tab-selection path, which a retry and a session change also take. A hydration
arrival, a cover landing and a re-render SHALL NOT move it.

#### Scenario: Selecting the tab starts at the top

- **WHEN** the user has scrolled part-way down another tab and selects `Артисты`
- **THEN** the grid renders from its first row
- **AND** selecting another tab and returning also renders from the first row

#### Scenario: Hydration does not move the grid

- **WHEN** the user has scrolled part-way down the grid and an artist summary or a cover arrives
- **THEN** the scroll offset is unchanged
- **AND** the user is not returned to the top

#### Scenario: A retry or a session change returns to the top

- **WHEN** the grid is reloaded after `"Повторить"`, a sign-in or a sign-out
- **THEN** the scroll offset returns to the top through the same reset the tab switch uses
- **AND** the grid rendered is the newly loaded one, not a mixture of the old and the new
