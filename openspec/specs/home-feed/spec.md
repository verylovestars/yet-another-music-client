# home-feed Specification

## Purpose
TBD - created by archiving change home-feed. Update Purpose after archive.
## Requirements
### Requirement: Home renders the designed feed on first paint

`Home` today is an empty `div().size_full()` — the app's first screen shows nothing. Home SHALL render three sections in order, separated by a 19 px gap inside the content card's scroll area: the wave hero, the shelf `"Собрано для вас"`, and `"Недавно прослушанное"`. All three SHALL be present on first paint in every session state, before any network work completes. Home SHALL NOT render an empty, blank or skeleton-only screen while it waits for data.

#### Scenario: First paint of Home

- **WHEN** the app opens on the Home route
- **THEN** the wave hero, the shelf `"Собрано для вас"` and `"Недавно прослушанное"` are all laid out
- **AND** each section is laid out before any content request has returned
- **AND** no section is omitted because its data has not arrived

#### Scenario: Anonymous user sees a complete screen

- **WHEN** an anonymous user opens Home
- **THEN** every section renders with content in it
- **AND** no section renders as empty, blank or as an error
- **AND** nothing on the screen requires signing in before it will render

#### Scenario: Sections keep their designed order

- **WHEN** Home renders in any session state
- **THEN** the wave hero is first, the shelf second and `"Недавно прослушанное"` third
- **AND** the order does not change with session state or with which content source supplied the section

### Requirement: The wave hero offers one primary action that never dead-ends

The hero SHALL show the title `"Моя волна"`, the subtitle `"Бесконечный поток, который подстраивается под вас"`, one primary action labelled `"Слушать"`, and two chips labelled `"Под настроение"` and `"По жанру"`. Activating `"Слушать"` SHALL start the wave for an authenticated session and SHALL open the sign-in route for an anonymous session. It SHALL NOT be disabled, hidden or silently inert in either state.

#### Scenario: Authenticated user activates the wave

- **WHEN** an authenticated user activates `"Слушать"`
- **THEN** the wave is requested from the account-bound rotor endpoints
- **AND** the first returned track becomes the player's current track
- **AND** the in-flight request is visible on the hero until it settles
- **AND** no audio is produced, because audio output remains a non-goal

#### Scenario: Anonymous user activates the wave

- **WHEN** an anonymous user activates `"Слушать"`
- **THEN** no account-bound rotor request is issued
- **AND** the sign-in route is offered from the hero
- **AND** the reason the wave needs an account is stated in one sentence
- **AND** the hero is not left in a state with nothing to do next

#### Scenario: The hero acts on the session it has now

- **WHEN** the session transitions from `Anonymous` to `Authenticated` while Home is open
- **THEN** activating `"Слушать"` afterwards starts the wave rather than offering sign-in
- **AND** no re-navigation or restart is needed

### Requirement: Provisional surfaces are visibly provisional

`"Под настроение"` and `"По жанру"` change nothing in this change. Every surface on Home that renders designed content instead of the user's own data — the two chips, placeholder shelf cards and placeholder recent rows — SHALL carry a visible indication that it is provisional. That indication SHALL NOT read as a failure, an error or an empty state.

#### Scenario: A chip is activated

- **WHEN** a user activates `"Под настроение"` or `"По жанру"`
- **THEN** nothing about the player or the feed changes
- **AND** the chip is visibly marked as not yet functional
- **AND** no error is raised and no notification is shown

#### Scenario: Placeholder content is not passed off as personal

- **WHEN** Home renders designed placeholder content in place of the user's own data
- **THEN** that content is marked as provisional where the user can see it
- **AND** it is not presented as personalised, recommended or recently played data about this user

### Requirement: Shelf content follows a declared source precedence

The shelf `"Собрано для вас"` SHALL choose its content by one precedence, in order: the account-bound landing blocks when the session is authenticated and the fetch succeeded; otherwise the six designed placeholder cards. The card count SHALL follow from the source rather than being fixed: when the designed placeholders supply the shelf it renders all six of them, and when the landing feed supplies it the shelf renders exactly as many cards as the feed returned. The two sources SHALL NOT be mixed, and a short block SHALL NOT be topped up to any count.

#### Scenario: Authenticated session with landing blocks

- **WHEN** an authenticated session's landing fetch returns entities
- **THEN** the shelf shows those entities' own titles, subtitles and covers
- **AND** no designed placeholder card is mixed in with them
- **AND** none of them carries a provisional marking

#### Scenario: Anonymous session

- **WHEN** the session is `Anonymous`
- **THEN** no landing request is issued
- **AND** the shelf shows the six designed placeholder cards
- **AND** each is marked provisional rather than presented as personalised

#### Scenario: Landing returns fewer than six entities

- **WHEN** an authenticated landing fetch returns fewer than six entities
- **THEN** the shelf renders exactly the entities it received, and no more card slots than that
- **AND** the remaining width is not filled with designed placeholders as though they were real recommendations
- **AND** the shelf's layout does not distribute a short block as though it were six cards

#### Scenario: The shelf header links onward

- **WHEN** the shelf renders
- **THEN** its header shows the title `"Собрано для вас"` and a trailing `"Все"`
- **AND** `"Все"` is present in every session state

### Requirement: Real shelf cards draw their own cover art

A shelf card built from a landing entity SHALL draw that entity's cover art inside its cover square. The card SHALL request the cover through the `cover-art` capability rather than fetching anything itself, and SHALL pass the entity's `cover_uri` unmodified — Home SHALL NOT build a URL, substitute the service's size template, or choose a scheme. A card whose entity carries no `cover_uri`, and a card whose cover has not arrived or has failed, SHALL render the placeholder fill that every cover square renders today, at the same size and radius.

#### Scenario: A card supplied by the API

- **WHEN** a shelf card is built from a landing entity that carries a `cover_uri`
- **THEN** that cover is requested and drawn inside the card's cover square
- **AND** the image is cropped to fill the square and clipped to its radius
- **AND** Home performs no URL construction of its own

#### Scenario: A card whose cover has not arrived

- **WHEN** a shelf card's cover is still loading, has failed, or was never supplied
- **THEN** the square renders its placeholder fill at the designed size and radius
- **AND** the card's height and the shelf's layout are unchanged

#### Scenario: Designed placeholder cards keep their tints

- **WHEN** the shelf shows the six designed placeholder cards
- **THEN** each renders its designed tint
- **AND** no cover request is issued for any of them

#### Scenario: The hero art is still drawn by the app

- **WHEN** the hero renders
- **THEN** its art is a gradient drawn by the app with a single-colour glyph centred on it
- **AND** the glyph is tinted by the element's own text colour, because an SVG rasterises to an alpha mask
- **AND** no image is fetched for it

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

### Requirement: In-flight work on Home is observable

Any request Home issues SHALL be representable as a state on Home's ViewModel, and the view SHALL render a pending form from that state. The view SHALL NOT inspect a task handle, and SHALL NOT block first paint on a request.

#### Scenario: A fetch is in flight

- **WHEN** Home has issued a content request that has not returned
- **THEN** the pending state is readable from the ViewModel
- **AND** the affected section renders a pending form while the rest of the screen stays interactive
- **AND** the pending form is distinguishable from an empty result and from a failure

#### Scenario: First paint does not wait

- **WHEN** Home is opened
- **THEN** it paints its full layout before any request settles
- **AND** the request is started from a ViewModel command rather than from `render`

### Requirement: A failed fetch leaves Home usable and offers a retry

A failed content request SHALL be recorded as a state, never a panic. Home SHALL stay laid out and
navigable, SHALL fall back to the designed placeholder content for the affected section, and SHALL
offer an explicit retry for that section.

This applies to every section that issues a request, which is now the shelf **and** the recently
played rail. The two fail independently: one failing SHALL NOT change what the other shows, and each
SHALL offer its own retry rather than one retry standing for the page.

#### Scenario: Landing fetch fails

- **WHEN** an authenticated landing fetch fails
- **THEN** the failure is recorded as a state on Home's ViewModel
- **AND** the shelf falls back to the designed placeholder cards
- **AND** a retry is offered for that section
- **AND** the hero and `"Недавно прослушанное"` remain usable

#### Scenario: The play-history fetch fails

- **WHEN** an authenticated play-history fetch fails
- **THEN** the failure is recorded as a state on Home's ViewModel
- **AND** the section falls back to the four designed rows, marked provisional
- **AND** a retry is offered for that section alone
- **AND** the hero and the shelf remain usable and keep whatever they were showing

#### Scenario: Retry is repeatable

- **WHEN** a user activates the retry and it fails again
- **THEN** the section returns to its failed state rather than accumulating notices
- **AND** the retry stays available

#### Scenario: An expected refusal is not an error

- **WHEN** a request is refused because it requires a bound account
- **THEN** that is rendered as the anonymous form of the section, not as a failure
- **AND** no retry is offered for something signing in would resolve

### Requirement: Recently played shows the account's own history or nothing it claims is theirs

`"Недавно прослушанное"` SHALL be populated from the account's play-history block and from nothing
else. A queue, a chart, a landing shelf, a search result or a locally recorded history SHALL NOT
stand in for it. When the account's history is not available — the session is `Anonymous`, the
request is in flight, it failed, or it returned nothing — the section SHALL render the four designed
rows it renders today, and those rows SHALL be marked provisional. Designed content SHALL NOT be
mixed with real history, and SHALL NOT be given cover art, a count or any other dressing that would
let it read as the user's own.

#### Scenario: An authenticated account with history

- **WHEN** the play-history request returns entities for an authenticated session
- **THEN** the section shows those entities, newest first, in the order the service returned them
- **AND** each shows its own title, its own second line and its own cover
- **AND** no designed row is mixed in with them
- **AND** none of them is marked provisional

#### Scenario: An anonymous session

- **WHEN** the session is `Anonymous`
- **THEN** no play-history request is issued
- **AND** the four designed rows render, marked provisional
- **AND** this is not rendered as a failure and offers no retry

#### Scenario: An account with no history yet

- **WHEN** the play-history request succeeds and returns no entities
- **THEN** the four designed rows render, marked provisional
- **AND** the section is not left blank and is not rendered as a failure

#### Scenario: No substitute source

- **WHEN** the section is populated
- **THEN** no request is issued for a queue, a chart, a landing shelf or a search result to stand in
  for play history
- **AND** no play history is recorded locally to fill it

### Requirement: The recent rail scrolls horizontally under a heading that does not move

The section SHALL render its entities as one horizontal row of cards that scrolls sideways, with the
heading laid out as a sibling above the row rather than as a layer over it. The row SHALL show as
many cards as the service returned — it SHALL NOT wrap to a second line, SHALL NOT be padded to a
fixed count, and SHALL NOT drop entities beyond one. The rail SHALL restrict its own scrolling to the
horizontal axis, so a vertical wheel scrolls the page rather than being converted into horizontal
travel while the page scrolls too.

#### Scenario: More entities than fit

- **WHEN** the service returns more cards than the content card's width can show
- **THEN** the row scrolls horizontally to reach the rest
- **AND** the row does not wrap into a second line
- **AND** the section's height does not change with the number of entities

#### Scenario: Fewer entities than fill the width

- **WHEN** the service returns fewer cards than fill the available width
- **THEN** exactly those cards render, laid out from the left at the designed gap
- **AND** the remaining width is left empty rather than filled with designed cards
- **AND** the cards are not spread to the far edges of the row

#### Scenario: A vertical wheel over the rail

- **WHEN** the pointer is over the rail and a vertical wheel event arrives
- **THEN** the page body scrolls vertically
- **AND** the rail does not travel horizontally on that event

#### Scenario: The heading stays put

- **WHEN** the rail is scrolled to any horizontal position
- **THEN** the heading is unchanged and unmoved
- **AND** no card is drawn over or under the heading

### Requirement: A recent entity carries the identity of the playlist or album it is

Each entity SHALL be reduced to its kind and the identity the service names for it — a playlist by
its owner id and kind, an album by its id — and that identity SHALL be parsed at the API boundary
rather than carried onward as an unparsed string. An entity whose kind is not one this app renders,
or whose identity cannot be parsed, SHALL be skipped, and skipping it SHALL cost one card and
SHALL NOT fail the request. Which cover path and which second line an entity has SHALL be chosen by
its kind, because the service states them in different places for a playlist and for an album.

#### Scenario: A playlist entity

- **WHEN** a playlist context is reduced
- **THEN** its owner id and kind are parsed into the identity a playlist is opened by
- **AND** its second line is its owner's name
- **AND** its cover comes from the playlist's own cover path

#### Scenario: An album entity

- **WHEN** an album context is reduced
- **THEN** its album id is parsed into the identity an album is opened by
- **AND** its second line is its artists
- **AND** its cover comes from the album's own cover path

#### Scenario: An unreadable entity

- **WHEN** an entity names a context this app does not render, or an identity that will not parse
- **THEN** that entity is skipped
- **AND** the request still succeeds
- **AND** every other entity in the block still renders

#### Scenario: Covers are resolved by the one resolver

- **WHEN** a recent card draws a cover
- **THEN** the entity's cover path is passed through unmodified and only the size is chosen
- **AND** no URL is built, and no size template is substituted, outside the cover resolver
- **AND** a card with no cover path, or whose cover has not arrived, renders the placeholder fill at
  the designed size and radius

### Requirement: Activating a recently played card opens it

A card in `"Недавно прослушанное"` that stands for a real entity SHALL be activatable, and activating
it SHALL open that entity's own route, carrying the identity the card holds. It SHALL NOT start
playback, SHALL NOT alter the queue and SHALL NOT change the transport. A designed placeholder row
SHALL NOT gain this behaviour, because there is no entity behind it to open.

#### Scenario: A real card is activated

- **WHEN** a user activates a card standing for a recently played playlist or album
- **THEN** that entity's route opens
- **AND** the player's current track, queue and transport state are unchanged
- **AND** the identity opened is the one the card carried, not one re-derived from its title

#### Scenario: A placeholder row

- **WHEN** the section is showing the designed placeholder rows
- **THEN** none of them opens an entity route
- **AND** they keep whatever behaviour they already had

#### Scenario: Home is intact on return

- **WHEN** the user returns to Home from an entity opened this way
- **THEN** Home shows the shelf and the rail it was showing
- **AND** the rail's horizontal scroll position is preserved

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
