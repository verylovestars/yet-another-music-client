# app-shell Specification

## Purpose
TBD - created by archiving change app-shell-redesign. Update Purpose after archive.
## Requirements
### Requirement: Shell frame metrics

The application shell SHALL fill the window with `bg-shell` and lay its children out as a vertical stack with gap `10` and padding `[10,10,10,7]`, containing a body row above a player-bar row. The body SHALL be a horizontal stack with gap `10` holding the nav rail and the content card, and SHALL absorb all height the player-bar row does not take.

#### Scenario: Shell renders the designed frame

- **WHEN** the app window opens at any size at or above its minimum
- **THEN** the window is filled with `bg-shell`
- **AND** the outer stack separates the body row and the player-bar row by `10`
- **AND** the outer stack insets its children by `10` at the top, `10` at the right, `10` at the bottom and `7` at the left
- **AND** the nav rail and the content card are separated by `10`

#### Scenario: Body absorbs the remaining height

- **WHEN** the window is resized taller or shorter
- **THEN** the body row grows or shrinks to consume the height the player-bar row does not take
- **AND** neither row overflows the window
- **AND** no scrollbar appears on the shell itself

### Requirement: Content card is the shell's clipping surface

The content card SHALL fill the space the nav rail leaves in the body row, SHALL be drawn with corner radius `14`, fill `bg-surface` and a 1 px `border-hairline`, and SHALL clip its contents. It SHALL shrink rather than grow the body when its contents are wider than the space available.

#### Scenario: Card is drawn as designed

- **WHEN** any route is showing
- **THEN** the content card fills the body row beside the nav rail
- **AND** it is drawn at corner radius `14` with fill `bg-surface` and a 1 px `border-hairline`

#### Scenario: Oversized content is clipped, not spilled

- **WHEN** a screen renders content wider or taller than the content card
- **THEN** that content is clipped at the card's rounded edge
- **AND** it does not paint over the nav rail, the player-bar row or the window edge
- **AND** the nav rail keeps its full width

#### Scenario: Card contents belong to other capabilities

- **WHEN** the content card renders
- **THEN** its header row and its scrolling body are supplied by the page and screen capabilities
- **AND** the shell makes no requirement about what they contain

### Requirement: Player bar occupies a fixed row the shell never compresses

The shell SHALL place the player bar in a full-width row of exactly `70` px below the body row. That row SHALL keep its height regardless of how tall the body's contents are, and the shell SHALL NOT clip it.

#### Scenario: Player row keeps its height under a tall body

- **WHEN** the showing screen renders content far taller than the content card
- **THEN** the player-bar row is still `70` px tall
- **AND** the body row shrinks instead
- **AND** no part of the player bar is clipped by the shell

#### Scenario: Player bar internals are out of scope

- **WHEN** the player-bar row renders
- **THEN** the shell supplies only the row's width, height and position
- **AND** the bar's fill, radius and contents are supplied by the player capability

### Requirement: Nav rail composition and metrics

The nav rail SHALL be `72` px wide with padding `[42,0,14,0]`, its children centred horizontally and distributed so that the destination group sits at the top and the account avatar at the bottom. The top group SHALL hold the `audio-waveform` logo at 28×28 in `logo`, then the destination items in a vertical stack with gap `6`, separated from the logo by `26`.

#### Scenario: Rail renders the designed layout

- **WHEN** the shell renders
- **THEN** the rail is `72` px wide
- **AND** it insets its children by `42` at the top and `14` at the bottom
- **AND** the `audio-waveform` logo is drawn at 28×28 in `logo` at the top of the rail
- **AND** the destination items follow the logo after `26`, separated from each other by `6`
- **AND** the account avatar is pinned to the bottom of the rail

#### Scenario: Rail does not scroll

- **WHEN** the rail renders at any window height at or above the window minimum
- **THEN** every destination is laid out without a scroll container
- **AND** no gradient fade is drawn at either end of the destination list
- **AND** a scroll gesture over the rail scrolls nothing

#### Scenario: Rail never clips a destination

- **WHEN** the rail lacks the height to lay out every destination
- **THEN** this is a visible layout overrun rather than a silently hidden destination
- **AND** no destination becomes unreachable without a scroll

### Requirement: Rail item states are distinguishable by fill, not by icon colour alone

Each destination SHALL render as a 44×38 pill at corner radius `12` centred in the rail width, containing a 21×21 icon. The showing destination SHALL fill its pill `surface-raise` and tint its icon `text-primary`. A destination that is not showing SHALL leave its pill `transparent` and tint its icon `text-secondary`. A hovered destination SHALL fill its pill `hover-overlay`, and its rendering SHALL be distinguishable from the showing destination's.

#### Scenario: The showing destination is unmistakable

- **WHEN** a route is showing
- **THEN** that destination's pill is filled `surface-raise` and its icon is `text-primary`
- **AND** every other destination's pill is `transparent` with a `text-secondary` icon
- **AND** the difference is a filled shape, not only a change of icon colour

#### Scenario: Hover is its own state

- **WHEN** the pointer rests over a destination that is not showing
- **THEN** that destination's pill is filled `hover-overlay`
- **AND** its rendering is distinguishable from the showing destination's rendering
- **AND** moving the pointer away returns it to the idle rendering

#### Scenario: Destinations carry no caption

- **WHEN** a destination renders
- **THEN** it shows its icon only
- **AND** no text label is drawn in the rail

### Requirement: Rail avatar is built from the account's initials

The rail avatar SHALL be a 32×32 circle. When an account is present it SHALL be filled `logo` and SHALL show the account's initials centred at size `12` weight `600`. Initials SHALL be derived from the account's display name, taking the first character of each of its first two whitespace-separated words, uppercased; when the display name yields no character the first character of the login SHALL be used. When no account is present, or when neither field yields a character, the avatar SHALL render the bundled placeholder image instead, with no `logo` fill and no initials. The avatar SHALL remain the control that opens the account popover.

#### Scenario: Two-word display name

- **WHEN** the account's display name is "Анна Ковалёва"
- **THEN** the rail avatar is a 32×32 circle filled `logo`
- **AND** it shows "АК" centred at size `12` weight `600`

#### Scenario: Single-word display name

- **WHEN** the account's display name is a single word
- **THEN** the rail avatar shows one initial
- **AND** no second character is invented from another field

#### Scenario: Display name is missing

- **WHEN** the account has no display name, or a display name that yields no character
- **THEN** the rail avatar shows the first character of the login, uppercased

#### Scenario: No account

- **WHEN** no account is present
- **THEN** the rail avatar renders the bundled placeholder image
- **AND** it is not filled `logo`
- **AND** no initials are drawn

#### Scenario: Avatar tracks the session

- **WHEN** the session state changes
- **THEN** the rail avatar re-renders to match without navigation or restart

#### Scenario: Avatar still opens the account menu

- **WHEN** the user activates the rail avatar
- **THEN** the account popover opens
- **AND** the popover's contents are supplied by the account-menu capability

### Requirement: Paint order, clipping and shrink invariants

GPUI has no z-index, so a later sibling paints over an earlier one and there is no way to raise an element without moving it. The account popover SHALL therefore be mounted as the last child of the window's root, and the shell SHALL NOT clip it against the nav rail, the content card, the player-bar row or the window edge. Every flex child of the shell that must be allowed to shrink SHALL be marked as shrinkable, because a GPUI flex child otherwise sizes to its content and displaces its siblings: the content card SHALL be horizontally shrinkable and the body row vertically shrinkable.

#### Scenario: Popover paints over the whole shell

- **WHEN** the account popover opens from the rail avatar at the bottom of the rail
- **THEN** it paints over the content card and over the player-bar row
- **AND** it is fully visible within the window bounds
- **AND** it is not clipped by the content card's clip

#### Scenario: Raising by reordering is the only mechanism

- **WHEN** an element in the shell must paint above its siblings
- **THEN** it is placed later in child order
- **AND** no z-index, stacking context or layer index is relied upon

#### Scenario: Wide content does not displace the rail

- **WHEN** a screen renders a row wider than the content card
- **THEN** the content card shrinks to the space the rail leaves
- **AND** the rail keeps its `72` px width
- **AND** nothing is pushed past the right edge of the window

#### Scenario: Tall content does not displace the player bar

- **WHEN** a screen renders content taller than the content card
- **THEN** the body row shrinks to the space the player-bar row leaves
- **AND** the player-bar row keeps its `70` px height

#### Scenario: Window at its minimum size

- **WHEN** the window is resized to its minimum size
- **THEN** the rail, the content card and the player-bar row are all still laid out
- **AND** no child overflows the window

### Requirement: The rail offers four destinations, with Search second

The rail SHALL offer four destinations in order — Главное, Поиск, Коллекция, Настройки — drawn with the `house`, `search`, `heart` and `settings` icons respectively, matching `Links` in the design (`bsJKD`). The order SHALL be asserted by a test rather than left to inspection: `the_rail_offers_three_destinations_in_the_designed_order` (`packages/desktop/src/model/route.rs:34-39`) asserts the three-element `IN_NAVBAR` slice verbatim (`model/route.rs:17`) and must fail; it SHALL be renamed and re-asserted at four elements in the designed order, and SHALL NOT be loosened into a length check, a set comparison or a `contains` assertion. The rail's geometry SHALL NOT change: four 38 px pills with three 6 px gaps (`packages/ui/src/navbar.rs:103-107`, `:13-17`) still lay out between the rail's 42 px top inset and the account avatar, because the two groups are distributed by `justify_between` rather than clipped — the stale doc note claiming "three items of 38 px with two 6 px gaps" (`navbar.rs:19-24`) is corrected in the same change.

Reaching Settings from the account menu SHALL continue to work, and both entry points SHALL produce the same showing route and the same rail state. The keyboard shortcut SHALL be a second entry point to Search on the same terms: `OpenSearch` on `cmd-k` / `ctrl-k` (replacing `FocusSearch` on `cmd-f` / `ctrl-f`, `packages/desktop/src/main.rs:33-39`, `:60-63`) SHALL navigate to `Route::Search` and SHALL leave the rail in exactly the state activating the Поиск destination leaves it in — one `AppVm::navigate` for both (`viewmodel/app_vm.rs:27`, `main.rs:182-184`), never a second navigation and never a route the rail disagrees with.

Adding the destination is an enum variant plus the shell's existing lookups — `Route::Search` (`model/route.rs:6-13`), `navbar_id` returning `"search"` (`main.rs:238-244`), `navbar_icon` returning `AppIcon::Search`, which already exists and already resolves to `icons/search.svg` (`packages/ui/src/icon.rs:27`, `:82`), and one more arm in `route_outlet` (`main.rs:215-236`) — so no routing table and no second navigation mechanism is introduced.

How a showing destination is drawn is unchanged and is specified by `### Requirement: Rail item states are distinguishable by fill, not by icon colour alone` (`openspec/specs/app-shell/spec.md:91-93`); the rail's width, insets, logo and avatar placement are unchanged and are specified by `### Requirement: Nav rail composition and metrics`.

#### Scenario: Four destinations in the designed order

- **WHEN** the rail renders
- **THEN** Главное, Поиск, Коллекция and Настройки are present in that order
- **AND** Поиск sits between Главное and Коллекция, not appended after Настройки

#### Scenario: The order is pinned by a test, not by inspection

- **WHEN** the navbar order test runs
- **THEN** it asserts the full four-element sequence in the designed order
- **AND** it is not a length check, a set comparison or a membership assertion
- **AND** a change that reorders or drops a destination fails it

#### Scenario: Each destination is drawn with its designed glyph

- **WHEN** the rail renders
- **THEN** Главное, Поиск, Коллекция and Настройки are drawn with `house`, `search`, `heart` and `settings` respectively
- **AND** the `search` glyph is reached through an `AppIcon` variant, not through a loose asset path

#### Scenario: The rail absorbs the fourth destination without clipping

- **WHEN** the rail renders at any window height at or above the window minimum
- **THEN** all four pills are laid out at 38 px with 6 px between them
- **AND** the slack between the destination group and the account avatar is distributed rather than any destination being clipped or hidden
- **AND** no scroll container and no fade appears in the rail

#### Scenario: Search reached from the rail

- **WHEN** the user activates the Поиск destination
- **THEN** the Search screen renders in the content card
- **AND** the Поиск pill takes the showing rendering
- **AND** every other destination's pill takes the idle rendering

#### Scenario: The shortcut and the rail item agree

- **WHEN** the user presses the search shortcut from any route
- **THEN** the showing route becomes Search and the Поиск pill takes the showing rendering
- **AND** the rail state is indistinguishable from the state activating the Поиск destination produces
- **AND** pressing the shortcut while Search is already showing changes neither the showing route nor the rail state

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

