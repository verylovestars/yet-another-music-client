## Why

The Collection route is the emptiest screen in the app. `packages/desktop/src/views/collection.rs` renders a `PageContainer` whose only content is `CollectionVm::sections(signed_in)` — a list that contains at most one entry, `CollectionSection::Favorites`, whose whole rendering is a bold English word "Favorites" (`packages/desktop/src/features/favorites/mod.rs`, 21 lines). There is no tab row, no track, no count, no play action. `guest-mode` froze that deliberately: its requirement *"Collections sections are structural placeholders in this change"* forbade any content request from this route.

The design replaces that screen entirely (`design/ym-app-design.md` §5): a toolbar of four tabs — `Треки`, `Альбомы`, `Плейлисты`, `Артисты` — a live count, a `"Слушать всё"` pill, and a full-width list of TrackRows. The account's liked tracks are the one part of this the API can actually serve today: `YMApi::liked_track_ids()` already wraps `GET /users/{uid}/likes/tracks`, and `TrackSummary` already carries title, artists, cover uri and duration. Nothing renders them.

This change turns Collection into the first screen in the app backed by real account data, and lifts the placeholder freeze it was under.

## What Changes

- **Toolbar.** A tab row (`Треки` / `Альбомы` / `Плейлисты` / `Артисты`) and an actions cluster (a count and the `"Слушать всё"` pill) become the first child of the Collection scroll area, laid out exactly as §5 specifies.
- **Selected tab becomes observable state** on `CollectionVm`. `CollectionSection` and `CollectionVm::sections(signed_in)` are replaced by a `CollectionTab` enum and a selected-tab command; `features/favorites` is deleted.
- **`Треки` is backed by the real account library.** `CollectionVm` gains an async command that reads the account uid, fetches liked track ids, and hydrates their metadata in batches. Loading, loaded, empty and failed are explicit states on the ViewModel, each with its own rendering.
- **`Альбомы`, `Плейлисты` and `Артисты` ship a visibly provisional placeholder**, not an empty list. `yandex-music` 0.7.0 has no `get_liked_albums` / `get_liked_artists` / `get_liked_playlists`; the reachable route is `collection_sync`, which returns bare ids and would need a second fan-out per tab, and the design specifies no card layout for any of the three. Both facts are recorded in `design.md`. Nothing in this change may present an unimplemented tab as an empty collection.
- **TrackRow rendering at full width.** Collection consumes the `TrackRow` widget defined by the sibling `home-feed` change (cover 40 radius 6, title 13/500, artist 12/normal `text-tertiary`, `heart` 16, duration 12/normal; row radius 8, padding [7,10], gap 14, hover `hover-overlay`).
- **Row activation sets player state.** Activating a row, and pressing `"Слушать всё"`, both call one new `PlayerVm` command that takes the ordered track ids and a start index. No audio is decoded or played — that stays a non-goal.
- **The heart unlikes.** Every row in `Треки` is liked by definition, so the only reachable transition is *unlike*. `yandex-music` 0.7.0 does expose `remove_liked_tracks`, so this is wrapped rather than stubbed.
- **Session behaviour.** `Треки` is account-bound. An anonymous user gets the same toolbar and a sign-in invitation in place of the list — never an error, never an empty collection. Signing in refills the list without re-navigation; signing out clears it.
- **New Russian copy** for loading, empty, failure, retry, the guest invitation and the provisional tabs. Every string is an extension beyond the design, and `design.md` records it as such.

## Capabilities

### New Capabilities

- `collection-library`: the Collection route's tabbed library — tab selection and its scroll semantics, the liked-tracks list and its loading/empty/failure states, the derived count and its Russian pluralisation, row activation and unliking, `"Слушать всё"` queue definition, and the anonymous form of the whole surface.

### Modified Capabilities

- `guest-mode`: two requirements change. *"Collections renders the same structure minus Favorites"* is restated against the tab layout that replaces sections — the removal now applies to the account-bound body of `Треки`, and what takes its place is the sign-in invitation that `guest-mode`'s own *"Anonymous state is never a dead end"* already demands. *"Collections sections are structural placeholders in this change"* is superseded: `Треки` performs a real content request, and the requirement is restated to confine placeholder rendering to the three tabs that have no implementation yet, with a mandatory provisional marker.

## Impact

**Packages touched:** `packages/ymapi`, `packages/desktop`. `packages/ui` is touched only if `home-feed` has not yet landed the shared `TrackRow` widget there; this change adds no widget of its own.

- `packages/ymapi` — two new wrappers, both over methods that already exist in `yandex-music` 0.7.0:
  - `YMApi::tracks(&self, track_ids: &[String]) -> Result<Vec<TrackSummary>, ApiError>` — wraps `YandexMusicClient::get_tracks(&GetTracksOptions::new(..))` (`POST /tracks`). Not account-bound. Returns summaries reordered to match the requested id order, because the endpoint does not promise response order.
  - `YMApi::unlike_track(&self, track_id: &str) -> Result<(), ApiError>` — wraps `YandexMusicClient::remove_liked_tracks(&RemoveLikedTracksOptions::new(uid, [track_id]))` (`POST /users/{uid}/likes/tracks/remove`). Account-bound, guarded by `require_account()` and by the cached `uid`, exactly like the existing `liked_track_ids()`. The vendor method returns a revision `u64`; the wrapper discards it.
  - Deliberately **not** wrapped, and recorded in `design.md`: `collection_sync`, `get_albums`, `get_artist`, `get_playlists`, `add_liked_tracks`. No endpoint is invented.
- `packages/desktop` —
  - `model/collection.rs`: `CollectionSection` is replaced by `CollectionTab { Tracks, Albums, Playlists, Artists }` with `label()`, `requires_account()` and `is_implemented()`; a new `model/track_count.rs` holds the Russian pluralisation of `трек`.
  - `viewmodel/collection_vm.rs`: `CollectionVm` becomes a stateful entity — selected tab, a `LibraryState` for the tracks tab, the retained `Task` handle, and the commands `select_tab`, `load_tracks`, `retry`, `unlike`, `play_all`, `clear`.
  - `viewmodel/player_vm.rs`: one new command that accepts an ordered queue and a start index.
  - `views/collection.rs`: the toolbar, the four tab bodies, and the state renderings.
  - `features/favorites/` is deleted.
  - `headless.rs`: `collections_renders_in_both_session_states` is rewritten against tabs, and new `#[gpui::test]` cases cover tab switching, sign-out clearing and state transitions.
- Depends on `design-tokens-and-theme` (every token and type ramp quoted here), `app-shell-redesign` (the content card and the scroll area this route renders into), and `page-header-and-search` (the fixed header row that supplies the `"Коллекция"` title; removing the sticky header is that change's work, not this one). Reuses the `TrackRow` widget defined by `home-feed`.
- Out of scope: the header/search row, the shell, and the player bar's internals. This change calls one player command and renders nothing inside the player bar.
