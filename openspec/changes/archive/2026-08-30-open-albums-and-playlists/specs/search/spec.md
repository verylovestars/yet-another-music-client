## MODIFIED Requirements

### Requirement: The type chips declare exactly what the wrapper can answer

The chip row SHALL be an `h_flex` with gap 8 carrying six chips in the order `"Всё"`, `"Треки"`, `"Исполнители"`, `"Альбомы"`, `"Плейлисты"`, `"Подкасты"`. A chip SHALL be height 28, radius 14, padding [0,14]; the active chip SHALL be filled `accent` with its label at 12/600 coloured `theme::Tokens::light().text_primary`, and an idle chip SHALL be filled `bg-sunken` with its label at 12/normal `text-secondary`.

`"Всё"`, `"Треки"`, `"Альбомы"` and `"Плейлисты"` SHALL issue real requests. `"Исполнители"` and `"Подкасты"` SHALL be selectable, SHALL issue no request, and SHALL render an explicitly provisional body naming the chip: a title stating what search can currently answer and a detail that interpolates the chip's own label, for example `"Фильтр «Исполнители» ещё не готов"`. No chip SHALL be disabled, hidden or silently inert.

The honesty rule SHALL continue to be enforced at the type level rather than by a branch. The
wrapper's scope enum SHALL carry only the wired values, and `YMApi::search` SHALL take it, so an
unwired chip is **not expressible** at the API boundary; a request for a scope the wrapper cannot
project SHALL be a compile error rather than a runtime surprise. A chip SHALL become wired only in
the same change that teaches the wrapper to answer it, so the enum and the chip row are never
momentarily out of agreement.

`"Альбомы"` and `"Плейлисты"` become answerable by this change, and the recorded reason they
previously could not be is now the recorded reason the request is built differently. The vendored
crate's `SearchType` (`yandex-music-0.7.0/src/model/search/mod.rs:39-56`) is exactly
`Artists | Albums | Tracks | Podcasts | All` and has **no `Playlists` variant**, and reading its
album or playlist branches means deserialising `BestResult`, whose hand-written `Deserialize`
hard-errors on an unrecognised `type`, and `Playlist`, which has ten non-`Option` fields — either can
fail the *whole* response and turn a working track search into a failed one. The wrapper SHALL
therefore issue and decode the search request itself, with its own tolerant wire types, in the same
way it already issues and decodes the landing feed and an entity's detail. It SHALL NOT ask the
vendored client for a section it cannot safely decode.

An item the wrapper cannot read SHALL be skipped rather than failing the response.

#### Scenario: The four wired chips issue real requests

- **WHEN** the user selects `"Всё"`, `"Треки"`, `"Альбомы"` or `"Плейлисты"` with a query active
- **THEN** a request is issued carrying that scope
- **AND** the ordinary pending, results, empty and failure states describe the outcome

#### Scenario: An unwired chip is selectable and honest

- **WHEN** the user selects `"Исполнители"` or `"Подкасты"`
- **THEN** the chip becomes the active chip and is drawn as such
- **AND** no request is issued
- **AND** the body says what search can answer, with a detail naming that chip
- **AND** it is not presented as an empty result or as a failure

#### Scenario: No chip is disabled or hidden

- **WHEN** the chip row is rendered in any state
- **THEN** all six chips are present in the designed order
- **AND** none is greyed out, non-interactive, or omitted because it is not wired

#### Scenario: An unwired scope cannot reach the network

- **WHEN** the code that issues a request is inspected
- **THEN** the value it passes can only be one of the wired scopes
- **AND** there is no code path in which an unwired chip reaches `YMApi::search`

#### Scenario: One unreadable item does not fail the search

- **WHEN** a response carries an item whose shape the wrapper cannot read
- **THEN** that item is skipped
- **AND** the rest of the results are returned
- **AND** the search does not enter its failure state

## ADDED Requirements

### Requirement: Album and playlist results render as cards and open what they are

Results for `"Альбомы"` and `"Плейлисты"` SHALL render as `ui::ShelfCard`s — whose anatomy, states
and intents are the `entity-card` capability's and SHALL NOT be restated here — laid out as rows of
cards inside the route's one scrolling body, introducing no scroll container of its own.

Each result SHALL carry the identity of the entity it stands for, and activating a card SHALL
navigate to that entity's route carrying that identity. The rail SHALL gain no destination, and the
back control SHALL return to Search with the query and the active chip intact.

Each card's element id SHALL be derived from the entity's identity with a Search-specific prefix.

These results SHALL NOT carry the provisional treatment: they are the user's real search results,
not designed placeholder content.

#### Scenario: Opening an album from search

- **WHEN** a card in the `"Альбомы"` results is activated
- **THEN** the route becomes that album's route carrying its identity
- **AND** the album's screen renders in the content card

#### Scenario: Back returns to the same search

- **WHEN** an entity opened from a search result is closed with the back control
- **THEN** the route returns to Search
- **AND** the query and the active chip are the ones that produced the result
- **AND** while the entity was showing, the `Поиск` rail pill carried the showing rendering

#### Scenario: Real results are not marked provisional

- **WHEN** album or playlist results render
- **THEN** no card is dimmed and no `"Пример данных"` note is shown for them
- **AND** the `"Часто ищут"` section keeps its own provisional treatment, unchanged

#### Scenario: An empty album search

- **WHEN** a query returns no albums
- **THEN** the empty state renders, distinct from the pending state and from a failure
- **AND** it does not read as a not-implemented chip
