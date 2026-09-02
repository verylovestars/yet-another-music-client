## ADDED Requirements

### Requirement: The account's collection is fetched once as one snapshot

The account's liked artists, liked albums, liked playlists and the recency of its liked tracks SHALL
be read in a single request to the vendored crate's collection-sync endpoint, and that request SHALL
be issued at most once per session unless a later command explicitly asks for it again. The request
SHALL be account-bound and SHALL be refused before it reaches the network when the client is
anonymous, or authenticated but without a read account status. The answer SHALL be reduced at the
API boundary into a snapshot carrying liked artist ids, liked album ids, liked playlist references
of owner and kind, and the newest liked-track timestamp; no other package SHALL see the vendor's
collection types.

#### Scenario: One request serves every collection surface

- **WHEN** the session is `Authenticated` and the user opens Collection, switches to `Артисты`, to
  `Альбомы` and to `Плейлисты`
- **THEN** the collection snapshot was requested exactly once
- **AND** every tab read the ids from that one snapshot rather than issuing a request of its own

#### Scenario: A second request is not issued while the first is in flight

- **WHEN** the snapshot load is asked for again while it is still loading, or after it has loaded
- **THEN** no second request is issued
- **AND** the state in force is left as it is

#### Scenario: The snapshot is refused without an account

- **WHEN** the snapshot is requested while the client is anonymous, or while it is authenticated but
  has not yet read account status
- **THEN** the account-required error is returned
- **AND** no HTTP request is issued

#### Scenario: The vendor's types stop at the boundary

- **WHEN** the snapshot is returned to a caller
- **THEN** it carries only this workspace's own types — bare ids, playlist references and a timestamp
- **AND** no type from the `yandex-music` crate appears in the value or in its public fields

### Requirement: The snapshot never becomes a second answer to "is this track liked"

The snapshot SHALL NOT publish liked track ids and SHALL NOT be readable as a liked-track membership
test. The liked-tracks section of the sync answer SHALL be used for one purpose only: deriving the
most recent liked-track timestamp. Every surface that asks whether a track is liked SHALL keep
asking the `track-likes` state.

#### Scenario: The snapshot carries no track ids

- **WHEN** a snapshot is loaded
- **THEN** the liked track ids from the sync answer are not exposed on it
- **AND** the only value derived from that section is the newest liked-track timestamp

#### Scenario: Likedness still has one owner

- **WHEN** any surface renders a like control while a snapshot is loaded
- **THEN** it reads the `track-likes` state for membership
- **AND** the snapshot is not consulted, so the two cannot disagree

#### Scenario: A timestamp that is absent is absent

- **WHEN** the sync answer carries no liked-track entries, or none of them carries a timestamp
- **THEN** the snapshot's liked-tracks timestamp is empty
- **AND** no date is substituted, invented or defaulted to the time of the request

### Requirement: Bare ids are hydrated into render-ready summaries, and a gap costs one card

Liked artist ids, liked album ids and the account's own playlists SHALL each be hydrated into
summaries carrying only what a card draws — an artist's id, name and cover path; an album's context
reference, title, artists and cover path; a playlist's context reference, title, cover path and
track count. Artists SHALL be hydrated with one request per id, because the vendored crate exposes
no batch form for them; albums SHALL be hydrated through the crate's batch form rather than one
request per album. An entity the reduction cannot read, or whose own request failed, SHALL be
skipped rather than failing the hydration; hydrated entities SHALL be ordered by the requested id
order rather than by the order answers arrive in.

#### Scenario: Albums are hydrated in batches

- **WHEN** the snapshot holds more liked album ids than one batch carries
- **THEN** they are requested in batches through the crate's batch album form
- **AND** one request per album is not issued

#### Scenario: Artists are hydrated one request per id, and progressively

- **WHEN** the snapshot holds liked artist ids
- **THEN** each id is requested through the crate's single-artist endpoint, several at a time
- **AND** each group of answers is published as it arrives, rather than after the last id resolves

#### Scenario: A failed single hydration is skipped

- **WHEN** one artist request fails or answers something the reduction cannot read
- **THEN** that artist is omitted from the hydrated list
- **AND** every other hydrated artist is still published
- **AND** the hydration is not reported as a failure

#### Scenario: Answers are ordered by the request, not by arrival

- **WHEN** hydration answers arrive out of the order their ids were asked for
- **THEN** the published list is in the snapshot's id order
- **AND** it stays in that order as further batches are spliced in

#### Scenario: Own playlists come from the account's own list

- **WHEN** the account's own playlists are hydrated
- **THEN** they come from one uid-addressed request for that account's playlist list
- **AND** each summary carries the context reference that opens it, its title, its cover path and its
  track count as the response states them
- **AND** a playlist the reduction cannot read is skipped rather than failing the list

### Requirement: The library is observable state with four distinct states per part

The snapshot and each hydrated part SHALL be held as observable state on a single long-lived
ViewModel that does not implement `Render`, reachable through a global that wraps the entity rather
than one holding the data. Nothing asked for, in flight, loaded and failed SHALL be four distinct
states, so a failure can never render as an empty collection. A loaded part SHALL carry the number
of ids it expects alongside the summaries hydrated so far, and SHALL state whether hydration has
finished, so a surface can tell "no artists in this collection" from "not hydrated yet".

#### Scenario: Failure and emptiness are different values

- **WHEN** the snapshot request fails
- **THEN** the state is the failed state and not a loaded, empty one
- **AND** a surface reading it can render a failure without inspecting anything else

#### Scenario: An account with nothing liked

- **WHEN** the snapshot succeeds and the account has liked no artist
- **THEN** the artists part is loaded, expects zero ids and holds none
- **AND** nothing about that state suggests a request failed

#### Scenario: The count is right before the covers are

- **WHEN** the snapshot has landed and hydration has published some but not all of its summaries
- **THEN** the part states the number of ids it expects, which is the snapshot's, not the number
  hydrated so far
- **AND** it states that hydration has not finished

#### Scenario: The parts do not fail one another

- **WHEN** album hydration fails outright and artist hydration succeeds
- **THEN** the albums part is failed and the artists part is loaded
- **AND** the snapshot itself stays loaded

### Requirement: The library is loaded, retried and cleared by named commands only

The ViewModel SHALL expose a load command that is idempotent, a retry that re-runs a failed load, a
clear that returns every part to its unloaded form, and a session watch. A view SHALL NOT assign to
any of this state and SHALL NOT await a request. Every mutation SHALL request a redraw in the same
command that made it. The in-flight tasks and the session subscription SHALL be retained on the
ViewModel, so that dropping the entity cancels the work and so that delivery is not silently lost.

#### Scenario: The load is idempotent

- **WHEN** two surfaces both ask for the library in the same frame
- **THEN** one request is issued
- **AND** the second call returns without changing the state in force

#### Scenario: Retry re-runs a failed load

- **WHEN** the snapshot failed and the retry command is invoked
- **THEN** the state returns to loading and the request is issued again
- **AND** a success replaces the failure with the loaded snapshot and its hydrations

#### Scenario: The state is written only by its own commands

- **WHEN** any part of the library state changes
- **THEN** the change was made by a named command on the ViewModel, which requested a redraw in the
  same method
- **AND** no view assigned to the state and no view awaited a request

#### Scenario: A superseded load cannot land

- **WHEN** a second load supersedes one that is still in flight
- **THEN** the first load's answer does not reach the state
- **AND** the hydration it started publishes nothing further

### Requirement: The library follows the session

While the session is anonymous the library SHALL issue no request at all and SHALL claim no state.
When a session becomes authenticated the library SHALL load without a restart; when it stops being
authenticated the library SHALL return to its unloaded form, with every in-flight task cancelled, so
no answer for the previous account can land on the next one. A notify on the session that is not a
change of authentication SHALL NOT re-issue a request.

#### Scenario: Anonymous issues nothing

- **WHEN** the library load is asked for while the session is anonymous
- **THEN** no request is issued
- **AND** the state stays unloaded rather than becoming loading, failed or loaded-and-empty

#### Scenario: Signing in loads the library

- **WHEN** the session becomes authenticated
- **THEN** the library loads without a restart and without the user opening Collection first

#### Scenario: Signing out forgets the account's collection

- **WHEN** the session stops being authenticated
- **THEN** every part returns to its unloaded form and no id, summary or timestamp from the previous
  account is readable
- **AND** the in-flight snapshot and hydration tasks are cancelled

#### Scenario: An unrelated session notify changes nothing

- **WHEN** the session notifies for a reason other than a change of authentication
- **THEN** no request is issued and no state changes

### Requirement: No endpoint is invented, and no value is invented either

Every request in this capability SHALL map to a method the vendored `yandex-music` 0.7.0 crate
exposes. A value the service does not state SHALL be omitted rather than defaulted, substituted or
computed from something that does not mean it. Where the service states an identifier in a type this
workspace's route values do not use, the conversion SHALL be checked and an identifier that does not
convert SHALL be skipped rather than truncated.

#### Scenario: Every request maps to a crate method

- **WHEN** a request in this capability is added
- **THEN** it maps to a method that exists in the vendored `yandex-music` 0.7.0 crate
- **AND** no URL is hand-assembled for a capability the crate already exposes

#### Scenario: A missing name, cover or count is omitted

- **WHEN** a hydrated entity's response omits its cover path, or its count
- **THEN** the summary carries no value for it
- **AND** no placeholder path, zero or designed copy is substituted
- **AND** an entity with no title is skipped, because a card with no title is not a card

#### Scenario: An identifier that does not convert is dropped

- **WHEN** an id the service states does not fit the type the batch endpoint or the route value
  requires
- **THEN** that id is skipped
- **AND** it is not truncated, wrapped or coerced into a different entity's id

### Requirement: The library's data source is a seam that a headless test can supply

The ViewModel SHALL reach the service through a trait rather than by constructing a client itself,
and the token SHALL be passed to that trait per call rather than held as ViewModel state. The
production implementation SHALL read account status before any uid-addressed request, so an endpoint
addressed by uid is never issued by a client that has not learned one. The test suite SHALL be able
to drive every state — loading, partial hydration, a skipped entity, a failed part, a superseded
load, sign-out mid-flight — with no network access.

#### Scenario: The suite drives every state without a network

- **WHEN** the headless suite exercises the library
- **THEN** it supplies its own backend and reaches loading, partially hydrated, loaded, failed and
  cleared states
- **AND** no test issues a network request

#### Scenario: The account is read before a uid-addressed request

- **WHEN** the production backend fetches the account's own playlists
- **THEN** account status is read first, so the uid the endpoint is addressed by is known
- **AND** a client that has not read it returns the account-required error instead of issuing the
  request

#### Scenario: The token is a parameter, not state

- **WHEN** the account changes under the long-lived ViewModel
- **THEN** the next request carries the token in force at the time of that call
- **AND** no request is issued with a token the session has replaced

### Requirement: This capability renders nothing

This capability SHALL add no view, no tab body, no card and no route. It SHALL leave the Collection
tab set, the tab labels and the provisional rendering of unimplemented tabs exactly as they are, so
that it can be applied on its own without changing a single pixel of the running app.

#### Scenario: The app looks identical after this change

- **WHEN** the change is applied and the app is run
- **THEN** every screen renders as it did before
- **AND** the tabs that have no body still render their provisional state

#### Scenario: The data has a consumer or it does not, and either is fine

- **WHEN** the library has loaded and no surface reads it yet
- **THEN** nothing renders differently and nothing errors
- **AND** the loaded state is still readable by the tab changes that depend on this one
