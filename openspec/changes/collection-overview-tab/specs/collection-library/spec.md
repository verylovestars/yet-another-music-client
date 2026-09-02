## ADDED Requirements

### Requirement: The Collection tabs render in the page header beside the title

The Collection route SHALL render its tab row in the page header, in the slot beside the title that
the `page-header` capability defines, and SHALL render no tab row inside the scroll area. The tab
row SHALL be `h_flex gap 4` containing exactly four tabs in this order with these labels: `Обзор`,
`Альбомы`, `Плейлисты`, `Артисты`. Each tab SHALL have padding [7,12] and radius 8; the active tab
SHALL be filled `surface-raise` with its label 13/600 `text-primary`; every idle tab SHALL be filled
`transparent` with its label 13/normal `text-secondary`. The tabs SHALL be identical in every body
state — loading, failed, empty, anonymous — and SHALL stay selectable in all of them.

The header SHALL hold nothing after the tabs. The `Header Search` field drawn on `Screen -
Collection` (`WkRkf`) is not implemented, and no field, placeholder, glyph or reserved space SHALL
stand in for it.

#### Scenario: Tab row structure and active tab

- **WHEN** the Collection route renders with `Обзор` selected
- **THEN** the header's title line holds the title `"Коллекция"` followed by the tab row
- **AND** four tabs render in the order `Обзор`, `Альбомы`, `Плейлисты`, `Артисты` at gap 4, each
  with padding [7,12] and radius 8
- **AND** `Обзор` is filled `surface-raise` with its label 13/600 `text-primary`
- **AND** the other three are filled `transparent` with labels 13/normal `text-secondary`
- **AND** no element renders after the tabs on that line

#### Scenario: The tabs are fixed

- **WHEN** the user scrolls the Collection body to any position
- **THEN** the tab row stays in the header band with the title
- **AND** no second tab row is drawn inside the scroll area

#### Scenario: The tabs do not depend on the body state

- **WHEN** the body is loading, has failed, is empty, or is the anonymous invitation
- **THEN** the tab row renders exactly as it does over a loaded body
- **AND** every tab is still selectable

#### Scenario: No header search field

- **WHEN** the Collection header renders in any state
- **THEN** it contains no search field, no `search` glyph and no `"Поиск в коллекции"` placeholder
- **AND** no width is reserved where the design draws one

### Requirement: The Overview renders the Liked card from the liked-track set

With `Обзор` selected and the session `Authenticated`, the body's first child SHALL be the Liked
card: `h_flex, padding 21, gap 21`, filled `bg-sunken` at radius 14, spanning the body's width. Its
info block SHALL be `h_flex gap 21` holding a 96 px cover at radius 12 filled `accent` with the
`heart-filled` glyph at 40 in the light theme's `text-primary` (the same theme-independent
foreground the play pill uses), then a column at `gap 7`: the kicker `"ПЛЕЙЛИСТ"` 11/600
`text-tertiary`, the title `"Мне нравится"` at the shipped hero scale `text-primary` (the design draws 24/700;
`design.md` decision 9 records why the type scale gains no row for it), a meta line 12/normal
`text-secondary`, and the actions row.

The meta line SHALL state the liked-track count, derived from the number of ids in the
`track-likes` state and formatted by the existing three-form Russian rule (`"128 треков"`). The
count SHALL NOT be derived from hydrated rows and SHALL NOT climb as metadata arrives. The total
duration the design shows (`"7 ч 44 мин"`) SHALL be **omitted**: this capability hydrates six
tracks, not the library, and a value the app has not computed is left out rather than estimated.

The preview SHALL be six `ui::TrackRow`s in two columns of up to three, drawing the first six liked
ids in the service's order. They SHALL be real rows and not a reduced form of one: each carries the
row's 40 px cover at `CoverSize::Row`, its title and artists, its duration, its filled heart — every
preview row is a liked track by construction — and its `⋯` context menu. Each column SHALL be
`flex_1 min_w_0` rather than a fixed width, so a 54 px row fits whatever the card has left, and the
preview SHALL remain a sibling of the info column on the card's `h_flex`. A row SHALL be drawn only
once its metadata is at hand; the metadata for the six ids SHALL be requested as one batch through
`YMApi::tracks`, never one request per track. Fewer than six liked tracks SHALL draw fewer rows and
no placeholder rows.

A preview row SHALL offer exactly what the same track's row on the Liked screen offers:

- activating it SHALL call `PlayerVm::play_queue` with **every** liked id in the service's order and
  this row's index in them, so the whole liked list follows exactly as the card's `"Слушать"` starts
  it, from a different place;
- its heart SHALL call `LikesVm::toggle` for the track's id, and nothing else — the preview is a
  derive over the liked ids, so the row leaves it on the next frame with no removal bookkeeping;
- its `⋯` SHALL open the shared track menu built by `track_menu_items` with the like pair offered
  (`likeable: true`), the player for `"Слушать далее"` and the navigator for `"Перейти к альбому"`;
- the open menu SHALL be held in the shared `MenuState` on the Collection view, keyed
  `collection-preview-{id}`, so at most one menu is open across the page, a second row's trigger
  moves the open slot, a row's own trigger closes it, and a press outside or Escape dismisses it and
  gives focus back.

#### Scenario: The card and its count

- **WHEN** the liked-track state is loaded with 128 ids and `Обзор` renders
- **THEN** the card is `h_flex, padding 21, gap 21`, filled `bg-sunken` at radius 14
- **AND** its cover is 96 px at radius 12 filled `accent` with `heart-filled` at 40
- **AND** the kicker reads `"ПЛЕЙЛИСТ"`, the title `"Мне нравится"`, and the meta line `"128
  треков"`
- **AND** the meta line carries no duration

#### Scenario: The preview draws the first six liked tracks as real rows

- **WHEN** the six-id metadata batch resolves
- **THEN** two columns of up to three `ui::TrackRow`s render the first six liked ids in the
  service's order
- **AND** each row shows the track's cover, its title, its artists, its duration, a filled heart and
  a `⋯` trigger
- **AND** exactly one metadata request was issued for the preview

#### Scenario: A preview row plays the liked list from its own index

- **WHEN** the user activates the fifth preview row of an eight-id liked set
- **THEN** `PlayerVm::play_queue` is called with every liked id in order and a start index of 4
- **AND** the route does not change

#### Scenario: A preview row's heart unlikes the track

- **WHEN** the user presses the heart on a preview row
- **THEN** `LikesVm::toggle` is called with that track's id
- **AND** the id leaves the liked set and the next liked id takes the freed place

#### Scenario: A preview row's menu is the page's only open menu

- **WHEN** the user presses one preview row's `⋯` and then another's
- **THEN** the first menu closes and the second opens
- **AND** pressing the open row's own `⋯` again closes it
- **AND** no two preview menus are open at once

#### Scenario: The count does not wait for the preview

- **WHEN** the liked ids have loaded and the preview batch has not resolved
- **THEN** the meta line already states the full count
- **AND** the preview area holds no row yet and no placeholder text

#### Scenario: A short library

- **WHEN** the account has liked four tracks
- **THEN** the preview renders four rows and no fifth or sixth
- **AND** the meta line reads `"4 трека"`

#### Scenario: A track unliked anywhere leaves the preview

- **WHEN** a `track-likes` change removes an id that the preview is drawing
- **THEN** that row is gone in the frame the change notifies
- **AND** the count decreases by one
- **AND** the next liked id in order takes the freed place once its metadata is at hand

### Requirement: The Liked card has three responsive states

The Liked card SHALL take one of three states from the width of the body's content box
(`body_content_width(viewport)`), which is the card's own width. The state SHALL be decided by a
framework-free function in the model layer (`model::liked_card_layout`) from that width alone, and
never from a measured element: GPUI resolves layout after `render` returns, so a measurement would
apply one frame late and every resize would draw the previous state once.

- **Wide** (card ≥ 959 px — the width `Board - Liked Card Responsive States` draws its own wide
  screen at, so the boundary is inclusive): one row, `gap 21, padding 21`, `bg-sunken` at radius 14.
  The info block is `flex_none`, holding the 96 px cover (heart at 40) and the 349 px info column;
  the preview is its sibling on the row and takes every remaining pixel (`flex_1 min_w_0`).
- **Medium** (560 ≤ card < 959): a column, `gap 21`. The info block is the card's full width with
  the same 96 px cover and an info column that fills it; the preview is the row beneath it, two
  columns of up to three rows, each `flex_1 min_w_0`.
- **Compact** (card < 560): a column, with the cover stepped down to 72 px, the heart to 30 and the
  title to 20/700 (`ui::theme::TEXT_HERO_COMPACT`). The kicker, the meta line and the actions row
  are unchanged. The preview is a single column of up to six rows at `gap 14`.

The rows SHALL be the real `ui::TrackRow`s of the requirement above in every state; the board's
30 px mini rows are not reinstated, and the wide state's fixed 205 px preview columns are replaced
by the board's *ratio* — a fixed-width info column and a preview that takes the rest — because a
54 px row with a cover, a heart and a duration does not fit 205 px.

#### Scenario: Wide

- **WHEN** the card is at least 959 px wide
- **THEN** the first preview row is to the right of the cover and of the actions row
- **AND** the cover is 96 px

#### Scenario: Medium

- **WHEN** the card is between 560 and 959 px wide
- **THEN** the first preview row is below the actions row
- **AND** the fourth row starts a second column beside the first
- **AND** the cover is still 96 px

#### Scenario: Compact

- **WHEN** the card is under 560 px wide
- **THEN** the cover is 72 px
- **AND** all six preview rows share one left edge and are stacked below the actions row

### Requirement: The Liked card plays, shuffles and opens the liked tracks

The card's actions row SHALL be `h_flex gap 10` holding the play pill — fill `accent`, radius 16,
padding [8,15], gap 7, the `play` glyph at 13 and the label `"Слушать"` 13/600, both in the light
theme's `text-primary` — and the shuffle button, a 32 px round button filled `bg-surface` with the
`shuffle` glyph at 14 `text-secondary`. Activating the pill SHALL call `PlayerVm::play_queue` with
the liked ids in the service's order and a start index of 0. Activating the shuffle button SHALL
call `PlayerVm::play_queue_shuffled` with the same ids. Both queue the whole liked set, including
ids whose metadata this capability never fetched. Activating the card's cover or its title SHALL
call `AppVm::navigate(Route::Liked)`. A preview row SHALL NOT navigate: it is a `ui::TrackRow` and
activating it plays, as the requirement above states. An action inside the card SHALL NOT also
activate the card.

Both actions SHALL be absent, not disabled, while there is nothing to play: the liked set has zero
ids, is loading, or has failed.

#### Scenario: Слушать

- **WHEN** the user activates `"Слушать"` on a loaded, non-empty liked set
- **THEN** `PlayerVm::play_queue` is called with every liked id in order and a start index of 0
- **AND** the route does not change

#### Scenario: Shuffle

- **WHEN** the user activates the shuffle button
- **THEN** `PlayerVm::play_queue_shuffled` is called with every liked id
- **AND** the route does not change

#### Scenario: Opening the Liked screen

- **WHEN** the user activates the card's cover or its title
- **THEN** `AppVm::navigate(Route::Liked)` is called
- **AND** no player command is issued
- **AND** activating a preview row instead plays rather than navigating

#### Scenario: Nothing to play

- **WHEN** the liked set is empty, loading or failed
- **THEN** neither the play pill nor the shuffle button is rendered
- **AND** no dimmed or disabled variant of either is drawn
- **AND** an empty, loaded set still renders the card with `"0 треков"` and still opens the Liked
  screen

### Requirement: The Overview renders the favourite artists shelf from the library snapshot

Beneath the Liked card, `Обзор` SHALL render the section `Любимые исполнители`: `v_flex gap 12`
with a header `h_flex justify space_between` holding the title at the shipped section-title scale `text-primary` (the design draws 16/700) and
the
`Показать все` control — `h_flex gap 4`, the label 12/normal `text-secondary` and the
`arrow-right` glyph at 13 `text-secondary` — then a row `h_flex gap 21` of at most six artist
cards. An artist card SHALL be a `v_flex gap 10` 142 px wide with its content centred: an 88 px
cover at radius 44 drawing the artist's artwork, then the name 12/500 `text-primary`. The cards
SHALL be the first six liked artists in the snapshot's order, read from `LibraryVm`'s hydrated
artists; this capability SHALL issue no artist request of its own.

An artist card SHALL NOT be activatable: no artist screen exists, so it draws no pointer cursor and
no hover response. The section SHALL be omitted entirely when the snapshot is loaded and names no
liked artist.

#### Scenario: Six artists

- **WHEN** the snapshot lists nine liked artists and their hydration has landed
- **THEN** the section header reads `"Любимые исполнители"` with `"Показать все"` at its trailing
  edge
- **AND** six cards render in snapshot order, each with a round 88 px cover and the name beneath
- **AND** the seventh, eighth and ninth are not drawn

#### Scenario: A card is not a control

- **WHEN** the pointer is over an artist card
- **THEN** no pointer cursor and no hover response appear
- **AND** activating it changes nothing

#### Scenario: No liked artists

- **WHEN** the snapshot is loaded and `liked_artist_ids` is empty
- **THEN** the section is not rendered
- **AND** nothing states that the user has no artists

### Requirement: The Overview renders the own playlists shelf

Beneath the artists shelf, `Обзор` SHALL render the section `Мои плейлисты` with the same header
shape — the title at the section-title scale `text-primary` and the same `Показать все` control — and a row `h_flex
gap 21` of at most four `ui::ShelfCard`s at 128 px, one per playlist from `LibraryVm`'s
`own_playlists`, in the order the service returned them: the cover through `ymapi::cover_url`, the
title, and the track count as the subtitle by the three-form rule. Activating a card SHALL call
`AppVm::navigate(Route::Context(ContextRef::Playlist { uid, kind }))`.

The `Создать плейлист` card the design draws first in this row SHALL NOT be rendered by this
capability: no create command exists here, and a card that opens nothing is a promise the app cannot
keep. `collection-playlists-tab` owns creation and may add the card. The section SHALL be omitted
entirely when the snapshot is loaded and the account owns no playlist.

#### Scenario: Four playlists

- **WHEN** `own_playlists` holds seven playlists
- **THEN** the section renders `"Мои плейлисты"`, `"Показать все"`, and four `ShelfCard`s at
  128 px in service order
- **AND** each card shows its cover, its title and its track count in Russian
- **AND** no `Создать плейлист` card is drawn

#### Scenario: Opening a playlist

- **WHEN** the user activates a playlist card
- **THEN** `AppVm::navigate` is called with `Route::Context(ContextRef::Playlist { uid, kind })`
  for that playlist
- **AND** the transport and the queue are unchanged

#### Scenario: No own playlists

- **WHEN** the snapshot is loaded and `own_playlists` is empty
- **THEN** the section is not rendered
- **AND** nothing states that the user has no playlists

### Requirement: Показать все selects the matching tab

Activating `Показать все` in the artists section SHALL call `CollectionVm::select_tab(Artists)`,
and in the playlists section `CollectionVm::select_tab(Playlists)` — the same command the tab row
uses, so the header's active tab, the body and the scroll offset change exactly as they do for a
tab activation. Neither SHALL navigate to another route.

#### Scenario: Show all artists

- **WHEN** the user activates `"Показать все"` in the artists section
- **THEN** the selected tab becomes `Артисты` through `select_tab`
- **AND** the header styles `Артисты` active and the body is the `Артисты` body
- **AND** the scroll offset returns to the top

#### Scenario: Show all playlists

- **WHEN** the user activates `"Показать все"` in the playlists section
- **THEN** the selected tab becomes `Плейлисты` through `select_tab`
- **AND** the route is still `Collection`

### Requirement: The Overview's two sources load, fail and recover independently

The Liked card SHALL follow the `track-likes` state, and the two shelves SHALL follow the
`collection-sync-library` snapshot. Each SHALL render its own loading, failed and loaded form, and
a failure in one SHALL NOT hide, dim or fail the other. Loading SHALL be drawn as skeletons in the
shape the content will take — the card's cover and text bars, six round 88 px blocks, four 128 px
squares — with no sentence beside them. A failure SHALL be a state on the owning ViewModel, never a
panic, and SHALL offer a retry that re-runs the load it stands for. A retry SHALL return the page to
the top.

#### Scenario: The liked set is loading

- **WHEN** `Обзор` renders while the liked ids are being fetched
- **THEN** the card's place holds a skeleton card and neither action is drawn
- **AND** the shelves render whatever state the snapshot is in, unaffected

#### Scenario: The liked set failed

- **WHEN** the liked-id fetch fails
- **THEN** the card's place renders `"Не удалось загрузить коллекцию"` with an action labelled
  `"Повторить"`
- **AND** activating it re-runs the liked-id load through `track-likes` and returns the page to the
  top
- **AND** the shelves keep rendering their own state

#### Scenario: The snapshot is loading

- **WHEN** the snapshot or a shelf's hydration is in flight
- **THEN** that shelf renders its skeleton row beneath its header
- **AND** the Liked card is unaffected

#### Scenario: The snapshot failed

- **WHEN** the snapshot request fails
- **THEN** each shelf's header carries `"Не удалось загрузить"` and a `"Повторить"` action
- **AND** activating it calls `LibraryVm::retry`
- **AND** the Liked card is unaffected

#### Scenario: A partial hydration is not a failure

- **WHEN** the snapshot loaded but one artist's hydration failed
- **THEN** the artists that hydrated render
- **AND** the section is not rendered as failed

### Requirement: The Overview is a fixed-length body in the scrolling column

The `Обзор` body SHALL render inside the ordinary scrolling column — `PageContent::new`, the form
`route_page` builds, composed here directly because this route's header carries the tab row and
`route_page` builds a bare title — rather than a windowed list, because its length is fixed by the design — one card, at most six artists, at most
four playlists — and not by a service response. The Collection route SHALL contain exactly one
scrolling surface in every state, and the body SHALL keep the `page-header` capability's body
spacing: gap 19, padding [0,21,21,21].

#### Scenario: One scrolling surface

- **WHEN** `Обзор` renders with every section present
- **THEN** the card and the two sections are consecutive children of the scrolling column,
  separated by 19
- **AND** no windowed list, header item or declared item height exists for this body

#### Scenario: Windowing is not lost for the other tabs

- **WHEN** `Альбомы`, `Плейлисты` or `Артисты` later render a grid whose length a service response
  decides
- **THEN** that tab's own change windows it
- **AND** the Overview's scrolling column is not the surface it renders into

## MODIFIED Requirements

### Requirement: Tab selection is observable state and returns the page to the top

The selected tab SHALL be observable state owned by the Collection ViewModel, not render-local state on the view, so it survives a re-render and is readable by anything observing that ViewModel. The model SHALL be `CollectionTab { Overview, Albums, Playlists, Artists }` with `Overview` the default, listed in that order and labelled `Обзор`, `Альбомы`, `Плейлисты`, `Артисты`; no `Tracks` variant SHALL remain. Selecting a tab SHALL swap the header's active styling and the body below it in the same frame, and SHALL reset the page's scroll offset to the top. Scrolling within a tab SHALL NOT be disturbed by any other event.

#### Scenario: Selecting a tab swaps the body

- **WHEN** the user activates the `Альбомы` tab while `Обзор` is selected
- **THEN** the ViewModel's selected tab becomes `Альбомы` through a named command
- **AND** the ViewModel notifies, and the view re-renders with `Альбомы` styled active and `Обзор` styled idle
- **AND** the body below the header is the `Альбомы` body

#### Scenario: The default tab is the Overview

- **WHEN** the Collection route is opened for the first time in a session
- **THEN** the selected tab is `Обзор`
- **AND** `CollectionTab::default()` is `Overview` and `CollectionTab::ALL` lists the four tabs in the designed order

#### Scenario: Switching scrolls back to the top

- **WHEN** the user has scrolled part-way down `Обзор` and then selects another tab
- **THEN** the scroll offset returns to the top
- **AND** the header, with its tab row, was visible the whole time

#### Scenario: Scroll position survives work inside a tab

- **WHEN** the user has scrolled within `Обзор` and the preview batch arrives, a shelf hydrates, or a track is unliked
- **THEN** the scroll offset is unchanged
- **AND** the user is not returned to the top

#### Scenario: Reloading returns to the top

- **WHEN** the Overview's content is loaded again after a retry, a sign-in or a sign-out
- **THEN** the scroll offset returns to the top
- **AND** the content rendered is the newly loaded one, not a mixture of the old and the new

### Requirement: An unimplemented tab is never presented as an empty collection

`Альбомы`, `Плейлисты` and `Артисты` have no implementation in this change; `collection-albums-tab`, `collection-playlists-tab` and `collection-artists-tab` fill them. Until each lands, that tab SHALL render an explicitly provisional placeholder that names the tab and states that it is not ready yet. None of them SHALL issue a content request, SHALL render an empty list, or SHALL use any wording that reports the user's library as empty. The placeholder SHALL be identical in both session states, because the tabs are unavailable to everyone rather than gated on an account. `Обзор` is not provisional and SHALL NOT render this placeholder in any state.

#### Scenario: A provisional tab states what it is

- **WHEN** the user selects `Альбомы` before `collection-albums-tab` has landed
- **THEN** the body renders `"Раздел ещё не готов"` as its title with `"Альбомы появятся позже"` beneath it
- **AND** the same pattern renders for `Плейлисты` and `Артисты` with their own subtitles
- **AND** no request is issued for that tab

#### Scenario: Not-implemented is never reported as empty

- **WHEN** any of the three tabs renders its placeholder
- **THEN** nothing on screen states or implies that the user has no albums, no playlists or no artists
- **AND** the rendering does not read as a failure either

#### Scenario: The provisional tabs do not depend on the session

- **WHEN** the three tabs render for an anonymous session and for an authenticated session
- **THEN** the rendering is identical in both
- **AND** signing in does not change them
- **AND** a guest is not told that a missing feature is a missing account

#### Scenario: Показать все reaches a provisional tab

- **WHEN** `"Показать все"` selects `Артисты` or `Плейлисты` before that tab's change has landed
- **THEN** the header styles the tab active and the body is that tab's provisional placeholder
- **AND** the placeholder is the same one the tab row reaches

### Requirement: Collection is coherent without an account and clears when the account goes away

The Collection route SHALL render a coherent screen for an anonymous session: the same header with the same four tabs `Обзор`, `Альбомы`, `Плейлисты`, `Артисты`, with the `Обзор` body replaced by a sign-in invitation and a route into sign-in. No account-bound request SHALL be issued while the session is anonymous — neither the liked ids, nor the preview batch, nor the snapshot. When the session becomes `Authenticated`, the Overview SHALL fill without a manual refresh or re-navigation. When the session returns to `Anonymous`, all account-bound content SHALL be dropped from state and from the screen.

#### Scenario: Anonymous user opens Collection

- **WHEN** an anonymous user opens Collection
- **THEN** the header renders with all four tabs styled exactly as they are for a signed-in user
- **AND** the `Обзор` body renders `"Войдите, чтобы увидеть свою коллекцию"` with an action labelled `"Войти"`
- **AND** no liked-ids, preview or snapshot request is issued
- **AND** no Liked card and no shelf is drawn
- **AND** nothing reads as an error or as an empty collection

#### Scenario: Signing in fills the Overview

- **WHEN** the session transitions to `Authenticated`, whether from this screen's `"Войти"` action or from anywhere else in the app
- **THEN** the liked ids are ensured through `track-likes` and the snapshot through `collection-sync-library`
- **AND** the loading forms, then the Liked card and the shelves, replace the invitation without a manual refresh and without re-navigating

#### Scenario: Signing out clears account-bound content

- **WHEN** the session returns to `Anonymous` while Collection is open
- **THEN** the preview rows are dropped from the ViewModel's state
- **AND** the sign-in invitation replaces the Overview on the same frame
- **AND** no track, artist or playlist from the previous account remains on screen
- **AND** no further request is issued for the previous account

## REMOVED Requirements

### Requirement: Collection renders the designed library toolbar
**Reason**: The tab row now renders in the page header beside the title (`### Requirement: The Collection tabs render in the page header beside the title`), and the count and the `Слушать всё` pill belonged to the removed `Треки` tab. Nothing scrolls away with the list any more, because Collection no longer has the list.
**Migration**: The play-all action and the track count live on the Liked screen's hero as `Слушать` and its meta line — see `liked-screen` (`liked-tracks-screen`). The Overview's Liked card offers `Слушать` for the same queue.

### Requirement: The Tracks tab reads and writes the account's liked tracks through wrapped endpoints only
**Reason**: The `Треки` tab is removed. Its list, hydration and like-following moved with it.
**Migration**: `liked-screen` (`liked-tracks-screen`) carries this requirement unchanged in substance: `LikedVm` reads the ids from `track-likes`, hydrates in batches through `YMApi::tracks`, and follows `LikeChanged` / `LikeRefused`. The Overview reads the same `track-likes` state for its count and hydrates only the six-track preview.

### Requirement: Loading, empty and failure are distinct and recoverable states
**Reason**: This requirement described the `Треки` tab's list states. The tab is removed.
**Migration**: `liked-screen` restates the three states for the Liked screen's list with the same copy (`"Загружаем треки"` skeletons, `"В коллекции пока нет треков"`, `"Не удалось загрузить коллекцию"` with `"Повторить"`). The Overview's own states are `### Requirement: The Overview's two sources load, fail and recover independently`.

### Requirement: The track count is derived from the loaded collection and agrees with it in Russian
**Reason**: The count in the actions cluster went with the toolbar and the `Треки` tab. The three-form rule itself stays in the framework-free model (`packages/desktop/src/model/track_count.rs`) and is still used.
**Migration**: `liked-screen` states the count on the hero's meta line by the same rule; the Overview's Liked card states it by the same rule (`### Requirement: The Overview renders the Liked card from the liked-track set`). A filtered count follows the filter only on the Liked screen, which is where the filter now lives.

### Requirement: Tracks render as full-width TrackRows identical to Home's
**Reason**: There is no track list on the Collection route any more.
**Migration**: `liked-screen` renders the liked tracks as `ui::TrackRow`s with the same wiring — liked state, activate, like and menu callbacks — that this requirement gave the `Треки` tab.

### Requirement: Row activation and "Слушать всё" set player state from the current list order
**Reason**: The rows and the pill are gone from this route.
**Migration**: `liked-screen` binds row activation and the hero's `Слушать` to `PlayerVm::play_queue` with the liked ids in list order. The Overview's Liked card binds `Слушать` to the same command with a start index of 0 and shuffle to `PlayerVm::play_queue_shuffled` (`### Requirement: The Liked card plays, shuffles and opens the liked tracks`).

### Requirement: Collection renders the designed filter field beneath the toolbar
**Reason**: The field filtered the `Треки` list, which is removed. The design draws no filter in the Overview, and the `Header Search` it draws on this screen is not implemented by decision.
**Migration**: `liked-screen` renders the filter field on the Liked screen with the placeholder `"Поиск в любимых треках"`, at the same geometry.

### Requirement: The filter narrows the rendered rows locally, with no request
**Reason**: The filter state, its memo and its matching rule belonged to the `Треки` list. The matching function (`packages/desktop/src/model/library.rs:117-144`) stays in the model and moves with `LibraryState` to `LikedVm`.
**Migration**: `liked-screen` restates local filtering — case-insensitive, `ё` folded, hydrated rows only, no request, no debounce, scroll-to-top on change — for the Liked screen, combined later with the genre filter by `liked-genre-chips`.
