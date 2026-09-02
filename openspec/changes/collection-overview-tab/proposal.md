## Why

`Screen - Collection` (`WkRkf`) no longer opens on a track list. Its first tab is `Обзор`: a
`Мне нравится` card that summarises the liked tracks and opens them, a `Любимые исполнители` shelf
and a `Мои плейлисты` shelf — the account's library at a glance, with the tabs drawn in the page
header rather than in a toolbar that scrolls away. The app today renders the previous design: four
tabs `Треки`, `Альбомы`, `Плейлисты`, `Артисты` inside the scroll area
(`packages/desktop/src/views/collection.rs:647-776`), the liked tracks windowed beneath them
(`:385-441`), and a filter field between the two (`:131-152`). The liked tracks now have a screen of
their own (`liked-tracks-screen`, `Route::Liked`), and the data the two shelves need arrives with
`collection-sync-library`, so the Overview can be built from real answers rather than drawn
provisionally.

## What Changes

- **BREAKING** The `Треки` tab is removed. `CollectionTab` becomes
  `{ Overview, Albums, Playlists, Artists }` with `Overview` the default
  (`packages/desktop/src/model/collection.rs:2-9`). Every requirement `collection-library` held
  about the tracks list — hydration, the count, the `Слушать всё` pill, the `TrackRow` list, the
  filter field and the local filter — is **removed** from this capability and lives on in
  `liked-screen`, where `LikedVm` takes the moved logic over (`liked-tracks-screen`).
- **BREAKING** The tab row leaves the scroll area. `PageHeader` gains a slot *beside* the title on
  the title line (`PageHeader::beside`), and Collection is its first filler; the header stays a
  fixed band and no header search field is drawn (the `Header Search` frame the design shows is
  dropped by decision).
- The `Обзор` body: the Liked card (96 px `accent` cover with the filled heart, kicker, title,
  the liked-track count, `Слушать` and shuffle, a 2×3 preview of the first six liked tracks),
  then `Любимые исполнители` (six round 88 px artist cards) and `Мои плейлисты` (four `ShelfCard`s
  at 128 px), each with a `Показать все` that selects the matching tab.
- The card's `Слушать` hands the whole liked id list to `PlayerVm::play_queue(ids, 0)`; its
  shuffle hands the same list to `PlayerVm::play_queue_shuffled` (`player-shuffle`); activating the
  card itself navigates to `Route::Liked` (`liked-tracks-screen`).
- `CollectionVm` loses the library, the filter, the memo and the like-watchers
  (`packages/desktop/src/viewmodel/collection_vm.rs:26-64`) and gains one small thing: the preview,
  the metadata of the first six liked ids, one `YMApi::tracks` request. The shelves read
  `LibraryVm` (`collection-sync-library`) and own nothing of it.
- `views/collection.rs` loses the windowed list, the header item and its declared heights
  (`:48-66`, `:131-152`), the filter field and the toolbar; the Overview is design-length content in
  the ordinary scrolling column (`route_page`).
- A round-cover `ui::ArtistCard` widget, shared with `collection-artists-tab`.
- `Альбомы`, `Плейлисты` and `Артисты` keep their provisional placeholder until
  `collection-albums-tab`, `collection-playlists-tab` and `collection-artists-tab` fill them.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `collection-library`: the tab set and the default tab change; tab selection stays ViewModel
  state but the tabs render in the header; the anonymous and provisional-tab requirements are
  rewritten for the four new tabs; every `Треки`-tab requirement is removed with a migration to
  `liked-screen`; the Overview body — the Liked card, its actions, the two shelves, their `Показать
  все`, and their loading / failed / empty states — is added.
- `page-header`: the header's title line may carry a tab row beside the title; the composition
  requirement names Collection as that slot's filler and stops listing Collection as a title-only
  header; the geometry requirement's long-title scenario accounts for a filled title line.

## Impact

- `packages/desktop`: `model/collection.rs`, `viewmodel/collection_vm.rs`, `views/collection.rs`,
  `main.rs` (construction of `Collection` gains `LibraryVm`), tests that name `CollectionTab::Tracks`
  or drive the Collection list.
- `packages/ui`: `page.rs` (`PageHeader::beside`), new `artist_card.rs`, `lib.rs`.
- `packages/ymapi`: nothing new — `YMApi::tracks` (`client.rs:323`) and `cover_url` are reused.
- Depends on `collection-sync-library` (`LibraryVm`, `ArtistSummary`, `PlaylistSummary`),
  `liked-tracks-screen` (`Route::Liked`, the moved list logic) and `player-shuffle`
  (`PlayerVm::play_queue_shuffled`). Independent of `collection-artists-tab`,
  `collection-albums-tab` and `collection-playlists-tab`, which edit the same three files and
  rebase on whichever lands first.
- `render-performance`'s windowed-list rule is not engaged: the Overview's length is fixed by the
  design (one card, six artists, four playlists), not by a service response.
