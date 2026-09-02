## MODIFIED Requirements

### Requirement: Player bar renders the designed chrome

The player bar SHALL render as a **vertical** frame: `h 70`, `radius-l 12`, fill `bg-player`,
`v_flex` with gap 2 and padding `[top 4, right 12, bottom 2, left 12]`, holding exactly two rows —
a **main row** `h 50`, `h_flex`, gap `space-m 14`, items centred, and a **progress row** `h 12`
spanning the frame's whole inner width. The main row SHALL hold exactly three zones in order:
**NowPlaying** `w 325`, **Transport** filling the remaining width, and **Output** `w 240`. The bar
SHALL NOT derive its background from cover artwork, and no zone SHALL be replaced, resized or
removed by any session state, playback limit or playback fault.

Those widths are the widths at rest. When the window is too narrow to hold all three, NowPlaying and
Output SHALL shrink — NowPlaying no further than **170**, Output no further than **120**, each
clipping its own contents past that — and the Transport SHALL NOT shrink below the **272** its seven
controls measure. At the narrowest window the app opens (`window_min_size` 760 wide) the three zones
SHALL still tile the row with no overlap.

Everything else in this requirement is unchanged: the fill, the radius, the two theme values of
`bg-player`, the pinned play-glyph colour, and the rule that a fractional fill is a child of its
track rather than a layer over it.

#### Scenario: Bar geometry and fill

- **WHEN** the player bar renders in any state
- **THEN** it is 70 px tall with corner radius 12 and filled `bg-player`
- **AND** its two rows are laid out `v_flex` with gap 2 inside padding `[4, 12, 2, 12]`, so the
  heights sum to exactly 70 with no slack and no overflow
- **AND** the main row is 50 tall and lays its three zones out `h_flex` with gap 14
- **AND** the progress row is 12 tall and starts and ends at the frame's inner edges, not inside
  the Transport zone
- **AND** the previous `hsla(26, 0.6, 0.6)` average-cover-colour background is gone

#### Scenario: The zones keep their widths whatever the state

- **WHEN** the session is anonymous, or the loaded track's limit is `Preview` or `Unavailable`, or
  playback has faulted
- **THEN** NowPlaying is still 325 wide, Output is still 240 wide and Transport still fills what is
  left
- **AND** nothing is rendered in place of a zone

#### Scenario: The side zones give way before the transport

- **WHEN** the bar renders in a window too narrow for 325 + 272 + 240 and its gaps — down to the
  760 px `window_min_size`
- **THEN** NowPlaying and Output shrink, in proportion to their resting widths, and the Transport
  keeps 272 with its controls still centred inside it
- **AND** neither side zone shrinks past its floor — NowPlaying 170, Output 120 — and each clips its
  own contents rather than painting over a neighbour
- **AND** the three zones' painted boxes do not overlap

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

The NowPlaying zone SHALL render, `h_flex` gap **8**, items centred, in order: a **50×50** cover
at `radius-m 8`, and a `v_flex` gap 2 holding a title row and an artist line. The title row SHALL be
`h_flex` gap 3 holding the title at **14/600** in `text-on-dark` and, when a track is loaded, an
`ellipsis` glyph **16** in `text-on-dark-dim`. The artist line SHALL render at 12/normal in
`text-on-dark-dim` and SHALL truncate rather than widen the zone. Title and artists SHALL come from
a `ymapi::TrackSummary` held by the player's ViewModel; no literal placeholder string SHALL stand in
for track metadata. The like control SHALL NOT be rendered in this zone.

Everything else in this requirement is unchanged: the cover's artwork behaviour, its placeholder
fills, the size requested for it, and the fact that the view constructs no URL and fetches nothing.

#### Scenario: A loaded track is described

- **WHEN** a track summary is loaded into the player
- **THEN** the title renders at 14/600 in `text-on-dark` and the artists at 12/normal in
  `text-on-dark-dim`, with gap 2 between them
- **AND** the cover and the metadata are 8 apart, which is the design's number and not `space-s 10`
- **AND** both values come from the loaded `TrackSummary`, not from a hard-coded string
- **AND** the literal strings `"Title"` and `"Artist"` appear nowhere in the player view

#### Scenario: The cover square draws the track's artwork

- **WHEN** a track carrying a `cover_uri` is loaded
- **THEN** a 50×50 square at `radius-m` renders to the left of the metadata, holding that artwork
  cropped to fill it and clipped to its radius
- **AND** the requested size is large enough for 50 px at 2× density
- **AND** the player view constructs no URL and fetches nothing itself

#### Scenario: The cover square while loading, failed or absent

- **WHEN** a track is loaded whose cover has not arrived, whose fetch or decode failed, or which
  carries no `cover_uri`
- **THEN** the 50×50 square renders filled `#D8D4CC`
- **AND** the fill is the bar's own literal rather than the themed `cover-placeholder` token,
  because this square sits on a bar that is dark in both themes
- **AND** no spinner, progress indicator or animation is shown

#### Scenario: The bar's background is unaffected

- **WHEN** a cover is drawn in the square
- **THEN** the bar's own fill is unchanged
- **AND** no colour is derived from the artwork

#### Scenario: Long metadata truncates instead of overflowing

- **WHEN** a title or artist string is wider than the 325 px NowPlaying zone allows
- **THEN** the text block truncates within the zone rather than pushing the Transport zone
- **AND** the zone's width stays 325
- **AND** the `ellipsis` glyph beside the title keeps its place and its 16 px size

#### Scenario: The like control has left this zone

- **WHEN** any state of the bar renders
- **THEN** no heart is drawn inside NowPlaying, liked or not
- **AND** the only like control on the bar is the transport's

### Requirement: Transport controls are present and interactive in every state

The Transport zone SHALL centre one row of controls, `h_flex` gap 6, items centred, in this order:
**dislike** (`heart-off` 19, `text-on-dark-dim`), **shuffle** (`shuffle` 18, `text-on-dark-dim`),
**previous** (`skip-back` 20, `text-on-dark`), **play/pause** (a **44×44** `accent` circle carrying
a **19 px** glyph in the pinned `#1A1A1A`), **next** (`skip-forward` 20, `text-on-dark`),
**repeat** (`repeat` 18, `text-on-dark-dim`, `text-on-dark` in an active mode) and **like**
(`heart` 18 in `text-on-dark-dim`, `heart-filled` in `like-active` when liked). Every control except
the play button SHALL be centred inside its own **32×32** hit frame. Previous, play/pause, next and
repeat SHALL remain interactive regardless of session state, track availability or a playback fault.

#### Scenario: The play glyph reflects transport state

- **WHEN** the transport is playing
- **THEN** the button's glyph is `pause`
- **WHEN** the transport is paused
- **THEN** the button's glyph is `play`
- **AND** in both cases the glyph is 19 px on a 44 px `accent` circle

#### Scenario: Every glyph is centred in a 32 px target

- **WHEN** the transport row renders
- **THEN** each of dislike, shuffle, previous, next, repeat and like is a 32×32 frame with its
  glyph centred in it
- **AND** the row's gap is 6, so the frames are what separates the glyphs rather than the gap alone

#### Scenario: Repeat moved here from the Output cluster

- **WHEN** the user activates the `repeat` control
- **THEN** the repeat mode advances to the next mode and returns to the first after the last
- **AND** the inactive mode renders the glyph in `text-on-dark-dim` and an active mode renders it in
  `text-on-dark`
- **AND** no `repeat` glyph is drawn in the Output zone

#### Scenario: The like control acts, from the transport

- **WHEN** a track is loaded and the session is `Authenticated` and the liked set is loaded
- **THEN** a heart glyph at 18 renders as the last control of the transport row — `heart` in
  `text-on-dark-dim` when the track is not liked, `heart-filled` in `like-active` when it is
- **AND** it carries a click handler, a pointer cursor and a hover affordance
- **AND** activating it invokes the `track-likes` toggle command for the loaded track's id
- **AND** the state it renders comes from the liked-track state, not from a flag the player keeps
  for itself

#### Scenario: Like and dislike are absent under the same condition

- **WHEN** no track is loaded, or the session is `Anonymous`, or the liked set is not loaded
- **THEN** neither the like control nor the dislike control is rendered
- **AND** the absence is a removal, not an inert or dimmed glyph, and nothing is drawn in their
  place
- **AND** because the two sit at opposite ends of the row, the play button stays centred in the
  Transport zone whether they are present or absent

#### Scenario: Every glyph paints its designed tint at rest

- **WHEN** any glyph on the bar renders with no pointer over it
- **THEN** it paints its named colour at full opacity, so a wired control and an inert one beside it
  render the same tint
- **AND** a resting opacity ramp SHALL NOT be applied to a control; the hover affordance is the only
  thing that moves a glyph off its designed tint

#### Scenario: A guest can still use the transport

- **WHEN** the session is anonymous
- **THEN** previous, play/pause, next, shuffle and repeat all still render and respond
- **AND** none of them is disabled, dimmed as unavailable, or replaced by a sign-in prompt

#### Scenario: An unavailable track does not remove the transport

- **WHEN** the loaded track's playback limit is `Unavailable`
- **THEN** the transport controls still render and still respond to clicks
- **AND** nothing is rendered in the bar to explain the limit

### Requirement: The empty state describes itself without reading as a failure

When no track is loaded, the player SHALL render the designed empty state: the title reads
`"Ничего не играет"` in `text-on-dark-dim`, the artist line reads
`"Выберите трек или включите волну"`, the cover square is filled `#FFFFFF14`, the `ellipsis` glyph,
the like control and the dislike control are all absent, the play glyph is `play`, and the progress
fill has zero width while the 3 px track still renders.

#### Scenario: No track is loaded

- **WHEN** the player has no current track
- **THEN** the title reads `"Ничего не играет"` and is tinted `text-on-dark-dim` rather than
  `text-on-dark`
- **AND** the artist line reads `"Выберите трек или включите волну"`
- **AND** the cover square is filled `#FFFFFF14`
- **AND** neither the `ellipsis` glyph, the like control nor the dislike control is rendered

#### Scenario: The empty state's progress

- **WHEN** the player has no current track
- **THEN** the progress fill has zero width while the 3 px track still renders
- **AND** the play button's glyph is `play`
- **AND** no time label is rendered, in this state or any other

#### Scenario: The empty state is not an error state

- **WHEN** the empty state renders
- **THEN** it is not worded as a failure, an error or a missing-content warning
- **AND** it names what the user can do next

#### Scenario: A missing control is never explained

- **WHEN** the like control, the dislike control or the `ellipsis` is absent, whether because no
  track is loaded or because the session is anonymous
- **THEN** nothing is rendered in its place — no message, no dimmed glyph and no sign-in prompt
  anywhere in the bar
- **AND** the route into sign-in that the anonymous session already offers elsewhere is the only one

### Requirement: The progress row reports position without implying playback

The progress row SHALL be the bar's second row: full inner width, `h 12`, items centred, holding a
single **3 px** track at radius 2 filled `#FFFFFF2E` carrying an `accent` fill sized by the position
fraction. The row SHALL NOT render an elapsed label, a total label or any other text. The elapsed
position SHALL be observable state owned by the player's ViewModel and SHALL change only when an
explicit command changes it. This change SHALL NOT decode audio, open an audio device, or fetch a
stream, and the progress row SHALL NOT be presented as evidence that audio is produced.

#### Scenario: The row is full-bleed and label-less

- **WHEN** the progress row renders in any state
- **THEN** the track spans the whole width between the bar's 12 px paddings
- **AND** no `m:ss` text is rendered beside it at either end
- **AND** the `m:ss` formatter itself is unchanged and still available to other surfaces

#### Scenario: Position is state, not a clock

- **WHEN** the transport is toggled to playing
- **THEN** no timer, ticker or spawned loop begins advancing the elapsed position
- **AND** the progress fill width does not change as a result of the toggle alone

#### Scenario: No audio pipeline is introduced

- **WHEN** any control on the player bar is activated
- **THEN** no audio decoder is constructed, no audio output device is opened and no stream URL is
  requested
- **AND** the absence of sound is not reported to the user as an error

#### Scenario: The fill is rendered from real durations

- **WHEN** a track with a known duration is loaded and the position is set by command
- **THEN** the `accent` fill occupies the position's fraction of the track's width
- **AND** that fraction is derived from the position and `TrackSummary::duration`, not from a
  rendered label

#### Scenario: Unknown duration falls back to the designed zero

- **WHEN** the loaded track's duration is unknown
- **THEN** the progress fill has zero width
- **AND** no placeholder glyph or undesigned copy is substituted

### Requirement: Seeking is bounded by what the playback limit permits

Clicking the progress track SHALL move the elapsed position to the clicked point, clamped to the
range the current `PlaybackLimit` permits. For a `Preview` limit that range SHALL be the preview
window the response reported, not the track's full duration. The track's rendered width SHALL
continue to represent the full duration, and the clicked point SHALL be mapped from the track's own
painted bounds, which now span the bar's full inner width.

#### Scenario: Seeking an unrestricted track

- **WHEN** the loaded track's limit is `Full` and the user clicks at a fraction of the track
- **THEN** the elapsed position becomes that fraction of the track's duration
- **AND** the fill width updates to the new position

#### Scenario: Seeking past a preview window

- **WHEN** the loaded track's limit is `Preview` and the user clicks beyond the preview window
- **THEN** the elapsed position is clamped to the end of the preview window
- **AND** the preview window's length is read from the limit rather than assumed
- **AND** the track's rendered width still represents the full duration
- **AND** the clamp is not reported to the user as an error, and no notice is rendered about it

#### Scenario: An unavailable track is not seekable

- **WHEN** the loaded track's limit is `Unavailable` and the user clicks the progress track
- **THEN** the elapsed position does not change
- **AND** the transport controls remain interactive

### Requirement: The Output cluster owns lyrics, the queue, sound settings and volume

The Output zone SHALL render, right-aligned, `h_flex` gap 11, items centred, in order: `mic-vocal`
18, `list-music` 18, `sliders-horizontal` 18 — all three in `text-on-dark-dim` — `volume-2` **19**
in `text-on-dark`, and a **60×4** volume track at radius 2 filled `#FFFFFF33` carrying a
`text-on-dark` fill. The cluster SHALL render in every session state and SHALL never be replaced by
anything. Volume level and queue visibility SHALL be observable state on the player's ViewModel,
each mutated only through a named command that notifies. `repeat` SHALL NOT be drawn here.

#### Scenario: The cluster is always present

- **WHEN** the bar renders, in any session state, under any playback limit, and whether or not
  playback has faulted
- **THEN** all five occupants of the Output zone render
- **AND** no pill, notice or other element takes the zone's place

#### Scenario: Volume is set by click and by drag

- **WHEN** the user presses on the 60×4 volume track and drags along it
- **THEN** the volume level follows the pointer within the track's bounds
- **AND** the `text-on-dark` fill width tracks the level
- **AND** releasing the pointer outside the track ends the drag rather than leaving it stuck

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

## ADDED Requirements

### Requirement: The bar names actions it does not yet perform

The bar SHALL render the lyrics (`mic-vocal`), sound-settings (`sliders-horizontal`), dislike
(`heart-off`) and shuffle (`shuffle`) glyphs the design draws, at the design's sizes and tints, with
**no behaviour of their own in this change**. Lyrics and sound settings SHALL carry no click
handler, no element id, no pointer cursor, no hover affordance and no tooltip, and SHALL NOT be
rendered in a disabled style: they are the design's glyph at the design's tint and nothing else.
Dislike and shuffle SHALL be rendered the same way here and SHALL be wired by the changes that own
their behaviour, each by adding a handler to one existing call site without altering any geometry
this specification fixes.

#### Scenario: An inert glyph is pressed

- **WHEN** the user clicks the `mic-vocal` or `sliders-horizontal` glyph
- **THEN** nothing happens: no state changes, no request is issued, no surface opens and nothing is
  said to the user
- **AND** no error, warning or "coming soon" message is produced

#### Scenario: An inert glyph is hovered

- **WHEN** the pointer rests over `mic-vocal` or `sliders-horizontal`
- **THEN** the cursor does not become a pointer
- **AND** the glyph does not brighten, dim, scale or gain a background
- **AND** no tooltip appears

#### Scenario: An inert glyph is not a disabled control

- **WHEN** the inert glyphs render
- **THEN** they are drawn at `text-on-dark-dim`, the same tint the cluster's other secondary glyphs
  use
- **AND** they are not greyed further, struck through, or otherwise styled as unavailable

#### Scenario: Dislike and shuffle are drawn but silent here

- **WHEN** the user clicks the dislike or the shuffle glyph while only this change has landed
- **THEN** no request is issued and no state changes
- **AND** the glyphs are nonetheless present, at 19 and 18 px in `text-on-dark-dim`, inside their
  32×32 frames

### Requirement: A track's own actions are reachable from the bar

When a track is loaded, an `ellipsis` glyph **16** in `text-on-dark-dim` SHALL render beside the
title and SHALL open the same track context menu the app's track rows offer, for the loaded track.
The menu SHALL be the app's one menu implementation — the same items, the same order, the same
one-open-at-a-time, focus, Escape and outside-press behaviour — and SHALL open **upwards** from the
trigger, because the bar sits at the bottom of the window. With no track loaded, no `ellipsis` SHALL
be rendered.

#### Scenario: The menu opens for the loaded track

- **WHEN** the user activates the `ellipsis` beside the title
- **THEN** a context menu opens carrying the actions the app offers for that track, in the order it
  offers them everywhere else
- **AND** every item acts on the loaded track's id, not on any other track
- **AND** activating an item closes the menu

#### Scenario: The menu opens above the bar

- **WHEN** the menu opens
- **THEN** it hangs upwards from its trigger so that it is fully on screen
- **AND** it paints over the surfaces beneath it by paint order, with no z-index

#### Scenario: The menu closes the way every other menu does

- **WHEN** the user presses Escape, or presses outside the open menu
- **THEN** the menu closes and focus returns where it was
- **AND** a press on the `ellipsis` itself while the menu is open closes it rather than reopening it

#### Scenario: No track, no trigger

- **WHEN** the player has no current track
- **THEN** no `ellipsis` is rendered
- **AND** no empty menu can be opened from the bar

### Requirement: A playback fault is stated without moving the bar

When playback has faulted, the bar SHALL state the fault in the **artist line** — the fault's own
Russian message, at the artist line's 12/normal in `text-on-dark-dim`, truncating like any other
value in that line — and SHALL change nothing else: no zone is replaced, resized or removed, and
every control stays where it is and stays interactive. Which of the artists, the fault message or
the empty-state copy occupies that line SHALL be decided by one pure function, so the precedence is
checkable without rendering a window.

#### Scenario: A fault takes the artist line

- **WHEN** the stream will not resolve, the machine has no audio output, or playback stops for a
  reason that was not the end of the track
- **THEN** the artist line reads that fault's message instead of the track's artists
- **AND** the title, the cover, the transport, the Output cluster and the progress row are all
  exactly as they were

#### Scenario: The fault is not hidden and not dressed up

- **WHEN** a fault applies
- **THEN** the message says plainly that something did not work, because something did not
- **AND** it is not rendered as a pill, a badge or a prompt that takes another element's place

#### Scenario: The line's precedence is a pure decision

- **WHEN** a fault applies and a track is loaded
- **THEN** the fault's message wins over the artists
- **WHEN** no fault applies and a track is loaded
- **THEN** the artists are shown
- **WHEN** no fault applies and no track is loaded
- **THEN** the empty state's copy is shown
- **AND** the same function answers all three, in an ordinary test with no window

#### Scenario: The fault clears

- **WHEN** the fault clears
- **THEN** the artist line returns to the loaded track's artists
- **AND** nothing else in the bar had to move for either transition

## REMOVED Requirements

### Requirement: A playback notice replaces the Output cluster

**Reason**: The surface this requirement governs no longer exists. The redesign's guest board is
pixel-identical to its playing board — no pill, no replacement — and the user decision recorded in
this change's brief is to follow it: the Output cluster now renders in every session state, so there
is nothing left for a notice to replace. The pill, its slot, the three-way precedence
(`output_slot`) and the sign-in route through the pill are removed with it.

**Migration**: The 30-second guest clamp is unaffected: it is `PlayerVm::seekable_to` over the limit
`SessionVm::record_playback_limit` stores, and neither is touched. Sign-in stays reachable through
the account menu, which was always the primary route. A playback *fault* — the other occupant of the
removed slot — is not lost: it is now stated in the artist line, specified by *A playback fault is
stated without moving the bar* above.

### Requirement: Playback notices are Russian and derived, never hard-coded or error-worded

**Reason**: These are the rules for producing notice copy, and no notice copy is produced any more.
With the pill gone, `SessionVm::playback_notice` had no caller and the `PlaybackNotice` type had no
reader, so the derivation, the seconds-noun inflection and the "no notice reads as a fault" scan are
removed together with the strings they guarded. Keeping a tested copy generator that nothing renders
would leave the next reader unable to tell live code from dead.

**Migration**: The Russian-plural helper stays for the surfaces that still count things; only the
seconds-noun caller is removed. The rule that failure copy must not be dressed up as a feature
survives where it still applies — `PlaybackFault`'s messages, which were never notices and were
always exempt from the notice scan, are unchanged.
