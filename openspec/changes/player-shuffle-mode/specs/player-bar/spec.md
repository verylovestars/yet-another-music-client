## ADDED Requirements

### Requirement: The shuffle control is a mode, not an action

The Shuffle button in the transport row SHALL render its glyph in `text-on-dark-dim` while the
shuffle mode is off and in `text-on-dark` while it is on — the same two-token convention the
`repeat` glyph already uses — and activating it SHALL toggle that mode and nothing else. The state
it draws SHALL be read from the player's ViewModel in `render`, not cached in the view. The control
SHALL remain interactive in every state, including with no track loaded and in an anonymous
session, where it toggles the mode and starts nothing. Its dimmed tint SHALL mean "off" and never
"disabled": the button SHALL NOT be removed, greyed as unavailable, or made inert.

Geometry — the 32×32 hit frame, the `shuffle` glyph at 18, and its position between the dislike
and previous controls — belongs to the transport row's own requirement and is not restated here.

#### Scenario: The glyph reports the mode

- **WHEN** the shuffle mode is off
- **THEN** the `shuffle` glyph is tinted `text-on-dark-dim`
- **WHEN** the mode is on
- **THEN** it is tinted `text-on-dark`
- **AND** the two states differ only in that tint — no badge, dot, ring or second glyph is added
- **AND** the tint comes from `text_color` on the element, because the svg is an alpha mask that
  carries no colour of its own

#### Scenario: Clicking toggles the mode

- **WHEN** the user activates the shuffle control
- **THEN** the player's shuffle command runs, the mode flips, and the bar repaints with the other
  tint
- **AND** the control carries a pointer cursor and the same hover affordance the other transport
  glyphs carry
- **AND** nothing is played, paused, sought or resolved by the click alone

#### Scenario: The control works with no track loaded

- **WHEN** the player has no current track and the user activates the shuffle control
- **THEN** the mode toggles and the glyph changes tint
- **AND** no track is started and no request is issued
- **AND** the control is neither hidden nor dimmed differently from its ordinary off state, unlike
  the like control, which is absent when there is nothing to like

#### Scenario: A guest can use it

- **WHEN** the session is anonymous
- **THEN** the shuffle control renders and responds exactly as it does for an authenticated
  session
- **AND** it is not replaced by a sign-in prompt

#### Scenario: The bar subscribes by reading

- **WHEN** the shuffle mode changes
- **THEN** the bar repaints because it reads the mode in `render` and the command notified
- **AND** no observation of the ViewModel is registered for this control
