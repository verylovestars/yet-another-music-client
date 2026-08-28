## ADDED Requirements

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

## REMOVED Requirements

### Requirement: Settings is a rail destination

**Reason**: The requirement pins the rail at *three* destinations in a fixed order — *"The rail SHALL offer three destinations in order — Главное, Коллекция, Настройки"* — and asserts that order in a scenario of its own, which a fourth destination contradicts outright. Search becomes the app's fourth route in this change: `Route` gains a `Search` variant and `IN_NAVBAR` gains a second entry (`packages/desktop/src/model/route.rs:6-13`, `:17`), matching `Links` in the design (`bsJKD`) and `Screen - Search` (`G847ny`), which draws the `search` item in the rail's second slot. The requirement cannot be amended in place without changing the very number it exists to pin, and its name — scoping a rail-wide guarantee to Settings — was already the wrong home for it.

**Migration**: The replacement is `### Requirement: The rail offers four destinations, with Search second` in this same delta. Every guarantee the removed requirement made about Settings is carried forward verbatim rather than dropped: that Settings is a rail destination drawn with the `settings` icon; that activating the Настройки destination renders the Settings screen and gives its pill the showing rendering; that reaching Settings from the account menu continues to work, renders the same screen and gives the same pill the showing rendering without a second navigation, with the account menu's entry remaining present and reachable; that both entry points produce the same showing route and the same rail state; and that activating the destination that is already showing changes nothing and schedules no repaint. Its three scenarios about Settings and about inert re-activation appear in the replacement with their wording intact; the pinned-order scenario is the only one that changes, becoming a four-element assertion. How a rail item is drawn was never this requirement's to give and stays with `### Requirement: Rail item states are distinguishable by fill, not by icon colour alone`, which this change does not touch.
