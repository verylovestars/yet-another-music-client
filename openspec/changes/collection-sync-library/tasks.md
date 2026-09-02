## 1. `ymapi` — the snapshot

- [x] 1.1 Probe the live service once, signed in, and record the answers: `POST collection/sync` with
      the four sections (albums, artists, playlists, tracks) requested and
      `allValuesRequired: true`; `GET artists/{id}`; the batch album `POST albums` with `album-ids`;
      `GET users/{uid}/playlists/list`. Note each status, byte size and whether
      `serde_json::from_value::<Collection>` succeeds. Redact and pin the bodies as
      `packages/ymapi/fixtures/{collection_sync,artist,albums,own_playlists}.json`. Verify by a test
      that deserialises each fixture through the path production uses.
      **Done, 2026-09-02.** `client::tests::probe_what_the_collection_endpoints_answer`, run
      signed in against the live service. Every one answered HTTP 200 and **every vendor model
      read it**, so the escape hatch in 1.2 is not taken:
      `collection/sync` 121 870 B, four sections requested and exactly four answered
      (`likedAlbums` 1 096 B, `likedArtists` 1 552 B, `likedPlaylists` 265 B, `likedTracks`
      **118 707 B** — 97% of the answer, for one timestamp; the design's stated cost, measured);
      `serde_json::from_value::<Collection>` ok, 25 artists / 18 albums / 2 playlists / 1 473
      tracks. `artists/{id}` 213 302 B, vendor `ArtistInfo` ok. `POST albums` 2 144 B, vendor
      `Vec<Album>` ok — and one of the three answered `{ "id": …, "error": "not-found" }`, a
      real skipped-entity case now pinned by a test. `users/{uid}/playlists/list` 14 538 B,
      vendor `Vec<Playlist>` ok, 11 playlists of kinds 102 and 1000..=1009 — **kind 3 was not
      among them**, which answers the design's open question: a surface drawing this list does
      not have to filter `Мне нравится` out. The sections' entries are *not* newest-first on the
      wire (albums and artists arrive oldest-first), which is why the reduction sorts.
      Fixtures pinned as `fixtures/{collection_sync,artist,albums,own_playlists}.json`: real
      bodies, trimmed to a few entries per section and with the artist answer's bulk lists
      emptied, otherwise verbatim. `serde_json` is a new *dev*-dependency of `ymapi` (already in
      the graph through `yandex-music`) so the fixtures can be driven through the production
      path from inside this crate.
- [x] 1.2 Add `packages/ymapi/src/library.rs` with `CollectionSnapshot { liked_artist_ids: Vec<u64>,
      liked_album_ids: Vec<u64>, liked_playlists: Vec<PlaylistRef>, liked_tracks_updated_at:
      Option<DateTime<Utc>> }`, `PlaylistRef { uid: u64, kind: u64 }` with `From<PlaylistRef> for
      ContextRef`, and the reduction from the vendor's `Collection`. Ids sorted newest-first by their
      entry timestamp; `liked_tracks_updated_at` = the maximum liked-track timestamp, `None` when
      there is none. **If task 1.1 showed any section failing to deserialise**, write hand-written
      fully-optional wire models here instead and read the endpoint through `self.http()`, as
      `shelf.rs` and `detail.rs` do, reducing an unreadable section to an empty list. Verify by unit
      tests over the fixture: expected counts, newest-first order, absent section → empty list,
      no liked track ids reachable from the snapshot.
- [x] 1.3 Add `YMApi::collection_snapshot(&self) -> Result<CollectionSnapshot, ApiError>` with
      `require_account()?` first. Verify by a test asserting an anonymous client returns
      `ApiError::RequiresAccount` and issues no request.
- [x] 1.4 Export `CollectionSnapshot` and `PlaylistRef` from `lib.rs`. Verify `cargo check -p ymapi`.

## 2. `ymapi` — the hydrations

- [x] 2.1 Add `ArtistSummary { id: u64, name: String, cover_uri: Option<String> }` and
      `YMApi::artists(&self, ids: &[u64]) -> Result<Vec<ArtistSummary>, ApiError>`, issuing one
      `get_artist` per id concurrently inside a single `run(..)` with `tokio::spawn` plus awaited
      handles (no new dependency), dropping any id whose request failed or whose answer has no name,
      and returning the survivors in the requested id order. Verify by unit tests over the fixture:
      order preserved, a nameless artist skipped, an empty slice → no request and an empty `Vec`.
- [x] 2.2 Add `AlbumSummary { context: ContextRef, title: String, artists: String, cover_uri:
      Option<String> }` and `YMApi::albums(&self, ids: &[u64])` through `get_albums`, converting each
      `u64` to `u32` with a checked cast and skipping an id that does not fit, joining artist names
      the way `TrackSummary::from` does (`packages/ymapi/src/track.rs:40-46`), and re-ordering the
      answer to the requested id order as `YMApi::tracks` does (`client.rs:323-343`). Verify by unit
      tests: out-of-order answer re-sorted, an unanswered id dropped, an out-of-range id skipped.
- [x] 2.3 Add `PlaylistSummary { context: ContextRef, title: String, cover_uri: Option<String>,
      track_count: Option<u64> }` and `YMApi::own_playlists(&self)` through `get_all_playlists`, with
      `require_account()?` and the `Auth::Account { uid: Some(uid) }` guard `liked_track_ids` uses
      (`client.rs:294-300`), skipping a playlist with no title. Verify by a test asserting an
      authenticated client that has not read account status returns `ApiError::RequiresAccount`
      without issuing a request.
- [x] 2.4 Export the three summary types from `lib.rs`. Verify `cargo clippy -p ymapi --all-targets`
      is clean.

## 3. `packages/desktop` — the framework-free state

- [x] 3.1 Add `model/library_snapshot.rs` with `LibrarySnapshotState { Idle, Loading,
      Loaded(CollectionSnapshot), Failed }` and `HydrationState<T> { Idle, Loading, Loaded { expected:
      usize, items: Rc<[T]>, complete: bool }, Failed }`, plus the `Hydrated` key trait implemented
      for the three summary types. **No `gpui` import in this file.** Verify by unit tests
      constructed in a plain `cargo test` with no `App`.
- [x] 3.2 Implement `HydrationState::with_batch(answered) -> Option<Self>` merging by the snapshot's
      id order — an id no longer expected dropped, an already-hydrated id not added twice, the rest
      inserted at its position — mirroring `LibraryState::with_rows`
      (`model/library.rs:269-300`), plus `completed()` setting `complete: true`. Verify by unit
      tests: two batches interleaved out of order produce the requested order; a batch spliced into a
      non-loaded part answers `None`; a duplicate answer is not added twice.
- [x] 3.3 Add the accessors the grids need — `expected()`, `items()`, `is_loading()`, `has_failed()`,
      `is_complete()`, `is_empty_collection()` (loaded, complete, expects zero) — and register the
      module in `model/mod.rs`. Verify `cargo test -p desktop` for the new module.

## 4. `packages/desktop` — `LibraryVm`

- [x] 4.1 Add `viewmodel/library_vm.rs` with the `LibraryBackend` trait (four methods, token per
      call, boxed local futures) and `LiveLibrary`, which builds `YMApi::authenticated(&token)` per
      call and calls `api.account()` before `own_playlists`. Verify `cargo check -p desktop`.
- [x] 4.2 Add `LibraryVm` — no `Render` impl — holding `LibrarySnapshotState`, three
      `HydrationState` fields, one retained `Task` per fetch and a retained session `Subscription`,
      with the read accessors the tabs need. Verify by a test asserting the type does not implement
      `Render` (a doc test or a trait-bound compile check) and that all four task fields are
      retained, not detached.
- [x] 4.3 Implement `ensure_loaded`: no-op while loaded or loading; no request and no state claimed
      while anonymous; `Loading` set and notified before the first await; on success it publishes the
      snapshot, sets each part to `Loading` with its expected count and starts the three hydrations.
      Verify by headless tests with a stub backend: a second call issues no second request; anonymous
      issues none; the loading state is observable before the answer lands.
- [x] 4.4 Implement the hydrations: albums in chunks of `BATCH` (100) through `albums`, artists in
      chunks of 8 through `artists`, own playlists in one call; each chunk spliced with `with_batch`,
      stopping when it answers `None`; a chunk that failed ends *that part's* hydration by marking it
      complete with what arrived, while a first-chunk failure with nothing published marks the part
      `Failed`. Verify by tests: a mid-hydration failure keeps the arrived items and marks complete;
      albums failing leaves artists loaded; a superseded load publishes nothing further.
- [x] 4.5 Implement `retry` (re-runs the load from the snapshot), `clear` (all four states to `Idle`,
      all tasks dropped) and `watch_session` (observes `SessionVm`, loads on the transition into
      authenticated, clears on the transition out, ignores every other notify), copying the shape of
      `LikesVm::watch_session` (`viewmodel/likes_vm.rs:187-204`). Verify by tests: sign-out mid-flight
      leaves nothing from the previous account readable; an unrelated `SessionVm` notify issues no
      request.
- [x] 4.6 Add the `LibraryChanged` event and `EventEmitter` impl, emitted when the snapshot lands,
      when a part completes, and on `clear`. Verify by a test subscribing to it and counting emissions
      across one full load.
- [x] 4.7 Add `LibraryVm::set_global` / `LibraryVm::global` wrapping the entity in a private
      `GlobalLibrary`, as `LikesVm` does (`likes_vm.rs:352-374`), and export the type from
      `viewmodel/mod.rs`. Verify `cargo clippy -p desktop --all-targets` is clean.

## 5. Wiring

- [x] 5.1 In `main.rs`, construct `LibraryVm` with `LiveLibrary` beside `LikesVm`, install the
      global, and call `watch_session` once, after the session global is installed. Verify the app
      starts signed in and signed out with no panic (`cargo run -p desktop`).
      **Written and compiled; the run is not done.** The construction, the global and the one
      `watch_session` call are in `main.rs` beside `LikesVm`'s, and `cargo check --workspace` is
      clean. The agent that wrote this was not permitted to launch the GUI, so the two starts are
      still owed. The headless suite covers the same two paths against the seam: signing in loads
      exactly once (`a_second_collection_load_while_the_first_is_in_flight_issues_no_second_request`)
      and anonymous issues nothing (`an_anonymous_session_asks_for_no_collection`).
- [x] 5.2 Confirm nothing renders differently: no view, no `CollectionTab` change, no
      `is_implemented` change. Verify by `git diff --stat` showing no file under `views/` or
      `packages/ui/` changed, and by running the app and comparing Collection, Home and Search by eye.
      **The diff half is done:** no file under `packages/desktop/src/views/` or `packages/ui/`
      changed, and `model/collection.rs` is untouched. The by-eye comparison waits on 5.1's run.

## 6. Verification

- [x] 6.1 `cargo clippy --workspace --all-targets` clean and `cargo test --workspace` green.
- [ ] 6.2 *(not done — needs the GUI, which this agent was not permitted to launch.)* Run the app signed in with a temporary one-shot log of the loaded counts (artists, albums,
      own playlists, liked-tracks timestamp) from `LibraryVm`, confirm they match the account's real
      collection in the official client, then remove the log. Verify the artist grid's data arrives
      progressively by logging each chunk's arrival.
- [ ] 6.3 *(not done — needs the GUI.)* Run the app with the network disabled: confirm the snapshot fails as a state, the app stays
      usable, `retry` re-issues the request, and nothing panics.
- [ ] 6.4 *(not done as a GUI run; covered headlessly by
      `signing_out_mid_flight_forgets_the_account`.)* Sign out while the hydration is in flight: confirm no answer lands afterwards and every
      part returns to `Idle`.

## 7. Interface additions carried for the dependent tabs

Named here so the tab changes consume an interface rather than widen one; both are additive and
nothing else reads them yet.

- [x] 7.1 `LibraryVm` carries a fourth part, `liked_playlists: HydrationState<PlaylistSummary>`,
      filled from the snapshot's refs by the same `ensure_loaded` / `retry` / `clear` /
      `watch_session`, with the matching fifth `LibraryBackend` method. Named by
      `collection-playlists-tab`'s design as an addition that "can land in either change".
- [x] 7.2 `YMApi::liked_playlists(&[PlaylistRef]) -> Vec<PlaylistSummary>` behind it: the endpoint
      takes one owner and many kinds while the refs span many owners, so the refs are grouped by
      `uid`, one request goes out per owner, and the union is re-ordered back into the requested ref
      order. Probed live on 2026-09-02 (HTTP 200 for both owners this account likes from) and pinned
      as `fixtures/liked_playlists.json`.
- [x] 7.3 `HydrationState::get(&key)` answers a lookup **by artist id** off an index built at splice
      time, which is `collection-artists-tab`'s first open question. Its second — whether snapshot
      failure and part failure are one state or two — is answered *two*, and `retry` is the single
      command that recovers either.

## Merge note (main)

Merging `main` (`2026-08-30-open-albums-and-playlists`) into this branch found a second way to fetch
the account's liked albums and playlists. **Main's `YMApi::liked_albums`, `YMApi::playlists`, their
`LikedAlbumsResponse` / `LikedPlaylistsResponse` / `OwnPlaylistsResponse` wire types, `merge_playlists`
and the `LibraryEntries` state machine in `model/entries.rs` are dropped in favour of this change's
`collection/sync` snapshot and `LibraryVm`.** One request answers the whole collection, and the
Artists tab and the Overview already read it, so a second listing with its own fetch time would have
been a second answer to the same question.

What was kept from main's `ymapi/src/library.rs`: `LibraryEntry` and the `WireAlbum` / `WirePlaylist`
reductions behind it, because `ymapi::search` decodes album and playlist hits into that shape — that
is main's search feature and it stays. Their tests came across, rewritten to exercise `reduce`
directly now that the response wrappers are gone.

What was added from main that this change lacked: `YMApi::set_album_liked` and
`YMApi::set_playlist_liked`, the like/unlike endpoints behind the entity cards' heart, together with
`likes_path`, `playlist_like_id` and `account_uid`. `YMApi::post_form` is now one generic method
serving both the playlist-create call (two fields, answer decoded) and the like calls (one field,
answer discarded through `Envelope<IgnoredAny>`).

`packages/ymapi/tests/live_likes.rs` reads its album round trip back through `collection_snapshot()`
instead of the deleted `liked_albums()`, so the live probe confirms the listing the app actually
renders.
