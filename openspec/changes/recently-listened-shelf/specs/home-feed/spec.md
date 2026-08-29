## REMOVED Requirements

### Requirement: Recently played is designed placeholder content in this change

**Reason**: Both premises the requirement rests on are false now. It forbids real history because
*"No play-history endpoint is wrapped, and audio output is a non-goal, so nothing has in fact been
played"* — but `audio-playback` shipped, so tracks are played, and `landing3?blocks=play_contexts`
answers HTTP 200 with the account's own recently opened albums and playlists (probed live on
2026-08-29: 8 entities, newest first). The requirement also fixes the section's shape at *"four
designed rows in two columns of two"*, which a service-decided count contradicts outright: a rail
that must show what was returned cannot be pinned at four.

**Migration**: Everything the requirement actually protected is carried forward by the requirements
added in this same delta. That no invented content is passed off as the user's listening survives as
`### Requirement: Recently played shows the account's own history or nothing it claims is theirs`,
which keeps the four designed rows as the anonymous, in-flight and failed rendering and keeps them
marked provisional. That no substitute source is used survives in the same requirement: the only
permitted source is the play-history block, and a queue, a chart, a search result or a landing shelf
still may not stand in for it. Nothing is loosened — the ban moves from "all sources" to "every
source but the one that actually means play history".

## ADDED Requirements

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

## MODIFIED Requirements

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
