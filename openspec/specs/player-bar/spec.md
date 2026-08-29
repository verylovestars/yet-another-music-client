# player-bar Specification

## Purpose
TBD - created by archiving change player-bar-redesign. Update Purpose after archive.
## Requirements
### Requirement: Player bar renders the designed chrome

The player bar SHALL render as `h 70`, `radius-l 12`, fill `bg-player`, `h_flex gap space-m 14`,
padding `[0, space-m]`, items centred, holding exactly three zones in order: **NowPlaying**
`w 300`, **Transport** filling the remaining width, and **Output** `w 260`. The bar SHALL NOT
derive its background from cover artwork.

#### Scenario: Bar geometry and fill

- **WHEN** the player bar renders in any state
- **THEN** it is 70 px tall with corner radius 12 and filled `bg-player`
- **AND** its children are laid out `h_flex` with gap 14 and horizontal padding 14
- **AND** the previous `hsla(26, 0.6, 0.6)` average-cover-colour background is gone

#### Scenario: The bar is a dark island in both themes

- **WHEN** the app theme is switched between light and dark
- **THEN** only `bg-player` changes value, from `#1F1D1A` to `#0F0E0D`
- **AND** `accent`, `text-on-dark` and `text-on-dark-dim` render identically in both themes
- **AND** the play button glyph stays `#1A1A1A` on the `accent` circle, preserving the designed
  11.6:1 contrast rather than following the themed `text-primary` value

#### Scenario: The progress and volume tracks need no stacking

- **WHEN** either the progress track or the volume track renders its fill
- **THEN** the fill is a child element inside the track's own `h_flex`, sized by fraction
- **AND** no z-index, overlay layer or absolute positioning is used to place it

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

### Requirement: Transport controls are present and interactive in every state

The Transport zone SHALL render `skip-back` 18, a 38×38 circular play button filled `accent`
carrying a 16 px glyph, and `skip-forward` 18, in a row with gap 14, above the progress row with
gap 5. Every transport control SHALL remain interactive regardless of session state, track
availability or the presence of a playback notice.

#### Scenario: The play glyph reflects transport state

- **WHEN** the transport is playing
- **THEN** the button's glyph is `pause`
- **WHEN** the transport is paused
- **THEN** the button's glyph is `play`
- **AND** in both cases the glyph is 16 px on a 38 px `accent` circle

#### Scenario: A guest can still use the transport

- **WHEN** the session is anonymous and a playback notice is showing
- **THEN** `skip-back`, the play button and `skip-forward` all remain clickable
- **AND** none of them is disabled, dimmed as unavailable, or replaced by a sign-in prompt

#### Scenario: An unavailable track does not remove the transport

- **WHEN** the loaded track's playback limit is `Unavailable`
- **THEN** the transport controls still render and still respond to clicks
- **AND** the reason is carried by the notice rather than by removing controls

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

### Requirement: The progress row reports position without implying playback

The progress row SHALL render elapsed 11 in `text-on-dark-dim`, a 3 px track at radius 2 filled
`#FFFFFF26` carrying an `accent` fill, and total 11, with gap 7. The elapsed position SHALL be
observable state owned by the player's ViewModel and SHALL change only when an explicit command
changes it. This change SHALL NOT decode audio, open an audio device, or fetch a stream, and the
progress row SHALL NOT be presented as evidence that audio is produced.

#### Scenario: Position is state, not a clock

- **WHEN** the transport is toggled to playing
- **THEN** no timer, ticker or spawned loop begins advancing the elapsed position
- **AND** the progress fill width does not change as a result of the toggle alone
- **AND** the elapsed label does not change as a result of the toggle alone

#### Scenario: No audio pipeline is introduced

- **WHEN** any control on the player bar is activated
- **THEN** no audio decoder is constructed, no audio output device is opened and no stream URL is
  requested
- **AND** the absence of sound is not reported to the user as an error

#### Scenario: Times are rendered from real durations

- **WHEN** a track with a known duration is loaded and the position is set by command
- **THEN** the elapsed label shows the position formatted as `m:ss`
- **AND** the total label shows `TrackSummary::duration` formatted as `m:ss`
- **AND** the `accent` fill occupies the position's fraction of the track's width

#### Scenario: Unknown duration falls back to the designed zero

- **WHEN** the loaded track's duration is unknown
- **THEN** the total label reads `0:00` and the progress fill has zero width
- **AND** no placeholder glyph or undesigned copy is substituted

### Requirement: Seeking is bounded by what the playback limit permits

Clicking the progress track SHALL move the elapsed position to the clicked point, clamped to the
range the current `PlaybackLimit` permits. For a `Preview` limit that range SHALL be the preview
window the response reported, not the track's full duration. The track's rendered width SHALL
continue to represent the full duration.

#### Scenario: Seeking an unrestricted track

- **WHEN** the loaded track's limit is `Full` and the user clicks at a fraction of the track
- **THEN** the elapsed position becomes that fraction of the track's duration
- **AND** the elapsed label and the fill width both update to the new position

#### Scenario: Seeking past a preview window

- **WHEN** the loaded track's limit is `Preview` and the user clicks beyond the preview window
- **THEN** the elapsed position is clamped to the end of the preview window
- **AND** the preview window's length is read from the limit rather than assumed
- **AND** the total label still shows the track's full duration
- **AND** the clamp is not reported to the user as an error

#### Scenario: An unavailable track is not seekable

- **WHEN** the loaded track's limit is `Unavailable` and the user clicks the progress track
- **THEN** the elapsed position does not change
- **AND** the transport controls remain interactive

### Requirement: The Output cluster owns repeat, volume and the queue

The Output zone SHALL render, right-aligned with gap 14: `repeat` 16, `volume-2` 16, a 72×3
volume track at radius 2 filled `#FFFFFF26` carrying a `text-on-dark` fill, and `list-music` 16,
with all glyphs tinted `text-on-dark-dim`. Repeat mode, volume level and queue visibility SHALL
be observable state on the player's ViewModel, each mutated only through a named command that
notifies.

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

### Requirement: A playback notice replaces the Output cluster

Whenever the session reports a playback notice, the Output cluster SHALL be replaced in place by
a pill filled `#FFFFFF1F` at `radius-s`, gap 7, padding `[7,10]`, carrying the notice text. The
pill SHALL occupy the same slot as the cluster it replaces, and the two SHALL NOT be shown
together.

#### Scenario: Guest preview notice

- **WHEN** the session is anonymous and the loaded track grants a 30-second preview
- **THEN** the Output cluster is not rendered
- **AND** a pill filled `#FFFFFF1F` at `radius-s` with gap 7 and padding `[7,10]` renders in its
  place, reading `"Гостям доступно 30 секунд трека"`
- **AND** the transport controls are unchanged and still interactive

#### Scenario: The whole pill is the route into sign-in

- **WHEN** the notice is one that signing in would resolve
- **THEN** the entire pill is the activation target, not only its trailing glyph
- **AND** activating it opens the sign-in surface

#### Scenario: A notice that sign-in would not resolve offers no sign-in

- **WHEN** the session is authenticated and a notice still applies to the loaded track
- **THEN** the pill renders its text with no trailing arrow, no pointer cursor and no click
  handler
- **AND** it still replaces the Output cluster

#### Scenario: The cluster returns when the notice clears

- **WHEN** the session stops reporting a notice
- **THEN** the pill is removed and repeat, volume and the queue button render in its slot
- **AND** the change takes effect without an app restart

### Requirement: Playback notices are Russian and derived, never hard-coded or error-worded

Every playback notice string SHALL be Russian. A notice that states a preview length SHALL
format that length from the duration the response reported, with the seconds noun inflected for
the number. No notice SHALL be worded as an error, a failure or a crash, and the notice shown
when no track is loaded SHALL state no duration.

#### Scenario: The preview length comes from the response

- **WHEN** the response reports a preview of 30 seconds for an anonymous session
- **THEN** the notice reads exactly `"Гостям доступно 30 секунд трека"`
- **WHEN** the response reports a preview of a different length
- **THEN** the notice states that length instead
- **AND** no code path substitutes a default of 30

#### Scenario: The seconds noun agrees with the number

- **WHEN** a preview length of 21 seconds is rendered
- **THEN** the noun is inflected for that number rather than left in a single fixed form
- **AND** the same holds for 22 and for 30

#### Scenario: No notice reads as a fault

- **WHEN** any notice is produced, for any limit and either session state
- **THEN** its text contains none of the Russian stems that denote an error, a failure or a crash
- **AND** the check that enforces this tests the Russian strings actually shipped, not the
  retired English ones

#### Scenario: The standing notice states no duration

- **WHEN** the session is anonymous and no track is loaded
- **THEN** the notice explains the limit without naming a number of seconds
- **AND** it offers sign-in as the resolution

