## Why

`recently-listened-shelf` puts the account's real recently played albums and playlists on Home, each
card carrying the identity the service names for it — and nothing opens them. The design has drawn
the destination since before either change: `Screen - Playlist` (`Nxmf4`) is a full screen with a
cover, a title, a description, a metadata line, a play / like / more action row, an in-playlist
search field and a track list built from the existing `TrackRow` component.

Nothing in the app can express that destination today. `Route` is a four-variant enum of rail
destinations (`packages/desktop/src/model/route.rs:6-13`); every route is reachable from the rail,
every route is a singleton view constructed once in `AppLayout::new`, and no route carries a
parameter. A playlist screen is the first route that is *about something* — it needs an argument, it
is reached from content rather than from the rail, and it needs a way back.

Both endpoints it needs answer today, probed live on 2026-08-29:
`GET /users/{uid}/playlists/{kind}` → HTTP 200 with title, description, owner, `trackCount`,
`durationMs`, `likesCount`, cover and the full `tracks` array; `GET /albums/{id}/with-tracks` →
HTTP 200 with title, artists, `trackCount`, cover, `likesCount`, `year` and `volumes`.

## What Changes

- **`ymapi`** gains `YMApi::context_detail(ContextRef)` returning one `ContextDetail` — kind, title,
  description or artists, owner, counts, total duration, cover path and the ordered
  `Vec<TrackSummary>` — reading `users/{uid}/playlists/{kind}` for a playlist and
  `albums/{id}/with-tracks` for an album, through the same hand-written-model path the landing
  reductions use and for the same reason.
- **`Route` gains a parameterised variant** `Route::Context(ContextRef)`, and `AppVm` gains the
  route it would return to, so the screen's back control has a destination that is the route the
  user actually came from rather than a hardcoded Home.
- **A new route view** `views/playlist.rs` plus `PlaylistVm`, rendering the designed screen: hero
  with cover and metadata, play / like / more actions, the in-playlist filter field, and the track
  list. The list is windowed, because its length is a service response and `render-performance`
  requires that.
- **`PageHeader` gains an optional back control** before the title, matching `Header Crumb`
  (`vNwhh`) — an `arrow-left` glyph and the page title on one line.
- **The Home rail becomes clickable**: `ShelfCard::on_activate` is wired to navigation, which is the
  one line `recently-listened-shelf` deliberately left out.
- **Playing the screen** hands the whole ordered track list to `PlayerVm::play_queue`, so the
  transport advances through the playlist rather than stopping after one track — the same shape
  `play_wave` already uses.

## Impact

- `packages/ymapi`: new `detail.rs`, `client.rs`, `lib.rs`.
- `packages/desktop`: `model/route.rs`, `model/playlist.rs`, `viewmodel/app_vm.rs`,
  `viewmodel/playlist_vm.rs`, `views/playlist.rs`, `views/home.rs`, `main.rs`.
- `packages/ui`: `page.rs` (`PageHeader::back`), `icon.rs` (`arrow-left`).
- Capability deltas: new `playlist-screen`; `app-shell`, `page-header`, `home-feed`.
