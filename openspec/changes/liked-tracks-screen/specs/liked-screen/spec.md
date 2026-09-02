## ADDED Requirements

### Requirement: The liked tracks open as a route of their own, reached from the Collection

The account's liked tracks SHALL be shown by a route of the app's own, not by a tab, a panel or an
overlay. That route SHALL carry no identity, because there is exactly one liked library per account
and a parameter that can only hold one value is a parameter that can be wrong. It SHALL NOT be a
rail destination and SHALL NOT add a fifth pill to the rail. Navigating to it while it is already
showing SHALL change nothing and SHALL schedule no repaint.

The route SHALL be reachable from the Collection Overview's `Мне нравится` card and SHALL NOT be
reachable from the rail, from a keyboard shortcut or from a URL, because none of those exist for it.

#### Scenario: Opening the screen

- **WHEN** the user activates the Collection Overview's Liked card
- **THEN** the route becomes the Liked route and its screen renders in the content card
- **AND** the rail still offers exactly four destinations
- **AND** no queue, transport or player state is changed by the navigation

#### Scenario: Re-opening what is already showing

- **WHEN** the Liked route is navigated to while it is already showing
- **THEN** the route does not change
- **AND** no repaint is scheduled and no request is issued

#### Scenario: The route carries nothing

- **WHEN** the Liked route is constructed anywhere in the app
- **THEN** it takes no argument
- **AND** no second field, flag or side channel says which library it shows

### Requirement: The Liked screen returns to the route it was opened from

While the Liked route is showing, the rail SHALL light the rail destination the user last came from,
and the screen SHALL offer a back control in its page header that returns to that same destination.
Back SHALL NOT be a hardcoded destination independent of where the user was, and the rail SHALL NOT
light a destination the back control disagrees with.

The header SHALL be the ordinary page header with a back control before its title, at the same
padding, type and colour every other route's header uses; it SHALL NOT be a second band, an overlay
on the body or an element inside the scroll area. **Its title SHALL name the destination the back
control returns to**, which is `"Коллекция"` for the entry point this change ships and is what
`Header Crumb` draws in `Screen - Liked` (`Jl2FO`). A crumb naming a destination that back does not
go to SHALL NOT be rendered.

#### Scenario: Opened from the Collection

- **WHEN** the screen is opened from the Collection Overview and the back control is activated
- **THEN** the route returns to Collection
- **AND** while the screen was showing, the Коллекция pill carried the showing rendering
- **AND** the header's title read `"Коллекция"`

#### Scenario: The crumb, the rail and back agree

- **WHEN** the Liked screen is showing
- **THEN** exactly one rail pill carries the showing rendering
- **AND** it is the destination the back control returns to
- **AND** it is the destination the header's title names

#### Scenario: Leaving by the rail instead

- **WHEN** the user activates a rail destination while the Liked screen is showing
- **THEN** that destination's route shows
- **AND** the Liked screen is not left underneath it and no back control remains

#### Scenario: The header stays fixed

- **WHEN** the body is scrolled to any position
- **THEN** the back control and the title stay in the header band
- **AND** they do not scroll away and are not drawn over the body

### Requirement: The Liked screen reads and writes the account's liked tracks through wrapped endpoints only

The screen SHALL be populated from the signed-in account's liked tracks. The liked track ids SHALL be
read from the `track-likes` capability's state rather than fetched by this capability, so opening the
screen issues no second liked-ids request. The load SHALL then hydrate those ids' metadata in batches
through a batch wrapper rather than one request per track. Removing a like SHALL be requested through
the `track-likes` toggle command, and the row SHALL be removed and restored in response to that
capability's events rather than by a mutation this capability owns. No request in this capability
SHALL be issued against an endpoint that the `yandex-music` crate does not expose, and no endpoint
SHALL be invented.

The account SHALL be read before any uid-addressed endpoint, metadata SHALL arrive in batches
reordered to the requested id order, the removal SHALL be optimistic with a restore at the original
index, and there SHALL be no undo.

#### Scenario: Load sequence for a signed-in account

- **WHEN** the Liked route opens with the session `Authenticated`
- **THEN** the liked track ids come from the `track-likes` state, which read account status first to
  learn the uid
- **AND** this capability issues no request for the liked track ids of its own
- **AND** it then requests track metadata in batches, appending rows in the requested id order as
  each batch resolves
- **AND** it does not issue one metadata request per track

#### Scenario: The list waits for the ids rather than racing them

- **WHEN** the Liked route opens while the liked ids are still being fetched
- **THEN** the screen renders its loading state
- **AND** the metadata hydration starts when the ids arrive, without a second request for them

#### Scenario: Batch results are reordered to the requested order

- **WHEN** a metadata batch returns its tracks in an order that differs from the ids requested
- **THEN** the wrapper reorders them to the requested id order before returning
- **AND** the rendered list order matches the liked-track id order

#### Scenario: A batch that lands after an unlike does not resurrect the row

- **WHEN** a metadata batch requested before an unlike answers after it
- **THEN** it is merged into the library as it is now rather than published over it
- **AND** the unliked row does not reappear and the count does not climb back

#### Scenario: The like control removes the like

- **WHEN** the user activates the heart on a row
- **THEN** the `track-likes` toggle command is invoked for that track id, which calls the wrapper
  over the crate's liked-track removal endpoint
- **AND** the row is removed from the list and the count decreases by one
- **AND** no undo affordance is offered

#### Scenario: A failed removal restores the row

- **WHEN** the removal request fails
- **THEN** the row is restored at the index it was removed from and the count returns to its previous
  value
- **AND** `"Не удалось убрать трек из коллекции"` is shown
- **AND** the rest of the list stays usable

#### Scenario: An unlike made elsewhere reaches this list

- **WHEN** a track is unliked from the search overlay, a playlist screen or the player bar while the
  Liked screen is showing
- **THEN** the row leaves this list too, through the same `track-likes` events
- **AND** no second removal request is issued

#### Scenario: No endpoint is invented

- **WHEN** any request in this capability is added
- **THEN** it maps to a method that exists in the vendored `yandex-music` 0.7.0 crate
- **AND** a needed value with no such method is omitted rather than invented

### Requirement: The hero renders the liked playlist's identity and a metadata line built only from what is known

The screen's first element SHALL be the hero `Playlist Hero` draws (`Jl2FO`): an `h_flex` at gap
`space-l` and height 152, holding a 152 × 152 cover at `radius-l` filled `accent` and carrying the
`heart` glyph at 56 in the theme-independent dark foreground the `accent` fill requires, beside a
`v_flex` at gap `space-s` holding, in order — the kicker `"ПЛЕЙЛИСТ"` at 11/600 in `text-tertiary`;
the title `"Мне нравится"` at 28/700 in `text-primary`; the description
`"Все треки, которые вам понравились — в одном плейлисте"` at 13 in `text-secondary`; the metadata
line at 12 in `text-tertiary`; and the actions row.

The cover SHALL be drawn from the token and the glyph rather than from an image: the liked library
has no `cover_uri`, and no request SHALL be issued to obtain one.

The metadata line SHALL be assembled from parts separated by `" · "`, and **a part with no source
SHALL be dropped rather than filled in**:

- the owner — the signed-in account's display label, omitted when the service named none;
- the count — the number of rows the filters leave visible, stated with the three-form Russian
  agreement rule that already lives in the framework-free model layer, and equal to the number of
  liked ids when no filter is in force;
- the total duration, in hours and minutes, summed from the hydrated rows' own durations. It SHALL be
  omitted until **every** liked id has a hydrated row carrying a duration, because a total that
  climbs while batches land is a number that is wrong on every frame but the last;
- an `"Обновлён …"` part, which SHALL be omitted entirely by this change: its only source is the
  liked-tracks timestamp the `collection-sync-library` capability fetches, and no date SHALL be
  invented, guessed from the newest track or taken from the clock.

#### Scenario: The designed hero

- **WHEN** the screen renders for an account labelled `Анна` with 128 liked ids, all hydrated,
  totalling 7 hours 44 minutes
- **THEN** the cover is the 152 px `accent` square with the `heart` glyph at 56
- **AND** the kicker, title and description read `"ПЛЕЙЛИСТ"`, `"Мне нравится"` and
  `"Все треки, которые вам понравились — в одном плейлисте"`
- **AND** the metadata line reads `"Анна · 128 треков · 7 ч 44 мин"`
- **AND** no `"Обновлён"` part is drawn

#### Scenario: A part with no source is dropped

- **WHEN** the account named no display label, or a batch is still in flight, or the update timestamp
  is unavailable
- **THEN** that part is absent from the line and its separator with it
- **AND** no placeholder, zero or invented value stands in its place
- **AND** the surrounding parts still read as one line

#### Scenario: The count is stable while metadata hydrates

- **WHEN** the ids have loaded, no filter is in force, and only the first metadata batch has arrived
- **THEN** the count already states the full number of ids and does not climb as further batches
  arrive
- **AND** the duration part is absent until the last batch has landed

#### Scenario: The count agrees with the number in Russian

- **WHEN** the stated count is 11, 12, 13, 14, 111 or 112
- **THEN** the noun is `треков`
- **AND** when it is 1, 21 or 101 the noun is `трек`, when it is 2, 3, 4, 22 or 103 it is `трека`, and
  when it is 0, 5, 9, 25 or 130 it is `треков`
- **AND** the rule is a pure function in the framework-free model layer, unit-testable with no `App`,
  `Window` or `Context`

#### Scenario: The count follows the filter

- **WHEN** a filter is in force and three of 128 loaded rows match
- **THEN** the count reads `"3 трека"`
- **AND** the owner and duration parts are unchanged by the filter

### Requirement: Слушать, Shuffle and row activation set player state from the current list order

The hero's actions row SHALL be an `h_flex` at gap `space-s`. Its first control SHALL be the primary
`Слушать` pill — fill `accent`, radius 17, padding `[9,18]`, gap `space-xs`, the `play` glyph at 15
and the label at 13/600, both in the theme-independent dark foreground `accent` requires. Activating
it, and activating a row, SHALL both invoke one named command on the player ViewModel taking the
queue as the **currently visible** list's ordered track ids together with the index to start from —
the row's own index in that list, or 0 for the pill. The command SHALL set the player's current track
and put the transport into its playing state.

The second control SHALL be the Shuffle button `Jl2FO` draws: 34 × 34, round, filled `bg-sunken`,
with the `shuffle` glyph at 15 in `text-primary`. Activating it SHALL hand the same visible ids to
the player's shuffled-start command, which begins a fresh random order at its first track. It SHALL
NOT be a persistent mode, SHALL NOT toggle and SHALL NOT be drawn in a selected state. **It SHALL be
drawn only while that command exists**: a build in which the player offers no shuffled start SHALL
omit the control rather than draw it inert or dimmed.

No action SHALL be reachable while the visible list is empty, still loading, failed, or the session
is anonymous; in those states the actions row SHALL be absent rather than disabled.

#### Scenario: Слушать

- **WHEN** the user activates `Слушать` on a loaded, non-empty list
- **THEN** the player command is called with the visible ids in the rendered order and a start index
  of 0
- **AND** the queue order is the rendered order, including ids whose metadata has not yet arrived
- **AND** the transport enters its playing state

#### Scenario: Activating a row

- **WHEN** the user activates the fourth row of the rendered list
- **THEN** the player command is called with the same ordered ids and a start index of 3
- **AND** the player's current track becomes that row's track
- **AND** playback capability is evaluated for that track, so an anonymous preview constraint appears
  on the player surface

#### Scenario: Shuffle starts a random order, not a mode

- **WHEN** the user activates Shuffle
- **THEN** the player's queue becomes the same ids in a random order, positioned at its first track
- **AND** no shuffle state is retained: a later ordinary activation plays in list order
- **AND** the control shows no selected, active or toggled rendering

#### Scenario: Shuffle is absent when the player cannot shuffle

- **WHEN** the player ViewModel offers no shuffled-start command
- **THEN** the Shuffle control is not rendered at all
- **AND** no dimmed, greyed or handler-less variant of it is drawn

#### Scenario: The queue follows the filter

- **WHEN** a filter is in force and the user activates `Слушать` or Shuffle
- **THEN** the queue is exactly the rows the filter leaves visible, in the rendered order
- **AND** it does not include the tracks the filter excluded

#### Scenario: Nothing to play

- **WHEN** the list is empty, still loading, failed, or the session is anonymous
- **THEN** neither `Слушать` nor Shuffle is rendered, so neither can be activated
- **AND** no player command is issued and no error is shown for the absence

### Requirement: Loading, empty, failure and anonymous are distinct and recoverable states

The screen SHALL represent in-flight work, a genuinely empty library, a failed fetch and an anonymous
session as four distinct states, each with its own rendering. A failed fetch SHALL leave the rest of
the screen usable and SHALL offer a retry that re-runs the load. An empty library SHALL NOT render
like a failure, and a failure SHALL NOT render like an empty library. In every one of the four the
page header and its back control SHALL still render, so the screen is always one activation from
being left.

No account-bound request SHALL be issued while the session is anonymous. When the session becomes
`Authenticated` the list SHALL fill without a manual refresh or re-navigation; when it returns to
`Anonymous` every account-bound row and id SHALL be dropped from state and from the screen on the
same frame.

#### Scenario: In-flight work is visible

- **WHEN** the liked tracks are being fetched
- **THEN** the screen renders the skeleton rows in the shape the list will land in
- **AND** no hero actions, no filter row and no count are rendered
- **AND** the header and its back control are still rendered

#### Scenario: A genuinely empty library

- **WHEN** the fetch succeeds and the account has liked no tracks
- **THEN** the screen renders `"В коллекции пока нет треков"` with the subtitle
  `"Отмечайте треки сердечком, чтобы они появились здесь"` and the `heart` specimen
- **AND** nothing on screen suggests that a request failed
- **AND** no retry action is offered, because there is nothing to retry

#### Scenario: A failed fetch stays usable and offers retry

- **WHEN** the fetch fails for any reason
- **THEN** the screen renders `"Не удалось загрузить коллекцию"` with the connection hint and an
  action labelled `"Повторить"`
- **AND** the header, the back control and the rest of the app remain usable
- **AND** the failure is recorded as a state on the ViewModel rather than raised as a panic
- **AND** the wording does not claim the library is empty

#### Scenario: Retry re-runs the load

- **WHEN** the user activates `"Повторить"`
- **THEN** the load command runs again from the account read
- **AND** the screen returns to its loading state and the scroll offset returns to the top
- **AND** a success replaces the failure rendering with the list

#### Scenario: An anonymous visitor

- **WHEN** an anonymous user reaches the Liked screen
- **THEN** the body renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled
  `"Войти"`
- **AND** no liked-tracks request is issued
- **AND** the hero's actions, the filter row and the count are absent
- **AND** nothing reads as an error or as an empty library

#### Scenario: Signing in fills the list

- **WHEN** the session transitions to `Authenticated`, from this screen's `"Войти"` action or from
  anywhere else in the app
- **THEN** the load command runs and the loading state, then the list, replace the invitation without
  a manual refresh and without re-navigating

#### Scenario: Signing out clears account-bound content

- **WHEN** the session returns to `Anonymous` while the screen is open
- **THEN** the loaded ids and rows are dropped from the ViewModel's state
- **AND** the sign-in invitation replaces the list on the same frame
- **AND** no track from the previous account remains on screen and no further request is issued for it

### Requirement: The Liked screen renders the designed filter row above the list

The screen SHALL render a `Filter Row` between the hero and the first track row, separated from each
by the body gap: an `h_flex` at gap `space-m` and height 34, whose first child is the filter field.
The field SHALL be 280 wide and `h 34` at radius 18, filled `bg-sunken`, laid out
`h_flex gap space-s, padding [0,14]` with `items_center`, holding the `search` glyph at 15 in
`text-tertiary` followed by the editable buffer, whose placeholder is `"Поиск в любимых треках"` at
13/normal. It SHALL NOT carry a submit button, a shortcut chip, a result count or a clear button, and
it SHALL NOT span the row's full width — the remainder of the row is a slot.

**That slot is left empty by this capability.** No chip, no label and no placeholder element SHALL be
drawn in it, and the row's own height and gap SHALL be the same whether or not something later fills
it. `liked-genre-chips` is what fills it.

The row SHALL scroll with the list rather than being pinned. It SHALL be rendered only when the
library is loaded and non-empty — including when the current filter matches nothing — and SHALL NOT
be rendered while loading, after a failure, for a genuinely empty library or for an anonymous
session; no dimmed or disabled variant SHALL be drawn in those states.

#### Scenario: Row and field structure

- **WHEN** the screen renders with a loaded, non-empty library
- **THEN** the filter row renders below the hero and above the first track row, at gap `space-m` and
  height 34
- **AND** the field is 280 × 34 at radius 18, filled `bg-sunken`, with `gap space-s` and horizontal
  padding 14
- **AND** the `search` glyph renders at 15 in `text-tertiary` before the buffer
- **AND** the empty buffer shows `"Поиск в любимых треках"` at 13/normal
- **AND** no shortcut chip, submit control, clear control or count is drawn inside it

#### Scenario: The slot beside the field is empty

- **WHEN** this capability alone is applied
- **THEN** the filter row holds the field and nothing else
- **AND** no chip, label or spacer stands where the chips will go

#### Scenario: The row scrolls with the content

- **WHEN** the user scrolls the track list
- **THEN** the filter row scrolls out of view with the hero above it
- **AND** no sticky, pinned or overlaid substitute for it is drawn

#### Scenario: The row is absent where there is nothing to filter

- **WHEN** the library is loading, has failed, is genuinely empty, or the session is anonymous
- **THEN** no filter row is rendered
- **AND** no disabled or greyed variant of it is drawn

#### Scenario: The row survives a filter that matches nothing

- **WHEN** the current filter matches no row
- **THEN** the field is still rendered with its text intact
- **AND** editing or clearing it is possible without leaving the screen

### Requirement: The filter narrows the rendered rows locally, with no request

Typing in the filter field SHALL narrow the rendered rows and SHALL NOT issue any request. The filter
SHALL be observable state owned by the Liked ViewModel, written through a named command from the
field's change event and from nowhere else; no production code path SHALL write into the field's
buffer. The filter SHALL NOT be debounced, because no request is being scheduled.

A row SHALL match when the trimmed query, compared case-insensitively and with `ё` folded to `е` on
both sides, is a substring of the row's title or of its artist line. Matching SHALL be a pure
function in the framework-free model layer, unit-testable with no `App`, `Window` or `Context`. Only
rows whose metadata has arrived SHALL be considered, since a title that has not been fetched cannot
be compared; as hydration batches land, the match set SHALL grow.

The visible rows and their queue ids SHALL be recomputed when the filter changes and when the library
is replaced, and SHALL NOT be recomputed during rendering. With an empty filter the visible set SHALL
be the library's own rows and ids, shared rather than copied.

A change of filter SHALL return the list to the top. A hydration batch and an unlike SHALL NOT move
the scroll offset, whether or not a filter is active. The filter and the text displayed in the field
SHALL persist across a session change and a reload, and SHALL be cleared when the screen is arrived
at, so a query left over from a previous visit does not hide most of the library on arrival.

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
- **THEN** the screen renders `"Ничего не найдено"` with the subtitle `"Попробуйте изменить запрос"`
- **AND** it does not render the empty-library or the failure copy
- **AND** no retry action is offered

#### Scenario: The filter is not written back into the field

- **WHEN** the session changes or the list is reloaded
- **THEN** the filter and the text shown in the field are unchanged and remain in force
- **AND** no production code path assigns a value into the field's buffer

#### Scenario: Arriving clears the field

- **WHEN** the user leaves the screen with a query typed and returns to it
- **THEN** the field is empty and every loaded row is rendered
- **AND** the field's buffer and the ViewModel's filter agree, both being empty

### Requirement: The liked tracks render as full-width TrackRows identical to Home's

Each loaded track SHALL render as a full-width `ui::TrackRow`. Its geometry, type scales, states,
cover treatment and shrink behaviour are specified by the `track-row` capability, and this capability
SHALL NOT restate or override them; the row this screen draws and the row Home draws SHALL be the
same widget with the same options wired differently.

What is this screen's own is which options it wires. Every row SHALL be built with its like control
in the liked state, because every row is a liked track by construction — the outlined `heart` appears
nowhere on this screen. Every row SHALL be given an activate callback, a like callback and the full
set of context-menu callbacks, so a row's hover form is complete: play scrim on the cover, the heart
at full strength, and a `⋯` in the trailing cell. At most one row menu SHALL be open at a time.

#### Scenario: Row anatomy comes from the shared widget

- **WHEN** a loaded track renders
- **THEN** it is a `ui::TrackRow` spanning the full width of the list
- **AND** its geometry and states are the ones the `track-row` capability defines
- **AND** this capability states no pixel value, colour token or font size of its own for the row

#### Scenario: Every row is liked

- **WHEN** any row renders
- **THEN** its like control is in the liked state
- **AND** the outlined `heart` glyph appears nowhere on this screen, because a row that is not liked
  is not in this list
- **AND** hovering the row does not change that control, which is already at full strength

#### Scenario: A hovered row offers every affordance

- **WHEN** the pointer enters a row
- **THEN** the cover draws the play scrim
- **AND** the trailing cell shows the `⋯` in place of the duration
- **AND** activating the `⋯` opens the track menu, closing any other open menu

#### Scenario: The cover draws the track's own artwork

- **WHEN** a loaded track carries a `cover_uri`
- **THEN** that artwork is requested and drawn inside the cover box, cropped to fill it and clipped to
  the box's radius
- **AND** the path is passed through unmodified

#### Scenario: A row whose cover is absent, loading or failed

- **WHEN** a row has no `cover_uri`, or its cover has not arrived, or its fetch or decode failed
- **THEN** the cover box renders the placeholder fill
- **AND** the row's height is the shared row height, the same as every other row

### Requirement: The track list is windowed and the hero scrolls with it

The list's length is decided by a service response, so it SHALL be windowed: only the rows in the
visible range SHALL be built, and the number of rows built per frame SHALL NOT grow with the size of
the library. The screen SHALL have exactly **one** scrolling surface in every state — a windowed list
handles its own wheel events, so it SHALL NOT be nested inside a scrolling body.

The hero, the metadata line, any notice and the filter row SHALL scroll with the list rather than
being pinned, matching the design's `Scroll Area`. They SHALL therefore be the windowed list's first
item, whose height SHALL be declared from its children's own declared heights rather than estimated,
so no child of it may wrap or grow beyond the height the list was promised. The states that draw no
rows — loading, failed, empty, no-matches and anonymous — are a fixed amount of content and SHALL NOT
be windowed.

#### Scenario: Only the visible window is built

- **WHEN** a library of many liked tracks is scrolled
- **THEN** only the rows the windowed list builds for the current range are constructed and only they
  request covers
- **AND** the number built per frame does not grow with the length of the library

#### Scenario: One scroller per state

- **WHEN** the screen renders in any of its states
- **THEN** exactly one surface scrolls
- **AND** a single wheel notch moves the content by a single notch's distance

#### Scenario: The hero scrolls away

- **WHEN** the user scrolls the list
- **THEN** the hero and the filter row scroll out of view above the rows
- **AND** no sticky, pinned or overlaid substitute for either is drawn
- **AND** the page header stays fixed above them

#### Scenario: The header item's height is declared, not estimated

- **WHEN** the first item is measured
- **THEN** its height is the sum of its children's declared heights and the gaps between them
- **AND** the description is one line that ellipses rather than a paragraph that wraps
- **AND** the item's height is the same whether or not the notice line is present, or it accounts for
  the notice explicitly

### Requirement: The liked library has exactly one owner and one hydration

The `LibraryState` for the liked tracks, its filter, its `visible` memo, its unlike notice and its
`track-likes` subscriptions SHALL live on **one** ViewModel, and the Collection route's ViewModel
SHALL NOT hold a second copy of any of them. Any other surface that needs the hydrated liked rows
SHALL read that same entity rather than construct its own, so one liked library is fetched once per
session and an unlike is applied once.

The Collection route's ViewModel SHALL retain the selected tab and nothing about the liked tracks.
The framework-free library model — the state's four variants, the filter's matching rule, the
optimistic removal and its restore, and the batch merge — SHALL stay in the model layer unchanged;
only its owner moves.

#### Scenario: One entity holds the liked library

- **WHEN** the Liked screen and any other surface both render hydrated liked rows
- **THEN** both read the same ViewModel entity
- **AND** the metadata batches are fetched once, not once per surface

#### Scenario: The Collection ViewModel keeps only its tab

- **WHEN** the Collection route's ViewModel is inspected
- **THEN** it holds the selected tab and its selection command
- **AND** it holds no library state, no filter, no visible memo, no unlike notice and no
  `track-likes` subscription

#### Scenario: The model layer is unchanged by the move

- **WHEN** the library model's tests run
- **THEN** they construct and assert the four states, the filter, the removal, the restore and the
  batch merge with no `App`, `Window` or `Context`
- **AND** they are unchanged by which ViewModel owns the state
