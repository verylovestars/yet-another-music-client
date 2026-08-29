# page-header Specification

## Purpose
TBD - created by archiving change page-header-and-search. Update Purpose after archive.
## Requirements
### Requirement: The page header is a fixed row, not an overlay

Every route SHALL render its header as a sibling of the scroll area, laid out above it in the same column. The header SHALL NOT be absolutely positioned over the scrolling content, and the scroll area SHALL NOT reserve a top inset for it. Content SHALL NOT pass underneath the header at any scroll position.

Nothing this requirement exists to guarantee changes in this delta. Its subject is *where the header sits* — a band above the body rather than a layer over it — and the restack moves what is *inside* the header, not the header's relationship to the scroll area. It is modified for one reason only: its `#### Scenario: Header height follows its content` restates the height rule as *"the sum of its vertical padding and its **tallest child**"*, which is the row form. That phrasing was correct while the header was a horizontal row, where the tallest of the title and the field set the height. On a column the children stack, so the height is the sum of the padding, the children **and the gaps between them**, and the old clause would understate a two-child header by a child plus a gap — on the Search route by 48, the field's 36 plus the gap's 12.

The height rule is **owned** by `### Requirement: The header is a column whose height its children derive`, the only requirement in this capability that states it normatively. This requirement merely observes that a height exists, because the observation is what makes *"the scroll area occupies the remaining height of the content card"* meaningful. To keep the two from drifting again, its scenario SHALL name the owner rather than restate the arithmetic: the arithmetic is quoted elsewhere only inside the owner's own scenario and, as a consequence rather than a rule, in `### Requirement: The header's slot beneath the title is optional and Search is its only filler`, whose `#### Scenario: A title-only header needs no compensating padding` observes that a single-child header needs no compensating padding. A capability that states one rule normatively in two requirements is a capability that will contradict itself the next time the axis moves, which is exactly what happened here.

The word *row* in this requirement's name is kept deliberately. It names a band in the shell's vertical stack — the header is one row of the column that also holds the scroll area, which is what *"laid out above it in the same column"* says — and not a horizontal arrangement of the header's own children. The header's internal axis is the column requirement's subject, not this one's. Renaming this requirement to say *band* or *sibling* would churn a name nothing else refers to and would suggest its subject had changed, when its subject is the only thing here that did not.

#### Scenario: Body scrolls beneath a fixed header

- **WHEN** a user scrolls a route's body to any position
- **THEN** the header stays in place at the top of the content card
- **AND** no content is drawn between the top of the scroll area and the bottom of the header
- **AND** the header's size, title size and background do not change with the scroll position

#### Scenario: Header height follows its content

- **WHEN** the header is laid out
- **THEN** its height is whatever `### Requirement: The header is a column whose height its children derive` derives it to be, this requirement asserting no arithmetic of its own
- **AND** no constant is used to declare a fixed header height
- **AND** the scroll area occupies the remaining height of the content card

### Requirement: No view paints a background substitute for a translucent header

GPUI has no backdrop filter, so a header overlapping scrolling content can only conceal it with an opaque fill. Because the header no longer overlaps anything, no view SHALL paint a background fill behind the header to stand in for translucency, and no scroll-derived visual state SHALL be introduced to trigger one.

#### Scenario: Header inherits the content card surface

- **WHEN** the header renders in either theme
- **THEN** it paints no background of its own
- **AND** the content card's surface shows through unchanged

#### Scenario: A reintroduced substitute is a defect

- **WHEN** a change proposes painting a background behind the header so that content may pass under it
- **THEN** that is a defect against this requirement
- **AND** the remedy is to keep the header outside the scroll area, not to tune the fill

### Requirement: No scroll-derived header state exists anywhere in the app

The application SHALL contain no sticky-header mode, no header-height constant, and no predicate that derives header appearance from a scroll offset. No view SHALL own a scroll handle whose only purpose is to feed such a predicate.

#### Scenario: Route views hold no header-driven scroll handle

- **WHEN** a route view's fields are read
- **THEN** none of them is a scroll handle kept solely to compute header state
- **AND** the route's render performs no comparison of a scroll offset against a spacing token

#### Scenario: The sticky API is absent, not deprecated

- **WHEN** the shared UI package is searched for the sticky header mechanism
- **THEN** the header-height constant, the sticky toggle, the header-kind selector and the scrolled predicate are all absent
- **AND** no deprecated or feature-gated variant of them remains for a caller to reach

### Requirement: The scroll area owns the page body

The scrolling body SHALL be a vertical column with gap 19, padding [0,21,21,21], clipped to its own bounds, filling the remaining height of the content card. It SHALL have a stable identity so that its scroll position is retained, and two routes SHALL NOT share one scroll position.

#### Scenario: Body spacing matches the design

- **WHEN** a route's body renders more than one child
- **THEN** consecutive children are separated by 19
- **AND** the body has no top padding, 21 on the left and right, and 21 at the bottom

#### Scenario: Routes do not share a scroll position

- **WHEN** a user scrolls one route, navigates to another route and scrolls it
- **THEN** each route's scroll position is independent of the other's
- **AND** neither route adopts the other's offset

### Requirement: The header's slot beneath the title is optional and Search is its only filler

`PageHeader::below` SHALL remain an optional slot (`packages/ui/src/page.rs:108-111`), and the Search route SHALL be the only route that fills it. A route that supplies no content for it SHALL render a header of its title alone, at the same layout, padding and spacing as every other route — the header is a column at `v_flex gap 12, padding [16,21]`, with no `justify` and no `items` alignment of its own, and the title is unchanged at 18/700 in `text-primary`. A route SHALL still supply a title string and nothing else about the header's structure, and SHALL NOT substitute arbitrary content for the header's layout.

The slot SHALL be named for where it draws rather than for a position along a row. `trailing` was a main-axis word from when the header was a horizontal row: it made `PageHeader::new(TITLE).trailing(field)` read as a field to the right of the title, which is not where the design puts it.

This is what the design now draws: the `Header` frame of `Screen - Home` (`CKst2`), `Screen - Collection` (`kqt1d`), `Screen - Settings` (`S1y4l`), `Screen - Account Menu` (`y1PH9`) and `Screen - Home (Dark)` (`nabzi`) holds a `Page Title` and nothing else, while `Screen - Search` (`G847ny`) holds the title with a full-width field on the line beneath it. It is also what the code becomes: `route_page` and `windowed_route_page` lose the `search: &SearchBar` parameter that put `SearchBar::field()` into the slot on all three routes (`packages/desktop/src/views/page.rs:26`, `:48`), so a header with no second child is the ordinary case and a header with one is the exception.

The slot staying optional rather than being deleted is deliberate: exactly one caller needs it, and a `PageHeader` that could hold only a title would force the Search route to build its own header and so reintroduce the composition this capability exists to fix.

The header's axis SHALL be a column unconditionally, and this capability SHALL NOT carry a second header geometry or derive its axis from whether the slot is filled. A title-only header renders identically under either axis, because a gap separates siblings and a title-only header has one child; a horizontal variant would therefore have no screen in the design and no caller in the code. That is the dead weight this change's `design.md` decision 9 rejected for `SearchField`, and the same reasoning binds here.

This requirement owns the header's *composition* — that the slot exists, that it is optional, and that the Search route is its only filler. The header's axis, spacing, typography and height are owned by `### Requirement: The header is a column whose height its children derive`; where the header sits relative to the scrolling content is owned by `### Requirement: The page header is a fixed row, not an overlay`; and what the body beneath it may do is owned by `### Requirement: The scroll area owns the page body`. Keeping the four apart is deliberate: a route may change what it puts in the slot without touching the geometry, and the geometry may change without renegotiating who is allowed to fill it.

#### Scenario: Home, Collection and Settings render a title-only header

- **WHEN** the Home, Collection or Settings route renders
- **THEN** its header shows its page title and no second child
- **AND** the title reads exactly `"Главное"`, `"Коллекция"` or `"Настройки"` respectively, at 18/700 in `text-primary`
- **AND** the header uses the same layout, padding and spacing as the Search route's header

#### Scenario: The Search route fills the slot beneath the title with the field

- **WHEN** the Search route renders
- **THEN** its header shows the title `"Поиск"` as its first child and the search field as its second, on the line beneath
- **AND** the field spans the full width of the header rather than sharing a line with the title
- **AND** that field is the only one in the application, so no other route's header contains a field

#### Scenario: Header composition is fixed

- **WHEN** a route builds its header
- **THEN** it supplies a title string and, at most, the one slot this capability defines
- **AND** it cannot substitute arbitrary content for the header's layout

#### Scenario: One header geometry serves every route

- **WHEN** any of the four routes renders its header
- **THEN** the header is a column, whether or not its slot is filled
- **AND** no horizontal header variant exists for a caller to select
- **AND** nothing branches on whether the slot is filled in order to choose an axis

#### Scenario: A title-only header needs no compensating padding

- **WHEN** a header renders with a single child
- **THEN** the header's `gap 12` has no visible effect, because a gap separates siblings and there is one child
- **AND** no route adds padding, a spacer or an empty element of its own to compensate
- **AND** the header's height is still the sum of its vertical padding, its children and the gaps between them

### Requirement: The header is a column whose height its children derive

The header SHALL be a vertical column with gap 12, padding [16,21], filling the width of the content card, and SHALL set neither a main-axis distribution nor a cross-axis alignment of its own. The page title SHALL be 18/700 in `text-primary` and SHALL be the column's first child, spanning the header's full width.

This replaces a horizontal row at gap 21 with `justify space_between` and `items center`. All three of those go, and each for its own reason rather than as a side effect of the axis:

- **gap 21 → 12** is the design's number. `Header` (`g60Hz`) carries `gap: 12`, and 12 is deliberately not on the spacing scale — the tokens are `SPACE_XS` 7, `SPACE_S` 10, `SPACE_M` 14, `SPACE_L` 21, `SPACE_XL` 28 (`packages/ui/src/theme.rs:24-28`) — so it SHALL be a literal. It SHALL NOT be written as `theme::RADIUS_L`, which happens to equal `px(12.)`: that is a corner radius, and borrowing it would tie the header's spacing to a constant that moves for an unrelated reason.
- **`justify space_between` goes** because it has nothing to distribute. The header's height follows its content, so a column has no free main-axis space, and the design leaves `justifyContent` unset on `g60Hz`.
- **`items center` goes** because on a column it would centre the title horizontally rather than aligning it vertically as it did on a row. The design leaves `alignItems` unset on `g60Hz`.

The height rule generalises rather than changing in kind: the header's height SHALL be the sum of its vertical padding, its children and the gaps between them. It was the sum of its vertical padding and its tallest child while the header was a row. Height remains **derived** in both forms, so this capability SHALL still contain no header height constant, and `### Requirement: No scroll-derived header state exists anywhere in the app` is unaffected. On the Search route the derived height moves from 68 to 101.6 — `16 + 16 + 21.6 + 12 + 36`, where 21.6 is the title's 18 at line-height 1.2 — and the scroll area absorbs the difference with no inset and no constant, because `PageHeader` is `flex_none` and `PageContent` is `flex_1().min_h_0()` (`packages/ui/src/page.rs:96-118`, `:148-170`).

A header gap constant is not a header *height* constant: the gap is a property the design states, where a height would be a measurement the layout already produces.

This requirement owns the header's axis, spacing, typography and height. What the slot beneath the title is and who may fill it is owned by `### Requirement: The header's slot beneath the title is optional and Search is its only filler`, the same split of composition from geometry the capability already had.

#### Scenario: Each route renders its own title

- **WHEN** the Home, Collection and Settings routes render
- **THEN** their titles read exactly `"Главное"`, `"Коллекция"` and `"Настройки"` respectively
- **AND** each is rendered at 18/700 in `text-primary`
- **AND** all three headers use the same layout, padding and spacing

#### Scenario: A long title has nothing to yield to

- **WHEN** the title is wider than the header can show
- **THEN** the title is the only child on its line, so no sibling is displaced and none has to be
- **AND** the slot beneath the title keeps its own line and its full width regardless of the title's length
- **AND** the title SHALL NOT be given `flex_1` or a `min_w_0` shrink allowance, which on a column would govern vertical growth rather than horizontal shrinking

#### Scenario: The height is the sum of the padding, the children and the gaps

- **WHEN** a header renders with a title and a filled slot
- **THEN** its height is its vertical padding plus its children plus the gaps between them
- **AND** no header height constant exists in the capability or in the code
- **AND** the scroll area absorbs the difference with no inset of its own

### Requirement: The header may carry a back control before its title

A route whose screen is reached from content rather than from the rail SHALL be able to render a back
control at the start of its header's title line, matching `Header Crumb` (`vNwhh`): a leading glyph,
a gap, then the page title in its usual type and colour. The control SHALL be part of the header's
title row, not a second band, not an overlay on the body and not an element inside the scroll area.
The header SHALL keep its existing padding, its optional slot beneath the title, and its rule that
its height is derived from its children rather than declared.

A route that offers no back control SHALL render exactly the header it renders today, with no
reserved space, no placeholder glyph and no change in the title's position.

#### Scenario: A screen with a back control

- **WHEN** a screen that offers a back control renders its header
- **THEN** the glyph sits before the title on the same line, separated by the designed gap
- **AND** the title keeps its usual type scale and colour
- **AND** the header's padding and the position of its slot beneath the title are unchanged

#### Scenario: A screen without one

- **WHEN** any other route renders its header
- **THEN** the title starts where it does today
- **AND** no space is reserved for a control that is not there

#### Scenario: The control is a control

- **WHEN** the pointer is over the back control
- **THEN** it shows the affordance of something activatable
- **AND** activating it is the route's own decision, the header holding no navigation state itself

#### Scenario: The header stays fixed

- **WHEN** the body is scrolled to any position
- **THEN** the back control stays in the header band with the title
- **AND** it does not scroll away and is not drawn over the body

