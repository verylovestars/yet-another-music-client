## ADDED Requirements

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

## MODIFIED Requirements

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

## REMOVED Requirements

### Requirement: The header carries the search field in its trailing slot

**Reason**: The requirement is contradicted by the design it was derived from. Its normative sentence — *"The field SHALL be present on all three routes"* — was true of a design pass in which every `Header` frame carried a 260×32 field; the current `ym-app-design.pen` removed the field from the `Home`, `Collection`, `Settings`, `Account Menu` and `Home (Dark)` headers, each of which now holds a page title alone, and gave the field a route of its own in `Screen - Search` (`G847ny`). It is also contradicted by the code after this change: `route_page` and `windowed_route_page` lose the `search: &SearchBar` parameter that made the guarantee mechanically true (`packages/desktop/src/views/page.rs:26`, `:48`), and `features/search/search_bar.rs` — the source of the field it named — is deleted. Keeping the requirement would leave the one requirement that describes header *composition* stating a fact about *search* that no route can satisfy.

**Migration**: The replacement is `### Requirement: The header's slot beneath the title is optional and Search is its only filler` in this same delta, which keeps the slot, keeps it as the header's last child, and names the Search route as the caller that fills it. What changes is the axis it is last along: the slot is now the line beneath the title rather than the end of a row, and it is named `below` instead of `trailing` for that reason. Where the field now lives is specified by the `search` capability's new route requirement, which places it in the Search route's own header at the design's new geometry. Nothing the removed requirement guaranteed is lost: its second guarantee — that a route supplies a title string and nothing else about the header's structure, and cannot substitute arbitrary content for the header's layout — is preserved as the replacement's `#### Scenario: Header composition is fixed`, with `row` reworded to `header` and no change of substance. Its layout guarantees were never its own, being stated by `### Requirement: Header layout and typography match the design`, which this delta now modifies rather than leaves alone, because the axis it fixes as horizontal is the axis this change rotates.


### Requirement: Header layout and typography match the design

**Reason**: The requirement's whole subject is an axis the design's 2026-08-28 restack rotates. Its one normative sentence fixes four things that the restack contradicts together: the header is *"a horizontal row with gap 21"*, it carries *"`justify space_between`"* and *"`items center`"*, and the page title *"SHALL be the row's leading child"* (`openspec/specs/page-header/spec.md:56-60`). `Header` (`g60Hz`) now carries `layout: vertical` and `gap: 12`, leaves `justifyContent` and `alignItems` unset, and puts the field on the line beneath the title, so the title is the column's first child rather than a row's leading one. A requirement whose subject is the row cannot be amended into a requirement about a column while keeping its identity: gap 21 is not the design's number any more, `space_between` has nothing to distribute once the main axis follows content, `items center` would centre the title horizontally instead of aligning it vertically, and *"leading child"* names a position along an axis that no longer exists. It is replaced rather than modified for the same reason `### Requirement: Settings is a rail destination` is replaced in this change's `app-shell` delta: the number and the axis the requirement exists to pin are the very things that change.

**Migration**: The replacement is `### Requirement: The header is a column whose height its children derive` in this same delta, which carries every guarantee this requirement made, restated at the new axis: padding [16,21] unchanged, the title unchanged at 18/700 in `text-primary` and still the header's first child, the header still filling the width of the content card, and the height still **derived** with no header height constant anywhere in the capability. Its two scenarios are accounted for individually rather than as a set:

- `#### Scenario: Each route renders its own title` is **carried forward verbatim** into the replacement. Its guarantee — the three titles read exactly `"Главное"`, `"Коллекция"` and `"Настройки"`, each at 18/700 in `text-primary`, all three headers sharing one layout, padding and spacing — is unaffected by the axis and is restated word for word.
- `#### Scenario: A long title yields rather than pushing the trailing slot` is **retired, not carried**. Its precondition is a title and a sibling competing for one row's width — *"the title is wider than the space left by the trailing slot"* — and that competition cannot arise on a column, where the title and the slot each own a full-width line. Its guarantees, that the title is the child that shrinks and that the trailing slot keeps its intrinsic width, describe a shrink negotiation that no longer has two parties. The outcome it protected — a long title never displacing the field — is not lost: it now holds **structurally**, because there is no sibling on the title's line to displace, and the replacement states that as `#### Scenario: A long title has nothing to yield to`. That scenario also pins the corollary the rotation creates, that the title SHALL NOT be given `flex_1` or a `min_w_0` shrink allowance, which on a column would govern vertical growth rather than horizontal shrinking. What the title does when it exceeds the header's width is unchanged by this change and was never this requirement's to state; the header sets no wrapping or truncation behaviour, and did not before.