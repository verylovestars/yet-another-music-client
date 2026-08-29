## MODIFIED Requirements

### Requirement: The Tracks tab reads and writes the account's liked tracks through wrapped endpoints only

The `Треки` tab SHALL be populated from the signed-in account's liked tracks. The liked track ids SHALL be read from the `track-likes` capability's state rather than fetched by this capability, so opening Collection issues no second liked-ids request. The load SHALL then hydrate those ids' metadata in batches through a batch wrapper rather than one request per track. Removing a like SHALL be requested through the `track-likes` toggle command, and the row SHALL be removed and restored in response to that capability's events rather than by a mutation this capability owns. No request in this capability SHALL be issued against an endpoint that the `yandex-music` crate does not expose, and no endpoint SHALL be invented.

Everything else in this requirement is unchanged: the account is still read before any uid-addressed endpoint, metadata still arrives in batches reordered to the requested id order, the removal is still optimistic with a restore at the original index, and there is still no undo.

#### Scenario: Load sequence for a signed-in account

- **WHEN** the Collection route opens with the session `Authenticated`
- **THEN** the liked track ids come from the `track-likes` state, which read account status first to learn the uid
- **AND** this capability issues no request for the liked track ids of its own
- **AND** it then requests track metadata in batches, appending rows in the requested id order as each batch resolves
- **AND** it does not issue one metadata request per track

#### Scenario: The list waits for the ids rather than racing them

- **WHEN** the Collection route opens while the liked ids are still being fetched
- **THEN** the tab renders its loading state
- **AND** the metadata hydration starts when the ids arrive, without a second request for them

#### Scenario: Batch results are reordered to the requested order

- **WHEN** a metadata batch returns its tracks in an order that differs from the ids requested
- **THEN** the wrapper reorders them to the requested id order before returning
- **AND** the rendered list order matches the liked-track id order

#### Scenario: The like control removes the like

- **WHEN** the user activates the heart on a row in `Треки`
- **THEN** the `track-likes` toggle command is invoked for that track id, which calls the wrapper over the crate's liked-track removal endpoint
- **AND** the row is removed from the list and the count decreases by one
- **AND** no undo affordance is offered

#### Scenario: A failed removal restores the row

- **WHEN** the removal request fails
- **THEN** the row is restored at the index it was removed from and the count returns to its previous value
- **AND** `"Не удалось убрать трек из коллекции"` is shown
- **AND** the rest of the list stays usable

#### Scenario: No endpoint is invented

- **WHEN** any request in this capability is added
- **THEN** it maps to a method that exists in the vendored `yandex-music` 0.7.0 crate
- **AND** a needed capability with no such method is rendered as an explicit provisional placeholder instead

### Requirement: Tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width TrackRow: `h_flex gap 14, padding [7,10], radius 8, items center`, fill `transparent`, holding a 40×40 cover at radius 6, a meta column `v_flex gap 1` with the title 13/500 `text-primary` above the artist 12/normal `text-tertiary`, then a `heart-filled` icon at 16 `like-active` and the duration 12/normal `text-tertiary`. The filled red heart is the resting state of every row in this tab, because every row in it is a liked track by construction. The row SHALL fill `hover-overlay` on hover. The cover treatment SHALL be identical to the treatment the same widget uses on Home; Collection SHALL NOT render covers differently from Home.

Everything else in this requirement is unchanged: the geometry, the type scales, the hover fill, the shrink behaviour of a long title, and the identical cover treatment. Only the heart's glyph and colour change, from the outlined `heart` in `text-tertiary` to the solid `heart-filled` in `like-active`.

#### Scenario: Row anatomy

- **WHEN** a loaded track renders in `Треки`
- **THEN** the row is `h_flex` with gap 14, padding [7,10], radius 8 and centred items, and spans the full width of the list
- **AND** the cover is 40×40 at radius 6
- **AND** the title is 13/500 `text-primary` and the artist is 12/normal `text-tertiary`, stacked `v_flex gap 1`
- **AND** the heart is `heart-filled` at 16 in `like-active` and the duration is 12/normal `text-tertiary`
- **AND** hovering the row fills it with `hover-overlay`

#### Scenario: Every row in the tab is liked

- **WHEN** any row renders in `Треки`
- **THEN** its like control is in the liked state
- **AND** the outlined `heart` glyph appears nowhere in this tab, because a row that is not liked is not in this list

#### Scenario: A long title does not push the duration off the row

- **WHEN** a track's title is longer than the space between the cover and the like/duration cluster
- **THEN** the meta column shrinks rather than overflowing
- **AND** the like icon and the duration stay on the row at their designed sizes

#### Scenario: Covers do not diverge from Home

- **WHEN** the same track renders in a Home TrackRow and in a Collection TrackRow
- **THEN** the cover is rendered the same way in both
- **AND** neither screen loads a cover image that the other does not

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
