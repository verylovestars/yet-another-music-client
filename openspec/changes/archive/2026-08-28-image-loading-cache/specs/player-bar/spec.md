## MODIFIED Requirements

### Requirement: Now Playing shows the current track from the API model

The NowPlaying zone SHALL render the current track's title and artists from a
`ymapi::TrackSummary` held by the player's ViewModel. It SHALL NOT render a literal placeholder
string in place of track metadata. The 52×52 cover square SHALL draw the loaded track's own
artwork, requested through the `cover-art` capability from the `cover_uri` that same
`TrackSummary` carries. The bar SHALL still not derive its background from cover artwork: the
image is confined to the square.

#### Scenario: A loaded track is described

- **WHEN** a track summary is loaded into the player
- **THEN** the title renders at 13/600 in `text-on-dark` and the artists at 12/normal in
  `text-on-dark-dim`, with gap 2 between them
- **AND** both values come from the loaded `TrackSummary`, not from a hard-coded string
- **AND** the literal strings `"Title"` and `"Artist"` appear nowhere in the player view

#### Scenario: The cover square draws the track's artwork

- **WHEN** a track carrying a `cover_uri` is loaded
- **THEN** a 52×52 square at `radius-s` renders to the left of the metadata, holding that artwork
  cropped to fill it and clipped to its radius
- **AND** the requested size is large enough for 52 px at 2× density
- **AND** the player view constructs no URL and fetches nothing itself

#### Scenario: The cover square while loading, failed or absent

- **WHEN** a track is loaded whose cover has not arrived, whose fetch or decode failed, or which
  carries no `cover_uri`
- **THEN** the 52×52 square renders filled `#D8D4CC`
- **AND** the fill is the bar's own literal rather than the themed `cover-placeholder` token,
  because this square sits on a bar that is dark in both themes
- **AND** no spinner, progress indicator or animation is shown

#### Scenario: The bar's background is unaffected

- **WHEN** a cover is drawn in the square
- **THEN** the bar's own fill is unchanged
- **AND** no colour is derived from the artwork

#### Scenario: The like control indicates rather than acts

- **WHEN** a track is loaded
- **THEN** a `heart` glyph at 17 in `text-on-dark-dim` renders to the right of the metadata
- **AND** it carries no click handler, no pointer cursor and no hover affordance, because the
  API client exposes no like or unlike endpoint
- **AND** no like or unlike request is issued from this surface

#### Scenario: Long metadata shrinks instead of overflowing

- **WHEN** a title or artist string is wider than the 300 px NowPlaying zone allows
- **THEN** the text block shrinks within the zone rather than pushing the Transport zone
- **AND** the zone's width stays 300
