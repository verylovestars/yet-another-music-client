## MODIFIED Requirements

### Requirement: ShelfCard and TrackRow are stateless shared widgets that report intent

`ShelfCard` and `TrackRow` SHALL live in `packages/ui` and SHALL be reusable by other routes. They SHALL take their data through a builder API, report each distinct user intent through its own callback, and hold no ViewModel and no domain state. An intent with no callback attached SHALL render without the affordance that advertises it — no pointer cursor and no hover response on that element — so a control is clickable exactly when it does something. Their text column SHALL be allowed to shrink, and both SHALL have a hover state. Audio decode and output remain a non-goal, so activating either SHALL set player state through a ViewModel command and SHALL NOT be expected to produce sound.

Everything else in this requirement is unchanged: the widgets stay in `packages/ui`, stay free of ViewModels, take data through builders, report each intent separately, shrink their text column and show a hover state. What is added is the rule that an unwired intent renders inert rather than merely unresponsive.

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

#### Scenario: An unwired like control is inert

- **WHEN** a `TrackRow` is built with no like callback, as Home's placeholder rows are
- **THEN** its heart shows no pointer cursor and no hover response
- **AND** the glyph still renders in its unliked form, so the row's anatomy is unchanged
- **AND** clicking it does nothing and does not activate the row

#### Scenario: The like control renders two distinct states

- **WHEN** a `TrackRow` is built with its liked flag set, and again with it clear
- **THEN** the liked form draws `heart-filled` in `like-active` and the unliked form draws `heart` in `text-tertiary`
- **AND** both occupy the same 16 px box, so the row's layout does not depend on the state

#### Scenario: Long text shrinks instead of overflowing

- **WHEN** a title or subtitle is longer than the space available
- **THEN** the text column shrinks within its row rather than pushing its siblings out of the layout
- **AND** the trailing elements of a `TrackRow` stay in place

#### Scenario: Hover is visible

- **WHEN** the pointer is over a `ShelfCard` or a `TrackRow`
- **THEN** the widget shows a hover state
- **AND** the state is a fill change only, with no transition or animation
