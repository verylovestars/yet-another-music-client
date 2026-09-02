## Why

Collection has four tabs and exactly one of them has a data source. `Треки` is populated from the
`track-likes` state and hydrated in batches (`packages/desktop/src/viewmodel/collection_vm.rs:176-286`);
`Альбомы`, `Плейлисты` and `Артисты` render `"Раздел ещё не готов"` behind
`CollectionTab::is_implemented` (`packages/desktop/src/model/collection.rs:36-44`), whose own comment
states the reason: `yandex-music` 0.7.0 exposes no `get_liked_albums`, `get_liked_artists` or
`get_liked_playlists`.

That reason is half true and this change ends it. The crate exposes `collection_sync` — `POST
collection/sync`, returning the account's liked album ids, artist ids, playlist refs and liked-track
entries in one answer (`yandex-music-0.7.0/src/api/collection/sync.rs:96-125`,
`src/model/collection/*`) — plus everything needed to turn those bare ids into cards:
`GET artists/{id}` (`api/artist/get_artist.rs`), the batch `albums` form
(`api/album/get_albums.rs`) and `GET users/{uid}/playlists/list`
(`api/playlist/get_all_playlists.rs`). What is missing is not an endpoint. It is one place in this
app that owns the answer to "what is in this account's collection".

The redesign makes that owner load-bearing rather than convenient: the new Overview tab draws a
liked-artists shelf and a my-playlists shelf, and three sibling tabs each draw a grid of the same
data. Five surfaces, one account, one fetch.

## What Changes

- **`ymapi` gains the collection snapshot.** `YMApi::collection_snapshot()` → `CollectionSnapshot
  { liked_artist_ids: Vec<u64>, liked_album_ids: Vec<u64>, liked_playlists: Vec<PlaylistRef { uid, kind }>,
  liked_tracks_updated_at: Option<DateTime<Utc>> }`, through the vendor's `collection_sync` with the
  liked-albums, liked-artists, liked-playlists and liked-tracks sections requested and clips omitted.
  Account-bound, refused by `require_account` before a request goes out, exactly as
  `liked_track_ids` is (`packages/ymapi/src/client.rs:292-303`).
- **The snapshot deliberately does not publish liked *track* ids.** `track-likes` states that the
  liked set is populated by exactly one request per session and that no surface derives likedness
  from another ViewModel's list; the sync's liked-tracks section is read for its newest timestamp
  and for nothing else.
- **`ymapi` gains three hydrations.** `YMApi::artists(&[u64])` → `Vec<ArtistSummary { id, name,
  cover_uri }>`, one `artists/{id}` request per id because the crate exposes no batch form;
  `YMApi::albums(&[u64])` → `Vec<AlbumSummary { context: ContextRef::Album { id }, title, artists,
  cover_uri }>` through the one batch request the crate does expose; and `YMApi::own_playlists()` →
  `Vec<PlaylistSummary { context: ContextRef::Playlist { uid, kind }, title, cover_uri, track_count }>`
  from the account's own playlist list. Each drops an entity it cannot reduce rather than failing the
  call, as `shelf_entries` and `context_detail` already do.
- **`packages/desktop` gains `LibraryVm`** (`viewmodel/library_vm.rs`), a non-`Render` entity
  installed as a global that wraps the entity — the shape `LikesVm` and `SessionVm` already use. It
  owns `LibrarySnapshotState { Idle, Loading, Loaded { .. }, Failed }` and three
  `HydrationState<T>` fields (`artists`, `albums`, `own_playlists`), and exposes the commands
  `ensure_loaded`, `retry`, `clear` and `watch_session` — the same four `LikesVm` has, for the same
  reasons.
- **A `LibraryBackend` trait is the seam**, for the reason `LikesBackend` is one
  (`packages/desktop/src/viewmodel/likes_vm.rs:27-35`): the in-flight guard, latest-wins
  cancellation and the partial-hydration paths are all consequences of *when* an answer arrives, and
  none of them is reachable against the live service inside `cargo test`.
- **Nothing is rendered by this change.** No view, no tab body, no shelf. `CollectionTab` keeps its
  current shape and `is_implemented` is untouched — the tabs that draw this data arrive in
  `collection-overview-tab`, `collection-artists-tab`, `collection-albums-tab` and
  `collection-playlists-tab`, each of which reads `LibraryVm` and issues no request of its own.

## Capabilities

### New Capabilities

- `collection-sync-library`: the account's collection — liked artists, liked albums, liked playlist
  refs, own playlists and the liked-tracks timestamp — fetched once per session, hydrated into
  render-ready summaries, and held as one piece of observable state every Collection surface reads.

### Modified Capabilities

_None._ `track-likes` is deliberately left alone: this capability publishes no liked track ids, so
that capability's "one fetch serves every surface" requirement keeps exactly one owner.
`collection-library`'s tab set and tab bodies are rewritten by the tab changes that depend on this
one; nothing here touches a rendered requirement.

## Impact

- `packages/ymapi`: new `library.rs` (the snapshot, the three summary types and their reductions),
  `client.rs` (four methods), `recent.rs` (`ContextRef` reused unchanged), `lib.rs` (exports), new
  fixtures under `fixtures/`.
- `packages/desktop`: new `model/library_snapshot.rs` (`LibrarySnapshotState`, `HydrationState<T>`,
  framework-free), new `viewmodel/library_vm.rs`, `viewmodel/mod.rs`, `main.rs` (construct, install
  the global, arm the session watch beside `LikesVm`'s).
- `packages/ui`: untouched.
- Depended on by `collection-overview-tab`, `collection-artists-tab`, `collection-albums-tab`,
  `collection-playlists-tab` and (for `liked_tracks_updated_at` only, optionally)
  `liked-tracks-screen`. It depends on nothing that is not already in `main`.
