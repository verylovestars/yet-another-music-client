## ADDED Requirements

### Requirement: The disliked-track set is one piece of observable state fetched once

The account's disliked track ids SHALL be held as observable state on the same long-lived ViewModel
that holds the liked ids and is reachable as a global, carrying both the service's order and a
membership lookup, in a state type that is not named for either opinion. That state SHALL be
populated by exactly one request per session — read the account first so the uid the endpoint is
addressed by is known, then fetch the disliked track ids — and every surface that needs to know
whether a track is disliked SHALL read that state rather than issue its own request.

The two sets SHALL be guarded independently: each answers its own "already loaded or already
loading" question and each records its own failure, so a failed dislike fetch cannot present as an
empty dislike set and cannot disturb the liked set. They SHALL be loaded and cleared by the same two
commands, so no second session subscription is registered.

#### Scenario: One fetch serves every surface

- **WHEN** the session becomes `Authenticated` and the user then opens Collection, opens a track
  menu, and plays a track
- **THEN** the disliked track ids were requested exactly once
- **AND** the player bar's dislike control and the track menu both answered "is this disliked" from
  that one state

#### Scenario: The two sets do not gate each other

- **WHEN** the disliked-id request fails and the liked-id request succeeds
- **THEN** the disliked state is recorded as failed and the liked state is loaded
- **AND** every like control renders from the loaded liked set
- **AND** the failure is a state, not an unwrap and not an empty set

#### Scenario: A second ask while one is in flight issues no second request

- **WHEN** two surfaces ask for the sets in the same frame while the first fetch has not answered
- **THEN** one request was issued for the liked ids and one for the disliked ids
- **AND** the in-flight state, not a separate flag, is what made that true

#### Scenario: The set clears when the account goes away

- **WHEN** the session returns to `Anonymous`
- **THEN** the disliked-track state returns to its unloaded form and its in-flight work is cancelled
- **AND** no id from the previous account is readable from it
- **AND** it populates again without a restart when a session becomes `Authenticated`

#### Scenario: The set answers membership without scanning

- **WHEN** a surface asks whether one id is disliked
- **THEN** the answer comes from the membership lookup, not from scanning the order
- **AND** the order and the lookup describe the same fetch, so they cannot disagree

### Requirement: Both directions of the dislike go through wrapped endpoints

Adding a dislike SHALL go through a wrapper over the `add_disliked_tracks` method the vendored
`yandex-music` 0.7.0 crate exposes, removing one SHALL go through a wrapper over
`remove_disliked_tracks`, and reading the set SHALL go through a wrapper over
`get_disliked_tracks`. All three SHALL be refused before reaching the network when the session is
not account-bound, and refused again when the client is account-bound but has not read account
status, because these endpoints are addressed by a uid only account status supplies. No request in
this capability SHALL be issued against an endpoint the crate does not expose, and no endpoint SHALL
be invented.

#### Scenario: Disliking a track calls the addition wrapper

- **WHEN** the user records a dislike
- **THEN** a wrapper over the crate's disliked-track addition endpoint is called for that track id
- **AND** the account is read first so the uid the endpoint is addressed by is known
- **AND** the revision the service returns is discarded, because nothing in this app tracks library
  revisions

#### Scenario: Un-disliking a track calls the removal wrapper

- **WHEN** the user removes a dislike
- **THEN** a wrapper over the crate's disliked-track removal endpoint is called for that track id

#### Scenario: The removal address is the vendor's, asymmetric as it is

- **WHEN** the dislike addresses are asserted
- **THEN** the addition is `users/{uid}/dislikes/tracks/add-multiple`
- **AND** the removal is `users/{uid}/dislikes/tracks/remove`, without the `-multiple` suffix every
  sibling endpoint in this family carries
- **AND** both are read from the vendored endpoint types rather than from a constant this workspace
  spells for itself, so a crate update that changed either address fails the assertion

#### Scenario: A mutation without an account never reaches the network

- **WHEN** either mutation is called while the client is anonymous, or while it is authenticated but
  has not yet read account status
- **THEN** it returns the account-required error
- **AND** no HTTP request is issued

### Requirement: A dislike toggle applies immediately per track id and reverts only itself on refusal

Activating a dislike control SHALL flip that track id's membership in the disliked-track state and
request a redraw before any request is awaited, so the glyph answers the click in the same frame.
The request SHALL be tracked per track id, latest-wins, so a repeated activation cannot leave the
state inverted. A refusal SHALL revert that one id — at its original position in the order when the
refusal was a removal — and SHALL leave every other id untouched. The command SHALL be a named
method on the ViewModel; a view SHALL NOT write the set and SHALL NOT await the request.

A command that would change nothing SHALL be a no-op that issues no request: disliking a track that
is already disliked, or un-disliking one that is not.

#### Scenario: The glyph answers before the network does

- **WHEN** the user activates a dislike control on a track that is not disliked
- **THEN** the id is in the disliked set and the control renders its disliked form before the
  request completes
- **AND** the mutation and the redraw request happen in the same command, before the first await

#### Scenario: A refused dislike reverts one id

- **WHEN** the addition request is refused
- **THEN** that id leaves the disliked set again and the control returns to its resting form
- **AND** no other id's membership changed
- **AND** no undo affordance and no new notice surface is offered, because the reverted glyph is the
  report

#### Scenario: A refused un-dislike restores the id in place

- **WHEN** the removal request is refused
- **THEN** the id returns to the disliked set at the position it held in the order

#### Scenario: Repeated activation is latest-wins

- **WHEN** the user activates the same dislike control twice faster than a request completes
- **THEN** the earlier request's task is cancelled rather than allowed to apply
- **AND** the state matches the last activation, not the last response to arrive

#### Scenario: A no-change command asks for nothing

- **WHEN** a dislike is recorded for a track that is already disliked
- **THEN** the state is unchanged, no request is issued and no event is emitted

#### Scenario: The set is written only by its own commands

- **WHEN** the disliked state changes for any reason
- **THEN** the change was made by a named command on the owning ViewModel, which notified in the
  same method
- **AND** no view assigned to the state and no view awaited a mutation

### Requirement: A like and a dislike are mutually exclusive and one command applies both halves

The service removes a like when a track is disliked and removes a dislike when a track is liked, so
this app SHALL model the pair as one exclusive opinion: no track SHALL be in both sets at any point
a frame can be drawn. Recording a dislike SHALL remove the id from the liked set in the same command,
before the same single redraw request and before the first await; recording a like SHALL remove the
id from the disliked set in the same way.

The like half of a dislike SHALL be announced with the same "this id stopped being liked" event the
liked set already emits, so surfaces that already react to a track ceasing to be liked need no
second subscription and no new event type. A refusal SHALL revert **both** halves together — the id
leaves the set it was added to and returns to the set it was taken from, at the index it held — and
SHALL announce the like half with the same refusal event those surfaces already consume, carrying
which command the refusal came out of so a surface that reports a failed un-like to the user does
not report one for a dislike. Both the optimistic change and the revert SHALL take the id out of the
set it is leaving **before** they put it into the set it is joining, so the two sets do not overlap
even between the statements of one command.

#### Scenario: Disliking a liked track drops the like

- **WHEN** the user dislikes a track that is currently liked
- **THEN** the id is in the disliked set and out of the liked set in the same frame
- **AND** both changes were made by one command, which notified once
- **AND** the "no longer liked" event was emitted for that id

#### Scenario: The two hearts never both light up

- **WHEN** any surface renders a like control and a dislike control for the same track id
- **THEN** at most one of them is in its active form
- **AND** that is true of every frame, because no command leaves the two sets overlapping between
  awaits

#### Scenario: Liking a disliked track drops the dislike

- **WHEN** the user likes a track that is currently disliked
- **THEN** the id is in the liked set and out of the disliked set in the same frame
- **AND** no separate dislike request is left in flight after the like's

#### Scenario: A refused dislike restores the like it dropped

- **WHEN** the dislike request for a track that was liked is refused
- **THEN** the id leaves the disliked set and returns to the liked set at the index it held
- **AND** the "the un-like was refused" event was emitted for that id, so a surface that removed a
  row on the optimistic change puts it back
- **AND** that event carries which command it came out of, so the surface puts the row back without
  reporting a failed un-like the user never asked for
- **AND** no notice is raised on any surface, because the reverted glyph is the report
- **AND** no other id in either set changed

#### Scenario: A surface that lists liked tracks follows the dislike

- **WHEN** a screen listing the account's liked tracks is open and one of its rows is disliked from
  another surface
- **THEN** that row leaves the list through the same event and the same handler an un-like uses
- **AND** a refusal puts it back at its own position

### Requirement: The dislike control is offered only where a real track and an account are both present

A dislike control SHALL be rendered only when the surface holds a service track id, the session is
`Authenticated`, and the disliked set has loaded. It SHALL be offered in exactly two places: the
player bar's transport, for the loaded track, and the `Не нравится` item of a `TrackRow`'s context
menu. It SHALL NOT be added to a `TrackRow`'s own controls, to an entity card, or to the queue
panel, because the design draws one dislike control and it is in the transport.

When the session is `Anonymous`, when no track is loaded, or when the disliked set is unloaded, still
loading or failed, the control SHALL be removed rather than disabled, dimmed or rendered inert — the
same rule the like control is held to, so the two controls appear and disappear together.

#### Scenario: The transport offers the toggle

- **WHEN** a track is loaded for an authenticated session whose disliked set has loaded
- **THEN** the transport's dislike control reflects that track's membership in the disliked set
- **AND** activating it toggles that track's dislike

#### Scenario: An anonymous session sees no dislike control

- **WHEN** the session is `Anonymous`
- **THEN** no dislike control is rendered in the transport and no `Не нравится` item is listed
- **AND** what remains is a removal, not a greyed-out or inert glyph
- **AND** no dislike request is issued from any surface

#### Scenario: A set that has not answered offers no control

- **WHEN** the session is `Authenticated` and the disliked set is unloaded, still loading or failed
- **THEN** the transport renders no dislike control
- **AND** no `Не нравится` item is listed in any track menu, even where the liked set has loaded and
  the menu's `Нравится` is offered — the two sets are guarded independently, so the item that writes
  the disliked set is offered on that set's own answer
- **AND** it appears without a restart once the set loads
- **AND** no click is accepted and silently discarded in the meantime

#### Scenario: The empty player offers nothing to dislike

- **WHEN** no track is loaded
- **THEN** the transport's dislike control is absent, exactly as the like control is
- **AND** its absence is not explained by any notice

#### Scenario: No other surface grows a dislike control

- **WHEN** a `TrackRow`, an entity card or the queue panel renders
- **THEN** it draws no dislike glyph of its own
- **AND** the only dislike a row offers is the named item in its context menu

### Requirement: Disliking the loaded track moves the transport on

Recording a dislike for the track the player currently holds SHALL advance the transport to the next
queue entry, because a control that agrees the user does not want to hear this track and then keeps
playing it contradicts itself. The advance SHALL use the same command the Next control uses, so
repeat's wrap and the end-of-queue stop are decided in one place; reaching the end of a
non-repeating queue therefore stops playback, which is not a failure and SHALL NOT be reported as
one.

The track the player *holds* is the **loaded** track, which is not always the entry the queue's
cursor stands on: a track can be shown in the bar without the queue moving. The advance SHALL
therefore be conditioned on the loaded track, and SHALL additionally require the queue to be
standing on that same id — a queue positioned elsewhere has nothing to advance past.

The advance SHALL be conditioned on the dislike having actually been **recorded**, not on the caller
having asked for one. The command that writes the disliked set records nothing when that set has not
loaded and nothing when the id is already disliked, and a transport that skips a track on the
strength of a dislike that was never written down takes the music away and leaves nothing behind to
show for it.

Recording a dislike for any other track id SHALL move nothing. Removing a dislike SHALL move
nothing. The decision SHALL be made by one command that both the transport's control and the menu's
item route through, so the two surfaces cannot disagree about it.

#### Scenario: The playing track is disliked

- **WHEN** the user dislikes the loaded track and the queue has an entry after it
- **THEN** that entry becomes the loaded track and playback continues
- **AND** the disliked id is in the disliked set and out of the liked set

#### Scenario: The last track of a queue is disliked

- **WHEN** the user dislikes the loaded track, it is the last entry and repeat is off
- **THEN** playback stops the way reaching the end of a queue stops it
- **AND** no fault or notice is raised

#### Scenario: Repeat decides the wrap, not the dislike

- **WHEN** the user dislikes the last entry of a queue while repeat is set to repeat the whole queue
- **THEN** the transport wraps to the first entry, because the advance went through the same command
  the Next control uses

#### Scenario: Disliking a track that is not playing moves nothing

- **WHEN** the user activates `Не нравится` in the menu of a row that is not the loaded track
- **THEN** the dislike is recorded
- **AND** the loaded track, the queue position and the play state are unchanged

#### Scenario: A dislike that was not recorded moves nothing

- **WHEN** the user activates `Не нравится` for the loaded track while the disliked set has not
  loaded, or activates it for a loaded track that is already disliked
- **THEN** nothing is written to the disliked set and no request is issued
- **AND** the loaded track, the queue position and the play state are unchanged

#### Scenario: The bar holds a track the queue is not standing on

- **WHEN** a track is shown in the player without the queue moving, and a dislike is recorded for
  the id the queue's cursor still stands on
- **THEN** the dislike is recorded
- **AND** the loaded track and the play state are unchanged, because the disliked id is not the one
  the player holds

#### Scenario: Removing a dislike moves nothing

- **WHEN** the user activates an already-disliked control for the loaded track
- **THEN** the id leaves the disliked set
- **AND** the transport does not advance
