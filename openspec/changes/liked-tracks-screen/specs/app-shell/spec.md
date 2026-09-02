## MODIFIED Requirements

### Requirement: The rail offers four destinations, with Search second

The rail SHALL offer four destinations in order — Главное, Поиск, Коллекция, Настройки — drawn with
the `house`, `search`, `heart` and `settings` icons respectively, matching `Links` in the design
(`bsJKD`). The order SHALL be asserted by a test rather than left to inspection, and that assertion
SHALL NOT be loosened into a length check, a set comparison or a `contains` assertion. The rail's
geometry SHALL NOT change: four 38 px pills with three 6 px gaps still lay out between the rail's
42 px top inset and the account avatar, distributed by `justify_between` rather than clipped.

**The app has routes that are not rail destinations, and there is now more than one kind of them.**
A playlist or album screen is reached from a card, and the Liked screen is reached from the
Collection Overview's `Мне нравится` card; neither SHALL add a fifth pill, and a further such route
SHALL NOT either. While **any** non-rail route is showing, exactly one rail pill SHALL still carry
the showing rendering: the rail destination the user last came from. The rail SHALL NOT go blank,
SHALL NOT light two pills, and SHALL NOT light a destination the back control disagrees with. This is
what `Screen - Playlist` (`Nxmf4`) draws, where the Главное pill is lit (`bXRDE`), and what
`Screen - Liked` (`Jl2FO`) draws, where the crumb reads `Коллекция`.

The rail SHALL ask one question of the showing route — whether it is a destination the rail can show
— and SHALL NOT enumerate the non-rail routes. Adding another one SHALL therefore be an enum variant
plus the shell's existing lookups, with no routing table, no second navigation mechanism and no
change to this rule.

Reaching Settings from the account menu SHALL continue to work, and both entry points SHALL produce
the same showing route and the same rail state. The keyboard shortcut SHALL remain a second entry
point to Search on the same terms: one `AppVm::navigate` for both, never a second navigation and
never a route the rail disagrees with.

#### Scenario: Four destinations in the designed order

- **WHEN** the rail renders
- **THEN** Главное, Поиск, Коллекция and Настройки are present in that order
- **AND** Поиск sits between Главное and Коллекция, not appended after Настройки

#### Scenario: The order is pinned by a test, not by inspection

- **WHEN** the navbar order test runs
- **THEN** it asserts the full four-element sequence in the designed order
- **AND** it is not a length check, a set comparison or a membership assertion
- **AND** a change that reorders or drops a destination fails it

#### Scenario: A non-rail route is showing

- **WHEN** a playlist screen, an album screen or the Liked screen is showing
- **THEN** the rail still offers exactly four destinations
- **AND** exactly one pill carries the showing rendering, being the destination the user came from
- **AND** activating any pill leaves the screen and shows that destination

#### Scenario: The rule is stated once for every non-rail route

- **WHEN** a route that is not a rail destination is added
- **THEN** the rail's lit pill and the back control's destination follow from the one origin value
  the shell already keeps
- **AND** neither the rail nor the shell branches on which non-rail route is showing to decide it
- **AND** every route value, rail destination or not, leaves exactly one pill lit

#### Scenario: Leaving one non-rail route for another

- **WHEN** the user moves from the Liked screen to a playlist screen, or the reverse
- **THEN** the lit pill is unchanged, because neither route is a destination the rail can show
- **AND** the back control still returns to the rail destination the user actually came from, not to
  the non-rail route in between

#### Scenario: Each destination is drawn with its designed glyph

- **WHEN** the rail renders
- **THEN** Главное, Поиск, Коллекция and Настройки are drawn with `house`, `search`, `heart` and
  `settings` respectively
- **AND** the glyph is reached through an `AppIcon` variant, not through a loose asset path

#### Scenario: Search reached from the rail

- **WHEN** the user activates the Поиск destination
- **THEN** the Search screen renders in the content card
- **AND** the Поиск pill takes the showing rendering
- **AND** every other destination's pill takes the idle rendering

#### Scenario: The shortcut and the rail item agree

- **WHEN** the user presses the search shortcut from any route
- **THEN** the showing route becomes Search and the Поиск pill takes the showing rendering
- **AND** the rail state is indistinguishable from the state activating the Поиск destination
  produces
- **AND** pressing the shortcut while Search is already showing changes neither the showing route nor
  the rail state

#### Scenario: The rail absorbs the fourth destination without clipping

- **WHEN** the rail renders at any window height at or above the window minimum
- **THEN** all four pills are laid out at 38 px with 6 px between them
- **AND** the slack between the destination group and the account avatar is distributed rather than any destination being clipped or hidden
- **AND** no scroll container and no fade appears in the rail

#### Scenario: Settings reached from the rail

- **WHEN** the user activates the Настройки destination
- **THEN** the Settings screen renders in the content card
- **AND** the Настройки pill takes the showing rendering

#### Scenario: Settings reached from the account menu

- **WHEN** the user activates the account menu's Settings entry
- **THEN** the Settings screen renders in the content card
- **AND** the Настройки pill takes the showing rendering without a second navigation
- **AND** the account menu's Settings entry remains present and reachable

#### Scenario: Activating the showing destination is inert

- **WHEN** the user activates the destination that is already showing
- **THEN** the showing route does not change
- **AND** no repaint is scheduled
