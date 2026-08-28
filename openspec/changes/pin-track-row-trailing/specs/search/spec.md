## MODIFIED Requirements

### Requirement: History rows are the designed track row with a remove control

The history section SHALL be a `v_flex` with gap 10 whose head is an `h_flex` with `justify space_between` and `items center` carrying the title `"История поиска"` at the app's `TEXT_SECTION_TITLE` 15/700 and a clear control labelled `"Очистить"`, and whose list is a `v_flex` with gap 2 of full-width rows.

A row SHALL be `ui::TrackRow` (`packages/ui/src/track_row.rs`) with its trailing control chosen as a remove control drawing the `x` glyph instead of the like control the row draws by default. The choice SHALL be a named trailing control rather than a free-form element slot, so a caller cannot put content taller than the row's declared height into a row whose height the render-performance rules depend on. The glyph SHALL set its own colour, because `svg()` rasterises to an alpha mask and paints nothing otherwise (`packages/ui/src/navbar.rs:76-82`).

The second line SHALL carry the entry **kind**, not an artist: `"Запрос"` for a query entry and `"Трек"` for a track entry. A query row's title SHALL be the query text and it SHALL carry **no** duration — `TrackRow::duration` already takes an `Option`, so the column is empty; the design draws a duration beside a `"Запрос"` row and that is mock-up filler, which rendering would mean inventing a duration for a string. A track row's title SHALL name the track and its artist and SHALL carry the stored duration.

The empty column SHALL nevertheless be **reserved**, at the same width the widget reserves on every other row. This list is the one place in the app that mixes durationless rows with duration-carrying ones, so without the reservation the remove control's horizontal position would depend on which kind of entry a row is — and the control here deletes the row under the pointer rather than toggling a state, which makes a moving target the most expensive kind. The reservation SHALL come from the widget and SHALL NOT be something this capability arranges for itself, and it SHALL NOT be achieved by giving a query row a duration.

Activating a query row SHALL write the text into the field and let the ordinary change path run the search, so there is one code path for "the query became X" whatever caused it. Activating a track row SHALL hand the stored summary to `PlayerVm::play_track` with **no network round trip**, which is why a track entry persists id, title, artist, cover and duration rather than an id alone. This capability SHALL define no second track row of its own.

#### Scenario: A query row

- **WHEN** the history holds a committed query
- **THEN** its row shows the query text as the title and `"Запрос"` as the second line
- **AND** the duration column is empty, and reserved at its designed width
- **AND** the trailing control is the remove control, not a like control

#### Scenario: A track row

- **WHEN** the history holds an activated track
- **THEN** its row shows the track and its artist as the title and `"Трек"` as the second line
- **AND** it shows the stored duration
- **AND** the trailing control is the remove control

#### Scenario: Query rows and track rows align

- **WHEN** the history holds a query entry and a track entry adjacent to one another
- **THEN** both rows' remove controls are at the same horizontal position
- **AND** the query row's empty column is the same width as the track row's duration

#### Scenario: Activating a query row re-runs it through the ordinary path

- **WHEN** the user activates a query row
- **THEN** the field holds that text
- **AND** the search runs through the same debounced change path a typed query uses
- **AND** no second, separate search command exists for history

#### Scenario: Activating a track row plays it offline

- **WHEN** the user activates a track row
- **THEN** the stored summary is handed to the player
- **AND** no request is issued to fetch the track before playing it

#### Scenario: A row's remove control does not activate the row

- **WHEN** the user activates the remove control on a history row
- **THEN** that entry is removed
- **AND** the row's own activation does not fire, so nothing is searched and nothing is played
