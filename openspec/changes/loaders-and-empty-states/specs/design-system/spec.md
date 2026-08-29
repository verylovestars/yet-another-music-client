## ADDED Requirements

### Requirement: Loading and empty renderings are shared components, not per-surface prose

Every surface that renders in-flight work, an empty result or a failed fetch SHALL do so through
the shared components in `packages/ui`, and SHALL NOT write a bespoke status line, notice block or
placeholder column of its own. The components are: a skeleton primitive, a skeleton track list, a
spinner, a spinner-with-label line, an empty state, and the pill button the empty state's actions
are drawn with. A surface SHALL supply the copy, the icon and the handlers; the form
SHALL come from the component.

The skeleton SHALL be filled `cover-placeholder`, so it is one token and resolves per appearance
with no branch at the call site. Its animation SHALL be defined once, inside the primitive, so two
skeletons on one screen cannot run at different periods.

A skeleton that stands in for a `TrackRow` SHALL use `TrackRow`'s own metrics — `ROW_HEIGHT`, its
horizontal padding, its gap, its cover size and radius, and its reserved `DURATION_SLOT` — rather
than the board's specimen metrics, so the list does not move when the real rows arrive. A skeleton
that stands in for a `ShelfCard` SHALL likewise use that card's own width and square cover.

#### Scenario: A surface needs a loading rendering

- **WHEN** a route renders a state whose meaning is "the content is on its way"
- **THEN** it renders the shared skeleton or the shared spinner line
- **AND** it does not build a placeholder column, bar or status line beside itself

#### Scenario: A surface needs an empty or failed rendering

- **WHEN** a route renders a state whose meaning is "there is nothing here" or "we could not find out"
- **THEN** it renders the shared empty state, supplying icon, title, detail and up to two actions
- **AND** the two meanings are given different icons and different actions, never the same rendering

#### Scenario: A skeleton stands in for a row that will replace it

- **WHEN** a skeleton track list is rendered where real `TrackRow`s will land
- **THEN** each skeleton row occupies `ROW_HEIGHT` with the row's own padding, gap, cover and duration slot
- **AND** the rows do not shift vertically or horizontally when the real rows arrive

### Requirement: The empty state renders the designed halo, type ramp and pill actions

The empty state SHALL render, centred on both axes: a 56×56 circle filled `bg-sunken` holding one
24×24 icon in `text-tertiary`; a title at 14/600 `text-primary`; an optional detail line at
12/normal `text-secondary`, line-height 1.45, centred and wrapped at 260 px; and zero, one or two
actions in an `h_flex` at gap 10.

An action SHALL be a pill — radius 99, padding [9,16], a 12/600 label — whose primary variant is
filled `accent` with no border and whose secondary variant is filled `bg-sunken` with a 1 px
`border-hairline`. The primary label SHALL be the **light** `text-primary` in both appearances,
for the reason the accent chip already states: `accent` is theme-independent, so its foreground has
to be. The secondary label SHALL be the themed `text-primary`, because `bg-sunken` is themed and a
fixed dark label would be unreadable on its dark value.

The pill SHALL NOT replace the outlined button geometry the design gives for a settled surface;
both SHALL exist, and a surface SHALL pick by whether the control is the only thing on the surface.

The 14/600 title SHALL be a named row of the type scale rather than a literal at the component,
since the design names it.

#### Scenario: An empty state with two actions

- **WHEN** an empty state is rendered with a primary and a secondary action
- **THEN** the halo, title and detail render as specified and the detail wraps at 260 px
- **AND** the primary action is an `accent` pill and the secondary a `bg-sunken` pill with a hairline border
- **AND** the primary label holds its light `text-primary` in both appearances, and the secondary label follows the theme

#### Scenario: An empty state with no action

- **WHEN** the state offers nothing to do — nothing failed and nothing can be retried
- **THEN** the actions row is absent, not an empty box
