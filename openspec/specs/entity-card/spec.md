# entity-card Specification

## Purpose
One widget owns the card that stands for an album or a playlist — its anatomy, its states, and the
two intents it reports. Home, Collection and Search each say only which cards they build and what
their intents do; none of them restates a pixel value, a colour token or a glyph name that belongs
here. The rule is `track-row`'s, for the same reason: three copies of one geometry drift
independently, and the card's anatomy previously lived inside `home-feed` as a Home requirement while
three surfaces drew it.
## Requirements
### Requirement: One capability owns the card, and every surface that draws an album or a playlist points at it

`ui::ShelfCard` (`packages/ui/src/shelf_card.rs`) SHALL be specified here and nowhere else. Home,
Collection and Search SHALL each state only which cards they build and which intents they wire, and
SHALL NOT restate the card's geometry, type scales, colours, glyphs or states. A surface that needs
the card to look or behave differently SHALL have that difference written here as a named option on
the card, not as a second card of its own.

The rule is `track-row`'s, for the same reason: the card's anatomy was written into `home-feed` as a
Home requirement while three surfaces draw it, and a shared widget specified inside one consumer's
capability drifts as soon as a second consumer needs it.

#### Scenario: A consumer spec does not restate the card

- **WHEN** any capability other than this one describes a surface that renders albums or playlists
- **THEN** it names `ui::ShelfCard` and the options it passes
- **AND** it states no pixel value, colour token, font size or glyph name that this capability
  already states

#### Scenario: A surface-specific difference is an option, not a fork

- **WHEN** a surface needs the card to differ — a narrower width, a tinted provisional cover, no play
  control
- **THEN** that difference is a named option on `ShelfCard`'s builder
- **AND** no second card widget exists in `packages/ui` or in any view module

### Requirement: The card's resting anatomy is the designed geometry

A `ShelfCard` SHALL be a `v_flex` at `gap` `SPACE_S`, its width set by its caller and defaulting to
158 px, holding a square cover of that width at radius `RADIUS_L` above a text column `v_flex gap 1`
carrying the title at 13/600 in `text-primary` above an optional subtitle at 12/normal in
`text-tertiary`. The cover square SHALL clip its artwork. The text column SHALL be sized at the
card's own absolute width and SHALL NOT be sized as a fraction of its parent.

The card SHALL draw its artwork from an address its caller already resolved, and SHALL NOT resolve,
size, request or cache a cover itself. The cover square SHALL be the artwork's loading state, its
failed state and its empty state alike, all three rendering the same fill.

#### Scenario: Resting card

- **WHEN** a card renders with no pointer over it
- **THEN** it is a `v_flex` at gap `SPACE_S` with a square cover at radius `RADIUS_L` above the text
  column
- **AND** the title is 13/600 `text-primary` and the subtitle, when present, is 12/normal
  `text-tertiary`
- **AND** the cover shows the artwork at the card's address, or the placeholder fill if there is none

#### Scenario: A cover that is absent, loading or failed

- **WHEN** a card has no cover address, or its artwork has not arrived, or its fetch or decode failed
- **THEN** the cover square renders the placeholder fill at the same size and radius
- **AND** the card's height does not change

#### Scenario: Non-square artwork does not disturb the row

- **WHEN** a card's artwork is not square
- **THEN** it is cropped to fill the square and clipped to it
- **AND** neither the card's width nor the text column's width is derived from the artwork

### Requirement: A card has three states, and each is reachable only when something backs it

A card SHALL have a resting state, a hover state and a pending state, and SHALL enter the hover and
pending states only where a real intent is wired.

A card with no activation SHALL draw no pointer cursor, no hover response and no play control: it is
a picture, and it SHALL NOT present itself as a control that silently does nothing. A card whose
caller wires no play intent SHALL draw no play control while still showing every other hover
response.

#### Scenario: An inert card

- **WHEN** a card is built with neither an activation nor a play intent
- **THEN** pointing at it produces no cursor change, no cover change, no underline and no control
- **AND** clicking it does nothing

#### Scenario: A card that opens but does not play

- **WHEN** a card is built with an activation but no play intent
- **THEN** hovering it lightens the cover, underlines the title and shows the pointer cursor
- **AND** no play control is drawn

### Requirement: Hover lights the cover, underlines the title and offers play

While the pointer is over an activatable card, the cover SHALL lighten and the title SHALL be
underlined. Where a play intent is wired, a circular play control SHALL be shown in the cover's
lower-left inset from the cover's edges, filled with `cover-scrim` and carrying the `play` glyph in
white.

The control SHALL be built on every frame and SHALL change only its opacity between the resting and
hovered states — from fully transparent to fully opaque. It SHALL NOT be added to or removed from the
element tree by hover, and SHALL NOT move.

This capability SHALL NOT claim a transition, a slide or a blur. The design specifies the control
entering by opacity **and** a 12 px vertical slide over a background-blurred fill; the framework has
no backdrop filter and this codebase has no transitions, so the control appears flatly, at its final
position, over an opaque scrim. Nothing in the implementation SHALL approximate the missing motion
with a partial one.

#### Scenario: Hovering a card that opens and plays

- **WHEN** the pointer enters an activatable card with a play intent
- **THEN** the cover lightens
- **AND** the title is underlined
- **AND** the play control is fully opaque in the cover's lower-left
- **AND** the pointer cursor is shown

#### Scenario: Leaving the card

- **WHEN** the pointer leaves the card
- **THEN** the cover, the title and the play control return to their resting appearance
- **AND** the card's element tree is the same as it was while hovered

#### Scenario: Hover does not change layout

- **WHEN** a card is hovered inside a row of cards
- **THEN** no card's position or size changes
- **AND** no neighbouring card is repainted differently

### Requirement: The card reports two distinct intents and performs neither

The card SHALL be stateless and SHALL NOT navigate, fetch, mutate or read a ViewModel. It SHALL
report at most two intents to its caller: **activate**, meaning the user asked to open this entity,
and **play**, meaning the user asked to play it.

Activating the play control SHALL report play and SHALL NOT report activate. Activating anywhere else
on the card SHALL report activate. The card SHALL NOT define what either intent does.

#### Scenario: Clicking the play control

- **WHEN** the play control is clicked
- **THEN** the play intent is reported once
- **AND** the activate intent is not reported
- **AND** the card itself neither navigates nor starts playback

#### Scenario: Clicking the cover beside the play control

- **WHEN** any part of the card other than the play control is clicked
- **THEN** the activate intent is reported once
- **AND** the play intent is not reported

### Requirement: A card that is still fetching says so on its own control

Where a play intent has been reported and its work has not finished, the card SHALL be able to show
that on the play control itself, in place of the `play` glyph, without changing the card's size or
its position in a row.

The card SHALL NOT own that pending flag. It is passed in by the caller, because the caller is the
only thing that knows whether the work it started is still running, and a widget that remembered
would disagree with its caller the moment the caller was rebuilt.

#### Scenario: Play is in flight

- **WHEN** a card is built with its pending flag set
- **THEN** the play control shows the pending form rather than the `play` glyph
- **AND** the control keeps its size, its fill and its position
- **AND** the card's own size is unchanged

#### Scenario: Pending is not remembered

- **WHEN** a card is rebuilt with the pending flag clear
- **THEN** the play control shows the `play` glyph again
- **AND** no state from the previous build survives

### Requirement: Cards are keyed by the identity they draw, never by their title

Every surface that builds cards SHALL give each card an element id derived from the entity's own
identity, prefixed per surface. A title SHALL NOT be used as a key.

Two playlists may share a title, and GPUI keeps hover state per element id. With hover now carrying a
visible control, a collision shows one card's play control over another card's artwork.

#### Scenario: Two entities with the same title

- **WHEN** a row holds two different entities whose titles are identical
- **THEN** their cards have different element ids
- **AND** hovering one shows the play control on that card alone

#### Scenario: The same entity on two surfaces

- **WHEN** the same playlist is drawn on Home and in Collection
- **THEN** the two cards have different element ids, because the prefix differs
- **AND** hovering one does not affect the other
