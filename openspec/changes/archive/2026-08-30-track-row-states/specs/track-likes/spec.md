## MODIFIED Requirements

### Requirement: The like control has two states, an outlined heart and a filled red one

A like control SHALL render the `heart` glyph in the surface's dim text colour when the track is not
liked, and the `heart-filled` glyph in `like-active` when it is. Both glyphs SHALL be drawn at the
size the surface's own design gives — 16 in a `TrackRow`, 17 in the player bar — and each SHALL set
its colour on the glyph element itself. The liked state SHALL NOT be signalled by `accent`, which
already means transport and active elsewhere.

The unliked glyph's dim colour SHALL respond to the surface's hover state where the surface has one.
In a `TrackRow` it is `text-tertiary` at rest and `text-secondary` while the row is hovered or its
menu is open, as the `track-row` capability states; this capability does not restate the row's
states. The **liked** glyph SHALL NOT respond to hover on any surface: `like-active` is already the
strongest form the control has, and varying it would make "liked" ambiguous.

#### Scenario: The unliked state

- **WHEN** a like control renders for a track that is not liked
- **THEN** the glyph is `heart`, the outlined form
- **AND** its colour is `text-tertiary` in a resting `TrackRow` and `text-on-dark-dim` in the player
  bar

#### Scenario: The unliked glyph brightens with its row

- **WHEN** an unliked like control's `TrackRow` is hovered or has its menu open
- **THEN** the glyph is `text-secondary`
- **AND** it returns to `text-tertiary` when the row does

#### Scenario: The liked state

- **WHEN** a like control renders for a track that is liked
- **THEN** the glyph is `heart-filled`, the solid form
- **AND** its colour is `like-active` on every surface, in both appearances, hovered or not
- **AND** it is not `accent`

#### Scenario: The toggle does not move the glyph

- **WHEN** a like control changes state
- **THEN** the two glyphs occupy the same box at the same size with the same silhouette
- **AND** nothing beside the control shifts position

#### Scenario: An interactive like control says so

- **WHEN** a like control is rendered with a callback attached
- **THEN** it shows a pointer cursor and a hover affordance
- **AND** activating it does not also activate the row or surface it sits in

## ADDED Requirements

### Requirement: The track menu's like pair agrees with the row's heart

The `Нравится` and `Не нравится` items in a `TrackRow`'s context menu SHALL route to the same liked-set
command the row's heart routes to, and SHALL be offered under the same conditions the heart is: a real
service track id, an `Authenticated` session, and a loaded liked set. A row that draws no heart SHALL
draw no like pair in its menu.

`Нравится` SHALL make the track liked and `Не нравится` SHALL make it not liked — they are two named
outcomes, not one toggle drawn twice. Activating either SHALL leave the row's heart showing the
resulting state without a second request.

#### Scenario: The menu and the heart agree

- **WHEN** the user activates `Нравится` in a row's menu
- **THEN** the same command the heart uses records the like
- **AND** the row's heart renders in the liked form once the command has notified

#### Scenario: The pair is absent where the heart is

- **WHEN** the session is `Anonymous`, or the row stands in for content the service does not know
- **THEN** the row draws no heart
- **AND** its menu, if it has one, draws neither `Нравится` nor `Не нравится`

#### Scenario: The two items are outcomes, not a toggle

- **WHEN** a menu opens on a track that is already liked
- **THEN** `Нравится` and `Не нравится` are both listed
- **AND** activating `Нравится` leaves the track liked rather than unliking it
