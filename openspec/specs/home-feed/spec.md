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

### Requirement: Recently played is designed placeholder content in this change

No play-history endpoint is wrapped, and audio output is a non-goal, so nothing has in fact been played. `"Недавно прослушанное"` SHALL therefore render the four designed placeholder rows in every session state. This change SHALL NOT invent a play-history endpoint, SHALL NOT substitute a queue, a chart or a search result for play history, and SHALL NOT record a local play history.

#### Scenario: Recently played renders in every session state

- **WHEN** Home renders for an anonymous or an authenticated session
- **THEN** `"Недавно прослушанное"` shows the four designed rows in two columns of two
- **AND** the rows are identical in both session states
- **AND** they are marked provisional

#### Scenario: No substitute source is used

- **WHEN** the recently-played section is populated
- **THEN** no request is issued for a queue, a chart, a landing block or a search result to stand in for play history
- **AND** the section does not claim these tracks were played by this user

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

A failed content request SHALL be recorded as a state, never a panic. Home SHALL stay laid out and navigable, SHALL fall back to the designed placeholder content for the affected section, and SHALL offer an explicit retry for that section.

#### Scenario: Landing fetch fails

- **WHEN** an authenticated landing fetch fails
- **THEN** the failure is recorded as a state on Home's ViewModel
- **AND** the shelf falls back to the designed placeholder cards
- **AND** a retry is offered for that section
- **AND** the hero and `"Недавно прослушанное"` remain usable

#### Scenario: Retry is repeatable

- **WHEN** a user activates the retry and it fails again
- **THEN** the section returns to its failed state rather than accumulating notices
- **AND** the retry stays available

#### Scenario: An expected refusal is not an error

- **WHEN** a request is refused because it requires a bound account
- **THEN** that is rendered as the anonymous form of the section, not as a failure
- **AND** no retry is offered for something signing in would resolve

