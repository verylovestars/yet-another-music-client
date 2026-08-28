## MODIFIED Requirements

### Requirement: Tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width TrackRow: `h_flex gap 14, padding [7,10], radius 8, items center`, fill `transparent`, holding a 40×40 cover at radius 6, a meta column `v_flex gap 1` with the title 13/500 `text-primary` above the artist 12/normal `text-tertiary`, then a `heart` icon at 16 `text-tertiary` and the duration 12/normal `text-tertiary` right-aligned in a reserved 40 px slot. The row SHALL fill `hover-overlay` on hover. The 40×40 cover SHALL draw the track's own artwork, requested through the `cover-art` capability from the `cover_uri` the row's `TrackSummary` already carries, and SHALL render the placeholder fill at the same size and radius while that artwork is loading, has failed, or was never supplied. Collection SHALL NOT construct a cover URL, choose a cover size, or fetch anything itself. The cover treatment SHALL be identical to the treatment the same widget uses on Home — same widget, same requested size, same fallback; Collection SHALL NOT render covers differently from Home. Covers SHALL NOT change the row's height: `TRACK_ROW_HEIGHT` remains a declared constant and a windowed list is still told each row's size in advance.

The duration slot SHALL be reserved on every row, including a row whose `TrackSummary` carries no duration, so the heart's horizontal position is a constant down the list and does not depend on how long a track is or on whether the service supplied a length at all. Collection SHALL NOT substitute a placeholder duration to achieve this; the slot is reserved and left empty. The row's anatomy — including this reservation — is the widget's, not Collection's, so Collection SHALL NOT restate, override or re-implement it.

#### Scenario: Row anatomy

- **WHEN** a loaded track renders in `Треки`
- **THEN** the row is `h_flex` with gap 14, padding [7,10], radius 8 and centred items, and spans the full width of the list
- **AND** the cover is 40×40 at radius 6
- **AND** the title is 13/500 `text-primary` and the artist is 12/normal `text-tertiary`, stacked `v_flex gap 1`
- **AND** the `heart` icon is 16 `text-tertiary` and the duration is 12/normal `text-tertiary`, right-aligned in a reserved 40 px slot
- **AND** hovering the row fills it with `hover-overlay`

#### Scenario: A long title does not push the duration off the row

- **WHEN** a track's title is longer than the space between the cover and the like/duration cluster
- **THEN** the meta column shrinks rather than overflowing
- **AND** the like icon and the duration stay on the row at their designed sizes

#### Scenario: The heart does not move down the list

- **WHEN** a loaded list holds tracks of differing durations, and at least one track whose duration the service did not supply
- **THEN** every row's heart is at the same horizontal position
- **AND** the row with no duration shows an empty slot rather than a substituted length
- **AND** scrolling the list does not change any of this

#### Scenario: Covers do not diverge from Home

- **WHEN** the same track renders in a Home TrackRow and in a Collection TrackRow
- **THEN** the cover is rendered the same way in both, by the same widget, at the same requested size
- **AND** neither screen resolves, sizes or fetches a cover that the other does not
- **AND** the second screen to draw it is served from the cache rather than issuing a second request

#### Scenario: The cover draws the track's own artwork

- **WHEN** a loaded track carries a `cover_uri`
- **THEN** that artwork is requested and drawn inside the 40×40 box, cropped to fill it and clipped to radius 6
- **AND** Collection passes the `cover_uri` through unmodified

#### Scenario: A row whose cover is absent, loading or failed

- **WHEN** a row has no `cover_uri`, or its cover has not arrived, or its fetch or decode failed
- **THEN** the 40×40 box renders the placeholder fill
- **AND** the row's height is `TRACK_ROW_HEIGHT`, the same as every other row

#### Scenario: Only the visible window requests covers

- **WHEN** a collection of many tracks is scrolled
- **THEN** only the rows the windowed list builds for the current range request covers
- **AND** the number of covers requested does not grow with the size of the collection
