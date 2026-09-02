## ADDED Requirements

### Requirement: The progress row expands under the pointer for precise seeking

While the pointer is inside the progress row, the bar SHALL render the designed seek-hover state:
the whole 12 px row SHALL be the hit area, the track SHALL grow from 3 px to 8 px filled
`#FFFFFF52`, the `accent` fill SHALL grow with it, and an 8 px `accent` thumb ringed 2 px in
`bg-player` SHALL sit centred on the fill's end. Two 50×20 popups at `radius-s` SHALL render 1 px
above the track, each carrying the shadow the board draws — offset `(0, 2)`, blur 6, colour
`#00000052` — and text at 11/700 pinned `#1A1A1A`: a **Current Time** popup filled `accent`, naming
the time at the pointer's x, horizontally centred on the pointer and clamped so it never leaves the
track's ends; and an **End Time** popup filled `text-on-dark`, naming the track's total duration,
right-aligned to the track's right end. When the pointer leaves the row the 3 px track SHALL return
and every element the hover added SHALL be gone.

The hovered pointer position SHALL be state of the player *view*, not of the player's ViewModel:
no command, field or notification about a hover SHALL exist on the ViewModel, and hovering SHALL
mutate no playback state. Seeking SHALL remain a click that calls the existing seek command,
clamped exactly as before. The mapping from a pointer x to a time and to a popup's left edge,
including both clamps, SHALL be a pure function that a unit test can call with no window.

#### Scenario: The row thickens under the pointer

- **WHEN** the pointer enters the progress row anywhere in its 12 px height, including outside the
  3 px track
- **THEN** the track renders 8 px tall filled `#FFFFFF52` with the elapsed fill also 8 px tall in
  `accent`
- **AND** the fill still occupies the current position's fraction of the track's width, unchanged
  by the hover
- **AND** a thumb renders centred on the fill's end: an 8 px `accent` circle inside a 2 px
  `bg-player` ring
- **AND** neither the bar's height nor the progress row's height changes

#### Scenario: The current-time popup follows the pointer

- **WHEN** the pointer moves along the hovered row
- **THEN** a 50×20 popup at `radius-s` filled `accent` renders just above the track, carrying the
  designed shadow and text at 11/700 in `#1A1A1A`
- **AND** its text is the time at the pointer's x, formatted `m:ss`
- **AND** the popup is horizontally centred on the pointer
- **AND** the time it names is the same time a click at that x would ask the seek command for

#### Scenario: The popup stays inside the bar at either end

- **WHEN** the pointer is within half the popup's width of the track's left or right end
- **THEN** the popup stops at that end of the track rather than extending past it
- **AND** it is not clipped, and it does not widen or narrow

#### Scenario: The end-time popup names the whole track

- **WHEN** the seek-hover state is showing
- **THEN** a second 50×20 popup at `radius-s`, filled `text-on-dark` and otherwise identical in
  radius, shadow and type, renders at the same height
- **AND** its right edge is the track's right end
- **AND** its text is the loaded track's total duration, formatted `m:ss`, unaffected by where the
  pointer is
- **AND** where the two popups overlap, the pointer's own time is the one painted on top

#### Scenario: Leaving the row restores the resting state

- **WHEN** the pointer leaves the progress row
- **THEN** the track renders 3 px tall again
- **AND** the thumb and both popups are gone — removed, not hidden behind an opacity or a colour
- **AND** the position, the fill's fraction and the playback state are exactly what they were
  before the pointer arrived

#### Scenario: Leaving the window clears the hover too

- **WHEN** the pointer leaves the window itself while the seek-hover state is showing — the common
  path, because the progress row sits at the bar's bottom edge
- **THEN** the row returns to its resting state and both popups are gone, exactly as if the pointer
  had left the row inside the window
- **AND** this SHALL NOT depend on a pointer-move event, because leaving the window produces none

#### Scenario: Hovering mutates nothing

- **WHEN** the pointer enters, moves along and leaves the row without a click
- **THEN** no seek is performed and the elapsed position does not change
- **AND** the player's ViewModel holds no hover state and receives no hover command
- **AND** no request is issued and no audio call is made

#### Scenario: A click still seeks exactly as before

- **WHEN** the user presses the primary button anywhere in the hovered row
- **THEN** the seek command is called with the same time the current-time popup was naming
- **AND** the resulting position is clamped by the playback limit exactly as it is without the
  hover state
- **AND** the hover state remains showing while the pointer is still on the row

#### Scenario: The popup names the pointed time even where the seek will be clamped

- **WHEN** the loaded track's limit is `Preview` and the pointer is past the preview window
- **THEN** the current-time popup names the time under the pointer, not the end of the preview
  window
- **AND** clicking there still moves the position only to the end of the preview window
- **AND** the difference is not reported as an error

#### Scenario: No duration means no times to name

- **WHEN** the pointer enters the row while no track is loaded or the loaded track's duration is
  unknown
- **THEN** neither popup renders
- **AND** the row's hover treatment still renders, because the affordance describes the control
- **AND** a click changes nothing

#### Scenario: The popups need no stacking context

- **WHEN** either popup renders
- **THEN** it paints above the bar's main row by being a later, absolutely positioned child of the
  bar's root
- **AND** no z-index and no sticky positioning is used, because the framework provides neither
- **AND** its vertical position is measured from the bar's own fixed-height frame, so it sits just
  above the track in a window of any height
- **AND** neither popup intercepts the pointer: both are inert paint, carrying no id, no occlusion
  and no handler, so the hover that produced them survives the pointer passing under them

#### Scenario: The pointer-to-time mapping is unit-testable

- **WHEN** the pure mapping is called with a track's bounds, the bar's bounds, a pointer x and a
  duration
- **THEN** it returns the time at that x and the popup's left edge, both already clamped
- **AND** an x before the track's left end yields the start and an x past its right end yields the
  duration
- **AND** it runs under an ordinary `cargo test` with no window, no `App` and no rendered frame
