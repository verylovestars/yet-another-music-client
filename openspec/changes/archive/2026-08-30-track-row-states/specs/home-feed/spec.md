## MODIFIED Requirements

### Requirement: ShelfCard and TrackRow are stateless shared widgets that report intent

`ShelfCard` and `TrackRow` SHALL live in `packages/ui` and SHALL be reusable by other routes. They
SHALL take their data through a builder API, report each distinct user intent through its own
callback, and hold no ViewModel and no domain state. An intent with no callback attached SHALL render
without the affordance that advertises it — no pointer cursor and no hover response on that element —
so a control is clickable exactly when it does something. Their text column SHALL be allowed to
shrink, and both SHALL have a hover state. Audio decode and output remain a non-goal, so activating
either SHALL set player state through a ViewModel command and SHALL NOT be expected to produce sound.

`TrackRow`'s anatomy, its `Default`/`Hover`/`MenuOpen` states, its cover play affordance, its
trailing control and cell and its context menu are specified by the `track-row` capability and SHALL
NOT be restated here. What this requirement keeps for the row is only the rule Home depends on: an
unwired intent renders inert.

Home's own rows SHALL be built with an activate callback and **no** like callback and **no** menu
callback, because they stand in for content Home does not yet have. Their hearts, their covers and
their trailing cells therefore render in the inert forms `track-row` defines: no pointer cursor, no
hover brightening, no play scrim, and the duration kept on hover in place of a `⋯`.

#### Scenario: Widget takes data and returns intent

- **WHEN** `ShelfCard` or `TrackRow` is constructed
- **THEN** every value it renders was passed in through its builder API
- **AND** it accepts no ViewModel entity and imports no ViewModel type
- **AND** each interaction it supports is exposed as a callback the caller routes to a command

#### Scenario: A track row is activated

- **WHEN** a user activates a row in `"Недавно прослушанное"`
- **THEN** that track becomes the player's current track
- **AND** the transport state changes accordingly
- **AND** no audio is produced, and this is not reported as a failure

#### Scenario: A shelf card is activated

- **WHEN** a user activates a shelf card
- **THEN** the card reports its identity to the caller
- **AND** a placeholder card reports that it is provisional rather than starting playback of content
  that does not exist

#### Scenario: The like control is distinct from the row

- **WHEN** a user activates the like control inside a track row
- **THEN** the row's own activation callback does not fire
- **AND** the two intents are reported through separate callbacks

#### Scenario: An unwired like control is inert

- **WHEN** a `TrackRow` is built with no like callback, as Home's placeholder rows are
- **THEN** its heart shows no pointer cursor and no hover response
- **AND** the glyph still renders in its unliked form at `text-tertiary` in every state, so the row's
  anatomy is unchanged
- **AND** clicking it does nothing and does not activate the row

#### Scenario: Home's rows offer no context menu

- **WHEN** a row in `"Недавно прослушанное"` is hovered
- **THEN** its trailing cell still shows the duration and draws no `⋯`
- **AND** no menu can be opened from Home

#### Scenario: Long text shrinks instead of overflowing

- **WHEN** a title or subtitle is longer than the space available
- **THEN** the text column shrinks within its row rather than pushing its siblings out of the layout
- **AND** the trailing elements of a `TrackRow` stay in place

#### Scenario: Hover is visible

- **WHEN** the pointer is over a `ShelfCard` or a `TrackRow`
- **THEN** the widget shows a hover state
- **AND** for a `ShelfCard` the state is a fill change only, with no transition or animation
- **AND** for a `TrackRow` the state is the one the `track-row` capability defines
