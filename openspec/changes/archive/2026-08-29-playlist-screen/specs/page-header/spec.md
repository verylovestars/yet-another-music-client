## ADDED Requirements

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
