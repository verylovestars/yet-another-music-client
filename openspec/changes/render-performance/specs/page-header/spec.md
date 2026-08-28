## MODIFIED Requirements

### Requirement: The scroll area owns the page body

The page body SHALL be a vertical column with gap 19, padding [0,21,21,21], clipped to its own bounds, filling the remaining height of the content card. It SHALL have a stable identity so that its scroll position is retained, and two routes SHALL NOT share one scroll position.

The body SHALL take one of exactly two forms, and the guarantees above SHALL hold identically in both:

- **A scrolling column** — the body itself scrolls, and every child is built each frame. This is the form for a route whose content length is fixed by the design.
- **A non-scrolling frame around one self-scrolling child** — the body holds a single windowed list that handles its own scroll events, and the spacing above is applied to that child rather than by the frame's own flex gap. This is the form for a route whose content length is decided by a service response.

A scrolling body SHALL NOT contain a self-scrolling child. GPUI's scroll listener is bubble-phase and does not stop propagation, so a self-scrolling list inside a scrolling ancestor receives one wheel event and applies its delta twice; the framing form exists precisely so that the two are never nested.

The scroll position SHALL be held as a pixel offset on the route's own view in both forms, because the framework drops the element state of an element it did not render in the previous frame. Where the body is a windowed list, the handle that carries that offset SHALL still expose it as a pixel offset, so that resetting a route to the top remains one call and does not become an item-index operation — revealing an item is a different operation from restoring a position.

This requirement is restated at the mechanism and unchanged at the guarantee. The spacing, the clipping, the fill, the stable identity and the independence of two routes' positions are exactly as before; what is new is that the body may be a frame around a windowed list rather than necessarily one scrolling column, and that nesting the two is forbidden.

#### Scenario: Body spacing matches the design

- **WHEN** a route's body renders more than one child
- **THEN** consecutive children are separated by 19
- **AND** the body has no top padding, 21 on the left and right, and 21 at the bottom
- **AND** this holds whether the spacing is applied by the body's own gap or by the windowed list it frames

#### Scenario: Routes do not share a scroll position

- **WHEN** a user scrolls one route, navigates to another route and scrolls it
- **THEN** each route's scroll position is independent of the other's
- **AND** neither route adopts the other's offset
- **AND** this holds whether either route's body scrolls itself or frames a self-scrolling child

#### Scenario: A route keeps its offset across navigation in either form

- **WHEN** a user scrolls a route part-way down, navigates away, and returns
- **THEN** the route is at the offset it was left at
- **AND** the offset was carried by a handle held on the route's view rather than by element state

#### Scenario: A scrolling body never wraps a self-scrolling child

- **WHEN** a route's body is a windowed list that handles its own scroll events
- **THEN** the body around it declares no overflow of its own and tracks no scroll handle
- **AND** one wheel notch moves the list by one notch rather than two

#### Scenario: Routes with design-bounded content are unaffected

- **WHEN** a route's content length is fixed by the design rather than by a service response
- **THEN** its body is the scrolling column form, unchanged
- **AND** it requires no declared item sizes and no windowing machinery
