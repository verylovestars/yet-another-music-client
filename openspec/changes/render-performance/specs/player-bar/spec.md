## MODIFIED Requirements

### Requirement: The Output cluster owns repeat, volume and the queue

The Output zone SHALL render, right-aligned with gap 14: `repeat` 16, `volume-2` 16, a 72×3
volume track at radius 2 filled `#FFFFFF26` carrying a `text-on-dark` fill, and `list-music` 16,
with all glyphs tinted `text-on-dark-dim`. Repeat mode, volume level and queue visibility SHALL
be observable state on the player's ViewModel, each mutated only through a named command that
notifies.

The queue surface SHALL have a bounded height and SHALL be scrollable within it. It SHALL NOT lay
out a row that falls outside its own bounds, and it SHALL NOT rely on clipping to hide rows that
the user has no way to reach: a row that is fetched and built SHALL be reachable by scrolling.
The metadata fetch that populates the surface SHALL be bounded too, and SHALL NOT request
metadata for an entire queue in order to fill a surface that can present a fraction of it.

A queue shortened by that bound SHALL NOT be presented as an empty queue, and SHALL NOT be
presented as a failure. The surface's existing three readings — a queue with rows, a queue whose
titles have not arrived, and a queue with nothing in it — remain distinct, and a bounded queue is
the first of the three.

The current rendering is a defect against this requirement rather than merely a slow one: the
surface builds a row for every upcoming track inside a container that clips its overflow and
provides no scrolling, so rows past the clip are laid out, discarded, and unreachable.

Everything else in this requirement is unchanged: the zone's layout, its glyphs, its tokens, the
volume interaction, the repeat cycle, the ownership of the three pieces of state on the ViewModel,
and the queue surface's reliance on paint order rather than on a stacking context.

#### Scenario: Volume is set by click and by drag

- **WHEN** the user presses on the volume track and drags along it
- **THEN** the volume level follows the pointer within the track's bounds
- **AND** the `text-on-dark` fill width tracks the level
- **AND** releasing the pointer outside the track ends the drag rather than leaving it stuck

#### Scenario: Repeat cycles through its modes

- **WHEN** the user activates the `repeat` control
- **THEN** the repeat mode advances to the next mode and returns to the first after the last
- **AND** the inactive mode renders the glyph in `text-on-dark-dim` and an active mode renders it
  in `text-on-dark`
- **AND** no two reachable modes render identically

#### Scenario: The queue button toggles a queue surface

- **WHEN** the user activates the `list-music` control
- **THEN** queue visibility toggles and a queue surface appears or disappears accordingly
- **AND** the surface lists the tracks queued after the current one
- **AND** when the queue holds no tracks the surface says so in one line that is not worded as an
  error

#### Scenario: The queue surface needs no stacking context

- **WHEN** the queue surface is visible
- **THEN** it paints above the surfaces beneath it by being the last child of the root
- **AND** no z-index is used, because the framework provides none

#### Scenario: Every row the queue surface builds is reachable

- **WHEN** the queue holds more tracks than the surface's bounded height can show at once
- **THEN** the surface is scrollable and every row it built can be brought into view
- **AND** no row is laid out only to be clipped away with no way to reach it

#### Scenario: The queue metadata fetch is bounded

- **WHEN** a large queue is started and the queue surface is opened
- **THEN** the metadata request covers at most the bound the surface can present
- **AND** it does not request metadata for the whole queue

#### Scenario: A bounded queue is not an empty queue

- **WHEN** the queue surface shows only as many rows as its bound permits
- **THEN** it does not render the empty-queue line
- **AND** it does not render a failure
- **AND** the three readings of the surface remain distinguishable
