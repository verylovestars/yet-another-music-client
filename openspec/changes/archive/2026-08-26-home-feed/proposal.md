## Why

`packages/desktop/src/views/home.rs` is nine lines long and renders `div().size_full()`. Home is the app's default route, so the first thing every user sees is an empty white card. The archived `guest-mode-and-auth` change left it that way on purpose — `landing3` returns HTTP 400 without a bound account, so there was no anonymous feed to render — but "no feed" was allowed to become "nothing at all".

`design/ym-app-design.md` §4 designs the screen: a wave hero, a shelf of six cards under `"Собрано для вас"`, and `"Недавно прослушанное"`. It also designs two components — `ShelfCard` and `TrackRow` — that `collection-library` and `page-header-and-search` both reuse, so where they live and what shape they take is decided here whether or not we mean to decide it.

The API constraint has not gone away, so this change states plainly what it does about it: the designed content is the baseline every session gets, real landing and rotor data replaces it when an account is bound, and the difference is visible to the user rather than implied.

## What Changes

- **Home renders.** Three sections at gap 19 inside the content card's scroll area: the wave hero, the shelf `"Собрано для вас"`, `"Недавно прослушанное"`. All three paint before any request settles, in every session state.
- **Wave hero** — `h 126`, `radius-l 12`, gradient `hero-a → hero-b` at 270°, clipped. Copy `"Моя волна"` 26/700 and `"Бесконечный поток, который подстраивается под вас"` 13/normal `text-secondary`. A primary pill (fill `accent`, radius 20, padding [9,16], gap 7, icon `play` 14 + `"Слушать"` 13/600) and two chips `"Под настроение"` / `"По жанру"` (fill `chip-surface`, 1px `border-hairline`, radius 20, padding [8,13], 12/normal). Hero art 126×126 with the `#FFD02B → #FFEFA8` 135° gradient and a centred `audio-lines` glyph 52 at `#1A1A1ACC`.
- **`"Слушать"` branches on the session.** Authenticated: request the wave from rotor and put its first track in the transport. Anonymous: no request is issued, and the control offers the sign-in route the `guest-mode` spec already requires, with a one-sentence reason. It is never disabled and never inert.
- **The two chips are provisional stubs.** They render, are visibly marked as not yet functional, and change nothing — the same treatment the archived change gave its Language and Appearance pickers.
- **Shelf `"Собрано для вас"`** — header 15/700 with a trailing `"Все"` 12/normal `text-secondary`; row `h_flex gap 20, justify space_between` of six `ShelfCard`s. One declared source precedence: the account-bound landing block when authenticated and the fetch succeeded, the six designed placeholder cards otherwise. Placeholders are marked provisional rather than presented as personalised data. Real entities are never topped up with placeholders to reach six.
- **`"Недавно прослушанное"`** — title 15/700, then `h_flex gap 21` of two `v_flex` columns of two `TrackRow`s. The four designed rows, in both session states, marked provisional. No play-history endpoint exists in `yandex-music` 0.7.0 and none is invented; no queue, chart or search result is substituted; no local history is recorded, because with audio output a non-goal nothing has been played.
- **`ShelfCard` and `TrackRow` become shared widgets in `packages/ui`** — stateless `RenderOnce` structs taking data through a builder API and reporting intent through callbacks, holding no ViewModel. `TrackRow` exposes activation and like as two separate callbacks. Both have a `hover-overlay` hover fill and `min_w_0` on their text column.
- **Loading, failure and anonymous each get a designed form.** In-flight work is readable from Home's ViewModel; a failed fetch is a state that falls back to placeholders and offers a retry; `ApiError::RequiresAccount` renders as the anonymous form rather than as a failure.
- **Covers are flat tints.** No remote image is fetched in this change. `cover_uri` is carried through the data unresolved.
- `packages/ymapi` gains the two endpoint wrappers Home needs and loses the one it supersedes.

## Capabilities

### New Capabilities

- `home-feed`: what the Home route shows and does — the three designed sections, the wave hero's session-dependent primary action, the shelf's content-source precedence, the placeholder-versus-real-data honesty rule, the shared `ShelfCard` / `TrackRow` contract, and Home's loading, failure and anonymous forms.

### Modified Capabilities

None. This change adds requirements under a new capability and contradicts none of `app-state`, `account-session`, `guest-mode` or `account-menu`.

It is bound by three of them and stays inside all three: `app-state` ("async results re-enter state through the ViewModel", "in-flight work is observable", "failure is a state, not a panic", "the ui package stays free of ViewModels"); `guest-mode` ("main screen is reachable without an account", "anonymous browsing uses only token-less endpoints", "anonymous state is never a dead end"); `account-session` (the session is read, never duplicated).

## Impact

**Packages touched:** `packages/ymapi`, `packages/ui`, `packages/desktop`.

- **`packages/ymapi`** — two new wrappers, one deletion, one new summary type. Nothing here is speculative; each is called by exactly one thing on Home.
  - **Added** `YMApi::shelf_entries() -> Result<Vec<ShelfEntry>, ApiError>` — account-bound. Wraps `YandexMusicClient::get_landing(&GetLandingOptions::new([LandingType::PersonalPlaylists]))` and reduces `Landing.blocks[].entities[].data` to `ShelfEntry`.
  - **Added** `YMApi::wave_tracks() -> Result<Vec<TrackSummary>, ApiError>` — account-bound. Wraps `YandexMusicClient::get_station_tracks(&GetStationTracksOptions::new("user:onyourwave").settings2(true))` and maps `StationTracks.sequence[].track` through the existing `From<&Track> for TrackSummary`.
  - **Added** type `ShelfEntry { id: String, title: String, subtitle: Option<String>, cover_uri: Option<String> }` — the `ymapi`-owned reduction of a landing entity, keeping `yandex_music::model` out of every other package. `subtitle` is optional because `Playlist.description` is.
  - **Removed** `YMApi::landing_block_count()` — superseded by `shelf_entries()`. Deleted rather than deprecated; nothing renders a count.
  - No new dependency. Both wrappers use methods already present in the pinned `yandex-music` 0.7.0.
- **`packages/ui`** — two new shared widgets plus the tokens they need.
  - New `ShelfCard` and `TrackRow`, both `RenderOnce` deriving `IntoElement`, consumed by this change and by `collection-library` and `page-header-and-search`.
  - Icons `play`, `heart` and `audio-lines` must resolve. `heart` and `play` are already embedded; `audio-lines` is one of the nine files `design-tokens-and-theme` adds. Every glyph is its own SVG file — GPUI cannot resolve `<use href>` — and each element sets its own `text_color`, because `svg()` rasterises to an alpha mask and paints nothing without one.
  - Colour and spacing tokens come from `design-tokens-and-theme`; this change consumes them and does not define them.
- **`packages/desktop`** — `views/home.rs` grows from a placeholder into the real screen; a new route-scoped `HomeVm` in `viewmodel/`; new model types for the shelf item and the section source state. The session and player ViewModels are read, not duplicated. New `#[gpui::test]` cases in `headless.rs`.
- **No new workspace dependency**, and no change to the window, the rail, the header row, the player bar or Collection.

**Depends on:** `design-tokens-and-theme` (colour tokens, Inter, the `audio-lines` icon) and `app-shell-redesign` (the content card and scroll area Home renders into).

**Consumed by:** `collection-library` and `page-header-and-search`, which both reuse `TrackRow`; `collection-library` also reuses `ShelfCard`.

**Explicitly out of scope:** the shell and rail, the header and search row, the player bar, Collection, audio decode and output, remote cover-image loading, and functional mood/genre pickers.
