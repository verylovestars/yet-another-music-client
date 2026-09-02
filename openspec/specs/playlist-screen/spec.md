# playlist-screen Specification

## Purpose
TBD - created by archiving change playlist-screen. Update Purpose after archive.
## Requirements
### Requirement: A playlist or album opens as its own route, carrying which one it is

The app SHALL be able to show one playlist or album as a route of its own. That route SHALL carry
the identity of the entity it shows as part of the route value, so no second field, flag or side
channel can disagree with it about what is showing. The route SHALL NOT be a rail destination and
SHALL NOT appear in the rail's list. Navigating to the entity that is already showing SHALL change
nothing and SHALL schedule no repaint.

#### Scenario: Opening an entity

- **WHEN** a user activates a recently played card
- **THEN** the route becomes that entity's route, carrying its identity
- **AND** the screen renders in the content card in place of the previous route's view
- **AND** the rail gains no additional destination

#### Scenario: Opening a second entity from the first

- **WHEN** the route moves from one entity to another
- **THEN** the screen shows the second entity's own data
- **AND** the first entity's title, cover, metadata and tracks are not shown alongside or beneath it
- **AND** no state from the first entity survives into the second, including at the first frame

#### Scenario: Re-opening what is already showing

- **WHEN** the showing entity is navigated to again
- **THEN** the route does not change
- **AND** no repaint is scheduled and no request is issued

### Requirement: The screen returns to the route it was opened from

While a non-rail route is showing, the rail SHALL light the rail destination the user last came
from, and the screen SHALL offer a back control that returns to that same destination. Back SHALL
NOT be a hardcoded destination independent of where the user was.

#### Scenario: Opened from Home

- **WHEN** a playlist is opened from Home and the back control is activated
- **THEN** the route returns to Home
- **AND** while the playlist was showing, the Главное pill carried the showing rendering

#### Scenario: The rail agrees with back

- **WHEN** a playlist is showing
- **THEN** exactly one rail pill carries the showing rendering
- **AND** it is the destination the back control returns to

#### Scenario: Leaving by the rail instead

- **WHEN** the user activates a rail destination while a playlist is showing
- **THEN** that destination's route shows
- **AND** the playlist is not left underneath it and no back control remains

### Requirement: The screen renders the entity's own data in the designed layout

The screen SHALL render, from the service's answer: the entity's cover, a kicker naming what kind of
entity it is, its title, its description or its artists, a metadata line, a primary play action, its
like count, and its tracks in the order the service returned them. Values SHALL come from the
response rather than being invented, and a value the response omits SHALL be left out rather than
substituted with placeholder text.

#### Scenario: A playlist

- **WHEN** a playlist's detail response arrives
- **THEN** the kicker names it a playlist
- **AND** its description and its owner's name are shown as the response states them
- **AND** its metadata line states the track count and the total duration the response gives

#### Scenario: An album

- **WHEN** an album's detail response arrives
- **THEN** the kicker names it an album
- **AND** its artists are shown in place of an owner
- **AND** its metadata line states the track count the response gives

#### Scenario: A missing value

- **WHEN** the response omits a description, a cover or a duration
- **THEN** that element is omitted from the layout
- **AND** no placeholder text, designed copy or invented value is shown in its place
- **AND** the surrounding layout does not collapse or shift the remaining elements out of the design

#### Scenario: A track the reduction cannot read

- **WHEN** one track in the response cannot be reduced
- **THEN** that track is skipped
- **AND** every other track still renders
- **AND** the request is not reported as a failure

### Requirement: The like count is data, and no control promises what the app cannot do

The like count SHALL be rendered as the service reports it. It SHALL NOT be clickable, SHALL NOT
show a pointer cursor and SHALL NOT respond to hover, because no like or unlike endpoint for a
playlist or album is wrapped. A control whose action does not exist SHALL NOT be drawn merely because
the design draws it.

#### Scenario: The like pill

- **WHEN** the screen renders
- **THEN** the entity's like count is shown
- **AND** pointing at it produces no pointer cursor and no hover response
- **AND** activating it changes nothing

#### Scenario: An action with no implementation

- **WHEN** the design draws a control this change implements no behaviour for
- **THEN** that control is omitted rather than drawn inert
- **AND** nothing on the screen advertises an action the app will not perform

### Requirement: Playing the screen plays the whole entity in order

Activating the primary play action SHALL hand every track the screen holds to the player as one
ordered queue, starting at the first. Activating a track row SHALL start the same queue at that
row's position, so the rest of the entity follows it. Neither SHALL result in a queue of one.

#### Scenario: The primary action

- **WHEN** the play action is activated
- **THEN** the player's queue becomes every track on the screen, in the shown order
- **AND** playback starts at the first track
- **AND** the transport advances to the second track when the first ends

#### Scenario: A row is activated

- **WHEN** a track row is activated
- **THEN** the queue becomes the same ordered list
- **AND** playback starts at that row's position
- **AND** the tracks after it remain queued behind it

#### Scenario: Filtering does not change what plays

- **WHEN** the in-screen filter is narrowing the visible rows and a visible row is activated
- **THEN** the queue is still the entity's full ordered track list
- **AND** playback starts at that track's position within the entity

### Requirement: The track list is windowed and its filter is local

The track list SHALL be windowed rather than laid out in full, because its length is decided by a
service response. The screen SHALL contain exactly one scrolling surface. The in-screen filter SHALL
match against the tracks already held, case-insensitively, over the title and the artists, and SHALL
issue no request.

#### Scenario: A long playlist

- **WHEN** an entity with hundreds of tracks is shown
- **THEN** only the rows near the viewport are built
- **AND** the screen scrolls in one surface, not two nested ones

#### Scenario: Filtering

- **WHEN** the user types into the filter
- **THEN** the visible rows narrow to those whose title or artists contain the text, ignoring case
- **AND** no request is issued
- **AND** clearing the filter restores every row

#### Scenario: A filter that matches nothing

- **WHEN** the filter matches no track
- **THEN** the screen says so
- **AND** it is not rendered as a failure and offers no retry

### Requirement: The screen is reachable without an account and fails without dead-ending

The detail request SHALL be issued whether or not a session is bound, because it succeeds without a
token; no account-bound request SHALL be issued by this screen. A failure SHALL be a state, never a
panic: the screen SHALL stay laid out and navigable, SHALL say what failed, and SHALL offer a retry.
The back control SHALL remain usable in every state, including while loading and after a failure.

#### Scenario: Anonymous

- **WHEN** an anonymous session opens an entity
- **THEN** the request is issued and the entity renders
- **AND** no sign-in wall is shown and no account-bound request is made

#### Scenario: In flight

- **WHEN** the detail request has not returned
- **THEN** the pending state is readable from the ViewModel and rendered
- **AND** the header, the back control and the rail stay usable
- **AND** the pending form is distinguishable from an empty result and from a failure

#### Scenario: Failed

- **WHEN** the detail request fails
- **THEN** the failure is recorded as a state
- **AND** the screen says the entity could not be loaded and offers a retry
- **AND** activating the retry that fails again returns to the failed state rather than accumulating
  notices
- **AND** the back control still returns to where the user came from

### Requirement: The hero offers the actions the screen can perform

The hero SHALL draw a 34 px circular «⋯» control beside its play-all, filled with `bg-sunken` and
carrying the `ellipsis` glyph in `text-secondary`. On hover, and while its menu is open, the fill
SHALL be `surface-raise`; while its menu is open the glyph SHALL be `text-primary`.

Its menu SHALL be `ui::ContextMenu`, anchored by its top-right corner below the control, and SHALL
offer «Слушать далее», «Перемешать» and «Поделиться». It SHALL NOT offer «Скачать», «Добавить в
плейлист» or «Не рекомендовать», which nothing backs, and SHALL NOT offer a library action: the
entity's detail never states whether this account likes it, and the screen SHALL NOT draw a like
state it does not know.

«Поделиться» SHALL put the entity's public address on the clipboard and SHALL say so beside the
hero's controls. The hero's height is declared rather than measured, so the message SHALL NOT be
placed where it would change that height.

#### Scenario: Opening the hero's menu

- **WHEN** the hero's «⋯» is activated
- **THEN** the popup is painted below the control and does not cover it
- **AND** it offers exactly «Слушать далее», «Перемешать» and «Поделиться»

#### Scenario: Closing it again

- **WHEN** a press lands outside the open popup, or Escape is pressed
- **THEN** the menu closes
- **AND** a press on the «⋯» itself leaves it closed rather than reopening it

#### Scenario: Sharing the entity

- **WHEN** «Поделиться» is activated
- **THEN** the entity's public address is on the clipboard
- **AND** the hero says the link was copied
- **AND** the hero's height is unchanged

#### Scenario: Queueing the entity next

- **WHEN** «Слушать далее» is activated while something is playing
- **THEN** the entity's whole ordered track list is queued after the current track
- **AND** nothing starts playing

#### Scenario: Queueing the entity next with nothing playing

- **WHEN** «Слушать далее» is activated while the queue is empty
- **THEN** the entity becomes the queue and starts, because there is no current entry for it to be
  next after
- **AND** the action does not silently do nothing

