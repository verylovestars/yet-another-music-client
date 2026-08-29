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

The count in the actions cluster SHALL be derived from the number of liked track ids that were loaded — not from a constant, and not from the number of rows whose metadata has arrived. The noun SHALL agree with that number using the three-form Russian rule: `треков` when the last two digits are 11 to 14; otherwise `трек` when the last digit is 1; otherwise `трека` when the last digit is 2, 3 or 4; otherwise `треков`. The rule SHALL live in the framework-free model layer and SHALL be unit-testable with no `App`, `Window` or `Context`.

#### Scenario: The designed value is reproduced

- **WHEN** 128 liked track ids have loaded
- **THEN** the count reads `"128 треков"`
- **AND** the text is 12/normal `text-tertiary`

#### Scenario: The teens exception beats the last digit

- **WHEN** the loaded count is 11, 12, 13, 14, 111 or 112
- **THEN** the noun is `треков`
- **AND** it is not `трек` or `трека`, even though 11, 111 end in 1 and 12, 13, 14, 112 end in 2, 3 or 4

#### Scenario: Singular and small-plural forms

- **WHEN** the loaded count is 1, 21 or 101
- **THEN** the noun is `трек`
- **AND** when the loaded count is 2, 3, 4, 22 or 103 the noun is `трека`
- **AND** when the loaded count is 0, 5, 9, 25 or 130 the noun is `треков`

#### Scenario: The count is stable while metadata hydrates

- **WHEN** the ids have loaded but only the first metadata batch has arrived
- **THEN** the count already states the full number of ids
- **AND** it does not climb as further batches arrive

### Requirement: Tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width TrackRow: `h_flex gap 14, padding [7,10], radius 8, items center`, fill `transparent`, holding a 40×40 cover at radius 6, a meta column `v_flex gap 1` with the title 13/500 `text-primary` above the artist 12/normal `text-tertiary`, then a `heart-filled` icon at 16 `like-active` and the duration 12/normal `text-tertiary`. The filled red heart is the resting state of every row in this tab, because every row in it is a liked track by construction. The row SHALL fill `hover-overlay` on hover. The cover treatment SHALL be identical to the treatment the same widget uses on Home; Collection SHALL NOT render covers differently from Home.

Everything else in this requirement is unchanged: the geometry, the type scales, the hover fill, the shrink behaviour of a long title, and the identical cover treatment. Only the heart's glyph and colour change, from the outlined `heart` in `text-tertiary` to the solid `heart-filled` in `like-active`.

#### Scenario: Row anatomy

- **WHEN** a loaded track renders in `Треки`
- **THEN** the row is `h_flex` with gap 14, padding [7,10], radius 8 and centred items, and spans the full width of the list
- **AND** the cover is 40×40 at radius 6
- **AND** the title is 13/500 `text-primary` and the artist is 12/normal `text-tertiary`, stacked `v_flex gap 1`
- **AND** the heart is `heart-filled` at 16 in `like-active` and the duration is 12/normal `text-tertiary`
- **AND** hovering the row fills it with `hover-overlay`

#### Scenario: Every row in the tab is liked

- **WHEN** any row renders in `Треки`
- **THEN** its like control is in the liked state
- **AND** the outlined `heart` glyph appears nowhere in this tab, because a row that is not liked is not in this list

#### Scenario: A long title does not push the duration off the row

- **WHEN** a track's title is longer than the space between the cover and the like/duration cluster
- **THEN** the meta column shrinks rather than overflowing
- **AND** the like icon and the duration stay on the row at their designed sizes

#### Scenario: Covers do not diverge from Home

- **WHEN** the same track renders in a Home TrackRow and in a Collection TrackRow
- **THEN** the cover is rendered the same way in both
- **AND** neither screen loads a cover image that the other does not

#### Scenario: The cover draws the track's own artwork

- **WHEN** a loaded track carries a `cover_uri`
- **THEN** that artwork is requested and drawn inside the 40×40 box, cropped to fill it and clipped to radius 6
- **AND** Collection passes the `cover_uri` through unmodified

#### Scenario: A row whose cover is absent, loading or failed

- **WHEN** a row has no `cover_uri`, or its cover has not arrived, or its fetch or decode failed
- **THEN** the 40×40 box renders the placeholder fill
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

`Альбомы`, `Плейлисты` and `Артисты` have no implementation in this change. Each SHALL render an explicitly provisional placeholder that names the tab and states that it is not ready yet. None of them SHALL issue a content request, SHALL render an empty list, or SHALL use any wording that reports the user's library as empty. The placeholder SHALL be identical in both session states, because the tabs are unavailable to everyone rather than gated on an account.

#### Scenario: A provisional tab states what it is

- **WHEN** the user selects `Альбомы`
- **THEN** the body renders `"Раздел ещё не готов"` as its title with `"Альбомы появятся позже"` beneath it
- **AND** the same pattern renders for `Плейлисты` and `Артисты` with their own subtitles
- **AND** no request is issued for that tab

#### Scenario: Not-implemented is never reported as empty

- **WHEN** any of the three tabs renders
- **THEN** nothing on screen states or implies that the user has no albums, no playlists or no artists
- **AND** the empty-collection copy used by `Треки` is not reused for them
- **AND** the rendering does not read as a failure either

#### Scenario: The provisional tabs do not depend on the session

- **WHEN** the three tabs render for an anonymous session and for an authenticated session
- **THEN** the rendering is identical in both
- **AND** signing in does not change them
- **AND** a guest is not told that a missing feature is a missing account

### Requirement: Collection is coherent without an account and clears when the account goes away

The Collection route SHALL render a coherent screen for an anonymous session: the same toolbar and the same four tabs, with the `Треки` body replaced by a sign-in invitation and a route into sign-in. No account-bound request SHALL be issued while the session is anonymous. When the session becomes `Authenticated`, the tracks list SHALL fill without a manual refresh or re-navigation. When the session returns to `Anonymous`, all account-bound content SHALL be dropped from state and from the screen.

#### Scenario: Anonymous user opens Collection

- **WHEN** an anonymous user opens Collection
- **THEN** the toolbar renders with all four tabs styled exactly as they are for a signed-in user
- **AND** the `Треки` body renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled `"Войти"`
- **AND** no liked-tracks request is issued
- **AND** the count and the Play-All pill are absent
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the list

- **WHEN** the session transitions to `Authenticated`, whether from this screen's `"Войти"` action or from anywhere else in the app
- **THEN** the load command runs
- **AND** the loading state, then the loaded list, replace the invitation without a manual refresh and without re-navigating
- **AND** the count and the Play-All pill appear with the loaded list

#### Scenario: Signing out clears account-bound content

- **WHEN** the session returns to `Anonymous` while Collection is open
- **THEN** the loaded ids and rows are dropped from the ViewModel's state
- **AND** the sign-in invitation replaces the list on the same frame
- **AND** no track from the previous account remains on screen
- **AND** no further request is issued for the previous account

