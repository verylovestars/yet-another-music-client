## MODIFIED Requirements

### Requirement: ShelfCard and TrackRow are stateless shared widgets that report intent

`ShelfCard` and `TrackRow` SHALL live in `packages/ui` and SHALL be reusable by other routes. They SHALL take their data through a builder API, report each distinct user intent through its own callback, and hold no ViewModel and no domain state. Their text column SHALL be allowed to shrink, and both SHALL have a hover state. Audio decode and output remain a non-goal, so activating either SHALL set player state through a ViewModel command and SHALL NOT be expected to produce sound.

A `TrackRow`'s trailing edge SHALL be declared rather than derived, for the same reason its height is: the widget states its height in advance so a windowed list cannot be given a row that disagrees with it, and it SHALL likewise state the width of its duration slot so a control the user aims at does not move between rows. The duration SHALL occupy a reserved slot of at least `DURATION_SLOT`, whose width SHALL be at least that of the widest `mm:ss` string the app's own font can draw at the small type scale, so that every duration the widget renders fits the reservation without widening it; and that slot SHALL be rendered whether or not the row carries a duration. The duration text SHALL be right-aligned within the slot. The reservation SHALL be a minimum and not a cap: a duration wider than the reservation SHALL widen its own row's slot rather than be truncated, clipped, or painted over the control beside it. The reservation SHALL be a property of the row and SHALL NOT depend on which trailing control the row draws, so a list mixing rows that carry durations with rows that do not aligns.

The trailing control itself needs no declared box, because it is already a fixed-size glyph in a non-flexing element and every control the row offers is the same size.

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
- **AND** a placeholder card reports that it is provisional rather than starting playback of content that does not exist

#### Scenario: The like control is distinct from the row

- **WHEN** a user activates the like control inside a track row
- **THEN** the row's own activation callback does not fire
- **AND** the two intents are reported through separate callbacks

#### Scenario: Long text shrinks instead of overflowing

- **WHEN** a title or subtitle is longer than the space available
- **THEN** the text column shrinks within its row rather than pushing its siblings out of the layout
- **AND** the trailing elements of a `TrackRow` stay in place

#### Scenario: A row with no duration reserves the slot anyway

- **WHEN** a `TrackRow` is built with no duration
- **THEN** the duration slot is still laid out at its reserved width, empty
- **AND** the trailing control sits at the same horizontal position it occupies on a row that has a duration
- **AND** no duration is invented to fill the slot

#### Scenario: Durations of different lengths do not move the trailing control

- **WHEN** one row shows `9:59` and the next shows `10:00`
- **THEN** both durations end at the same right edge
- **AND** both rows' trailing controls share one horizontal position

#### Scenario: A duration wider than the reservation is drawn in full

- **WHEN** a row carries a duration whose rendered string is wider than the reservation
- **THEN** the duration is rendered complete, neither truncated nor clipped
- **AND** that row's slot widens to hold it, moving only that row's trailing control
- **AND** every other row in the list keeps its trailing position

#### Scenario: Hover is visible

- **WHEN** the pointer is over a `ShelfCard` or a `TrackRow`
- **THEN** the widget shows a hover state
- **AND** the state is a fill change only, with no transition or animation
