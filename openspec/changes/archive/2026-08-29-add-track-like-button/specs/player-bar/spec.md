## MODIFIED Requirements

### Requirement: Now Playing shows the current track from the API model

The NowPlaying zone SHALL render the current track's title and artists from a
`ymapi::TrackSummary` held by the player's ViewModel. It SHALL NOT render a literal placeholder
string in place of track metadata. Its like control SHALL be a live toggle over the account's liked
tracks, owned by the `track-likes` capability.

Everything else in this requirement is unchanged: the type scales and tokens for the title and
artists, the 52×52 flat cover placeholder, and the shrink-rather-than-overflow behaviour of the
300 px zone.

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

#### Scenario: The like control acts

- **WHEN** a track is loaded and the session is `Authenticated`
- **THEN** a heart glyph at 17 renders to the right of the metadata — `heart` in `text-on-dark-dim`
  when the track is not liked, `heart-filled` in `like-active` when it is
- **AND** it carries a click handler, a pointer cursor and a hover affordance
- **AND** activating it invokes the `track-likes` toggle command for the loaded track's id
- **AND** the state it renders comes from the liked-track state, not from a flag the player keeps
  for itself

#### Scenario: The like control is absent without an account

- **WHEN** a track is loaded and the session is `Anonymous`
- **THEN** no like control is rendered in the NowPlaying zone
- **AND** the absence is a removal, not an inert or dimmed heart
- **AND** no like or unlike request is issued from this surface

#### Scenario: Long metadata shrinks instead of overflowing

- **WHEN** a title or artist string is wider than the 300 px NowPlaying zone allows
- **THEN** the text block shrinks within the zone rather than pushing the Transport zone
- **AND** the zone's width stays 300

### Requirement: The empty state describes itself without reading as a failure

When no track is loaded, the player SHALL render the designed empty state: the title slot reads
`"Ничего не играет"` in `text-on-dark-dim`, the artist slot reads
`"Выберите трек или включите волну"`, the like control is absent, the play glyph is `play`, both
time labels read `0:00`, and the progress fill has zero width.

Everything else in this requirement is unchanged: the copy, the tokens, the cover fill and the
times-and-progress behaviour. What is added is that the like control's absence with no track is now
one of two reasons it can be absent — the other being an anonymous session — and neither is a
failure.

#### Scenario: No track is loaded

- **WHEN** the player has no current track
- **THEN** the title slot reads `"Ничего не играет"` and is tinted `text-on-dark-dim` rather than
  `text-on-dark`
- **AND** the artist slot reads `"Выберите трек или включите волну"`
- **AND** the like control is not rendered at all
- **AND** the cover square is filled `#FFFFFF14`

#### Scenario: The empty state's times and progress

- **WHEN** the player has no current track
- **THEN** the elapsed label reads `0:00` and the total label reads `0:00`
- **AND** the progress fill has zero width while the 3 px track still renders
- **AND** the play button's glyph is `play`

#### Scenario: The empty state is not an error state

- **WHEN** the empty state renders
- **THEN** it is not worded as a failure, an error or a missing-content warning
- **AND** it names what the user can do next

#### Scenario: A missing like control is never explained

- **WHEN** the like control is absent, whether because no track is loaded or because the session is
  anonymous
- **THEN** nothing is rendered in its place — no message, no dimmed glyph and no sign-in prompt
  inside the NowPlaying zone
- **AND** the route into sign-in that the anonymous session already offers elsewhere is the only
  one
