## Context

Five surfaces from the Collection redesign — the Overview artists shelf, the Overview playlists
shelf, and the `Артисты`, `Альбомы` and `Плейлисты` grids — describe one account's collection. Each
one is a separate change, implemented by a separate agent, applied in an unspecified order. If any of
them fetches for itself, opening Collection costs three to five requests for one answer, and the
first thing a user notices is three grids disagreeing about how many artists they like.

This change writes the answer once and nothing else. It is deliberately the least visible change in
the graph: it ships no view.

### Evidence: what the vendored crate actually exposes

Read from `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/yandex-music-0.7.0/src`. **These
shapes are read from the crate source, not probed against the live service** — unlike
`playlist-screen`, whose endpoints were captured on 2026-08-29. Task 1.1 probes them and pins
fixtures before anything is built on top.

| Need | Crate method | Wire form | Answer shape |
|---|---|---|---|
| The collection | `collection_sync(&CollectionSyncOptions)` | `POST collection/sync`, JSON body of per-section options | `Collection { liked_albums, liked_artists, liked_clips, liked_playlists, liked_tracks }`, each `Option` (`model/collection/mod.rs:16-23`) |
| Liked albums | — | — | `LikedAlbum { album_id: u64, timestamp }` (`liked_albums.rs:14-19`) |
| Liked artists | — | — | `LikedArtist { artist_id: u64, timestamp }`, plus a `disliked` list (`liked_artists.rs:10-20`) |
| Liked playlists | — | — | `LikedPlaylist { composite_data: { uid: u64, kind: u32, timestamp }, info }` (`liked_playlists.rs:11-30`) |
| Liked tracks | — | — | `LikedTrack { track_id: String, album_id, timestamp }` (`liked_tracks.rs:16-21`) |
| One artist | `get_artist(&GetArtistOptions)` | `GET artists/{id}` | `ArtistInfo { artist: Artist { id, name, cover, .. }, .. }` (`api/artist/get_artist.rs:26-28`) |
| Many albums | `get_albums(&GetAlbumsOptions)` | **`POST albums`**, form field `album-ids` (comma-joined), ids typed `u32` | `Vec<Album>` (`api/album/get_albums.rs:26-40`) |
| Own playlists | `get_all_playlists(&GetAllPlaylistsOptions)` | `GET users/{uid}/playlists/list` | `Vec<Playlist { kind: u32, uid, title, cover, track_count, .. }>` (`api/playlist/get_all_playlists.rs:23-32`) |

Four things in that table shape the design.

1. **There is no batch artist endpoint.** `artists/{id}` is the only form. A collection with 120
   liked artists is 120 requests, and that is not a detail that can be hidden.
2. **`get_albums` is a `POST` with form data, not the query string** `albums/?album-ids=` the brief
   named. The crate's `Endpoint` impl sets `METHOD: POST` and `with_form_data([("album-ids", ..)])`.
   Same endpoint, same semantics, different verb — worth saying because a reader checking the wire
   traffic against the brief would otherwise think something was wrong.
3. **The batch takes `u32` ids while `collection/sync` answers `u64`.** The conversion is checked and
   an id that does not fit is dropped, never truncated.
4. **The sync answer has no collection-level "liked tracks updated at".** `LikedTracksCollection`
   carries `info { revision, checksum }` and a per-entry `timestamp` — a revision is a counter, not a
   date. See decision 3.

## Goals / Non-Goals

**Goals.** One request for the account's collection, per session. Bare ids turned into what a card
draws. One observable owner, shaped like the one this app already has for likes. A seam the headless
suite can drive through every state. Zero rendered change.

**Non-Goals.** Any view (four sibling changes own those). Hydrating *liked* playlists — the snapshot
publishes their refs and `collection-playlists-tab` hydrates them through `users/{uid}/playlists?kinds=`,
because that tab is the only surface that needs them and it needs them alongside its create-card and
its own-playlist list. Creating, renaming or deleting a playlist. Disliked artists (the sync answers
them; nothing in the design draws them). Clips. Persisting the snapshot to disk. Revision-based
incremental sync (decision 8).

## Decisions

### 1. One entity, four states per part, shaped like `LikesVm`

`LibraryVm` is a non-`Render` entity — that absence is the whole of what makes it a ViewModel — held
in a global that *wraps* the entity rather than one holding the data, exactly as `LikesVm` and
`SessionVm` are (`packages/desktop/src/viewmodel/likes_vm.rs:352-374`). A global holding the data
directly is not auto-tracked, and a grid reading it in `render` would silently never repaint.

State is one snapshot plus three parts, in `model/library_snapshot.rs` with no `gpui` import:

```rust
pub enum LibrarySnapshotState { Idle, Loading, Loaded(CollectionSnapshot), Failed }

pub enum HydrationState<T> {
    Idle,
    Loading,
    Loaded { expected: usize, items: Rc<[T]>, complete: bool },
    Failed,
}
```

`expected` is the id count from the snapshot, so a grid's header count is right from the first frame
after the snapshot lands rather than creeping upward as answers arrive — the same reason
`LibraryState::Loaded` keeps `ids` beside `rows` (`packages/desktop/src/model/library.rs:13-26`).
`complete` is what separates "this account likes no artists" from "not hydrated yet", which is the
difference between an empty state and a skeleton.

Three parts rather than one aggregate state: albums can fail while artists succeed, and one enum over
all three would force a shared verdict on three independent fetches.

*Alternative rejected — one `HydrationState` per tab, owned by each tab's ViewModel.* That is four
owners of one account's collection, which is the problem this change exists to solve.

### 2. Splicing, not replacing — the merge rule is already written down

`HydrationState::with_batch(answered)` merges a batch into whatever the part currently holds, keyed
by the snapshot's id order: an id no longer in the plan is dropped, an already-hydrated id is not
added twice, everything else is inserted at its position. This is `LibraryState::with_rows`
(`model/library.rs:269-300`) with a different element type, and it is written down there at length —
including why re-publishing the requested snapshot instead is how a concurrent mutation gets undone.
The generic form takes a key through a small `Hydrated` trait (`type Key: Eq + Hash`) so the artist's
`u64`, the album's and playlist's `ContextRef` all use one implementation.

### 3. `liked_tracks_updated_at` is derived from the entries, and the sync section is fetched for that alone

There is no collection-level timestamp (evidence, point 4). So the snapshot requests the liked-tracks
section and reduces it to `liked.iter().map(|t| t.timestamp).max()` — the newest like — and to
nothing else. `liked-tracks-screen` renders it as `"Обновлён …"` and omits the clause when it is
absent, which is what the spec's "no date is substituted" scenario protects.

The ids in that section are dropped at the boundary and never reach a caller. `track-likes` requires
the liked set to have exactly one owner and requires that no surface derive likedness from another
ViewModel's list; publishing a second copy here would be a second owner with a different fetch time,
and the two would disagree the moment a heart is toggled.

*Alternative rejected — omit the liked-tracks section from the request.* Then the hero has no
"Обновлён" line at all, and the design draws one. *Alternative rejected — take the section's
`revision`.* It is a counter; rendering it as a date is inventing one.

*Cost, stated plainly:* the liked-tracks section is the largest part of the answer — one entry per
liked track, thousands for a heavy account, ids and timestamps only. Task 1.1 measures it; if it
dominates the response, decision 8's revision option is the escape hatch.

### 4. Artists: one request per id, several at a time, published as they land

No batch form exists. So `YMApi::artists(&[u64])` takes a *chunk* of ids and issues one
`artists/{id}` per id inside a single `run(..)` on this crate's tokio runtime, spawning them together
and awaiting the handles — `tokio` is already a dependency with `rt-multi-thread`, and no `futures`
crate is added for a `join_all`. A per-id failure yields no entry rather than failing the chunk.

`LibraryVm` drives the chunking (8 ids at a time) and splices each answered chunk, so a grid of 120
artists fills progressively instead of showing a skeleton for the duration of 120 round trips. The
chunk size is a constant beside `CollectionVm`'s `BATCH` (`viewmodel/collection_vm.rs:14`) and is
about politeness to the service, not about payload size: unlike a batch endpoint, every one of these
is a separate connection.

*Alternative rejected — all ids at once.* 120 simultaneous requests from a desktop client is the kind
of thing an unofficial API notices. *Alternative rejected — strictly sequential.* 120 sequential
round trips at ~100 ms is twelve seconds before the last card appears.

### 5. `ContextRef` is reused; only the artist gets a bare id

`AlbumSummary` and `PlaylistSummary` carry `context: ContextRef` — the `Copy`, parse-once route value
that already exists (`packages/ymapi/src/recent.rs:15-21`) — so a card's activation is
`AppVm::navigate(Route::Context(card.context))` with nothing re-parsed and nothing re-assembled.
`ArtistSummary` carries a bare `u64`, because there is no artist route to carry: `Route` has no
artist variant and `ContextRef` is `Playlist | Album` only. `collection-artists-tab` says so out
loud and draws inert cards; inventing an artist `ContextRef` here would hand it a route that goes
nowhere.

`PlaylistRef { uid: u64, kind: u64 }` on the snapshot is the same pair `ContextRef::Playlist` holds,
kept as its own name because the brief fixes it and because a *liked* playlist ref is a plan for a
future request, not yet a card. It converts into `ContextRef::Playlist` in one `From` impl. The
vendor types `kind` as `u32` here and `ContextRef` takes `u64`; the widening is lossless.

### 6. `LibraryBackend`, and the token as a parameter

```rust
pub trait LibraryBackend: 'static {
    fn snapshot(&self, token: AccessToken) -> SnapshotFuture;
    fn artists(&self, token: AccessToken, ids: Vec<u64>) -> ArtistsFuture;
    fn albums(&self, token: AccessToken, ids: Vec<u64>) -> AlbumsFuture;
    fn own_playlists(&self, token: AccessToken) -> PlaylistsFuture;
}
```

Boxed local futures, one method per fetch, token per call — the shape and the reasoning are
`LikesBackend`'s (`viewmodel/likes_vm.rs:27-35`): the token is a parameter because the session can
change under a long-lived entity, and a client built once would keep using the token the app started
with. `LiveLibrary` calls `api.account()` before `own_playlists`, for the reason written at
`likes_vm.rs:44-49` — every uid-addressed endpoint learns its uid from account status, and a client
that has not asked is refused by `require_account` before a request goes out, which would render as a
failure and read as a bug to a user who is plainly signed in.

`collection_sync` is *not* uid-addressed — the endpoint is `collection/sync` with no path parameter —
but it is still account-bound, so `require_account()` guards it in `client.rs` the way
`shelf_entries` is guarded (`packages/ymapi/src/client.rs:425`).

### 7. Latest-wins by retained tasks, and no generation counter

One `Task` field for the snapshot and one per part. Reassigning a field drops the previous task,
and dropping a GPUI task cancels it — which is where latest-wins comes from, with nothing to compare
a late response against. `clear` drops all four, which is what stops an answer for the previous
account from landing on the next one. Each hydration chunk re-checks that the part it is splicing
into is still the one it started from, and stops when it is not; that check is `with_batch`
answering `None`, exactly as `apply_batch` reads it today (`viewmodel/collection_vm.rs:288-296`).

The session watch is `cx.observe` on `SessionVm` reacting to the *transition*, not the state, and is
retained in a named field — a `Subscription` bound to `_` is dropped immediately and delivery stops
with no error, no warning and no panic.

### 8. Full sync every session; no revision bookkeeping

`CollectionSyncOptions` accepts a `revision` per section and answers only what changed since. This
change sends `all_values_required(true)` with no revision and takes the whole collection. Storing
revisions means persisting them, invalidating them on sign-out, and reconciling a delta against a
list this app does not keep between runs — a cache with no store behind it. The full answer is bare
ids; it is small enough that the saving would buy nothing a user could perceive.

### 9. GPUI constraints that actually bear on this change

Almost none, and that is the point of it shipping no view. Two do:

* **A notify is what paints, and reading in `render` is the subscription.** The tab views this
  unblocks read `LibraryVm` in `render` and need no `cx.observe`; every command here notifies in the
  method that mutated. The `EventEmitter` this ViewModel carries (`LibraryChanged`, emitted when the
  snapshot lands, a part completes, or the library clears) exists for the one case reading cannot
  serve: a surface that *caches* something derived — `collection-artists-tab` memoises a row
  partition through `ItemSizes` — and must invalidate it once rather than re-derive it per frame.
* **A redraw requested during the draw phase is discarded.** So no surface may call `ensure_loaded`
  from `render`; the tab changes call it from their route-arrival path, which is where
  `CollectionVm::load_tracks` is called from today.

The rest of the usual list — no z-index, no `position: sticky`, no backdrop filter, alpha-mask svg
tinting — belongs to the changes that draw the cards, and each of them states it.

## Risks / Trade-offs

* **The vendor's collection models are strict, and one missing field fails the whole answer.**
  `LikedPlaylist` requires `compositeData.uid/kind/timestamp` *and* `info.revision/snapshot`;
  `LikedAlbumsCollection` requires `info` and `values.liked`. Any one absent field fails
  `serde_json::from_value::<Collection>` and the snapshot fails entirely — the same class of defect
  that made `get_landing` unusable and forced the hand-written models in `shelf.rs`. → Task 1.1 probes
  the live answer and pins it as a fixture before anything is built on it. If a section will not
  parse, the escape hatch is the one this crate has taken twice: hand-written, fully-optional models
  in `ymapi` reading the same endpoint through `self.http()`, with a section that will not read
  reduced to an empty list rather than to a failure. That fallback is written into task 1.2, not left
  to be discovered.
* **120 liked artists is 120 requests.** → Chunked at 8, published progressively, and a per-id
  failure costs one card. If the service rate-limits, the visible result is a partially filled grid
  rather than a failure — which is the correct rendering of what happened, but it is worth stating
  that this capability can succeed *partially* in a way the tracks list never did.
* **The liked-tracks section may be the bulk of the response for one timestamp.** → Measured in task
  1.1. If it is disproportionate, the fallback is to request that section with a `revision` of `0`
  and `all_values_required(false)` and accept that the timestamp is absent for accounts the service
  answers thinly for — the screen already omits the clause when it is absent.
* **`u64` → `u32` for the album batch.** → Checked conversion, id skipped on overflow, covered by a
  unit test. Real album ids are far below the boundary; the check is there so the failure mode is a
  missing card and not the wrong one.
* **This change is unobservable when applied alone.** Nothing on screen changes, so a broken snapshot
  is invisible until a tab change lands on top of it. → The verification tasks include a temporary
  debug assertion run (task 6.2) that prints the loaded counts once, plus fixture-driven tests that
  do not need a view.

## Migration Plan

Additive. No existing type changes shape, no existing request moves, `CollectionTab` and every view
are untouched, so there is nothing to migrate and no data to convert. Rollback is reverting the
change: the four dependent tab changes are not applied yet, and until they are, nothing reads
`LibraryVm`.

Application order inside the change: `ymapi` first (tasks 1–2, verifiable on their own by
`cargo test -p ymapi`), then the framework-free model (task 3), then the ViewModel (task 4), then the
one wiring line in `main.rs` (task 5).

## Open Questions

* Does `collection/sync` answer sections the request did not name? The options struct skips absent
  sections when serialising, and the response model has every section as `Option` — so a request for
  four sections most likely answers four. Task 1.1 confirms it; nothing in the design depends on the
  answer, since absent sections reduce to empty lists.
* Does `users/{uid}/playlists/list` include the account's `Мне нравится` pseudo-playlist (kind 3)? If
  it does, `collection-playlists-tab` will want it filtered out — the Liked screen is its own card on
  Overview. Recorded here rather than decided, because the filtering belongs to the surface that
  draws the list, and this change publishes what the service says.
* Should the snapshot expose disliked artist ids? The sync answers them and no design surface draws
  them. Left out until one does.
