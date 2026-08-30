## Why

The app can already *show* a playlist or an album. `Route::Context(ContextRef)`
(`packages/desktop/src/model/route.rs:29`) carries the entity's identity inside the route value,
`AppVm::navigate` records where the user came from and `AppVm::back` returns there
(`packages/desktop/src/viewmodel/app_vm.rs:61-89`), `main.rs:283-291` maps the route onto the
playlist view and `main.rs:209-230` opens it on arrival, and the whole screen — hero, windowed track
list, local filter, play-all, retry — is specified and shipped (`openspec/specs/playlist-screen/spec.md`).

**What the app cannot do is get there.** Two entry points exist in the entire product:

1. the Home "Недавно прослушанное" rail (`packages/desktop/src/views/home.rs:509-517`), and
2. the track menu's `Перейти к альбому` (`packages/desktop/src/views/track_menu.rs:272-283`).

Both are incidental. Neither is a place a user goes to *find* an album or a playlist. Every surface
in the design that is actually about albums and playlists is inert:

- **Home's `Собрано для вас` shelf draws real cards that do nothing.**
  `views/home.rs:320-338` builds a `ShelfCard` per `ShelfEntry` with its real title, subtitle and
  cover, and never calls `.on_activate`. The card is a picture of a playlist. The stated reason is
  that `ShelfEntry` (`packages/ymapi/src/shelf.rs:12-27`) carries an opaque landing `id` — `"kDIOy9a8"` —
  and no `uid`/`kind` pair, so no `ContextRef` can be built from one.
  **That reason is no longer true, and the repository's own fixture disproves it.**
  `packages/ymapi/fixtures/landing3_personal_playlists.json` carries, on the entity Home already
  parses, `"kind": 186618111` and `"uid": 692529388` beside the `title`, `cover` and `trackCount` the
  wire type does read. The identity was in the response the whole time; `LandingPlaylist`
  (`shelf.rs:161-170`) simply does not name those two fields. This change names them.

- **Collection's `Альбомы` and `Плейлисты` tabs say the section is not ready.**
  `CollectionTab::is_implemented` is true only for `Tracks` (`packages/desktop/src/model/collection.rs:42-44`),
  and `views/collection.rs:768-786` short-circuits the other three into
  `Раздел ещё не готов` / `Альбомы появятся позже`. Collection imports no `ShelfCard` at all. The
  design's `Screen - Collection` draws both sections — `Мои плейлисты` as a row of cards — and
  `Board - Collection Hover States` specifies their hover behaviour to the pixel. This is the single
  largest gap between the design and the app.

- **Search answers only tracks.** Its album and playlist results are drawn as deliberately inert
  provisional cards (`views/search.rs:1144-1151`, comment: *"No `on_activate`: there is nothing to
  activate"*).

So the situation is: a fully-built detail screen, a route that carries identity correctly, and
almost no way for a user to reach either. **The gap is the entry points, not the destination.**

Second, the cards themselves have one state. `ShelfCard::render` gives an activatable card
`cursor_pointer()` and a cover that goes to `opacity(0.9)` on hover (`packages/ui/src/shelf_card.rs:126,171`),
and that is the whole vocabulary. The design specifies considerably more, and specifies it from a
DOM-verified reading of the real client — `Board - Collection Hover States` (`Ut6jF`), notes 1-5:

> «Плейлист: те же контролы, отступ 8px … play 36px снизу-слева («стекло» #00000012 + background
> blur), меню «⋯» 28px снизу-справа. Название подчёркивается.»
> «Появление контролов: opacity 0→1 + сдвиг по Y ±12px … как в DOM Яндекса (transform matrix ±12).»

A card that is a link to a screen should look like one, and a card whose primary action is *play*
should offer play without a round trip through the detail screen.

## What Changes

### The entity identity reaches every card that draws an entity

- **`ymapi::ShelfEntry` gains the identity it always had on the wire.** `LandingPlaylist`
  (`shelf.rs:161-170`) learns `uid` and `kind` — the only two fields `ContextRef::Playlist` needs.
  `ShelfEntry` gains `context: Option<ContextRef>`. `Option`, and not because of hedging: the block
  Home requests is `landing3?blocks=personal-playlists` (`client.rs:424-434`), every entity in it is
  a `personal-playlist`, and an album never appears there — so the album arm has nothing to parse
  and the only honest thing an entry that resolved no identity can do is keep drawing and open
  nothing. Dropping such an entry would silently shorten a shelf the design fixes at six cards.
- **Home's shelf cards open.** `views/home.rs:320-338` gains the same `.on_activate` the recent rail
  already has (`home.rs:509-517`) — `app.navigate(Route::Context(context))` — for every card whose
  entry resolved a `ContextRef`, and only for those. The six `DESIGNED_CARDS` fallbacks
  (`home.rs:341-354`) stay inert and stay `provisional(true)`: they stand for nothing, so they open
  nothing.

### Collection's two dead tabs become the design's two sections

- **`ymapi` gains the library listing the archived change deferred — and it costs one request, not
  three.** `openspec/changes/archive/2026-08-26-collection-library/design.md:58` recorded this work
  as "the correct next step" and named `collection_sync`, which returns bare ids "needing a second
  fan-out through calls that have no batch form". **That was read from the vendored crate's surface
  rather than from the service, and it is wrong.** Probed against the live account,
  `users/{uid}/likes/albums?rich=true` answers whole albums in one GET, and
  `users/{uid}/likes/playlists` answers whole playlists in one GET. `collection/sync` is not the
  endpoint and stays unwrapped. `design.md` decision 2 carries the probe's output. Both new methods
  are wrapped in `ymapi` and nowhere else, per the existing requirement that Collection reads the
  account through wrapped endpoints only (`openspec/specs/collection-library/spec.md:61`).
- **One reduced type serves both tabs.** A card needs an identity, a title, a subtitle and a cover
  URI and nothing else, and that is true of an album and of a playlist alike, so the two fan-outs
  reduce to one `LibraryEntry { context: ContextRef, title, subtitle, cover_uri }`. Two wire shapes,
  one model, one renderer, one loading state machine — the alternative is two of each, differing
  only in which field the subtitle came from.
- **`CollectionTab::is_implemented` becomes true for `Albums` and `Playlists`.** The existing
  requirement that an unimplemented tab is never presented as an empty collection
  (`openspec/specs/collection-library/spec.md:278`) is not weakened: `Артисты` remains unimplemented
  and keeps saying so, and the two newly-implemented tabs get the same four-state machine
  (`Idle`/`Loading`/`Loaded`/`Failed`) the `Треки` tab already has (`packages/desktop/src/model/library.rs:13-26`),
  so an empty library and a failed fetch stay different states that never render alike.
- **Both tabs render a grid of cards, not a list of rows.** The design draws a wrapped row of 128 px
  cards. GPUI *does* offer `flex_wrap()` (`gpui-0.2.2/src/styled.rs:228-230`) — an earlier reading of
  this proposal claimed it did not, and the claim is corrected here rather than deleted, because it
  would have justified hand-built row frames for no reason. What a wrapped flex line cannot do is
  tell a windowed list how tall it is in advance, and `Треки` is windowed
  (`packages/desktop/src/windowed.rs`) precisely because a service decides its length. Which of the
  two the grid uses, and why, is decided in `design.md` against the real card counts.

### Search's album and playlist results stop being pictures

- **The search wrapper answers albums and playlists.** Today `ymapi::SearchScope` has two variants
  and `SearchPage` projects only the vendor's `tracks` section (`packages/ymapi/src/search.rs:17-21,53-64`),
  because asking the vendored crate for the other sections risks failing the *whole* response — its
  `BestResult` hard-errors on an unrecognised `type` (`client.rs:236-242`). So search stops going
  through the vendor's `search()` and issues its own GET against this crate's own tolerant wire
  types, exactly as `shelf_entries` and `context_detail` already do. `design.md` decision 8b.
  The recorded reason `"Плейлисты"` was thought unwirable — `SearchType` has no `Playlists` variant
  — turns out to describe the crate and not the API: the service answers `type=playlist` with a full
  `result.playlists.results` array. Verified by probe, not assumed.
- **`Альбомы` and `Плейлисты` chips become answerable and their results become cards.** The inert
  provisional cards at `views/search.rs:1144-1151` are replaced by real ones. The chip requirement —
  "the type chips declare exactly what the wrapper can answer" (`openspec/specs/search/spec.md:249`) —
  stays true because `model::SearchScope::wired` (`packages/desktop/src/model/search_scope.rs:47-53`)
  only starts answering `Some` in the same commit that teaches the wrapper. `Исполнители` and
  `Подкасты` stay unwired and keep saying so.

### The card gains the states the design draws for it

A new capability, **`entity-card`**, owns the card the way `track-row` owns the row: one widget, one
anatomy, one set of states, and every surface that draws an album or a playlist points at it rather
than restating it. Home, Collection and Search then have nothing to say about card anatomy.

- **Resting.** Unchanged from what ships today.
- **Hover.** The cover lightens, the title underlines (design note 2), and a 36 px play control
  appears in the cover's lower-left. Two things the design draws are not reachable in this
  framework and are resolved rather than attempted: the control's *"стекло"* is `#00000012` plus a
  **background blur**, and GPUI has no backdrop filter — `blur_radius` exists only on
  `BoxShadow` (`gpui-0.2.2/src/style.rs:313-314`) — so the fill is an opaque substitute chosen in
  `design.md`; and the entrance is `opacity 0→1` plus a 12 px slide, where this codebase has no
  transitions at all (`packages/ui/src/shelf_card.rs:171`, *"Hover is a flat fill change; there are
  no transitions"*), so the control appears flatly at its final position.
- **Play plays the entity, in order, without leaving the surface.** The play control hands the whole
  entity to the player as one ordered queue. It is not a shortcut to the detail screen: the card
  and the screen agree about what playing this thing means, and `PlaylistVm::play_all`
  (`packages/desktop/src/viewmodel/playlist_vm.rs:153`) already defines it.
- **Activating anywhere else opens the entity**, which is the change's whole point, and the play
  control does not open it — the two actions are distinct and neither performs the other.

**`pin`, `«⋯»` and the card's like control are drawn in the design and are deliberately NOT
implemented here.** No pin capability exists, no card context menu exists, and there is no
album-like or playlist-like mutation in `ymapi`. Drawing them inert would violate the rule this
codebase already committed to: *"a control this change implements no behaviour for is omitted rather
than drawn inert"* (`openspec/specs/playlist-screen/spec.md`, "An action with no implementation").
They are named here so their absence reads as a decision rather than an oversight.

### Non-goals

Stated because each is a plausible reading of the above and none is intended.

- **`Артисты`.** Not an album and not a playlist; `collection_sync` yields artist ids and there is no
  batch artist endpoint (`archive/2026-08-26-collection-library/design.md:56`). The tab keeps saying
  it is not ready.
- **The playlist screen itself.** Its hero, list, filter, play-all and failure states are untouched.
  This change adds ways in, not changes to what is found there.
- **Pin, the card context menu, liking an album or a playlist.** Above.
- **A history stack.** `AppVm::origin` is one level deep by design (`app_vm.rs:10-19`); a card opened
  from Collection returns to Collection, and nothing here needs more.
- **Cover art.** `cover-art` already owns resolution, fetching and caching; every new card requests
  its artwork through `ymapi::cover_url` at the draw site exactly as the existing cards do, and this
  change resolves, sizes or fetches nothing itself.

## Impact

**Packages touched:** `packages/ymapi`, `packages/ui`, `packages/desktop`. `packages/audio` is
untouched — the play control reaches the player through `PlayerVm`, which already owns every audio
decision.

- **`packages/ymapi`** — `shelf.rs` (two wire fields, one reduced field), one new module for the
  library listing, `client.rs` (two new wrapped methods), `search.rs` (two answered types),
  `lib.rs` (exports). No change to `cover.rs`, `detail.rs`, `recent.rs`, `stream.rs` or auth.
- **`packages/ui`** — `shelf_card.rs`: the hover treatment, the play control and one new handler.
  Every existing call site compiles unmodified; a card with no play handler draws no play control,
  which is the same rule `on_activate` already follows.
- **`packages/desktop`** — `model/collection.rs`, a library-state model, `viewmodel/collection_vm.rs`,
  `views/collection.rs`, `views/home.rs`, `views/search.rs`, `headless.rs`.
- **Capabilities:** adds `entity-card`; modifies `collection-library`, `home-feed`, `search`. Removes
  none.
- **Depends on** nothing unlanded.
- **Visible change users will notice first:** the two Collection tabs stop apologising, and Home's
  shelf cards become clickable — the same cards, in the same place, that previously did nothing.
