## MODIFIED Requirements

### Requirement: Collection renders the designed library toolbar

The Collection route SHALL render, as the first child of its scroll area, a toolbar laid out `h_flex gap 21, justify space_between` holding a tab row and an actions cluster. The tab row SHALL be `h_flex gap 4` containing exactly four tabs in this order with these labels: `Треки`, `Альбомы`, `Плейлисты`, `Артисты`. Each tab SHALL have padding [7,12] and radius 8; the active tab SHALL be filled `surface-raise` with its label 13/600 `text-primary`; every idle tab SHALL be filled `transparent` with its label 13/normal `text-secondary`. The actions cluster SHALL be `h_flex gap 12` holding the track count 12/normal `text-tertiary` followed by the Play-All pill — fill `accent`, radius 20, padding [8,15], gap 7, icon `play` at 13 and label 13/600 `"Слушать всё"`. The toolbar SHALL scroll with the list rather than being pinned.

Where the `Треки` body is a windowed list, the toolbar SHALL be the list's first item, carrying its own declared height distinct from a row's. It SHALL NOT be lifted out of the scrolling body and pinned above it, and no sticky, overlaid or absolutely positioned substitute for it SHALL be introduced. This constrains the choice of windowing element: an element that lays every item out at one measured height cannot hold the toolbar and would force it out of the scroll area, which this requirement forbids.

The addition is a constraint, not a relaxation. The toolbar's layout, tokens, type ramp, order and scrolling behaviour are unchanged; what is new is that the way it keeps scrolling away is now specified, so that an implementation cannot satisfy the windowing requirement by pinning it.

#### Scenario: Toolbar structure and active tab

- **WHEN** the Collection route renders with `Треки` selected and a loaded, non-empty list
- **THEN** the toolbar is `h_flex gap 21` with `justify space_between`
- **AND** four tabs render in the order `Треки`, `Альбомы`, `Плейлисты`, `Артисты` at gap 4, each with padding [7,12] and radius 8
- **AND** `Треки` is filled `surface-raise` with its label 13/600 `text-primary`
- **AND** the other three are filled `transparent` with labels 13/normal `text-secondary`
- **AND** the actions cluster renders the count then the `accent` pill at radius 20, padding [8,15], gap 7, with the `play` icon at 13 and the label `"Слушать всё"` at 13/600

#### Scenario: Toolbar is not pinned

- **WHEN** the user scrolls the Collection page
- **THEN** the toolbar scrolls out of view with the content above the list
- **AND** no sticky, pinned or overlaid substitute for it is drawn
- **AND** where the body is windowed, the toolbar achieved this by being the list's first item rather than by being excluded from the list

#### Scenario: The toolbar declares its own height, not a row's

- **WHEN** the `Треки` body is a windowed list
- **THEN** the size declared for the list's first item is the toolbar's own height
- **AND** it differs from the height declared for a track row
- **AND** the toolbar is not squeezed, clipped or padded to a row's height

#### Scenario: Actions cluster is absent when there is nothing to play

- **WHEN** the visible tab has no playable rows, because it is loading, failed, empty, anonymous, or one of `Альбомы` / `Плейлисты` / `Артисты`
- **THEN** neither the count nor the Play-All pill is rendered
- **AND** the toolbar renders the tab row alone
- **AND** no dimmed, greyed or otherwise disabled variant of the pill is drawn

### Requirement: Tab selection is observable state and returns the page to the top

The selected tab SHALL be observable state owned by the Collection ViewModel, not render-local state on the view, so it survives a re-render and is readable by anything observing that ViewModel. Selecting a tab SHALL swap the toolbar's active styling and the body below it in the same frame, and SHALL reset the page's scroll offset to the top. Scrolling within a tab SHALL NOT be disturbed by any other event.

The scroll offset SHALL be written in exactly one place — the tab-selection command's path — so that no metadata batch, no unlike and no re-render can move it. It SHALL be represented as a pixel offset regardless of whether the body is a scrolling column or a windowed list, so that resetting to the top is one assignment rather than an item-index operation.

Where the `Треки` body is a windowed list, the number of layout nodes it builds in one frame SHALL be bounded by the height available to display them and SHALL NOT grow with the number of loaded tracks. Loading more tracks SHALL increase what the user can scroll to and SHALL NOT increase what is built per frame.

The tab semantics, the ownership of the selected tab, and all four existing scroll guarantees are unchanged. What is added is the bound on per-frame work and the statement that the offset's representation and its single write site survive the change of mechanism.

#### Scenario: Selecting a tab swaps the body

- **WHEN** the user activates the `Альбомы` tab while `Треки` is selected
- **THEN** the ViewModel's selected tab becomes `Альбомы` through a named command
- **AND** the ViewModel notifies, and the view re-renders with `Альбомы` styled active and `Треки` styled idle
- **AND** the body below the toolbar is the `Альбомы` body

#### Scenario: Switching scrolls back to the top

- **WHEN** the user has scrolled part-way down `Треки` and then selects another tab
- **THEN** the scroll offset returns to the top
- **AND** the tab row is visible without further scrolling

#### Scenario: Scroll position survives work inside a tab

- **WHEN** the user has scrolled within `Треки` and a metadata batch arrives, or a row is unliked
- **THEN** the scroll offset is unchanged
- **AND** the user is not returned to the top

#### Scenario: Reloading the list returns to the top

- **WHEN** the tracks list is loaded again after a retry, a sign-in or a sign-out
- **THEN** the scroll offset returns to the top
- **AND** the list rendered is the newly loaded one, not a mixture of the old and the new

#### Scenario: The offset has exactly one write site

- **WHEN** the Collection view's source is searched for writes to the scroll offset
- **THEN** exactly one is found, on the tab-selection path
- **AND** no metadata batch, unlike or re-render path writes it

#### Scenario: Per-frame work does not grow with the library

- **WHEN** the `Треки` tab is loaded with a library large enough that most rows are out of view
- **THEN** the rows built in one frame are bounded by the available height
- **AND** the same bound holds when the library is several times larger
- **AND** rows out of view are not laid out

#### Scenario: Scrolling reaches every loaded row

- **WHEN** the user scrolls the windowed `Треки` list from the first row to the last
- **THEN** every loaded row can be brought into view
- **AND** no row is skipped, duplicated, or rendered at a height different from its neighbours
- **AND** the scrollbar's extent corresponds to the whole loaded list rather than to the built window
