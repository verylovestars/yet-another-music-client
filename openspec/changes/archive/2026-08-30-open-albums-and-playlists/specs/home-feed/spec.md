## MODIFIED Requirements

### Requirement: ShelfCard and TrackRow are stateless shared widgets that report intent

`ShelfCard` and `TrackRow` SHALL live in `packages/ui` and SHALL be reusable by other routes. They
SHALL take their data through a builder API, report each distinct user intent through its own
callback, and hold no ViewModel and no domain state. An intent with no callback attached SHALL render
without the affordance that advertises it — no pointer cursor and no hover response on that element —
so a control is clickable exactly when it does something. Audio decode and output remain a non-goal,
so activating either SHALL set player state through a ViewModel command and SHALL NOT be expected to
produce sound.

`TrackRow`'s anatomy, its `Default`/`Hover`/`MenuOpen` states, its cover play affordance, its
trailing control and cell and its context menu are specified by the `track-row` capability and SHALL
NOT be restated here.

`ShelfCard`'s anatomy, its resting/hover/pending states, its play control and its two intents are
specified by the `entity-card` capability and SHALL NOT be restated here. What this requirement keeps
for both widgets is only the rule Home depends on: an unwired intent renders inert.

Home's own rows SHALL be built with an activate callback and **no** like callback and **no** menu
callback, because they stand in for content Home does not yet have. Their hearts, their covers and
their trailing cells therefore render in the inert forms `track-row` defines: no pointer cursor, no
hover brightening, no play scrim, and the duration kept on hover in place of a `⋯`.

#### Scenario: Widget takes data and returns intent

- **WHEN** `ShelfCard` or `TrackRow` is constructed
- **THEN** every value it renders was passed in through its builder API
- **AND** it accepts no ViewModel entity and imports no ViewModel type
- **AND** each interaction it supports is exposed as a callback the caller routes to a command

#### Scenario: Home does not restate the card

- **WHEN** this capability describes a shelf card or a recent card
- **THEN** it names `ui::ShelfCard` and the options Home passes
- **AND** it states no pixel value, colour token, font size or glyph name that `entity-card` states

## ADDED Requirements

### Requirement: A landing entity carries the identity of the playlist it is

A shelf entry reduced from the landing feed SHALL carry the identity of the entity it stands for,
where the response supplies one, as part of the entry rather than beside it. The identity SHALL be
read from the fields the service already sends and SHALL NOT be reconstructed from, or confused with,
the landing block's own opaque entity id — that id addresses a landing card, not a playlist.

The identity SHALL be optional on the entry. A landing block may return an entity kind this app has
no route for, and such an entry SHALL still render as a card rather than being dropped from the
shelf.

#### Scenario: An entry the response identifies

- **WHEN** a landing entity carries the two fields that identify a playlist
- **THEN** the reduced entry carries that playlist's identity
- **AND** the identity is the one the entity's own route is built from

#### Scenario: An entry the response does not identify

- **WHEN** a landing entity carries no identity this app can route to
- **THEN** the entry still carries its title, subtitle and cover URI
- **AND** it is still rendered in the shelf
- **AND** it carries no identity rather than a fabricated one

#### Scenario: The landing id is not an entity id

- **WHEN** an entry is reduced
- **THEN** the landing block's own entity id is not used as the playlist's identity
- **AND** no request is ever addressed with it

### Requirement: A shelf card opens the playlist it stands for

A shelf card built from a landing entity that carries an identity SHALL open that entity's route when
activated, carrying its identity, and the rail SHALL gain no destination. Activating it SHALL NOT
change the player's queue or transport: the card stands for a playlist, and the screen it opens is
where playing one is decided.

A shelf card whose entry carries no identity, and every one of the six designed placeholder cards,
SHALL remain inert — no pointer cursor, no hover response, and nothing happens on click — because
there is nothing for them to open.

Each shelf card's element id SHALL be derived from a value that is unique among the cards on screen.

#### Scenario: Activating a real shelf card

- **WHEN** a shelf card whose entry carries an identity is activated
- **THEN** the route becomes that entity's route carrying its identity
- **AND** the entity's screen renders in the content card
- **AND** the player's queue and transport are unchanged

#### Scenario: Back returns to Home

- **WHEN** an entity opened from a shelf card is closed with the back control
- **THEN** the route returns to Home
- **AND** while the entity was showing, the `Главное` rail pill carried the showing rendering

#### Scenario: A placeholder card opens nothing

- **WHEN** the shelf is showing the six designed placeholder cards
- **THEN** none of them shows a pointer cursor or a hover response
- **AND** clicking one changes neither the route nor the player

#### Scenario: An unidentified real card opens nothing

- **WHEN** a real entry carries no identity
- **THEN** its card draws its title, subtitle and cover as any other card does
- **AND** it shows no pointer cursor and clicking it changes nothing
