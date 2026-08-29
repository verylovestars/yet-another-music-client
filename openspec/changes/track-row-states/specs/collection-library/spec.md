## MODIFIED Requirements

### Requirement: Tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width `ui::TrackRow`. Its geometry, type scales, states,
cover treatment and shrink behaviour are specified by the `track-row` capability, and Collection SHALL
NOT restate or override them; the row Collection draws and the row Home draws SHALL be the same widget
with the same options wired differently.

What is Collection's own is which options it wires. Every row in the `Треки` tab SHALL be built with
its like control in the liked state, because every row in it is a liked track by construction — the
outlined `heart` appears nowhere in this tab. Every row SHALL be given an activate callback, a like
callback, and the full set of context-menu callbacks, so `Треки` is the tab where a row's hover form
is complete: play scrim on the cover, the heart at full strength, and a `⋯` in the trailing cell.

#### Scenario: Row anatomy comes from the shared widget

- **WHEN** a loaded track renders in `Треки`
- **THEN** it is a `ui::TrackRow` spanning the full width of the list
- **AND** its geometry and states are the ones the `track-row` capability defines
- **AND** this capability states no pixel value, colour token or font size of its own for the row

#### Scenario: Every row in the tab is liked

- **WHEN** any row renders in `Треки`
- **THEN** its like control is in the liked state
- **AND** the outlined `heart` glyph appears nowhere in this tab, because a row that is not liked is
  not in this list
- **AND** hovering the row does not change that control, which is already at full strength

#### Scenario: A hovered row in Треки offers every affordance

- **WHEN** the pointer enters a row in `Треки`
- **THEN** the cover draws the play scrim
- **AND** the trailing cell shows the `⋯` in place of the duration
- **AND** activating the `⋯` opens the track menu

#### Scenario: A long title does not push the duration off the row

- **WHEN** a track's title is longer than the space between the cover and the like/duration cluster
- **THEN** the meta column shrinks rather than overflowing
- **AND** the like icon and the trailing cell stay on the row at their designed sizes

#### Scenario: Covers do not diverge from Home

- **WHEN** the same track renders in a Home TrackRow and in a Collection TrackRow
- **THEN** the cover is rendered the same way in both
- **AND** neither screen loads a cover image that the other does not

#### Scenario: The cover draws the track's own artwork

- **WHEN** a loaded track carries a `cover_uri`
- **THEN** that artwork is requested and drawn inside the cover box, cropped to fill it and clipped to
  the box's radius
- **AND** Collection passes the `cover_uri` through unmodified

#### Scenario: A row whose cover is absent, loading or failed

- **WHEN** a row has no `cover_uri`, or its cover has not arrived, or its fetch or decode failed
- **THEN** the cover box renders the placeholder fill
- **AND** the row's height is `TRACK_ROW_HEIGHT`, the same as every other row

#### Scenario: Only the visible window requests covers

- **WHEN** a collection of many tracks is scrolled
- **THEN** only the rows the windowed list builds for the current range request covers
- **AND** the number of covers requested does not grow with the size of the collection
