## MODIFIED Requirements

### Requirement: The wave hero offers one primary action that never dead-ends

The hero SHALL show the title `"Моя волна"`, the subtitle
`"Бесконечный поток, который подстраивается под вас"`, one primary action labelled `"Слушать"`,
and two chips labelled `"Под настроение"` and `"По жанру"`. Activating `"Слушать"` SHALL start the
wave for an authenticated session and SHALL open the sign-in route for an anonymous session. It
SHALL NOT be disabled, hidden or silently inert in either state. Starting the wave SHALL establish
the returned tracks as the player's queue and SHALL begin playing the first of them.

#### Scenario: Authenticated user activates the wave

- **WHEN** an authenticated user activates `"Слушать"`
- **THEN** the wave is requested from the account-bound rotor endpoints
- **AND** the returned tracks become the player's queue in the order they were returned
- **AND** the first returned track becomes the player's current track and starts playing
- **AND** the in-flight request is visible on the hero until it settles

#### Scenario: Anonymous user activates the wave

- **WHEN** an anonymous user activates `"Слушать"`
- **THEN** no account-bound rotor request is issued
- **AND** the sign-in route is offered from the hero
- **AND** the reason the wave needs an account is stated in one sentence
- **AND** the hero is not left in a state with nothing to do next

#### Scenario: The hero acts on the session it has now

- **WHEN** the session transitions from `Anonymous` to `Authenticated` while Home is open
- **THEN** activating `"Слушать"` afterwards starts the wave rather than offering sign-in
- **AND** no navigation or restart is required

#### Scenario: A wave whose first track cannot be played

- **WHEN** the first returned track's stream cannot be resolved
- **THEN** the failure is reported as a playback fault
- **AND** the hero is not left claiming a request is still in flight

### Requirement: ShelfCard and TrackRow are stateless shared widgets that report intent

`ShelfCard` and `TrackRow` SHALL live in `packages/ui` and SHALL be reusable by other routes. They
SHALL take their data through a builder API, report each distinct user intent through its own
callback, and hold no ViewModel and no domain state. Their text column SHALL be allowed to shrink,
and both SHALL have a hover state. Activating either SHALL report intent through a callback the
caller routes to a ViewModel command; the widget SHALL know nothing about whether that command
produces sound.

#### Scenario: Widget takes data and returns intent

- **WHEN** `ShelfCard` or `TrackRow` is constructed
- **THEN** every value it renders was passed in through its builder API
- **AND** it accepts no ViewModel entity and imports no ViewModel type
- **AND** each interaction it supports is exposed as a callback the caller routes to a command

#### Scenario: A track row is activated

- **WHEN** a user activates a row in `"Недавно прослушанное"`
- **THEN** that track becomes the player's current track
- **AND** the transport state changes accordingly
- **AND** the widget itself neither starts nor references an audio pipeline

#### Scenario: A shelf card is activated

- **WHEN** a user activates a shelf card
- **THEN** the card reports its identity to the caller
- **AND** a placeholder card reports that it is provisional rather than starting playback of
  content that does not exist

#### Scenario: The like control is distinct from the row

- **WHEN** a user activates the like control inside a track row
- **THEN** the row's own activation callback does not fire
- **AND** the two intents are reported through separate callbacks

#### Scenario: Long text shrinks instead of overflowing

- **WHEN** a title or subtitle is longer than the space available
- **THEN** the text column shrinks within its row rather than pushing its siblings out of the
  layout
- **AND** the trailing elements of a `TrackRow` stay in place

#### Scenario: Hover is visible

- **WHEN** the pointer is over a `ShelfCard` or a `TrackRow`
- **THEN** the widget shows a hover state
- **AND** the state is a fill change only, with no transition or animation

### Requirement: Recently played is designed placeholder content in this change

No play-history endpoint is wrapped, so nothing the user played is retrievable.
`"Недавно прослушанное"` SHALL therefore render the four designed placeholder rows in every
session state. This change SHALL NOT invent a play-history endpoint, SHALL NOT substitute a queue,
a chart or a search result for play history, and SHALL NOT record a local play history. The
existence of real playback SHALL NOT be taken as licence to synthesise a history from it.

#### Scenario: Recently played renders in every session state

- **WHEN** Home renders for an anonymous or an authenticated session
- **THEN** the four designed placeholder rows are shown
- **AND** they are visibly provisional and not worded as an empty state

#### Scenario: No substitute source is used

- **WHEN** the recently-played section is populated
- **THEN** its rows come from the designed placeholder content
- **AND** no queue, chart, search result or locally recorded play list is substituted
- **AND** the section does not claim these tracks were played by this user
