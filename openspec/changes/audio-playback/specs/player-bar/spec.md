## REMOVED Requirements

### Requirement: The progress row reports position without implying playback

**Reason**: The requirement exists to stop the bar claiming something the app could not do. The
app can now do it. Its geometry clauses are preserved verbatim in the replacement requirement
below; what is removed is the prohibition on a decoder, an output device and a stream fetch, and
the scenarios *Position is state, not a clock* and *No audio pipeline is introduced*, which this
change contradicts by design.

**Migration**: Replaced by *The progress row reports the decoder's position*, added below. The
3 px track, radius 2, `#FFFFFF26` fill, `accent` fill, 11 px labels, gap 7 and the `m:ss`
formatting are unchanged; the `0:00` fallback for an unknown duration is unchanged.

## ADDED Requirements

### Requirement: The progress row reports the decoder's position

The progress row SHALL render elapsed 11 in `text-on-dark-dim`, a 3 px track at radius 2 filled
`#FFFFFF26` carrying an `accent` fill, and total 11, with gap 7. The elapsed position SHALL be
observable state owned by the player's ViewModel, and its value SHALL be the position the audio
decoder reports. While audio is playing, the fill and the elapsed label SHALL advance; while
nothing is playing, they SHALL NOT move. The row SHALL NOT show a position the decoder has not
reached.

#### Scenario: The fill advances while playing and only while playing

- **WHEN** a track is playing
- **THEN** the elapsed label and the fill width advance as the decoder plays
- **WHEN** the transport is paused
- **THEN** both hold their values until playback resumes or a seek moves them

#### Scenario: Toggling play with no track loaded moves nothing

- **WHEN** the transport is toggled while no track is loaded
- **THEN** the elapsed label stays `0:00` and the fill stays at zero width
- **AND** no stream is requested and no decoder is constructed

#### Scenario: The row never leads the sound

- **WHEN** decoding stalls or the output device falls behind
- **THEN** the rendered position stays at the decoder's position
- **AND** it does not continue advancing on a timer of its own

#### Scenario: Times are rendered from real durations

- **WHEN** a track with a known duration is loaded
- **THEN** the elapsed label shows the decoder's position formatted as `m:ss`
- **AND** the total label shows `TrackSummary::duration` formatted as `m:ss`
- **AND** the `accent` fill occupies the position's fraction of the track's width

#### Scenario: Unknown duration falls back to the designed zero

- **WHEN** the loaded track's duration is unknown
- **THEN** the total label reads `0:00` and the progress fill has zero width
- **AND** no placeholder glyph or undesigned copy is substituted

### Requirement: The transport arrows move through the queue

`skip-back` and `skip-forward` SHALL each carry a click handler invoking a named command on the
player's ViewModel. They SHALL remain interactive in every session state, with or without a
notice or a fault, exactly as the play button does. A rendered transport control with no handler
SHALL be a defect.

#### Scenario: Both arrows act

- **WHEN** the user activates `skip-forward`
- **THEN** the player advances to the next queue entry
- **WHEN** the user activates `skip-back`
- **THEN** the player moves to the previous entry, or restarts the current track at the first
  entry

#### Scenario: The arrows are live in every state

- **WHEN** the session is anonymous, or a notice or fault is showing, or the queue holds one track
- **THEN** both arrows still respond to clicks
- **AND** neither is disabled, dimmed as unavailable or replaced

#### Scenario: No control is rendered without a handler

- **WHEN** the transport zone renders
- **THEN** every control in it has a click handler
- **AND** no glyph in the zone is decorative

### Requirement: A playback fault takes the Output slot ahead of a notice

Whenever the player holds a playback fault, the Output slot SHALL render a fault pill in place of
both the Output cluster and any limit notice. The pill SHALL reuse the notice pill's geometry —
fill `#FFFFFF1F`, `radius-s`, gap 7, padding `[7,10]`, sibling replacement with no stacking
context — and SHALL carry Russian copy that names the failure plainly. The fault pill SHALL NOT
offer sign-in unless signing in is the resolution.

#### Scenario: The fault replaces the cluster and the notice

- **WHEN** the player holds a fault
- **THEN** the Output cluster is not rendered
- **AND** any limit notice is not rendered
- **AND** the fault pill renders in that slot in the notice pill's geometry

#### Scenario: The fault pill needs no stacking context

- **WHEN** the fault pill renders
- **THEN** it is a sibling occupying the slot, not an overlay
- **AND** no z-index or absolute positioning is used

#### Scenario: The cluster returns when the fault clears

- **WHEN** the fault clears and no notice applies
- **THEN** repeat, volume and the queue button render in the slot again
- **AND** the change takes effect without an app restart

#### Scenario: The fault does not read as a limitation

- **WHEN** the fault pill renders
- **THEN** its copy states that playback could not start rather than describing a granted window
- **AND** it contains no URL, host, signature or library error text
