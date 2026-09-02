## Why

`Альбомы` has been a placeholder since Collection shipped: the tab renders `"Раздел ещё не готов"` and
issues no request, because `yandex-music` 0.7.0 exposes no liked-albums endpoint and the one route to
them — `collection/sync` for the ids, then a fan-out — had no wrapper
(`packages/desktop/src/model/collection.rs:35-44`). `collection-sync-library` closes that gap: it
publishes the liked album ids and hydrates them into `AlbumSummary` values through `LibraryVm`. The
destination for an album already exists too — `Route::Context(ContextRef::Album { id })` opens the
designed album screen (`packages/desktop/src/model/route.rs:29`, `playlist-screen`). So every piece the
tab needs is either shipped or specified; this change is the tab body itself.

## What Changes

- **The `Альбомы` tab gets a body.** A grid of the account's liked albums, each drawn as the existing
  `ui::ShelfCard` (`packages/ui/src/shelf_card.rs`) — cover, title, artists line — at the 128 px width
  the Collection design gives its own cards, laid out in rows at `space-l`. The order is the order
  `collection-sync-library` publishes the ids in; this change reorders nothing.
- **Activating a card opens the album** through `AppVm::navigate(Route::Context(ContextRef::Album
  { id }))`, the same one-line wiring Home's recent rail uses (`packages/desktop/src/views/home.rs:520-527`).
  Nothing plays: the album screen is where playing one is decided.
- **The grid is windowed.** Its length is a service response, so `render-performance` requires it.
  The windowing unit is a *row of cards*, and the number of cards per row follows the window width
  through a pure function in the model layer.
- **Four states, none of them the placeholder**: loading (a pulsing skeleton shelf built from
  `ui::Skeleton` + `pulse`), genuinely empty (`ui::EmptyState`, `album` glyph, no action), failed
  (`ui::EmptyState`, `cloud-off`, `"Повторить"` → `LibraryVm::retry`), and anonymous (the same
  sign-in invitation `Треки` draws). The `"Раздел ещё не готов"` rendering for `Альбомы` is removed.
- **`ShelfCard` gains a single-line mode** (`ShelfCard::single_line()`) and a declared height, because a
  row in a windowed list must have a text-independent height (`render-performance`). Home's cards are
  untouched: the mode is opt-in.
- **`ui` gains `SkeletonCards`**, the §12.3 shelf skeleton `skeleton.rs:180-188` deliberately left
  unbuilt for want of a caller. This tab is the caller.
- No new endpoint is wrapped and none is invented: every request this tab depends on is issued by
  `collection-sync-library`, and this change issues none of its own.

Not in this change: a toolbar count or a `"Слушать всё"` for albums (the existing spec keeps the actions
cluster absent on `Альбомы`, and the design draws nothing for it); a filter field; liking or unliking an
album (no wrapped endpoint — `playlist-screen` already records that rule); the tabs' move into the page
header, which is `collection-overview-tab`'s.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `collection-library`: the `Альбомы` tab acquires a body — grid, activation, windowing and its four
  states — stated as **added** requirements. Nothing existing is modified or removed: the standing
  requirement "An unimplemented tab is never presented as an empty collection" already reads
  "until each lands" in `collection-overview-tab`, which owns the tab set, and the new requirement
  here says in its own scenario that `CollectionTab::Albums` reports itself implemented and
  account-bound with no provisional subtitle, while the placeholder stays for whichever of
  `Плейлисты` and `Артисты` has not landed. That keeps this change applicable in any order beside
  its two siblings, which say the same thing about their own tabs.

## Impact

Packages touched: `packages/desktop` and `packages/ui`. `packages/ymapi` is **not** touched — its
additions are `collection-sync-library`'s.

- `packages/desktop/src/model/collection.rs`: `Albums` becomes implemented and account-bound; its
  provisional subtitle goes; tests updated.
- `packages/desktop/src/model/`: a pure `grid` helper — cards per row from an available width, rows
  from a card count.
- `packages/desktop/src/windowed.rs`: nothing structural; the row-of-cards list reuses `ItemSizes`.
- `packages/desktop/src/viewmodel/collection_vm.rs`: `select_tab` asks `LibraryVm::ensure_loaded` when
  the selected tab reads the library.
- `packages/desktop/src/views/collection.rs`: the `Альбомы` windowed body, its header item and its
  four state bodies; the `has_rows` branch stops naming `Треки` alone.
- `packages/desktop/src/main.rs`: the shell's fixed horizontal chrome stated as one constant, so the
  grid can derive its width from the viewport.
- `packages/ui/src/shelf_card.rs`: `single_line()`, `ShelfCard::height(width, has_subtitle)`.
- `packages/ui/src/skeleton.rs`: `SkeletonCards`.
- Depends on `collection-sync-library` for `LibraryVm`, `LibrarySnapshotState`, `HydrationState`,
  `AlbumSummary`. Independent of `collection-overview-tab`: it applies against either `CollectionTab`
  (with or without `Tracks`), and the header item it adds to the windowed list is the one that change
  later moves into `PageHeader`.
