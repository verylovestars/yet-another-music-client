# track-likes Specification

## Purpose
TBD - created by archiving change add-track-like-button. Update Purpose after archive.
## Requirements
### Requirement: The liked-track set is one piece of observable state fetched once

The account's liked track ids SHALL be held as observable state on a single long-lived ViewModel reachable as a global, carrying both the service's order and a membership lookup. That state SHALL be populated by exactly one request per session — read the account first so the uid the endpoint is addressed by is known, then fetch the liked track ids — and every surface that needs to know whether a track is liked SHALL read that state rather than issue its own request. No surface SHALL derive likedness from list membership in some other ViewModel.

#### Scenario: One fetch serves every surface

- **WHEN** the session becomes `Authenticated` and the user then opens Collection, searches, and plays a track
- **THEN** the liked track ids were requested exactly once
- **AND** Collection's track list, the search results and the player bar all answered "is this liked" from that one state

#### Scenario: Order and membership come from the same fetch

- **WHEN** the liked ids are loaded
- **THEN** the state carries them in the order the service returned, newest first
- **AND** it also answers membership for a single id without scanning that order at every row
- **AND** both views of the data describe the same fetch, so they cannot disagree

#### Scenario: The set clears when the account goes away

- **WHEN** the session returns to `Anonymous`
- **THEN** the liked-track state returns to its unloaded form
- **AND** no id from the previous account is readable from it
- **AND** the state populates again without a restart when a session becomes `Authenticated`

#### Scenario: A failed fetch is a state, not a panic

- **WHEN** the liked-id request fails
- **THEN** the failure is recorded as a state on the ViewModel
- **AND** the task does not unwrap or panic on the error path
- **AND** every surface renders its unliked form rather than an error, because a like is an action and not content

### Requirement: Both directions of the like go through wrapped endpoints

Adding a like SHALL go through a wrapper over the `add_liked_tracks` method the vendored `yandex-music` 0.7.0 crate exposes, and removing one SHALL go through the existing wrapper over `remove_liked_tracks`. Both SHALL be refused before reaching the network when the session is not account-bound. No request in this capability SHALL be issued against an endpoint the crate does not expose, and no endpoint SHALL be invented.

#### Scenario: Liking a track calls the addition wrapper

- **WHEN** the user activates an unliked like control
- **THEN** a wrapper over the crate's liked-track addition endpoint is called for that track id
- **AND** the account is read first so the uid the endpoint is addressed by is known

#### Scenario: Unliking a track calls the removal wrapper

- **WHEN** the user activates a liked like control
- **THEN** the existing wrapper over the crate's liked-track removal endpoint is called for that track id

#### Scenario: A mutation without an account never reaches the network

- **WHEN** either mutation is called while the client is anonymous, or while it is authenticated but has not yet read account status
- **THEN** it returns the account-required error
- **AND** no HTTP request is issued

#### Scenario: No endpoint is invented

- **WHEN** any request in this capability is added
- **THEN** it maps to a method that exists in the vendored `yandex-music` 0.7.0 crate
- **AND** the revision the service returns is discarded, because nothing in this app tracks library revisions

### Requirement: A toggle applies immediately per track id and reverts only itself on refusal

Activating a like control SHALL flip that track id's membership in the liked-track state and request a redraw before any request is awaited, so the glyph answers the click in the same frame. The request SHALL be tracked per track id, latest-wins, so a repeated activation cannot leave the state inverted. A refusal SHALL revert that one id — at its original position in the order when the refusal was a removal — and SHALL leave every other id untouched. The command SHALL be a named method on the ViewModel; a view SHALL NOT write the set and SHALL NOT await the request.

#### Scenario: The glyph answers before the network does

- **WHEN** the user activates an unliked like control
- **THEN** the id is in the liked set and the control renders its liked form before the request completes
- **AND** the mutation and the redraw request happen in the same command, before the first await

#### Scenario: A refused like reverts one id

- **WHEN** the addition request is refused
- **THEN** that id leaves the liked set again and the control returns to its unliked form
- **AND** no other id's membership changed
- **AND** no undo affordance and no new notice surface is offered, because the reverted glyph is the report

#### Scenario: A refused unlike restores the id in place

- **WHEN** the removal request is refused
- **THEN** the id returns to the liked set at the position it held in the order
- **AND** any surface ordered by that order renders it back where it was

#### Scenario: Repeated activation is latest-wins

- **WHEN** the user activates the same like control twice faster than a request completes
- **THEN** the earlier request is cancelled rather than allowed to apply
- **AND** the state matches the last activation, not the last response to arrive

#### Scenario: The set is written only by its own commands

- **WHEN** the like state changes for any reason
- **THEN** the change was made by a named command on the owning ViewModel, which notified in the same method
- **AND** no view assigned to the state and no view awaited a mutation

### Requirement: The like control has two states, an outlined heart and a filled red one

A like control SHALL render the `heart` glyph in the surface's dim text colour when the track is not
liked, and the `heart-filled` glyph in `like-active` when it is. Both glyphs SHALL be drawn at the
size the surface's own design gives — 16 in a `TrackRow`, 17 in the player bar — and each SHALL set
its colour on the glyph element itself. The liked state SHALL NOT be signalled by `accent`, which
already means transport and active elsewhere.

The unliked glyph's dim colour SHALL respond to the surface's hover state where the surface has one.
In a `TrackRow` it is `text-tertiary` at rest and `text-secondary` while the row is hovered or its
menu is open, as the `track-row` capability states; this capability does not restate the row's
states. The **liked** glyph SHALL NOT respond to hover on any surface: `like-active` is already the
strongest form the control has, and varying it would make "liked" ambiguous.

#### Scenario: The unliked state

- **WHEN** a like control renders for a track that is not liked
- **THEN** the glyph is `heart`, the outlined form
- **AND** its colour is `text-tertiary` in a resting `TrackRow` and `text-on-dark-dim` in the player
  bar

#### Scenario: The unliked glyph brightens with its row

- **WHEN** an unliked like control's `TrackRow` is hovered or has its menu open
- **THEN** the glyph is `text-secondary`
- **AND** it returns to `text-tertiary` when the row does

#### Scenario: The liked state

- **WHEN** a like control renders for a track that is liked
- **THEN** the glyph is `heart-filled`, the solid form
- **AND** its colour is `like-active` on every surface, in both appearances, hovered or not
- **AND** it is not `accent`

#### Scenario: The toggle does not move the glyph

- **WHEN** a like control changes state
- **THEN** the two glyphs occupy the same box at the same size with the same silhouette
- **AND** nothing beside the control shifts position

#### Scenario: An interactive like control says so

- **WHEN** a like control is rendered with a callback attached
- **THEN** it shows a pointer cursor and a hover affordance
- **AND** activating it does not also activate the row or surface it sits in

### Requirement: The control is offered only where a real track and an account are both present

A like control SHALL be rendered on a surface only when that surface holds a service track id, the session is `Authenticated`, and the liked set has loaded — a control that cannot answer or change the account's likes SHALL be absent rather than drawn. It SHALL be offered on every surface that renders a track the service knows: `TrackRow`s in Collection's `Треки` tab, in search results, on the album and playlist screen and in the player's queue panel, and the player bar's NowPlaying zone. It SHALL NOT be offered on a row that stands in for content that does not exist. When the session is `Anonymous` the control SHALL be removed rather than disabled, dimmed or rendered inert.

#### Scenario: Search results offer the toggle

- **WHEN** search results render for an authenticated session
- **THEN** each result row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like

#### Scenario: The album and playlist screen offers the toggle

- **WHEN** an album or a playlist opens for an authenticated session whose liked set has loaded
- **THEN** each track row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like without starting playback

#### Scenario: The queue panel offers the toggle

- **WHEN** the queue panel is open for an authenticated session whose liked set has loaded
- **THEN** each queued row's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like without skipping to that track

#### Scenario: The player bar offers the toggle

- **WHEN** a track is loaded in the player for an authenticated session
- **THEN** the NowPlaying zone's like control reflects that track's membership in the liked set
- **AND** activating it toggles that track's like
- **AND** the same track's control in a visible track list renders the same state in the same frame

#### Scenario: A placeholder row offers nothing to like

- **WHEN** a row stands in for designed placeholder content rather than a service track
- **THEN** its like control carries no callback
- **AND** it shows no pointer cursor and no hover affordance

#### Scenario: An anonymous session sees no like control

- **WHEN** the session is `Anonymous`
- **THEN** no like control is rendered on any surface that offers one to an authenticated session
- **AND** what remains is a removal, not a greyed-out or inert heart
- **AND** no like or unlike request is issued from any surface

#### Scenario: A liked set that has not answered offers no control

- **WHEN** the session is `Authenticated` and the liked set is unloaded, still loading or failed
- **THEN** no like control is rendered on the surfaces that offer one
- **AND** the control appears without a restart once the set loads
- **AND** no click is accepted and silently discarded in the meantime

### Requirement: The track menu's like pair agrees with the row's heart

The `Нравится` and `Не нравится` items in a `TrackRow`'s context menu SHALL route to the same liked-set
command the row's heart routes to, and SHALL be offered under the same conditions the heart is: a real
service track id, an `Authenticated` session, and a loaded liked set. A row that draws no heart SHALL
draw no like pair in its menu.

`Нравится` SHALL make the track liked and `Не нравится` SHALL make it not liked — they are two named
outcomes, not one toggle drawn twice. Activating either SHALL leave the row's heart showing the
resulting state without a second request.

#### Scenario: The menu and the heart agree

- **WHEN** the user activates `Нравится` in a row's menu
- **THEN** the same command the heart uses records the like
- **AND** the row's heart renders in the liked form once the command has notified

#### Scenario: The pair is absent where the heart is

- **WHEN** the session is `Anonymous`, or the row stands in for content the service does not know
- **THEN** the row draws no heart
- **AND** its menu, if it has one, draws neither `Нравится` nor `Не нравится`

#### Scenario: The two items are outcomes, not a toggle

- **WHEN** a menu opens on a track that is already liked
- **THEN** `Нравится` and `Не нравится` are both listed
- **AND** activating `Нравится` leaves the track liked rather than unliking it
