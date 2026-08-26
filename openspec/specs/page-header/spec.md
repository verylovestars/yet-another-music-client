# page-header Specification

## Purpose
TBD - created by archiving change page-header-and-search. Update Purpose after archive.
## Requirements
### Requirement: The page header is a fixed row, not an overlay

Every route SHALL render its header as a sibling of the scroll area, laid out above it in the same column. The header SHALL NOT be absolutely positioned over the scrolling content, and the scroll area SHALL NOT reserve a top inset for it. Content SHALL NOT pass underneath the header at any scroll position.

#### Scenario: Body scrolls beneath a fixed header

- **WHEN** a user scrolls a route's body to any position
- **THEN** the header stays in place at the top of the content card
- **AND** no content is drawn between the top of the scroll area and the bottom of the header
- **AND** the header's size, title size and background do not change with the scroll position

#### Scenario: Header height follows its content

- **WHEN** the header is laid out
- **THEN** its height is the sum of its vertical padding and its tallest child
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

### Requirement: Header layout and typography match the design

The header SHALL be a horizontal row with gap 21, padding [16,21], `justify space_between` and `items center`, filling the width of the content card. The page title SHALL be 18/700 in `text-primary` and SHALL be the row's leading child.

#### Scenario: Each route renders its own title

- **WHEN** the Home, Collection and Settings routes render
- **THEN** their titles read exactly `"Главное"`, `"Коллекция"` and `"Настройки"` respectively
- **AND** each is rendered at 18/700 in `text-primary`
- **AND** all three headers use the same layout, padding and spacing

#### Scenario: A long title yields rather than pushing the trailing slot

- **WHEN** the title is wider than the space left by the trailing slot
- **THEN** the title is the child that shrinks
- **AND** the trailing slot keeps its intrinsic width

### Requirement: The header carries the search field in its trailing slot

Every route's header SHALL place the search field as its trailing child, aligned to the end of the row. The field SHALL be present on all three routes.

#### Scenario: The field is present on every route

- **WHEN** any of the three routes renders
- **THEN** its header shows the page title on the leading side and the search field on the trailing side
- **AND** the field is the same field on every route, differing only in which route's state it drives

#### Scenario: Header composition is fixed

- **WHEN** a route builds its header
- **THEN** it supplies a title string and nothing else about the row's structure
- **AND** it cannot substitute arbitrary content for the row's layout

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

