# track-row Specification

## Purpose
TBD - created by syncing change track-row-states. Update Purpose after archive.
## Requirements
### Requirement: One capability owns the row, and every surface that draws a track points at it

`ui::TrackRow` (`packages/ui/src/track_row.rs`) SHALL be specified here and nowhere else. Home,
Collection, Search, the playlist and album screens and the player's queue panel SHALL each state
only which rows they build and which intents they wire, and SHALL NOT restate the row's geometry,
type scales, colours, glyphs or states. A surface that needs the row to look or behave differently
SHALL have that difference written here as a named option on the row, not as a second row of its
own.

The rule exists because the row's anatomy was previously written down three times — in `home-feed`,
in `collection-library` and by reference in `search` — and three copies of one geometry drift
independently.

#### Scenario: A consumer spec does not restate the row

- **WHEN** any capability other than this one describes a surface that renders tracks
- **THEN** it names `ui::TrackRow` and the options it passes
- **AND** it states no pixel value, colour token, font size or glyph name that this capability
  already states

#### Scenario: A surface-specific difference is an option, not a fork

- **WHEN** a surface needs the row to differ — a remove control instead of a like, a resting liked
  heart, no context menu
- **THEN** that difference is a named, enumerated option on `TrackRow`'s builder
- **AND** no second row widget exists in `packages/ui` or in any view module

### Requirement: The row's resting anatomy is the designed geometry

A `TrackRow` SHALL be an `h_flex` at `gap` `SPACE_M`, `padding` `[SPACE_XS, SPACE_S]`, corner radius
`RADIUS_M`, items centred, filling the width of its list, with fill `transparent`. It SHALL hold, in
order: a 40x40 cover at radius `RADIUS_S`; a meta column `v_flex gap 1` carrying the title at 13/500
in `text-primary` above the artist at 12/normal in `text-tertiary`; a 16 px trailing control; and the
trailing cell. Its height SHALL be `ROW_HEIGHT`, fixed by the cover plus the row's vertical padding
rather than by its text, and the title and artist SHALL truncate rather than wrap.

The meta column SHALL be the only part of the row allowed to shrink. A long title SHALL narrow that
column and SHALL NOT move the trailing control or the trailing cell.

#### Scenario: Resting row

- **WHEN** a `TrackRow` renders with the pointer elsewhere
- **THEN** its fill is `transparent`
- **AND** the cover shows the track's artwork, or the placeholder fill when there is none
- **AND** the trailing cell shows the duration at 12/normal in `text-tertiary`, or nothing when the
  row was given no duration

#### Scenario: A long title shrinks its own column

- **WHEN** a title or artist is longer than the space available
- **THEN** the meta column shrinks and the text truncates on one line
- **AND** the trailing control and the trailing cell do not move
- **AND** the row's height is still `ROW_HEIGHT`

#### Scenario: The row's height does not depend on its content

- **WHEN** rows carrying titles, artists and durations of any length render in a windowed list
- **THEN** every row measures `ROW_HEIGHT`
- **AND** the list's declared item height and the rendered height agree

### Requirement: The row has three states, and MenuOpen is one of them

A `TrackRow` SHALL be in exactly one of three states: `Default`, `Hover`, or `MenuOpen`. `MenuOpen`
SHALL render every hover affordance that `Hover` renders, and SHALL hold them while the pointer is
over the open menu and therefore no longer over the row.

`Default` and `Hover` SHALL be resolved during paint and SHALL NOT be entity state, because a row
that reported hover to its owner would repaint a windowed list of thousands on every pointer crossing
of a row boundary. **`MenuOpen` SHALL be entity state**, held by the entity that owns the list, keyed
by the row's identity, and changed through a named method that notifies — it outlives the pointer, so
it is the one of the three that a paint-time query cannot answer.

At most one row in a list SHALL be in `MenuOpen` at a time. Opening a menu on a second row SHALL
close the first.

#### Scenario: Hover

- **WHEN** the pointer enters a row whose menu is closed
- **THEN** the row is in `Hover`
- **AND** it leaves `Hover` when the pointer leaves

#### Scenario: The menu holds the hover form

- **WHEN** a row's menu is open and the pointer moves off the row and onto the menu
- **THEN** the row is still in `MenuOpen`
- **AND** its fill, cover overlay, like colour and trailing cell are exactly what `Hover` draws,
  except for the `⋯` colour this capability states separately

#### Scenario: Only one menu is open

- **WHEN** a row's menu is open and the user activates the `⋯` on a different row
- **THEN** the first row returns to `Default` or `Hover` according to the pointer
- **AND** the second row is in `MenuOpen`

### Requirement: Hover fills the row and lights the cover with a play affordance

In `Hover` and `MenuOpen` the row's fill SHALL be `hover-overlay`. The change SHALL be a fill change
only, with no transition and no animation.

The 40x40 cover SHALL additionally draw a `#00000059` scrim over its whole box, clipped to the
cover's radius, with a white `play` glyph 20 px centred on it. The scrim and glyph SHALL be absent in
`Default`. The cover SHALL NOT change size, position or radius between states.

The cover overlay SHALL be an affordance for the row's own activation, not a second control:
activating the cover SHALL fire the row's activate callback, the same one activating the meta column
fires. A row built with no activate callback SHALL draw no scrim and no play glyph, because there is
nothing for the affordance to advertise.

#### Scenario: Hover fill

- **WHEN** a row is in `Hover` or `MenuOpen`
- **THEN** its fill is `hover-overlay`
- **AND** no other geometry in the row changes

#### Scenario: The cover gains a play affordance

- **WHEN** a row with an activate callback enters `Hover` or `MenuOpen`
- **THEN** its cover draws a `#00000059` scrim clipped to radius `RADIUS_S`
- **AND** a white `play` glyph at 20 px is centred over it
- **AND** the artwork or placeholder underneath is unchanged

#### Scenario: Activating the cover activates the row

- **WHEN** the user activates the cover of a hovered row
- **THEN** the row's activate callback fires
- **AND** no separate cover callback exists

#### Scenario: An unactivatable row shows no play affordance

- **WHEN** a row is built with no activate callback, as Home's placeholder rows are
- **THEN** hovering draws the `hover-overlay` fill but no scrim and no play glyph
- **AND** the cover shows no pointer cursor

### Requirement: Hover brightens the unliked heart and leaves the liked one alone

In `Hover` and `MenuOpen` a like control in its unliked form SHALL draw `heart` in `text-secondary`
rather than the `text-tertiary` it draws in `Default`. A like control in its liked form SHALL draw
`heart-filled` in `like-active` in all three states — it is already at full strength, and dimming or
brightening it would make "liked" ambiguous.

A trailing control that is not a like control — the remove control search history uses — SHALL take
the same `text-tertiary` to `text-secondary` brightening, because it is the same 16 px slot doing the
same job. `TrailingControl::Absent` SHALL stay absent in every state.

#### Scenario: The unliked heart brightens

- **WHEN** a row whose track is not liked enters `Hover` or `MenuOpen`
- **THEN** its `heart` glyph is `text-secondary`
- **AND** it returns to `text-tertiary` when the row returns to `Default`

#### Scenario: The liked heart does not react to hover

- **WHEN** a row whose track is liked is in `Default`, `Hover` or `MenuOpen`
- **THEN** its glyph is `heart-filled` in `like-active` in all three
- **AND** the control occupies the same 16 px box in all three

#### Scenario: An unwired control does not brighten

- **WHEN** a row is built with no like callback
- **THEN** hovering the row leaves the glyph at `text-tertiary`
- **AND** the glyph shows no pointer cursor and no hover response of its own

### Requirement: The trailing cell swaps the duration for the menu trigger, in place

The duration and the `⋯` menu trigger SHALL occupy one cell, not two. In `Default` the cell draws the
duration; in `Hover` and `MenuOpen` it draws a 16 px `ellipsis` glyph instead, at the same position.
The cell SHALL be the reserved trailing slot the row already declares, so the swap SHALL NOT move the
like control beside it and SHALL NOT change the row's width or height.

The trigger SHALL be `text-secondary` in `Hover` and `text-primary` in `MenuOpen`, so the open menu
is legible from the row itself.

A row built with no menu SHALL keep its duration in `Hover` and `MenuOpen` and SHALL draw no `⋯`.
This is the case for Home's placeholder rows and for search history rows, whose cell may carry no
duration at all — those rows are unchanged by this capability.

#### Scenario: The swap

- **WHEN** a row that was given a menu and a duration enters `Hover`
- **THEN** the trailing cell draws the `ellipsis` glyph at 16 px in `text-secondary`
- **AND** the duration is not drawn
- **AND** the like control's x position is identical to its x position in `Default`

#### Scenario: The trigger while the menu is open

- **WHEN** the row is in `MenuOpen`
- **THEN** the `ellipsis` glyph is `text-primary`

#### Scenario: A row with no menu keeps its duration

- **WHEN** a row built with no menu callback is hovered
- **THEN** the trailing cell still draws its duration, or stays empty if it had none
- **AND** no `ellipsis` glyph appears anywhere in the row

#### Scenario: The swap does not disturb the row

- **WHEN** a row cycles `Default` to `Hover` to `MenuOpen` and back
- **THEN** the row's width and height are unchanged throughout
- **AND** the cover, meta column and trailing control keep their positions

### Requirement: The menu is one anchored popup with four groups of named actions

Activating the `⋯` SHALL open a popup anchored below the trigger, its right edge aligned to the
row's inner right edge. It SHALL be 240 wide, fill `bg-surface`, radius `RADIUS_XL`, stroked with
`border-hairline` 1 px inset, and cast a shadow of colour `#00000033` at offset `(0, 10)` with blur
28. It SHALL be a `v_flex` at `gap` 2 with `padding` `SPACE_XS`.

Each item SHALL be an `h_flex` at `gap` `SPACE_S`, `padding` `[SPACE_XS, SPACE_S]`, radius
`RADIUS_M`, items centred, filling the popup's width, holding a 16 px glyph in `text-secondary` and a
label at 13/normal in `text-primary`. A hovered item SHALL fill `hover-overlay`.

The items SHALL be, in order, in four groups separated by a 1 px `divider` rule inset by `SPACE_S`
horizontally and 3 px vertically:

1. `Нравится` (`heart`), `Не нравится` (`dislike`)
2. `Слушать далее` (`play-next`), `Добавить в плейлист` (`add-to-playlist`)
3. `Перейти к альбому` (`album`), `Перейти к исполнителю` (`artist`)
4. `Поделиться` (`share`)

The glyph names are the shipped files'. The design file names their Lucide equivalents — `heart-off`,
`list-start`, `list-plus`, `disc-3`, `mic-vocal`, `share-2` — because the mock-up was drawn with
Lucide loaded; the sprite this app ships is Yandex's own and carries all seven, so the drawn glyphs
are the reference app's rather than a lookalike of them.

Every item SHALL report its intent through its own callback. An item whose callback the caller did
not wire SHALL be absent from the menu rather than drawn inert — a menu of dead entries is worse than
a shorter menu. A row whose caller wired no menu callback at all SHALL draw no `⋯`, as stated above.

#### Scenario: The popup's form

- **WHEN** the menu opens
- **THEN** it is 240 wide with fill `bg-surface`, radius `RADIUS_XL`, a 1 px inset `border-hairline`
  stroke and a `#00000033` shadow at offset `(0, 10)` blur 28
- **AND** its right edge is aligned to the row's inner right edge, below the `⋯`

#### Scenario: The items and their order

- **WHEN** a menu opens with every action wired
- **THEN** it lists `Нравится`, `Не нравится`, `Слушать далее`, `Добавить в плейлист`,
  `Перейти к альбому`, `Перейти к исполнителю`, `Поделиться` in that order
- **AND** a divider separates it into the four groups named in this requirement
- **AND** each item carries its named glyph at 16 px in `text-secondary` and its label at 13/normal
  in `text-primary`

#### Scenario: Item hover

- **WHEN** the pointer is over a menu item
- **THEN** that item fills `hover-overlay`
- **AND** no other item is filled

#### Scenario: An unwired action is absent

- **WHEN** a caller wires only some of the menu's actions
- **THEN** the menu draws only the wired items and the dividers that still separate two groups
- **AND** no drawn item does nothing when activated

#### Scenario: An action whose destination is where the user already is

- **WHEN** a surface renders the very thing an item would navigate to — the album screen offering
  `Перейти к альбому`
- **THEN** that item is absent
- **AND** this is the same rule as an unwired action, because navigating to the current screen is not
  a destination

#### Scenario: Activating an item

- **WHEN** the user activates a menu item
- **THEN** that item's callback fires with the row's track identity
- **AND** the row's own activate callback does not fire
- **AND** the menu closes

### Requirement: The menu closes on outside click and on Esc, and is drawn above the list

The menu SHALL close when the user clicks outside it, when the user presses Esc, and when an item is
activated. Closing SHALL return the row to `Hover` or `Default` according to where the pointer is.

The menu SHALL be painted above every row below it in the list, including rows the list draws after
the menu's own row. A menu opened on the last visible row SHALL be fully visible.

#### Scenario: Outside click

- **WHEN** a menu is open and the user clicks anywhere outside it
- **THEN** the menu closes
- **AND** the click does not activate whatever was under it

#### Scenario: The trigger of an open menu closes it

- **WHEN** a menu is open and the user activates that row's own `⋯`
- **THEN** the menu closes and stays closed
- **AND** it does not reopen — the press lands outside the popup and so is a
  dismissal as well as a trigger activation, and the two SHALL NOT cancel out

#### Scenario: A press on another row's trigger is both

- **WHEN** a menu is open and the user activates the `⋯` of a row that popup is
  not covering
- **THEN** the first menu closes and the second opens from the one press

#### Scenario: Esc

- **WHEN** a menu is open and the user presses Esc
- **THEN** the menu closes
- **AND** focus returns to where it was before the menu opened

#### Scenario: The menu is not painted under the next row

- **WHEN** a menu opens on a row that has rows below it
- **THEN** the menu is drawn over those rows in full
- **AND** no row's fill, text or cover appears through it

#### Scenario: A menu near the bottom of the list

- **WHEN** a menu opens on a row close to the bottom edge of the scroll area
- **THEN** the whole menu is visible
- **AND** it does not extend past the window
