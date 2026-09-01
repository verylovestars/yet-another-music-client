## RENAMED Requirements

- FROM: `### Requirement: The card reports two distinct intents and performs neither`
- TO: `### Requirement: The card reports distinct intents and performs none of them`

## MODIFIED Requirements

### Requirement: Hover lights the cover, underlines the title and offers play

While the pointer is over an activatable card, the cover SHALL lighten and the title SHALL be
underlined. Where a play intent is wired, a circular play control 36 px across SHALL be shown in the
cover's lower-left, inset 8 px from the cover's edges, filled with `cover-scrim` and carrying the
`play` glyph in white.

Where a menu intent is wired, a 28 px control carrying the `ellipsis` glyph SHALL be shown at the
cover's lower-right, inset by the same 8 px and filled with `card-control`. Where a like intent is
wired, a 28 px control carrying the heart SHALL be shown 4 px to the right of the «⋯», and the «⋯»
SHALL step left by that control's width and gap so the two share the inset. Both SHALL be bottom-aligned with
the play control.

The controls SHALL be built on every frame and SHALL change only their opacity between the resting
and hovered states — from fully transparent to fully opaque. They SHALL NOT be added to or removed
from the element tree by hover, and SHALL NOT move.

This capability SHALL NOT claim a transition, a slide or a blur. The design specifies the play
control entering by opacity **and** a 12 px vertical slide over a background-blurred fill; the
framework has no backdrop filter and this codebase has no transitions, so the controls appear flatly,
at their final positions, over opaque fills. Nothing in the implementation SHALL approximate the
missing motion with a partial one.

The design also draws a pin control at the cover's upper-right. No pin endpoint exists in this
application or in the service client it vendors, so the card SHALL NOT draw one.

#### Scenario: Hovering a card that opens and plays

- **WHEN** the pointer enters an activatable card with a play intent
- **THEN** the cover lightens
- **AND** the title is underlined
- **AND** the play control is fully opaque in the cover's lower-left
- **AND** the pointer cursor is shown

#### Scenario: Hovering a card that also offers a menu and a like

- **WHEN** the pointer enters a card built with a menu intent and a like intent
- **THEN** the «⋯» and the heart are fully opaque inside the cover's lower-right
- **AND** the heart is the outermost of the two
- **AND** both are bottom-aligned with the play control

#### Scenario: Leaving the card

- **WHEN** the pointer leaves the card
- **THEN** the cover, the title and every control return to their resting appearance
- **AND** the card's element tree is the same as it was while hovered

#### Scenario: Hover does not change layout

- **WHEN** a card is hovered inside a row of cards
- **THEN** no card's position or size changes
- **AND** no neighbouring card is repainted differently

#### Scenario: No card draws a pin

- **WHEN** any surface builds a card
- **THEN** no pin control is drawn on it
- **AND** no pin intent exists on the card's builder

### Requirement: The card reports distinct intents and performs none of them

The card SHALL be stateless and SHALL NOT navigate, fetch, mutate or read a ViewModel. It SHALL
report at most four intents to its caller: **activate**, meaning the user asked to open this entity;
**play**, meaning the user asked to play it; **menu**, meaning the user asked for its actions; and
**like**, meaning the user asked to change whether it is in their library.

Each control SHALL report its own intent and no other. Activating anywhere on the card that is not a
control SHALL report activate. The card SHALL NOT define what any intent does.

A control whose intent is not wired SHALL NOT be drawn. A card with no activation SHALL draw no
pointer cursor, no hover response and no controls: it is a picture, and it SHALL NOT present itself
as a control that silently does nothing.

#### Scenario: Clicking the play control

- **WHEN** the play control is clicked
- **THEN** the play intent is reported once
- **AND** no other intent is reported
- **AND** the card itself neither navigates nor starts playback

#### Scenario: Clicking the «⋯» or the heart

- **WHEN** either of the two pills is clicked
- **THEN** that control's own intent is reported once
- **AND** no other intent is reported
- **AND** the card itself neither opens a menu nor mutates the library

#### Scenario: Clicking the cover beside the play control

- **WHEN** any part of the card other than a control is clicked
- **THEN** the activate intent is reported once
- **AND** no other intent is reported

## ADDED Requirements

### Requirement: The card draws the menu it was given, and knows nothing about it

A card SHALL accept a list of menu actions, a flag saying whether its own menu is the open one, a
dismissal handler and a focus handle, and SHALL draw the popup — `ui::ContextMenu` — only while that
flag is set and the list is non-empty. The card SHALL NOT decide whether the menu is open, SHALL NOT
close it, and SHALL NOT assemble its actions.

The popup SHALL be anchored by its top-right corner immediately below the «⋯», SHALL be deferred so
that it paints above every later card, and SHALL be dismissed by a press outside it or by Escape,
both reported to the caller.

While the card's menu is open, the «⋯» SHALL be fully opaque regardless of the pointer, and SHALL
draw the `card-control-open` fill. The pointer has to leave the card to reach the popup's items, and
a trigger that faded on the way would leave the popup hanging off nothing.

#### Scenario: The menu is open

- **WHEN** a card is built with actions and its menu-open flag set
- **THEN** the popup is painted below the «⋯» and does not cover it
- **AND** every action the caller wired is drawn
- **AND** the «⋯» is opaque with no pointer over the card

#### Scenario: The menu is open but nothing was wired

- **WHEN** a card's menu-open flag is set and its action list is empty
- **THEN** no popup is painted

#### Scenario: The menu is dismissed

- **WHEN** a press lands outside the open popup, or Escape is pressed
- **THEN** the dismissal is reported to the caller
- **AND** the card does not close the menu itself

### Requirement: A card's heart states a fact the caller knows

Where a like intent is wired, the caller SHALL also state whether the entity is in the account's
library, and the card SHALL draw the filled heart in `like-active` when it is and the outlined heart
in white when it is not.

A surface that does not know the answer SHALL wire no like intent. A heart whose filled state is a
guess reports the user's own library back to them, wrongly, which is worse than no heart.

#### Scenario: A surface that knows

- **WHEN** a card is built by a surface whose entries are in the library by construction
- **THEN** the heart is drawn filled in `like-active`
- **AND** clicking it reports the like intent once

#### Scenario: A surface that does not know

- **WHEN** a card is built by a surface that never learns whether the entity is liked
- **THEN** no heart is drawn
- **AND** the card's other controls are unaffected
