## Why

`Плейлисты` has been a placeholder since Collection shipped: the tab renders `"Раздел ещё не готов"`
with `"Плейлисты появятся позже"` and issues no request, because `yandex-music` 0.7.0 exposes no
liked-playlists endpoint and the route to one — `collection/sync` for the refs, then a fan-out — had
no wrapper (`packages/desktop/src/model/collection.rs:49-56`). `collection-sync-library` closes half
of that gap: it publishes `liked_playlists: Vec<PlaylistRef { uid, kind }>` from the sync snapshot and
hydrates the account's *own* playlists through `GET users/{uid}/playlists/list`
(`api/playlist/get_all_playlists.rs:22-26`). What is still missing is the hydration of the *liked*
refs — `GET users/{uid}/playlists?kinds=` (`api/playlist/get_playlists.rs:69-80`) — and the one
control on this screen that is not a read at all: `Создать плейлист`, which the design draws as the
first card of the row (`Screen - Collection`, Section - Playlists) and which
`POST users/{uid}/playlists/create` (`api/playlist/create_playlist.rs:35-37`) can actually perform.

The destination for a playlist already exists: `Route::Context(ContextRef::Playlist { uid, kind })`
opens the designed playlist screen (`packages/desktop/src/model/route.rs:29`, `playlist-screen`), and
Home's recent rail already wires exactly that activation
(`packages/desktop/src/views/home.rs:517-527`). So the tab is the last piece, and creation is the
first write this app performs that is not a like.

## What Changes

- **The `Плейлисты` tab gets a body.** A windowed grid of cards at the design's 128 px width, in one
  fixed order: the `Создать плейлист` card first, then the account's own playlists
  (`LibraryVm::own_playlists`), then the playlists it has liked. Neither group is re-sorted; each is
  rendered in the order the service returned it.
- **Liked playlist refs are hydrated.** New `YMApi::liked_playlists(refs: &[PlaylistRef])` →
  `Vec<PlaylistSummary>`. The endpoint is addressed to **one** owner and takes many kinds, while the
  refs span many owners, so the call groups the refs by `uid` and issues one request per distinct
  owner, then reorders the union back into the requested ref order — the same reordering rule
  `YMApi::tracks` already applies to its batches (`packages/ymapi/src/client.rs:323`).
  `LibraryVm` gains `liked_playlists: HydrationState<PlaylistSummary>` beside the `artists`, `albums`
  and `own_playlists` that `collection-sync-library` defines, filled by the same `ensure_loaded` /
  `retry` / `clear` / `watch_session` commands.
- **Activating a card opens the playlist** through
  `AppVm::navigate(Route::Context(ContextRef::Playlist { uid, kind }))`. Nothing plays: the playlist
  screen is where playing one is decided.
- **Creating a playlist becomes a real capability.** Activating the Create card opens a gpui-component
  modal asking for a title; confirming it issues `POST users/{uid}/playlists/create` and puts a
  **provisional** card in the grid, carrying the typed title, un-activatable until the service answers
  with the `(uid, kind)` that gives it an identity. A failure removes the provisional card, states
  `"Не удалось создать плейлист"` on Collection's existing notice line, and keeps the typed title so a
  retry does not retype it.
- **Four read states, none of them the placeholder**: loading (a pulsing skeleton shelf), genuinely
  empty (`ui::EmptyState`, `list-music` glyph, no retry — and the Create card still renders above it,
  because an account with no playlists is exactly who that card is for), failed (`ui::EmptyState`,
  `cloud-off`, `"Повторить"` → `LibraryVm::retry`), and anonymous (the sign-in invitation `Треки`
  draws, with no Create card). The `"Раздел ещё не готов"` rendering for `Плейлисты` is removed.
- **`packages/ui` gains `CreateCard`** — the design's cover-sized square with a hairline border and a
  `plus` glyph over a two-line caption. It is not a `ShelfCard`: it has no artwork, its square is a
  bordered affordance rather than a cropped image, and giving `ShelfCard` an "actually I am a button"
  mode would put a second layout inside a widget whose whole job is one.
- **`AppIcon::Plus` and `icons/plus.svg`**, extracted through `tools/icons/extract.py`. GPUI cannot
  resolve a sprite reference, so every glyph is its own file.
- No endpoint is invented. Every request this change issues maps to a method the vendored
  `yandex-music` 0.7.0 crate exposes; the two it adds are read through hand-written, fully-optional
  wire models for the reason `packages/ymapi/src/detail.rs:73-126` already records.

Not in this change: renaming, deleting, reordering or changing the visibility of a playlist
(`rename_playlist.rs`, `delete_playlist.rs`, `change_playlist_visibility.rs` exist in the crate, but
the design draws no control for any of them, and a menu the design does not draw is not this change's
to invent); liking or unliking a playlist; adding tracks to a playlist from the track menu; a filter
field or a `"Слушать всё"` for playlists (the design draws neither, and the existing spec keeps the
actions cluster absent on `Плейлисты`); the tabs' move into the page header, which is
`collection-overview-tab`'s; the Create card drawn on the **Overview** shelf, which is that change's
to place — it calls the same command this change defines.

## Capabilities

### New Capabilities

- `playlist-create`: creating a playlist from the app — the modal that asks for a title, the single
  wrapped `POST`, the provisional card that stands for a playlist the service has not confirmed yet,
  and the failure path. Its own capability rather than part of `collection-library`, because it is a
  write that will be reachable from the Overview shelf and from a future "add to playlist" flow, and
  because none of its behaviour is about the Collection tab's layout.

### Modified Capabilities

- `collection-library`: the `Плейлисты` tab acquires a body — the card order, activation, windowing
  and its four states — and stops being one of the provisional tabs. The requirement "An unimplemented
  tab is never presented as an empty collection" is narrowed to the tabs this change leaves
  unimplemented; the anonymous-session requirement gains the `Плейлисты` body.

## Impact

Packages touched: `packages/ymapi`, `packages/desktop` and `packages/ui`. `tools/icons/extract.py`
gains one entry.

- `packages/ymapi/src/playlists.rs` (new): `PlaylistSummary`, the per-owner grouping and reordering,
  the fully-optional wire models for `users/{uid}/playlists?kinds=` and for the create response.
- `packages/ymapi/src/client.rs`: `liked_playlists(refs)` and `create_playlist(title)`, both behind
  `require_account()`; a form-`POST` sibling of the existing GET-only `fetch` helper
  (`packages/ymapi/src/client.rs:501-518`) if `collection-sync-library` has not already added one for
  `POST collection/sync`.
- `packages/desktop/src/model/collection.rs`: `Playlists` becomes implemented and account-bound; its
  provisional subtitle goes; tests updated.
- `packages/desktop/src/model/grid.rs`: the pure cards-per-row helper — shared with
  `collection-albums-tab` and `collection-artists-tab`; whichever lands first adds it.
- `packages/desktop/src/viewmodel/library_vm.rs`: `liked_playlists` hydration, and the two commands
  `playlist-create` needs to insert, confirm and drop a provisional entry.
- `packages/desktop/src/viewmodel/playlist_create_vm.rs` (new): the dialog's state and the create
  command.
- `packages/desktop/src/views/collection.rs`: the `Плейлисты` windowed body and its four state
  bodies; the `has_rows` branch stops naming `Треки` alone.
- `packages/ui/src/create_card.rs` (new), `packages/ui/src/icon.rs` (`Plus`),
  `packages/ui/src/shelf_card.rs` (`ShelfCard::height(width)`, shared with `collection-albums-tab`).
- Depends on `collection-sync-library` for `LibraryVm`, `LibrarySnapshotState`, `HydrationState`,
  `PlaylistRef` and `own_playlists`. Independent of `collection-overview-tab` and of the other two tab
  changes: it applies against `CollectionTab` with or without `Tracks`, and the shared additions it
  names (`model/grid.rs`, `ShelfCard::height`) are named identically in the sibling proposals so
  whichever lands second finds them already present.
