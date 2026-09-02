## ADDED Requirements

### Requirement: Every route body draws a vertical scrollbar

`ui::PageContent` SHALL draw a vertical scrollbar over the right edge of the body in **both** its
forms — the scrolling column and the frame around a self-scrolling child — bound to the handle that
owns the body's offset. The framing form SHALL take that handle from its caller and SHALL NOT
install a scroll listener of its own; the child remains the route's only scroller. The scrollbar
SHALL be `gpui_component::Scrollbar`, and its thumb SHALL be painted in `scrollbar-thumb`, on hover
`scrollbar-thumb-hover`, over a transparent track. The scrollbar SHALL sit at the body's edge, not
inside its 21 px inset, which is why the framing form's child carries the padding.

#### Scenario: A windowed list shows its position

- **WHEN** the `Мне нравится` list is longer than its viewport
- **THEN** a thumb is drawn at the right edge of the body, sized and placed by the list's offset
- **AND** dragging it moves the list
- **AND** the wheel still moves the list exactly once per notch

#### Scenario: A short body draws no thumb

- **WHEN** a body's content fits its viewport
- **THEN** no thumb is drawn

#### Scenario: The thumb follows the appearance

- **WHEN** the theme resolves to dark
- **THEN** the thumb is `#FFFFFF33`, `#FFFFFF59` on hover
- **AND** in light it is `#00000033`, `#00000059` on hover

### Requirement: A return-to-top control appears one viewport down

Every route body SHALL carry a `Наверх` control — the design's `ScrollToTop` (`UbeiB`): 40 × 40,
radius 20, `bg-surface`, 1 px `border-hairline`, the menu shadow, an `arrow-up` glyph at 18 in
`text-primary` — absolutely positioned `space-l` from the body's right and bottom edges, over the
content. It SHALL be present exactly when the body has been scrolled at least one viewport height
from the top, and absent otherwise; the predicate SHALL be a pure function of the offset and the
viewport height. A click SHALL set the vertical offset to zero, keep the horizontal offset, and
request a repaint.

#### Scenario: Below the threshold it is absent

- **WHEN** a body is at the top, or scrolled less than one viewport height
- **THEN** no control is drawn and nothing reserves space for one

#### Scenario: At the threshold it appears

- **WHEN** the body's offset is at or beyond one viewport height
- **THEN** the control is drawn in the body's bottom-right corner, `space-l` from both edges

#### Scenario: A click returns to the top

- **WHEN** the control is clicked
- **THEN** the body's offset is zero and the control is gone on the next frame
- **AND** the header did not move — it was never part of the scrolling body

#### Scenario: A zero-height viewport never shows it

- **WHEN** the body has not been laid out and reports a zero-height viewport
- **THEN** the predicate is false

### Requirement: The thumb colours are tokens the theme publishes

`ui::theme::Tokens` SHALL carry `scrollbar_thumb` and `scrollbar_thumb_hover`, themed, with the
values above, and the theme command that publishes the palette SHALL also write them — and a
transparent track — into `gpui_component::Theme` after every mode change, so a mode change cannot
leave the library's default thumb behind.

#### Scenario: A mode change keeps the design's thumb

- **WHEN** the mode changes from **Светлая** to **Тёмная**
- **THEN** the next frame's thumb is the dark value, not the library's `#525252e6`
