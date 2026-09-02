## ADDED Requirements

### Requirement: The transport's dislike control acts on the loaded track

The dislike glyph `player-bar-layout` draws in the transport — `heart-off` 19 centred in a 32 × 32
frame at the left end of the control row — SHALL gain a handler and a second colour, and nothing
else about it SHALL move: not the glyph, not the size, not the frame, not the row's gap, not its
position in the order. This requirement is the behaviour that requirement's *The bar names actions
it does not yet perform* defers to; the geometry stays where it is specified.

The control SHALL render `text-on-dark-dim` when the loaded track is not disliked and `text-on-dark`
when it is — the active-mode signal `repeat` already uses in this same row, at the same size, three
controls away. It SHALL NOT use `like-active`, which means *liked* on every surface, and SHALL NOT
use `accent`, which the play button and the progress fill already use in this bar. Both states SHALL
draw the same glyph at the same size in the same frame, so the control does not change silhouette,
scale or position when it toggles.

Activating it SHALL toggle the loaded track's dislike through the `track-dislikes` command that also
decides the transport's advance, so the bar and the track menu record identical operations. The
state it renders SHALL come from the disliked-track state, not from a flag the player keeps for
itself. The control SHALL be present only when a track is loaded, the session is `Authenticated` and
the disliked set has loaded — the same shape as the like control's condition, and in practice the
same moment, because one command loads both sets.

#### Scenario: The dislike control acts

- **WHEN** a track is loaded for an authenticated session whose disliked set has loaded
- **THEN** the transport's `heart-off` glyph carries a click handler, a pointer cursor and a hover
  affordance
- **AND** activating it toggles that track's dislike
- **AND** when the track was not disliked, the transport also advances as the `track-dislikes`
  capability states

#### Scenario: The disliked state is a brighter glyph, not a red one

- **WHEN** the loaded track is disliked
- **THEN** the glyph is `heart-off` in `text-on-dark`
- **AND** it is not `like-active` and not `accent`
- **WHEN** the loaded track is not disliked
- **THEN** the glyph is `heart-off` in `text-on-dark-dim`

#### Scenario: The toggle does not move the glyph

- **WHEN** the dislike control changes state
- **THEN** both states draw `heart-off` at 19 in the same 32 × 32 frame at the same place in the row
- **AND** nothing beside the control shifts position

#### Scenario: Wiring the control changes no geometry

- **WHEN** this change lands on top of the drawn control
- **THEN** the glyph, its size, its 32 × 32 frame, the row's gap of 6 and the control's position at
  the left end of the row are all unchanged
- **AND** the only additions are a handler, an element id and the second colour

#### Scenario: The control is absent without a track, an account or a loaded set

- **WHEN** no track is loaded, or the session is `Anonymous`, or the disliked set is unloaded, still
  loading or failed
- **THEN** no dislike control is rendered in the transport
- **AND** the absence is a removal, not an inert or dimmed glyph
- **AND** no dislike request is issued from this surface

#### Scenario: The two hearts in the row never both light up

- **WHEN** the transport renders its dislike control and its like control for the same loaded track
- **THEN** at most one of them is in its active form
- **AND** activating either puts the other into its resting form in the same frame
