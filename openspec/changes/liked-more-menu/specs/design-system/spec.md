## ADDED Requirements

### Requirement: One anchored action menu widget serves every `⋯` in the app

`packages/ui` SHALL contain exactly one anchored action menu widget, `ui::ContextMenu`, built from a
flat list of `ui::ContextMenuItem`s. Every surface that opens a `⋯` popup — a track row's context
menu, an entity card's, the Liked hero's More and the playlist hero's — SHALL open that widget rather
than assemble a popup of its own. No second popup implementation SHALL exist for the same purpose.

The widget SHALL own the popup's whole chrome: 240 px wide, filled `bg-surface`, radius `RADIUS_XL`,
stroked with a 1 px inset `border-hairline`, and carrying the app's one drop shadow — colour
`#00000033` at offset `(0, 10)` with blur 28. It SHALL be a `v_flex` at `gap` 2 with `padding`
`SPACE_XS`, and it SHALL occlude the pointer so a click on it cannot reach whatever is behind it.

Each item SHALL be an `h_flex` at `gap` `SPACE_S`, `padding` `[SPACE_XS, SPACE_S]`, radius
`RADIUS_M`, items centred, filling the popup's width, holding a 16 px glyph in `text-secondary` and a
label at 13/normal in `text-primary`. A hovered item SHALL fill `hover-overlay`, and no other item
SHALL fill with it.

Each item SHALL carry the group it belongs to. The widget SHALL derive the 1 px `divider` rules —
inset `SPACE_S` horizontally and 3 px vertically — from the group boundaries that survive among the
items it was given, so a caller that omits an action leaves no dangling rule behind and never
computes a divider itself.

The widget SHALL report when it holds no items, and a caller SHALL draw neither the popup nor the
trigger that would open it in that case.

The widget SHALL hold no ViewModel and SHALL take no theme argument, like every widget in this
crate.

#### Scenario: Two surfaces, one popup

- **WHEN** the track row's `⋯` and the Liked hero's `⋯` are both opened
- **THEN** both popups are the same widget with the same width, fill, radius, stroke and shadow
- **AND** neither surface declares any of those values itself

#### Scenario: The item shape

- **WHEN** a menu draws an item
- **THEN** the item is a full-width `h_flex` at `gap` `SPACE_S` and `padding` `[SPACE_XS, SPACE_S]`
  with radius `RADIUS_M`, a 16 px glyph in `text-secondary` and a 13/normal label in `text-primary`
- **AND** pointing at it fills it `hover-overlay` and fills no other item

#### Scenario: Dividers follow the surviving groups

- **WHEN** a caller supplies items from some but not all of the groups
- **THEN** a rule is drawn between each pair of adjacent items whose groups differ, and nowhere else
- **AND** no rule is drawn at the top or bottom of the popup

#### Scenario: A menu with nothing in it

- **WHEN** a caller supplies no items
- **THEN** the widget reports itself empty
- **AND** the caller draws neither the popup nor the trigger

### Requirement: The action menu owns its anchoring, its painting order and its dismissal

`ui::ContextMenu` SHALL own the scaffolding around the popup, not just its contents: the caller SHALL
supply the items, the corner the popup hangs from, and what to do when it is dismissed, and nothing
else.

The widget SHALL anchor the popup at its own rendered position from the named corner, SHALL be
painted deferred at the top level so it is drawn after — and therefore above — every element that
follows it in tree order, and SHALL be painted outside its ancestors' content masks so a clipping
list cannot cut it off. It SHALL snap into the window with a `SPACE_S` margin so a menu opened near
an edge is fully visible without the caller computing flip-up geometry.

The widget SHALL take focus while open, so Esc reaches it wherever it was opened from, and SHALL
report the dismissal on an outside press and on Esc so the owner can close it and restore focus.

GPUI paints in tree order with no z-index and clips virtualised list items, so a popup painted in
place would go under later siblings and be cut at the viewport edge. That is why the deferred,
anchored, snapping block belongs to the widget: every caller would otherwise have to rebuild it
correctly, and the one that got it wrong would fail only near an edge.

#### Scenario: Drawn above what follows it

- **WHEN** a menu is opened from an element that has later siblings, inside a clipping scroll area
- **THEN** the whole popup is drawn over those siblings
- **AND** it is not cut off at the scroll area's edge

#### Scenario: Near a window edge

- **WHEN** a menu is opened close to the bottom or side of the window
- **THEN** the whole popup is visible, inset by `SPACE_S` from the window edge
- **AND** the caller supplied no measured bounds and no flip-up geometry

#### Scenario: Dismissal reaches the owner

- **WHEN** the user presses outside the open popup or presses Esc
- **THEN** the widget reports the dismissal once
- **AND** the owner closes the menu and returns focus to where it was before the menu opened

#### Scenario: The caller chooses only the corner

- **WHEN** one surface hangs its menu from the popup's top-right and another from a different corner
- **THEN** both use the same widget with a different corner argument
- **AND** neither reimplements the anchoring, the deferral or the dismissal
