## MODIFIED Requirements

### Requirement: The menu is one anchored popup with four groups of named actions

Activating the `⋯` SHALL open the shared `ui::ContextMenu` widget, anchored below the trigger with its
right edge aligned to the row's inner right edge. The popup's chrome, item shape, hover fill and
group dividers are the widget's and are specified once by the `design-system` capability; the row
SHALL NOT declare any of those values itself, so a row's menu and the menu on any other surface
cannot drift apart.

The items SHALL be, in order, in four groups separated by the widget's divider rule:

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
- **THEN** it is the shared action menu widget, with the width, fill, radius, stroke and shadow that
  widget specifies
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

#### Scenario: The row declares no popup chrome of its own

- **WHEN** the popup's width, fill, radius, stroke, shadow, padding or divider inset changes
- **THEN** it changes in the shared widget only
- **AND** every row's menu and every other surface's menu change with it

### Requirement: The menu closes on outside click and on Esc, and is drawn above the list

The menu SHALL close when the user clicks outside it, when the user presses Esc, and when an item is
activated. Closing SHALL return the row to `Hover` or `Default` according to where the pointer is.
The outside press, the Esc key and the focus the popup takes to receive that key are the shared
widget's, reported to the row's owner as a dismissal; the row SHALL NOT rebuild that scaffolding, and
SHALL decide only what closing means for its own state.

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
