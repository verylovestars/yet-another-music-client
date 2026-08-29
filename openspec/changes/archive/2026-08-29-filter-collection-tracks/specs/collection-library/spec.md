## ADDED Requirements

### Requirement: Collection renders the designed filter field beneath the toolbar

The Collection route SHALL render a filter field as the second element of its scroll area, between
the toolbar and the track list, at the same `fill_container` width and the same horizontal inset as
both, separated from each by the body gap. The field SHALL be `h 34`, radius 18, filled `bg-sunken`,
laid out `h_flex gap 10, padding [0,14]` with `items_center`, holding the `search` glyph at 15 in
`text-tertiary` followed by the editable buffer, whose placeholder is `"Поиск в коллекции"` at
13/normal. It SHALL scroll with the list rather than being pinned, and it SHALL NOT carry a submit
button, a shortcut chip, a result count or a clear button.

The field SHALL be rendered only on the `Треки` tab and only when the library is loaded and
non-empty — including when the current filter matches nothing. It SHALL NOT be rendered while
loading, after a failure, for a genuinely empty collection, for an anonymous session, or on the
`Альбомы`, `Плейлисты` and `Артисты` tabs, and no dimmed or disabled variant SHALL be drawn in those
states.

#### Scenario: Field structure and placement

- **WHEN** the Collection route renders `Треки` with a loaded, non-empty library
- **THEN** the filter field renders below the toolbar and above the first track row
- **AND** it is `h 34` at radius 18, filled `bg-sunken`, with `gap 10` and horizontal padding 14
- **AND** the `search` glyph renders at 15 in `text-tertiary` before the buffer
- **AND** the empty buffer shows `"Поиск в коллекции"` at 13/normal
- **AND** no shortcut chip, submit control, clear control or count is drawn inside it

#### Scenario: The field scrolls with the content

- **WHEN** the user scrolls the Tracks list
- **THEN** the field scrolls out of view with the toolbar above it
- **AND** no sticky, pinned or overlaid substitute for it is drawn

#### Scenario: The field is absent where there is nothing to filter

- **WHEN** the visible tab is loading, has failed, is a genuinely empty collection, requires an
  account with no session, or is one of `Альбомы` / `Плейлисты` / `Артисты`
- **THEN** no filter field is rendered
- **AND** no disabled or greyed variant of it is drawn

#### Scenario: The field survives a filter that matches nothing

- **WHEN** the current filter matches no row
- **THEN** the field is still rendered with its text intact
- **AND** editing or clearing it is possible without leaving the tab

### Requirement: The filter narrows the rendered rows locally, with no request

Typing in the filter field SHALL narrow the rendered rows and SHALL NOT issue any request. The
filter SHALL be observable state owned by the Collection ViewModel, written through a named command
from the field's change event and from nowhere else; no production code path SHALL write into the
field's buffer. The filter SHALL NOT be debounced, because no request is being scheduled.

A row SHALL match when the trimmed query, compared case-insensitively and with `ё` folded to `е` on
both sides, is a substring of the row's title or of its artist line. Matching SHALL be a pure
function in the framework-free model layer, unit-testable with no `App`, `Window` or `Context`. Only
rows whose metadata has arrived SHALL be considered, since a title that has not been fetched cannot
be compared; as hydration batches land, the match set SHALL grow.

The visible rows and their queue ids SHALL be recomputed when the filter changes and when the library
is replaced, and SHALL NOT be recomputed during rendering. With an empty filter the visible set
SHALL be the library's own rows and ids, shared rather than copied.

A change of filter SHALL return the list to the top. A hydration batch and an unlike SHALL NOT move
the scroll offset, whether or not a filter is active. The filter SHALL persist across a tab switch, a
session change and a reload, together with the text displayed in the field.

#### Scenario: Typing narrows the list

- **WHEN** the user types `хмур` into the filter field with a loaded library
- **THEN** the ViewModel's filter becomes `хмур` through its named command
- **AND** only rows whose title or artist contains that text, case-insensitively, are rendered
- **AND** no request is issued

#### Scenario: Matching is case-insensitive and folds `ё`

- **WHEN** the query is `елка` and a row is titled `Ёлка`
- **THEN** the row matches
- **AND** the query `ЛАУД` matches a row whose artist is `Лауд`
- **AND** a query of only whitespace is treated as no filter at all

#### Scenario: Only hydrated rows can match

- **WHEN** the liked ids have loaded and the first metadata batch has arrived
- **THEN** the filter is applied to the rows that have arrived
- **AND** as further batches land, rows that match are added to the visible set
- **AND** no id without metadata is rendered as a row

#### Scenario: Clearing the filter restores the whole list

- **WHEN** the user empties the field, by deleting the text or by pressing Escape while it has focus
- **THEN** every loaded row is rendered again
- **AND** the visible rows and ids are the library's own, shared rather than copied

#### Scenario: A filter change returns the list to the top

- **WHEN** the user has scrolled part-way down and then edits the filter
- **THEN** the scroll offset returns to the top
- **AND** when a metadata batch arrives or a row is unliked instead, the offset is unchanged

#### Scenario: A filter matching nothing is its own state

- **WHEN** the filter matches no loaded row
- **THEN** the view renders `"Ничего не найдено"` with the subtitle `"Попробуйте изменить запрос"`
- **AND** it does not render the empty-collection or the failure copy
- **AND** no retry action is offered

#### Scenario: The filter is not written back into the field

- **WHEN** the tab is switched, the session changes or the list is reloaded
- **THEN** the filter and the text shown in the field are unchanged and remain in force
- **AND** no production code path assigns a value into the field's buffer

## MODIFIED Requirements

### Requirement: The track count is derived from the loaded collection and agrees with it in Russian

With no filter in force, the count in the actions cluster SHALL be derived from the number of liked
track ids that were loaded — not from a constant, and not from the number of rows whose metadata has
arrived. With a filter in force, the count SHALL state the number of matched rows and the Play-All
pill SHALL queue exactly those rows' ids, in the displayed order; the count then follows hydration,
because a match can only be found in a row that has arrived.

The noun SHALL agree with whichever number is stated using the three-form Russian rule: `треков` when
the last two digits are 11 to 14; otherwise `трек` when the last digit is 1; otherwise `трека` when
the last digit is 2, 3 or 4; otherwise `треков`. The rule SHALL live in the framework-free model
layer and SHALL be unit-testable with no `App`, `Window` or `Context`.

#### Scenario: The designed value is reproduced

- **WHEN** 128 liked track ids have loaded and no filter is in force
- **THEN** the count reads `"128 треков"`
- **AND** the text is 12/normal `text-tertiary`

#### Scenario: The teens exception beats the last digit

- **WHEN** the stated count is 11, 12, 13, 14, 111 or 112
- **THEN** the noun is `треков`
- **AND** it is not `трек` or `трека`, even though 11, 111 end in 1 and 12, 13, 14, 112 end in 2, 3 or 4

#### Scenario: Singular and small-plural forms

- **WHEN** the stated count is 1, 21 or 101
- **THEN** the noun is `трек`
- **AND** when the stated count is 2, 3, 4, 22 or 103 the noun is `трека`
- **AND** when the stated count is 0, 5, 9, 25 or 130 the noun is `треков`

#### Scenario: The count is stable while metadata hydrates

- **WHEN** the ids have loaded, no filter is in force, and only the first metadata batch has arrived
- **THEN** the count already states the full number of ids
- **AND** it does not climb as further batches arrive

#### Scenario: The count and the pill follow the filter

- **WHEN** a filter is in force and three of 128 loaded rows match
- **THEN** the count reads `"3 трека"`
- **AND** activating the Play-All pill queues exactly those three tracks, in the order they are
  rendered
- **AND** it does not queue the tracks the filter excluded
