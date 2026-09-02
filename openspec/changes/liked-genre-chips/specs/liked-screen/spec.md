## ADDED Requirements

### Requirement: Every reduced track carries its album's genre id

`ymapi::TrackSummary` SHALL carry `genre: Option<String>`, the `genre` id of the track's **first**
album as the service names it (`yandex-music-0.7.0/src/model/album/mod.rs:39`), chosen by the same
first-album rule `album_id` already follows (`packages/ymapi/src/track.rs:33-36`). It SHALL be set
by both reductions — `From<&Track>` (`track.rs:39`) and the detail wire model's `WireTrack::reduce`
(`detail.rs:297`) — so a track hydrated through `YMApi::tracks` and the same track read from an
album or playlist body agree. It SHALL be `None` when the track names no album or the album names
no genre. The value SHALL be the service's id verbatim (`rusrap`, `electronics`), never a title, and
no request SHALL be issued to obtain it: it is read from the response the caller already has.

#### Scenario: A track with an album genre

- **WHEN** a `tracks` batch answers with a track whose first album carries `"genre": "rusrap"`
- **THEN** the reduced summary's `genre` is `Some("rusrap")`
- **AND** its `album_id` is that same album's id

#### Scenario: A track without one

- **WHEN** a track names no album, or its first album carries no `genre`
- **THEN** the summary's `genre` is `None`
- **AND** the track still reduces — the missing genre costs it a chip, not a row

#### Scenario: Both reductions agree

- **WHEN** one track is reduced through `YMApi::tracks` and again through `YMApi::context_detail`
- **THEN** both summaries carry the same `genre`

### Requirement: Genre titles come from the service's genre catalogue, read once

`ymapi` SHALL expose `YMApi::genres()` returning `Vec<GenreTitle { id: String, title: String }>`
from `GET /genres` (`yandex-music-0.7.0/src/api/common/get_genres.rs:22-24`). The response is a
tree — every genre carries `subGenres` (`model/common/genre.rs:24`) — and the result SHALL be that
tree **flattened**, so a leaf id such as `rusrap` is answered as readily as its root `rap`. The
title SHALL be the entry's `title` field as the service returns it (`genre.rs:13`), which is
Russian for this client; the app SHALL NOT translate, transliterate or title-case an id itself. An
entry lacking an id or a title SHALL be skipped rather than failing the list.

The request SHALL be read through a hand-written, fully optional wire model in `ymapi`, not through
`YandexMusicClient::get_genres`, whose `Genre` requires `weight`, `composerTop`, `images`,
`showInMenu` and — inside `radioIcon` — `backgroundColor` and `imageUrl` (`genre.rs:9-16`,
`model/info/icon.rs:6-7`), any one of which absent fails the **whole** list. The request SHALL NOT
be guarded by `require_account()`: the catalogue is not addressed by a user.

The Liked screen SHALL request the catalogue **at most once per process**, on its first load, and
SHALL retain the answer across reloads, session changes and navigations. A failed catalogue request
SHALL NOT fail the screen, SHALL NOT be reported as a notice and SHALL NOT offer a retry of its own:
the list, the text filter and every hero action work without it, and the next load of the screen
tries again.

#### Scenario: The tree is flattened

- **WHEN** the catalogue answers with `rap` carrying `subGenres: [rusrap, foreignrap]`
- **THEN** `genres()` yields entries for `rap`, `rusrap` and `foreignrap`, each with its own title
- **AND** a liked track whose album genre is `rusrap` resolves to `"Русский рэп"` and not to its
  parent's title

#### Scenario: An unreadable entry

- **WHEN** one entry in the catalogue has no `title` or no `id`
- **THEN** that entry is skipped
- **AND** every other entry is still returned
- **AND** the request is not reported as a failure

#### Scenario: One request per process

- **WHEN** the Liked screen is opened, left, and opened again, or its list is reloaded
- **THEN** `GET /genres` has been issued exactly once
- **AND** the chip titles are drawn from the retained answer

#### Scenario: The catalogue fails

- **WHEN** `GET /genres` fails while the liked ids and their metadata load normally
- **THEN** the track list, the filter field and the hero render exactly as they would otherwise
- **AND** no genre chip row is drawn, because no chip can be titled
- **AND** no failure copy, notice or retry names the catalogue

### Requirement: The Liked screen renders a genre chip row derived from the liked tracks

The Filter Row of the Liked screen SHALL carry, after the filter field and separated from it by
`space-m`, a chip row: an `h_flex` with gap `space-xs`, height 28, whose first chip reads `"Всё"` and
whose remaining chips name genres present among the hydrated rows. Each chip SHALL be
`ui::FilterChip` — height 28, radius 14, padding `[0,14]` (`packages/ui/src/filter_chip.rs:124-127`)
— in its **raised** tone: the active chip filled `surface-raise` with its label at 12/600 in
`text-primary`, an idle chip filled `bg-sunken` with its label at 12/normal in `text-secondary`, an
idle chip with a handler showing a pointer and `hover-overlay` under the pointer, the active chip
keeping its own fill under the pointer (`filter_chip.rs:76-85`). The Search route's chips SHALL be
unchanged by the tone's introduction.

A chip's label SHALL be the catalogue title for the genre id; a genre id with no catalogue title
SHALL NOT be drawn, neither as the raw id nor as placeholder text. The chip set SHALL be derived
from **all hydrated rows** — not from the rows the text filter currently leaves visible — so typing
into the field does not reorder or remove chips. Genres SHALL be ordered by the number of hydrated
rows carrying them, descending, ties broken by the order of first appearance in the liked id list,
and the set SHALL be capped at **four** genre chips after `"Всё"`, which is what the design draws
and what the row's width holds beside the 280 px field; the cap is a count, not a measurement.

The chip row SHALL be drawn only when at least one genre chip exists: a row holding `"Всё"` alone is
a control that filters nothing. It SHALL NOT be drawn while the library is loading, after a failure,
for a genuinely empty collection or for an anonymous session — the same states in which
`liked-tracks-screen` draws no filter field — and no dimmed or disabled variant SHALL be drawn in
those states. As hydration batches land the set SHALL grow and reorder in place; a batch SHALL NOT
move the scroll offset.

#### Scenario: The designed row

- **WHEN** the liked library is loaded and its hydrated rows carry `electronics` ×41, `rusrap` ×37,
  `pop` ×12, `rock` ×9 and `jazz` ×2, all titled by the catalogue
- **THEN** the row reads `Всё`, `Электроника`, `Русский рэп`, `Поп`, `Рок` in that order
- **AND** `jazz` is not drawn, because the cap is four
- **AND** `Всё` is the active chip and the four genre chips are idle

#### Scenario: Ties and untitled ids

- **WHEN** two genres carry the same number of rows
- **THEN** the one whose first row appears earlier in the liked id order comes first
- **AND** a genre id the catalogue does not title is skipped, and the next titled genre takes its
  place under the cap

#### Scenario: Typing does not move the chips

- **WHEN** the user types a query that leaves only `rusrap` rows visible
- **THEN** the chip row still shows the same chips in the same order
- **AND** only the track list narrows

#### Scenario: Nothing to filter by

- **WHEN** no hydrated row carries a titled genre — the catalogue failed, no batch has landed, or
  every album lacks a genre
- **THEN** no chip row is drawn, not even `"Всё"`
- **AND** the filter field is still drawn and still works

#### Scenario: Chips grow with hydration

- **WHEN** the first metadata batch has landed and later batches are still arriving
- **THEN** the chips reflect the rows that have arrived
- **AND** each further batch updates the set and order without changing the scroll offset

### Requirement: Selecting a genre narrows the rows locally, together with the text filter

The selected genre SHALL be observable state on `LikedVm` — `genre: Option<String>`, the service
id — written through the named command `select_genre(Option<String>)` from a chip's click and from
nowhere else. Activating `"Всё"` SHALL write `None`; activating the already-active chip SHALL change
nothing and schedule no repaint. A change of genre SHALL issue no request and SHALL NOT be debounced.

The visible rows SHALL be those that satisfy **both** filters: the text filter as
`liked-tracks-screen` states it (trimmed, case-folded, `ё` folded, over title and artists) **and**,
when a genre is selected, `row.genre == Some(genre)`. The combination SHALL be one pure function in
the framework-free model layer — `LibraryState::filtered(query, genre)` — unit-testable with no
`App`, `Window` or `Context`, and with neither filter in force it SHALL hand back the library's own
rows and ids, shared rather than copied. The visible rows and their queue ids SHALL be recomputed when
the genre changes, when the text changes and when the library is replaced, and never during
rendering. The track count, the play-all queue and the no-matches body SHALL follow the combined
visible set exactly as they follow the text filter alone.

A change of genre SHALL return the list to the top. The selection SHALL persist across a navigation
away and back, a reload and a session change, exactly as the text filter does; but a selected genre
that no longer has any hydrated row — every such track unliked, or a different account's library
loaded — SHALL reset to `None` rather than leave the screen filtered by a chip that is not there. A
selected genre that has rows but has fallen below the cap SHALL still be drawn, in place of the
fourth chip, so the active filter is always visible and can always be cleared.

#### Scenario: Selecting a chip

- **WHEN** the user activates `Русский рэп`
- **THEN** `LikedVm::genre` becomes `Some("rusrap")` through `select_genre`
- **AND** only rows whose `genre` is `rusrap` are rendered, in liked order
- **AND** the chip is the active one and `"Всё"` is idle
- **AND** no request is issued and the list is at the top

#### Scenario: Genre and text combine as AND

- **WHEN** `rusrap` is selected and the user types `хмур`
- **THEN** the rows rendered are those with `genre == rusrap` **whose** title or artists contain
  `хмур`
- **AND** the count states that number and the play-all queue is exactly those ids
- **AND** clearing the field leaves every `rusrap` row visible; activating `"Всё"` with the text
  still typed leaves every `хмур` row visible

#### Scenario: Neither filter in force shares the library

- **WHEN** the field is empty and `"Всё"` is active
- **THEN** the visible rows and ids are the library's own handles, not copies

#### Scenario: A combination matching nothing

- **WHEN** the selected genre and the typed text together match no hydrated row
- **THEN** the screen renders the no-matches copy `liked-tracks-screen` states
- **AND** the chip row and the field are still drawn, so either filter can be cleared
- **AND** no failure copy and no retry is offered

#### Scenario: Re-activating the active chip

- **WHEN** the active chip is activated again
- **THEN** the state does not change and no repaint is scheduled

#### Scenario: The selection survives navigation and reload

- **WHEN** a genre is selected and the user leaves the screen and returns, or the list reloads
- **THEN** the same genre is active and the rows are still narrowed by it

#### Scenario: The selected genre disappears

- **WHEN** every hydrated row carrying the selected genre has been unliked, or a session change
  loads a library with no such row
- **THEN** the selection resets to `None`
- **AND** the list shows every row the text filter allows

#### Scenario: The selected genre drops below the cap

- **WHEN** the selected genre has rows but is no longer among the four most numerous
- **THEN** it is still drawn as the last genre chip, active
- **AND** the chip it displaces is the one that would otherwise have been fourth

### Requirement: No mood chip is drawn

The design draws `Бодрое` and `Грустное` beside the genre chips. No endpoint the wrapper reaches
reports a mood for a track, an album or a playlist, so the app SHALL NOT draw either chip: not as an
inert chip, not as a disabled one, and not as a provisional one naming a filter that does not exist.
The chip row SHALL contain `"Всё"` and titled genres only.

#### Scenario: The row after implementation

- **WHEN** the Liked screen renders its chip row
- **THEN** no chip reads `Бодрое` or `Грустное`
- **AND** every chip after `"Всё"` corresponds to a genre id carried by at least one hydrated row
