## MODIFIED Requirements

### Requirement: The header's slot beneath the title is optional and Search is its only filler

`PageHeader::below` SHALL remain an optional slot (`packages/ui/src/page.rs:108-111`), and the Search route SHALL be the only route that fills it. The header SHALL also offer a second optional slot, `PageHeader::beside`, drawn on the **title line** after the title, and the Collection route SHALL be the only route that fills it — with its tab row, which `collection-library` specifies. The two slots are independent: a route may fill either, both or neither, and no header SHALL branch on one to decide the other.

A route that supplies no content for either slot SHALL render a header of its title alone, at the same layout, padding and spacing as every other route — the header is a column at `v_flex gap 12, padding [16,21]`, with no `justify` and no `items` alignment of its own, and the title is unchanged at 18/700 in `text-primary`. A route SHALL still supply a title string and, at most, the two slots this capability defines, and SHALL NOT substitute arbitrary content for the header's layout.

The title line SHALL be a row when it carries anything besides the title — a back control before it, a `beside` slot after it, or both — at `items center` with the designed gaps, and the title SHALL keep its type, its colour and its position at the start of the line's content. When the `beside` slot is filled the title SHALL cease to be full-width and SHALL take only the width it needs, `flex_none`, so the slot draws immediately after it rather than being pushed to the far edge: on the title line width is the main axis, so `w_full` there would consume the line. A header whose title line carries nothing but the title SHALL be laid out exactly as it is today — one full-width title, no wrapper, no reserved inset — so filling neither slot costs nothing.

The slot SHALL be named for where it draws rather than for a position along a row. `trailing` was a main-axis word from when the *header* was a horizontal row: it made `PageHeader::new(TITLE).trailing(field)` read as a field to the right of the title, which is not where the design puts it. `beside` is not a return of that word. The header is still a column; `beside` names the one line inside it that is a row, and it says *where on that line* rather than *how the header is arranged*.

This is what the design now draws: the `Header` frame of `Screen - Home` (`CKst2`), `Screen - Settings` (`S1y4l`), `Screen - Account Menu` (`y1PH9`) and `Screen - Home (Dark)` (`nabzi`) holds a `Page Title` and nothing else; `Screen - Search` (`G847ny`) holds the title with a full-width field on the line beneath it; and `Screen - Collection` (`WkRkf`) holds the title with its `Tabs` frame on the same line, 21 after it. The Collection header that this capability previously called title-only (`kqt1d`) is the superseded rendering of that screen. `Screen - Collection` also draws a `Header Search` field at the trailing edge of that line, which is **not** implemented — by decision, recorded in `collection-overview-tab` — so no route fills the title line's trailing edge and the header SHALL reserve no space there.

Both slots staying optional rather than becoming required is deliberate: exactly one caller needs each, and a `PageHeader` that could hold only a title would force Search and Collection to build their own headers and so reintroduce the composition this capability exists to fix.

The header's axis SHALL be a column unconditionally, and this capability SHALL NOT carry a second header geometry or derive its axis from whether either slot is filled. A title-only header renders identically under either axis, because a gap separates siblings and a title-only header has one child; a horizontal *header* variant would therefore have no screen in the design and no caller in the code. That is the dead weight this change's `design.md` decision 9 rejected for `SearchField`, and the same reasoning binds here. The title *line* being a row is not a second header geometry: it is one child of the column, exactly as the back control already made it.

This requirement owns the header's *composition* — that the two slots exist, that both are optional, that Search is the only filler of the one beneath and Collection the only filler of the one beside. The header's axis, spacing, typography and height are owned by `### Requirement: The header is a column whose height its children derive`; where the header sits relative to the scrolling content is owned by `### Requirement: The page header is a fixed row, not an overlay`; and what the body beneath it may do is owned by `### Requirement: The scroll area owns the page body`. Keeping the four apart is deliberate: a route may change what it puts in a slot without touching the geometry, and the geometry may change without renegotiating who is allowed to fill them.

#### Scenario: Home and Settings render a title-only header

- **WHEN** the Home or Settings route renders
- **THEN** its header shows its page title and no second child, on the title line or beneath it
- **AND** the title reads exactly `"Главное"` or `"Настройки"` respectively, at 18/700 in `text-primary`
- **AND** the header uses the same layout, padding and spacing as the Search and Collection headers

#### Scenario: The Search route fills the slot beneath the title with the field

- **WHEN** the Search route renders
- **THEN** its header shows the title `"Поиск"` as its first child and the search field as its second, on the line beneath
- **AND** the field spans the full width of the header rather than sharing a line with the title
- **AND** that field is the only one in the application, so no other route's header contains a field

#### Scenario: The Collection route fills the slot beside the title with its tabs

- **WHEN** the Collection route renders
- **THEN** its header shows the title `"Коллекция"` and, on the same line after it, the tab row `collection-library` specifies
- **AND** the title is `flex_none` at its own width, so the tabs begin immediately after it
- **AND** the slot beneath the title is empty, so the header has one child
- **AND** nothing is drawn at the trailing edge of the title line

#### Scenario: Header composition is fixed

- **WHEN** a route builds its header
- **THEN** it supplies a title string and, at most, the two slots this capability defines
- **AND** it cannot substitute arbitrary content for the header's layout

#### Scenario: One header geometry serves every route

- **WHEN** any route renders its header
- **THEN** the header is a column, whether or not either slot is filled
- **AND** no horizontal header variant exists for a caller to select
- **AND** nothing branches on whether a slot is filled in order to choose the header's axis

#### Scenario: A title-only header needs no compensating padding

- **WHEN** a header renders with a single child and nothing beside its title
- **THEN** the header's `gap 12` has no visible effect, because a gap separates siblings and there is one child
- **AND** the title line is the bare title, with no row wrapper and no reserved inset
- **AND** no route adds padding, a spacer or an empty element of its own to compensate
- **AND** the header's height is still the sum of its vertical padding, its children and the gaps between them

### Requirement: The header is a column whose height its children derive

The header SHALL be a vertical column with gap 12, padding [16,21], filling the width of the content card, and SHALL set neither a main-axis distribution nor a cross-axis alignment of its own. The page title SHALL be 18/700 in `text-primary` and SHALL be the first thing on the column's first line.

This replaces a horizontal row at gap 21 with `justify space_between` and `items center`. All three of those go, and each for its own reason rather than as a side effect of the axis:

- **gap 21 → 12** is the design's number. `Header` (`g60Hz`) carries `gap: 12`, and 12 is deliberately not on the spacing scale — the tokens are `SPACE_XS` 7, `SPACE_S` 10, `SPACE_M` 14, `SPACE_L` 21, `SPACE_XL` 28 (`packages/ui/src/theme.rs:24-28`) — so it SHALL be a literal. It SHALL NOT be written as `theme::RADIUS_L`, which happens to equal `px(12.)`: that is a corner radius, and borrowing it would tie the header's spacing to a constant that moves for an unrelated reason.
- **`justify space_between` goes** because it has nothing to distribute. The header's height follows its content, so a column has no free main-axis space, and the design leaves `justifyContent` unset on `g60Hz`.
- **`items center` goes** because on a column it would centre the title horizontally rather than aligning it vertically as it did on a row. The design leaves `alignItems` unset on `g60Hz`.

The **column's** gap is 12 and is not the gap of the title line. The title line is a row of its own, and the gaps on it are the design's for that line: 10 after the back control (`Header Crumb`, `vNwhh`) and 21 between the title and the `beside` slot (`Header` on `Screen - Collection`, `WkRkf`, whose `Tabs` frame sits 21 after the `Page Title`). A line gap SHALL NOT be borrowed from `HEADER_GAP` because both happen to be spacing: they are two different measurements from two different frames, and tying them would move one when the other's design changed.

The height rule generalises rather than changing in kind: the header's height SHALL be the sum of its vertical padding, its children and the gaps between them, each child's own height being the tallest thing on it. It was the sum of its vertical padding and its tallest child while the header was a row. Height remains **derived** in every form, so this capability SHALL still contain no header height constant, and `### Requirement: No scroll-derived header state exists anywhere in the app` is unaffected. On the Search route the derived height is 101.6 — `16 + 16 + 21.6 + 12 + 36`, where 21.6 is the title's 18 at line-height 1.2 — and the scroll area absorbs the difference with no inset and no constant, because `PageHeader` is `flex_none` and `PageContent` is `flex_1().min_h_0()` (`packages/ui/src/page.rs:96-118`, `:148-170`). On the Collection route the header is one line whose tallest child is the tab row — padding 7 above and below a 13/600 label at line-height 1.35, so 31.55 against the title's 21.6 — and the derived height is `16 + 16 + 31.55`, which no code states and no constant records. The design draws that header at 62; the arithmetic is not required to reproduce a drawn number, and this requirement asserts the rule, not the pixel.

A header gap constant is not a header *height* constant: the gap is a property the design states, where a height would be a measurement the layout already produces.

This requirement owns the header's axis, spacing, typography and height. What the slots are and who may fill them is owned by `### Requirement: The header's slot beneath the title is optional and Search is its only filler`, the same split of composition from geometry the capability already had.

#### Scenario: Each route renders its own title

- **WHEN** the Home, Collection and Settings routes render
- **THEN** their titles read exactly `"Главное"`, `"Коллекция"` and `"Настройки"` respectively
- **AND** each is rendered at 18/700 in `text-primary`
- **AND** all three headers use the same layout, padding and spacing

#### Scenario: A long title with nothing beside it

- **WHEN** the title is wider than the header can show, on a route whose `beside` slot is empty
- **THEN** the title is the only thing on its line, so no sibling is displaced and none has to be
- **AND** the slot beneath the title keeps its own line and its full width regardless of the title's length
- **AND** the title SHALL NOT be given `flex_1` or a `min_w_0` shrink allowance on the column, which there would govern vertical growth rather than horizontal shrinking

#### Scenario: A long title with a filled slot beside it

- **WHEN** the title and the content beside it together exceed the header's width
- **THEN** the title yields first: it is the shrinking child and its overflow is clipped, not wrapped to a second line
- **AND** the `beside` content keeps its intrinsic width and is not compressed or clipped by the title
- **AND** the header's height does not grow, because nothing on the line wrapped

#### Scenario: The height is the sum of the padding, the children and the gaps

- **WHEN** a header renders with a title line and, where the route fills it, a slot beneath
- **THEN** its height is its vertical padding plus its children plus the gaps between them, each child's height being the tallest thing on it
- **AND** no header height constant exists in the capability or in the code
- **AND** the scroll area absorbs the difference with no inset of its own
