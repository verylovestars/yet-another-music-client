# collection-library Specification

## Purpose
TBD - created by archiving change collection-library. Update Purpose after archive.
## Requirements
### Requirement: Collection renders the designed library toolbar

The Collection route SHALL render, as the first child of its scroll area, a toolbar laid out `h_flex gap 21, justify space_between` holding a tab row and an actions cluster. The tab row SHALL be `h_flex gap 4` containing exactly four tabs in this order with these labels: `Треки`, `Альбомы`, `Плейлисты`, `Артисты`. Each tab SHALL have padding [7,12] and radius 8; the active tab SHALL be filled `surface-raise` with its label 13/600 `text-primary`; every idle tab SHALL be filled `transparent` with its label 13/normal `text-secondary`. The actions cluster SHALL be `h_flex gap 12` holding the track count 12/normal `text-tertiary` followed by the Play-All pill — fill `accent`, radius 20, padding [8,15], gap 7, icon `play` at 13 and label 13/600 `"Слушать всё"`. The toolbar SHALL scroll with the list rather than being pinned.

#### Scenario: Toolbar structure and active tab

- **WHEN** the Collection route renders with `Треки` selected and a loaded, non-empty list
- **THEN** the toolbar is `h_flex gap 21` with `justify space_between`
- **AND** four tabs render in the order `Треки`, `Альбомы`, `Плейлисты`, `Артисты` at gap 4, each with padding [7,12] and radius 8
- **AND** `Треки` is filled `surface-raise` with its label 13/600 `text-primary`
- **AND** the other three are filled `transparent` with labels 13/normal `text-secondary`
- **AND** the actions cluster renders the count then the `accent` pill at radius 20, padding [8,15], gap 7, with the `play` icon at 13 and the label `"Слушать всё"` at 13/600

#### Scenario: Toolbar is not pinned

- **WHEN** the user scrolls the Collection page
- **THEN** the toolbar scrolls out of view with the content above the list
- **AND** no sticky, pinned or overlaid substitute for it is drawn

#### Scenario: Actions cluster is absent when there is nothing to play

- **WHEN** the visible tab has no playable rows, because it is loading, failed, empty, anonymous, or one of `Альбомы` / `Плейлисты` / `Артисты`
- **THEN** neither the count nor the Play-All pill is rendered
- **AND** the toolbar renders the tab row alone
- **AND** no dimmed, greyed or otherwise disabled variant of the pill is drawn

### Requirement: Tab selection is observable state and returns the page to the top

The selected tab SHALL be observable state owned by the Collection ViewModel, not render-local state on the view, so it survives a re-render and is readable by anything observing that ViewModel. Selecting a tab SHALL swap the toolbar's active styling and the body below it in the same frame, and SHALL reset the page's scroll offset to the top. Scrolling within a tab SHALL NOT be disturbed by any other event.

#### Scenario: Selecting a tab swaps the body

- **WHEN** the user activates the `Альбомы` tab while `Треки` is selected
- **THEN** the ViewModel's selected tab becomes `Альбомы` through a named command
- **AND** the ViewModel notifies, and the view re-renders with `Альбомы` styled active and `Треки` styled idle
- **AND** the body below the toolbar is the `Альбомы` body

#### Scenario: Switching scrolls back to the top

- **WHEN** the user has scrolled part-way down `Треки` and then selects another tab
- **THEN** the scroll offset returns to the top
- **AND** the tab row is visible without further scrolling

#### Scenario: Scroll position survives work inside a tab

- **WHEN** the user has scrolled within `Треки` and a metadata batch arrives, or a row is unliked
- **THEN** the scroll offset is unchanged
- **AND** the user is not returned to the top

#### Scenario: Reloading the list returns to the top

- **WHEN** the tracks list is loaded again after a retry, a sign-in or a sign-out
- **THEN** the scroll offset returns to the top
- **AND** the list rendered is the newly loaded one, not a mixture of the old and the new

### Requirement: The Tracks tab reads and writes the account's liked tracks through wrapped endpoints only

The `Треки` tab SHALL be populated from the signed-in account's liked tracks. The liked track ids SHALL be read from the `track-likes` capability's state rather than fetched by this capability, so opening Collection issues no second liked-ids request. The load SHALL then hydrate those ids' metadata in batches through a batch wrapper rather than one request per track. Removing a like SHALL be requested through the `track-likes` toggle command, and the row SHALL be removed and restored in response to that capability's events rather than by a mutation this capability owns. No request in this capability SHALL be issued against an endpoint that the `yandex-music` crate does not expose, and no endpoint SHALL be invented.

Everything else in this requirement is unchanged: the account is still read before any uid-addressed endpoint, metadata still arrives in batches reordered to the requested id order, the removal is still optimistic with a restore at the original index, and there is still no undo.

#### Scenario: Load sequence for a signed-in account

- **WHEN** the Collection route opens with the session `Authenticated`
- **THEN** the liked track ids come from the `track-likes` state, which read account status first to learn the uid
- **AND** this capability issues no request for the liked track ids of its own
- **AND** it then requests track metadata in batches, appending rows in the requested id order as each batch resolves
- **AND** it does not issue one metadata request per track

#### Scenario: The list waits for the ids rather than racing them

- **WHEN** the Collection route opens while the liked ids are still being fetched
- **THEN** the tab renders its loading state
- **AND** the metadata hydration starts when the ids arrive, without a second request for them

#### Scenario: Batch results are reordered to the requested order

- **WHEN** a metadata batch returns its tracks in an order that differs from the ids requested
- **THEN** the wrapper reorders them to the requested id order before returning
- **AND** the rendered list order matches the liked-track id order

#### Scenario: The like control removes the like

- **WHEN** the user activates the heart on a row in `Треки`
- **THEN** the `track-likes` toggle command is invoked for that track id, which calls the wrapper over the crate's liked-track removal endpoint
- **AND** the row is removed from the list and the count decreases by one
- **AND** no undo affordance is offered

#### Scenario: A failed removal restores the row

- **WHEN** the removal request fails
- **THEN** the row is restored at the index it was removed from and the count returns to its previous value
- **AND** `"Не удалось убрать трек из коллекции"` is shown
- **AND** the rest of the list stays usable

#### Scenario: No endpoint is invented

- **WHEN** any request in this capability is added
- **THEN** it maps to a method that exists in the vendored `yandex-music` 0.7.0 crate
- **AND** a needed capability with no such method is rendered as an explicit provisional placeholder instead

### Requirement: Loading, empty and failure are distinct and recoverable states

The Tracks tab SHALL represent in-flight work, a genuinely empty collection, and a failed fetch as three distinct states, each with its own rendering. A failed fetch SHALL leave the rest of the screen usable and SHALL offer a retry that re-runs the load. An empty collection SHALL NOT render like a failure, and a failure SHALL NOT render like an empty collection.

#### Scenario: In-flight work is visible

- **WHEN** the liked tracks are being fetched
- **THEN** the ViewModel is in its loading state and the view renders `"Загружаем треки"`
- **AND** the toolbar's tab row still renders and every tab is still selectable
- **AND** no count and no Play-All pill are rendered

#### Scenario: A genuinely empty collection

- **WHEN** the fetch succeeds and the account has liked no tracks
- **THEN** the view renders `"В коллекции пока нет треков"` with the subtitle `"Отмечайте треки сердечком, чтобы они появились здесь"`
- **AND** nothing on screen suggests that a request failed
- **AND** no retry action is offered, because there is nothing to retry

#### Scenario: A failed fetch stays usable and offers retry

- **WHEN** the fetch fails for any reason
- **THEN** the view renders `"Не удалось загрузить коллекцию"` with an action labelled `"Повторить"`
- **AND** the tab row, the other tabs and the rest of the app remain usable
- **AND** the failure is recorded as a state on the ViewModel rather than raised as a panic
- **AND** the wording does not claim the collection is empty

#### Scenario: Retry re-runs the load

- **WHEN** the user activates `"Повторить"`
- **THEN** the load command runs again from the account read
- **AND** the view returns to its loading state
- **AND** a success replaces the failure rendering with the list

### Requirement: The track count is derived from the loaded collection and agrees with it in Russian

The count in the actions cluster SHALL be derived from the number of liked track ids that were
loaded — not from a constant, and not from the number of rows whose metadata has arrived. A filter
SHALL NOT change it: the count describes the library, and a filter narrows what is shown, not what
is liked. With a filter in force the Play-All pill SHALL queue exactly the matched rows' ids, in the
displayed order, while the count keeps stating the whole library.

The noun SHALL agree with whichever number is stated using the three-form Russian rule: `треков` when
the last two digits are 11 to 14; otherwise `трек` when the last digit is 1; otherwise `трека` when
the last digit is 2, 3 or 4; otherwise `треков`. The rule SHALL live in the framework-free model
layer and SHALL be unit-testable with no `App`, `Window` or `Context`.

#### Scenario: The designed value is reproduced

- **WHEN** 128 liked track ids have loaded and no filter is in force
- **THEN** the count reads `"128 треков"`
- **AND** the text is 12/normal `text-tertiary`

#### Scenario: The teens exception beats the last digit

- **WHEN** the stated count is 11, 12, 13, 14, 111 or 112
- **THEN** the noun is `треков`
- **AND** it is not `трек` or `трека`, even though 11, 111 end in 1 and 12, 13, 14, 112 end in 2, 3 or 4

#### Scenario: Singular and small-plural forms

- **WHEN** the stated count is 1, 21 or 101
- **THEN** the noun is `трек`
- **AND** when the stated count is 2, 3, 4, 22 or 103 the noun is `трека`
- **AND** when the stated count is 0, 5, 9, 25 or 130 the noun is `треков`

#### Scenario: The count is stable while metadata hydrates

- **WHEN** the ids have loaded, no filter is in force, and only the first metadata batch has arrived
- **THEN** the count already states the full number of ids
- **AND** it does not climb as further batches arrive

#### Scenario: The pill follows the filter and the count does not

- **WHEN** a filter is in force and three of 128 loaded rows match
- **THEN** the count still reads `"128 треков"`
- **AND** activating the Play-All pill queues exactly those three tracks, in the order they are
  rendered
- **AND** it does not queue the tracks the filter excluded

### Requirement: Tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width `ui::TrackRow`. Its geometry, type scales, states,
cover treatment and shrink behaviour are specified by the `track-row` capability, and Collection SHALL
NOT restate or override them; the row Collection draws and the row Home draws SHALL be the same widget
with the same options wired differently.

What is Collection's own is which options it wires. Every row in the `Треки` tab SHALL be built with
its like control in the liked state, because every row in it is a liked track by construction — the
outlined `heart` appears nowhere in this tab. Every row SHALL be given an activate callback, a like
callback, and the full set of context-menu callbacks, so `Треки` is the tab where a row's hover form
is complete: play scrim on the cover, the heart at full strength, and a `⋯` in the trailing cell.

#### Scenario: Row anatomy comes from the shared widget

- **WHEN** a loaded track renders in `Треки`
- **THEN** it is a `ui::TrackRow` spanning the full width of the list
- **AND** its geometry and states are the ones the `track-row` capability defines
- **AND** this capability states no pixel value, colour token or font size of its own for the row

#### Scenario: Every row in the tab is liked

- **WHEN** any row renders in `Треки`
- **THEN** its like control is in the liked state
- **AND** the outlined `heart` glyph appears nowhere in this tab, because a row that is not liked is
  not in this list
- **AND** hovering the row does not change that control, which is already at full strength

#### Scenario: A hovered row in Треки offers every affordance

- **WHEN** the pointer enters a row in `Треки`
- **THEN** the cover draws the play scrim
- **AND** the trailing cell shows the `⋯` in place of the duration
- **AND** activating the `⋯` opens the track menu

#### Scenario: A long title does not push the duration off the row

- **WHEN** a track's title is longer than the space between the cover and the like/duration cluster
- **THEN** the meta column shrinks rather than overflowing
- **AND** the like icon and the trailing cell stay on the row at their designed sizes

#### Scenario: Covers do not diverge from Home

- **WHEN** the same track renders in a Home TrackRow and in a Collection TrackRow
- **THEN** the cover is rendered the same way in both
- **AND** neither screen loads a cover image that the other does not

#### Scenario: The cover draws the track's own artwork

- **WHEN** a loaded track carries a `cover_uri`
- **THEN** that artwork is requested and drawn inside the cover box, cropped to fill it and clipped to
  the box's radius
- **AND** Collection passes the `cover_uri` through unmodified

#### Scenario: A row whose cover is absent, loading or failed

- **WHEN** a row has no `cover_uri`, or its cover has not arrived, or its fetch or decode failed
- **THEN** the cover box renders the placeholder fill
- **AND** the row's height is `TRACK_ROW_HEIGHT`, the same as every other row

#### Scenario: Only the visible window requests covers

- **WHEN** a collection of many tracks is scrolled
- **THEN** only the rows the windowed list builds for the current range request covers
- **AND** the number of covers requested does not grow with the size of the collection

### Requirement: Row activation and "Слушать всё" set player state from the current list order

Activating a row, and activating the `"Слушать всё"` pill, SHALL both invoke one named command on the player ViewModel that takes the queue as the current list's ordered track ids together with the index to start from — the row's own index, or 0 for the pill. The command SHALL set the player's current track and put the transport into its playing state. **No audio SHALL be decoded or produced**; the effect of this capability is player state only. Neither action SHALL be reachable while the list is empty or still loading.

#### Scenario: Activating a row

- **WHEN** the user activates the fourth row of a loaded list
- **THEN** the player command is called with the full list of track ids in list order and a start index of 3
- **AND** the player's current track becomes that row's track and the transport enters its playing state
- **AND** playback capability is evaluated for that track, so an anonymous preview constraint appears on the player surface
- **AND** no sound is produced

#### Scenario: Слушать всё

- **WHEN** the user activates `"Слушать всё"` on a loaded, non-empty list
- **THEN** the same player command is called with the same ordered ids and a start index of 0
- **AND** the queue order is the list order, including ids whose metadata has not yet arrived
- **AND** no sound is produced

#### Scenario: Nothing to play

- **WHEN** the list is empty, still loading, failed, or the session is anonymous
- **THEN** the Play-All pill is not rendered at all, so it cannot be activated
- **AND** no player command is issued
- **AND** no error is shown for the absence

### Requirement: An unimplemented tab is never presented as an empty collection

`Артисты` has no implementation. It SHALL render an explicitly provisional placeholder that names
the tab and states that it is not ready yet, SHALL issue no content request, SHALL NOT render an
empty list, and SHALL NOT use any wording that reports the user's library as empty. The placeholder
SHALL be identical in both session states, because the tab is unavailable to everyone rather than
gated on an account.

`Альбомы` and `Плейлисты` are implemented by this change and SHALL NOT render that placeholder. They
are covered by the requirements below, including the rule that an empty library and a failed fetch
are different states which never render alike — so removing their placeholder does not weaken the
guarantee this requirement exists for. The tab count does not change: there are still four tabs, in
the same order, with the same labels.

#### Scenario: A provisional tab states what it is

- **WHEN** the user selects `Артисты`
- **THEN** the body renders `"Раздел ещё не готов"` as its title with `"Артисты появятся позже"` beneath it
- **AND** no request is issued for that tab

#### Scenario: Not-implemented is never reported as empty

- **WHEN** `Артисты` renders
- **THEN** nothing on screen states or implies that the user has no artists
- **AND** the empty-collection copy used by `Треки` is not reused for it
- **AND** the rendering does not read as a failure either

#### Scenario: The provisional tab does not depend on the session

- **WHEN** `Артисты` renders for an anonymous session and for an authenticated session
- **THEN** the rendering is identical in both
- **AND** a guest is not told that a missing feature is a missing account

#### Scenario: An implemented tab no longer apologises

- **WHEN** the user selects `Альбомы` or `Плейлисты` with an account bound
- **THEN** neither `"Раздел ещё не готов"` nor `"появятся позже"` appears
- **AND** the tab shows its loading, loaded, empty or failed state instead

### Requirement: Collection is coherent without an account and clears when the account goes away

The Collection route SHALL render a coherent screen for an anonymous session: the same toolbar and
the same four tabs, with the body of every account-bound tab replaced by a sign-in invitation and a
route into sign-in. No account-bound request SHALL be issued while the session is anonymous. When
the session becomes `Authenticated`, the selected tab's content SHALL fill without a manual refresh
or re-navigation. When the session returns to `Anonymous`, all account-bound content SHALL be dropped
from state and from the screen.

`Альбомы` and `Плейлисты` are account-bound exactly as `Треки` is: the endpoints behind them are
addressed by user id and refuse without one. They SHALL therefore show the same invitation, issue no
request while anonymous, and be dropped on sign-out in the same frame as the tracks are.

#### Scenario: Anonymous user opens Collection

- **WHEN** an anonymous user opens Collection
- **THEN** the toolbar renders with all four tabs styled exactly as they are for a signed-in user
- **AND** the body of `Треки`, `Альбомы` and `Плейлисты` renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled `"Войти"`
- **AND** no liked-tracks, liked-albums or liked-playlists request is issued
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the selected tab

- **WHEN** the session transitions to `Authenticated`, whether from this screen's `"Войти"` action or from anywhere else in the app
- **THEN** the load command for the selected tab runs
- **AND** the loading state, then the loaded content, replace the invitation without a manual refresh and without re-navigating

#### Scenario: Signing out clears account-bound content

- **WHEN** the session returns to `Anonymous` while Collection is open
- **THEN** the loaded ids, rows and library entries are dropped from the ViewModel's state
- **AND** the sign-in invitation replaces the body on the same frame
- **AND** no track, album or playlist from the previous account remains on screen
- **AND** no further request is issued for the previous account

### Requirement: Collection renders the designed filter field beneath the toolbar

The Collection route SHALL render a filter field as the second element of its scroll area, between
the toolbar and the track list, at the same `fill_container` width and the same horizontal inset as
both, separated from each by the body gap. The field SHALL be `h 34`, radius 18, filled `bg-sunken`,
laid out `h_flex gap 10, padding [0,14]` with `items_center`, holding the `search` glyph at 15 in
`text-tertiary` followed by the editable buffer, whose placeholder is `"Поиск в коллекции"` at
13/normal. It SHALL scroll with the list rather than being pinned, and it SHALL NOT carry a submit
button, a shortcut chip, a result count or a clear button.

The field SHALL be rendered only on the `Треки` tab and only when the library is loaded and
non-empty — including when the current filter matches nothing. It SHALL NOT be rendered while
loading, after a failure, for a genuinely empty collection, for an anonymous session, or on the
`Альбомы`, `Плейлисты` and `Артисты` tabs, and no dimmed or disabled variant SHALL be drawn in those
states.

#### Scenario: Field structure and placement

- **WHEN** the Collection route renders `Треки` with a loaded, non-empty library
- **THEN** the filter field renders below the toolbar and above the first track row
- **AND** it is `h 34` at radius 18, filled `bg-sunken`, with `gap 10` and horizontal padding 14
- **AND** the `search` glyph renders at 15 in `text-tertiary` before the buffer
- **AND** the empty buffer shows `"Поиск в коллекции"` at 13/normal
- **AND** no shortcut chip, submit control, clear control or count is drawn inside it

#### Scenario: The field scrolls with the content

- **WHEN** the user scrolls the Tracks list
- **THEN** the field scrolls out of view with the toolbar above it
- **AND** no sticky, pinned or overlaid substitute for it is drawn

#### Scenario: The field is absent where there is nothing to filter

- **WHEN** the visible tab is loading, has failed, is a genuinely empty collection, requires an
  account with no session, or is one of `Альбомы` / `Плейлисты` / `Артисты`
- **THEN** no filter field is rendered
- **AND** no disabled or greyed variant of it is drawn

#### Scenario: The field survives a filter that matches nothing

- **WHEN** the current filter matches no row
- **THEN** the field is still rendered with its text intact
- **AND** editing or clearing it is possible without leaving the tab

### Requirement: The filter narrows the rendered rows locally, with no request

Typing in the filter field SHALL narrow the rendered rows and SHALL NOT issue any request. The
filter SHALL be observable state owned by the Collection ViewModel, written through a named command
from the field's change event and from nowhere else; no production code path SHALL write into the
field's buffer. The filter SHALL NOT be debounced, because no request is being scheduled.

A row SHALL match when the trimmed query, compared case-insensitively and with `ё` folded to `е` on
both sides, is a substring of the row's title or of its artist line. Matching SHALL be a pure
function in the framework-free model layer, unit-testable with no `App`, `Window` or `Context`. Only
rows whose metadata has arrived SHALL be considered, since a title that has not been fetched cannot
be compared; as hydration batches land, the match set SHALL grow.

The visible rows and their queue ids SHALL be recomputed when the filter changes and when the library
is replaced, and SHALL NOT be recomputed during rendering. With an empty filter the visible set
SHALL be the library's own rows and ids, shared rather than copied.

A change of filter SHALL return the list to the top. A hydration batch and an unlike SHALL NOT move
the scroll offset, whether or not a filter is active. The filter SHALL persist across a tab switch, a
session change and a reload, together with the text displayed in the field.

#### Scenario: Typing narrows the list

- **WHEN** the user types `хмур` into the filter field with a loaded library
- **THEN** the ViewModel's filter becomes `хмур` through its named command
- **AND** only rows whose title or artist contains that text, case-insensitively, are rendered
- **AND** no request is issued

#### Scenario: Matching is case-insensitive and folds `ё`

- **WHEN** the query is `елка` and a row is titled `Ёлка`
- **THEN** the row matches
- **AND** the query `ЛАУД` matches a row whose artist is `Лауд`
- **AND** a query of only whitespace is treated as no filter at all

#### Scenario: Only hydrated rows can match

- **WHEN** the liked ids have loaded and the first metadata batch has arrived
- **THEN** the filter is applied to the rows that have arrived
- **AND** as further batches land, rows that match are added to the visible set
- **AND** no id without metadata is rendered as a row

#### Scenario: Clearing the filter restores the whole list

- **WHEN** the user empties the field, by deleting the text or by pressing Escape while it has focus
- **THEN** every loaded row is rendered again
- **AND** the visible rows and ids are the library's own, shared rather than copied

#### Scenario: A filter change returns the list to the top

- **WHEN** the user has scrolled part-way down and then edits the filter
- **THEN** the scroll offset returns to the top
- **AND** when a metadata batch arrives or a row is unliked instead, the offset is unchanged

#### Scenario: A filter matching nothing is its own state

- **WHEN** the filter matches no loaded row
- **THEN** the view renders `"Ничего не найдено"` with the subtitle `"Попробуйте изменить запрос"`
- **AND** it does not render the empty-collection or the failure copy
- **AND** no retry action is offered

#### Scenario: The filter is not written back into the field

- **WHEN** the tab is switched, the session changes or the list is reloaded
- **THEN** the filter and the text shown in the field are unchanged and remain in force
- **AND** no production code path assigns a value into the field's buffer

### Requirement: `Альбомы` and `Плейлисты` read the account's library through wrapped endpoints only

Both tabs SHALL obtain their content through `ya-music` methods. No view and no ViewModel SHALL build a
URL, name a host, name a path segment, or hold the account's user id. The user id these endpoints are
addressed by SHALL stay inside `ya-music`; it SHALL NOT be added to the account summary and SHALL NOT be
exposed by any accessor.

Each tab's content SHALL be obtained in the smallest number of requests the service permits. The
number of requests SHALL NOT grow with the number of entries: an endpoint that returns only ids
SHALL NOT be used where the same endpoint can return the entries whole.

Each entry SHALL reduce to exactly four things — the entity's identity, a title, an optional subtitle
and an optional cover URI — and SHALL be the same reduced type for an album as for a playlist. The
subtitle's wording is decided where the entry is reduced, not where it is drawn.

#### Scenario: No URL leaves the API crate

- **WHEN** either tab loads
- **THEN** every request is issued by a `ya-music` method
- **AND** no string containing a host, a path segment or a user id exists in `packages/desktop`
- **AND** the account summary carries no user id

#### Scenario: A library loads without a fan-out per card

- **WHEN** a library of many albums or playlists loads
- **THEN** the number of requests does not grow with the number of entries
- **AND** no request is issued per entry
- **AND** no second request is issued to turn an id into something drawable

#### Scenario: One reduced type

- **WHEN** an album entry and a playlist entry are both loaded
- **THEN** both are the same reduced type carrying an identity, a title, an optional subtitle and an optional cover URI
- **AND** neither carries a field the other does not

### Requirement: Both library tabs have the same four states, and empty is not failure

Each of `Альбомы` and `Плейлисты` SHALL have four distinct observable states — nothing asked for yet,
in flight, loaded, and failed — and SHALL render each differently. A loaded-but-empty library SHALL
NOT render as a failure and SHALL offer no retry; a failure SHALL say the content could not be loaded
and SHALL offer a retry that can be activated repeatedly without accumulating notices.

The two tabs' states SHALL be independent: a failure in one SHALL NOT be shown in the other, and
loading one SHALL NOT discard the other's loaded content.

Selecting a tab whose content is already loaded SHALL issue no request.

#### Scenario: In flight

- **WHEN** a tab's content has been requested and has not returned
- **THEN** the pending state is readable from the ViewModel and rendered
- **AND** it is distinguishable from an empty result and from a failure
- **AND** the toolbar and the tabs stay usable

#### Scenario: An empty library

- **WHEN** the account has liked no albums
- **THEN** `Альбомы` says so in its own words
- **AND** it does not read as a failure and offers no retry
- **AND** it does not reuse the not-implemented wording

#### Scenario: A failed load

- **WHEN** the request for a tab fails
- **THEN** the failure is recorded as a state for that tab alone
- **AND** the tab says the content could not be loaded and offers a retry
- **AND** activating a retry that fails again returns to the failed state rather than adding a second notice
- **AND** the other tab's content is unaffected

#### Scenario: Re-selecting a loaded tab

- **WHEN** the user leaves a loaded tab and returns to it
- **THEN** the content is still there
- **AND** no request is issued

### Requirement: Both library tabs render cards, and every card opens its entity

Each entry SHALL render as a `ui::ShelfCard` — whose anatomy, states and intents are the
`entity-card` capability's and SHALL NOT be restated here — laid out as rows of cards in the tab's
scrolling body, one scrolling surface for the screen.

Activating a card SHALL navigate to that entity's route, carrying its identity. Collection SHALL NOT
decide what that screen shows.

The row's cards-per-row count SHALL be a fixed number rather than one measured from the resolved
width of the content card during render, and the last row SHALL be allowed to be short rather than
padded with empty cards.

Each card's element id SHALL be derived from the entity's identity with a Collection-specific prefix.

#### Scenario: Opening an album

- **WHEN** a card in `Альбомы` is activated
- **THEN** the route becomes that album's route carrying its identity
- **AND** the playlist/album screen renders in the content card
- **AND** the rail gains no destination

#### Scenario: Back returns to Collection

- **WHEN** an entity opened from Collection is closed with the back control
- **THEN** the route returns to Collection
- **AND** while the entity was showing, the `Коллекция` rail pill carried the showing rendering

#### Scenario: The last row is short

- **WHEN** the number of entries is not a multiple of the cards-per-row count
- **THEN** the final row holds fewer cards
- **AND** no empty or placeholder card is drawn to fill it

#### Scenario: Two entities with the same title

- **WHEN** two entries in a tab have identical titles
- **THEN** their cards have different element ids
- **AND** hovering one does not change the other

### Requirement: A card's play control plays the whole entity without leaving Collection

Activating a card's play control SHALL fetch that entity's tracks and hand them to the player as one
ordered queue starting at the first, and SHALL NOT change the route. It SHALL NOT be a shortcut that
opens the entity and then plays it: what plays SHALL be identical to what the entity's own screen
would play.

While that fetch is in flight the originating card SHALL show its pending form, and no other card
SHALL. A failure SHALL be reported on the screen rather than swallowed, SHALL leave the player's
current queue untouched, and SHALL leave the card usable.

Activating a second card's play control while a fetch is in flight SHALL supersede the first: at most
one such fetch SHALL be outstanding, and a superseded response SHALL NOT reach the player.

#### Scenario: Playing from a card

- **WHEN** a card's play control is activated
- **THEN** the player's queue becomes that entity's full ordered track list starting at the first track
- **AND** the route is still Collection
- **AND** the transport advances to the second track when the first ends

#### Scenario: While it is fetching

- **WHEN** the fetch behind a card's play control has not returned
- **THEN** that card shows its pending form
- **AND** no other card does
- **AND** the tab stays scrollable and the other cards stay activatable

#### Scenario: The fetch fails

- **WHEN** the fetch behind a card's play control fails
- **THEN** the screen says so
- **AND** the player's current queue and playback are unchanged
- **AND** the card returns to its resting form and can be activated again

#### Scenario: A second play supersedes the first

- **WHEN** a second card's play control is activated before the first fetch returns
- **THEN** the first response does not reach the player
- **AND** only the second card shows the pending form
- **AND** the queue that plays is the second entity's

#### Scenario: Play does not open

- **WHEN** a card's play control is activated
- **THEN** the route does not change
- **AND** the entity's screen is not shown

### Requirement: A card in the library tabs offers the four actions Collection can perform

Every card in `Альбомы` and `Плейлисты` SHALL wire the play intent and the menu intent.

It SHALL wire the like intent — a filled heart and «Убрать из любимых» — only for an entity the
account *liked*: every album in `Альбомы`, and a **saved** playlist in `Плейлисты`. It SHALL NOT
wire it for a playlist the account owns. `Плейлисты` is the account's own playlists merged with its
saved ones, and an own playlist is in the tab because the account created it; asking the likes
endpoint to remove one succeeds and changes nothing, so the heart would be a control that visibly
does nothing. `LibraryEntry::owned` is what separates the two.

An own playlist SHALL therefore offer play, «Слушать далее», «Перемешать» and «Поделиться», and no
library action at all, until there is a confirmation surface for «Удалить плейлист».

Its menu SHALL offer exactly the actions this application can perform, in the design's order and
groups: «Слушать далее», «Перемешать», «Убрать из любимых», «Поделиться». The design's «Закрепить»,
«Редактировать плейлист», «Добавить в плейлист», «Скачать» and «Не рекомендовать» SHALL NOT be drawn,
because nothing backs them; «Удалить плейлист» SHALL NOT be drawn while the application has no
confirmation surface to put in front of an irreversible deletion.

- «Слушать далее» SHALL queue the entity's whole ordered track list after the track playing, and
  SHALL start nothing — **unless the queue is empty**, in which case there is no current entry for
  the entity to be next after and it SHALL be started instead. The singular form
  (`PlayerVm::play_next`) already follows that rule, and for the reason this project keeps applying:
  an action that reports success and changes nothing is a defect.
- «Перемешать» SHALL start the entity's whole track list in an order the account did not choose.
- «Убрать из любимых» SHALL ask the service to remove the entity and SHALL then reload the tab.
- «Поделиться» SHALL put the entity's public address on the clipboard and SHALL say so.

#### Scenario: Queueing an entity next

- **WHEN** «Слушать далее» is activated while something is playing
- **THEN** the entity's tracks are inserted after the current track in the entity's own order
- **AND** what is playing keeps playing

#### Scenario: Queueing an entity next with nothing playing

- **WHEN** «Слушать далее» is activated while the queue is empty
- **THEN** the entity becomes the queue and starts
- **AND** the action does not silently do nothing

#### Scenario: Shuffling an entity

- **WHEN** «Перемешать» is activated
- **THEN** every track of the entity is handed to the player
- **AND** none is dropped or repeated

#### Scenario: A playlist the account owns

- **WHEN** the `Плейлисты` tab draws a playlist the account owns
- **THEN** no heart is drawn on its card
- **AND** its menu offers no «Убрать из любимых»
- **AND** its other actions are unaffected

#### Scenario: Removing an entity from the library

- **WHEN** the heart or «Убрать из любимых» is activated
- **THEN** the service is asked to remove that entity
- **AND** the tab reloads, so the card leaves only because the service agreed

#### Scenario: A refused removal

- **WHEN** the service refuses the removal
- **THEN** the card is still there
- **AND** the tab says the removal failed, and offers no retry of its own

#### Scenario: Sharing an entity

- **WHEN** «Поделиться» is activated
- **THEN** the entity's public address is on the clipboard
- **AND** the tab says the link was copied

#### Scenario: Only one menu is open

- **WHEN** a card's «⋯» is activated while another card's menu is open
- **THEN** the first menu closes
- **AND** exactly one menu is open

### Requirement: Home and Search draw no card menu and no card heart

The cards on Home and in Search SHALL keep the play intent alone. They SHALL NOT draw a «⋯» or a
heart.

Neither surface learns whether the account likes what it is drawing, and neither owns the commands
the menu's actions route to. The design boards that specify the cluster and the menus describe the
library tabs and the playlist hero; extending either to a surface that cannot answer the question is
how a heart comes to report the wrong library state.

#### Scenario: A Home or Search card

- **WHEN** a card is drawn on Home or in Search results
- **THEN** hovering it shows the play control and nothing else
- **AND** no «⋯» and no heart are painted

