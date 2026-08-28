## Why

1. Nothing in this app has ever drawn a picture of anything. Every cover — track rows, shelf
   cards, the player bar's now-playing square — is a solid rectangle: `ui/src/track_row.rs:166-173`
   and `ui/src/shelf_card.rs:101-115` both render `div().bg(self.tint.unwrap_or(tokens.cover_placeholder))`,
   and `desktop/src/features/player/player_view.rs:313-340` renders `div().bg(rgba(0xD8D4CCFF))`.
   The only two `img()` calls in the workspace are in `ui/src/avatar.rs:152` and `:187`, and both
   point at files compiled into the binary.

2. The data has been sitting there unused since the first change. `ymapi::TrackSummary::cover_uri`
   (`ymapi/src/track.rs:14`) and `ymapi::ShelfEntry::cover_uri` (`ymapi/src/shelf.rs:17`) are
   populated on every fetch and read by nobody. The field's own doc comment says so: *"carried
   unresolved … nothing in this workspace loads remote images yet."* Three shipped specs write that
   absence into SHALL language — `home-feed` §"Covers render as flat tints in this change",
   `collection-library` §"Covers do not diverge from Home", `player-bar` §"The cover square is a
   flat placeholder in this change" — and `render-performance/design.md:229` lists remote image
   loading as a Non-Goal that is *"still unowned"*. This change claims it.

3. The naive way of claiming it is a defect, not a feature. GPUI's default image path memoises
   every decoded bitmap in `App::loading_assets`, an unbounded `FxHashMap` that is only ever
   emptied by an explicit `remove_asset` call (`gpui-0.2.2/src/app.rs:548, 1998-2024`). A liked
   collection of 1369 tracks scrolled end to end would leave 1369 decoded RGBA bitmaps resident
   forever — at 100×100 that is ~55 MB of texture memory that nothing frees. `RetainAllImageCache`,
   the one cache GPUI ships, is documented as LRU and implemented as a plain `HashMap` with no
   eviction at all (`gpui-0.2.2/src/elements/image_cache.rs:227-228`). Neither is acceptable next
   to a capability whose spec already forbids per-frame cost proportional to the collection.

4. There is also no transport. `main.rs:39` is `Application::new().with_assets(Assets)` with no
   `.with_http_client(..)`, so `cx.http_client()` is GPUI's `NullHttpClient`, whose `send` is
   `bail!("No HttpClient available")` (`gpui-0.2.2/src/app.rs:2343-2357`). Every remote `img()`
   in this binary fails today, silently, as a missing element.

## What Changes

- **A cover URL becomes a resolvable thing.** `packages/ymapi` gains `CoverSize` and
  `cover_url(cover_uri, size) -> Option<String>`, which substitutes the service's literal `%%`
  size template and prepends the scheme. The `%%` substitution is written down exactly once, in
  the crate that already owns every other piece of vendor URL shape.

- **`packages/ymapi` gains a cover byte fetch.** `fetch_cover(url) -> Result<Vec<u8>, ApiError>`
  runs on the crate's existing tokio bridge (`ymapi::run`, `ymapi/src/runtime.rs:40`) over a
  pooled `reqwest::Client`. No second HTTP stack, no second TLS stack, no second runtime, and
  GPUI's `HttpClient` seam is left unused rather than implemented — a remote cover never becomes
  a `Resource::Uri` that GPUI itself fetches.

- **A bounded two-tier cover cache lands in `packages/desktop`.** `CoverCache` implements
  `gpui::ImageCache` and is mounted once, ambiently, on the shell's root element
  (`div().image_cache(..)`, `gpui-0.2.2/src/elements/div.rs:1252`), so every `img()` anywhere
  under it resolves through it with no per-call-site plumbing. Tier one is a byte-budgeted LRU of
  decoded `Arc<RenderImage>` that releases the GPU texture through `cx.drop_image` on eviction.
  Tier two is a size-budgeted directory of encoded bytes under `dirs::cache_dir()`, so a cover
  survives a restart and a second launch draws it without touching the network.

- **Loading is demand-driven, bounded and negative-cached.** A cover is requested only when an
  element that wants it is actually laid out, which is what makes Collection's windowed list
  fetch the visible rows and nothing else. Concurrent fetches are capped. A failure is a cached
  state, not a retry loop: a 404 is recorded and never re-requested until it is evicted.

- **`ui::TrackRow` and `ui::ShelfCard` gain a `cover` slot.** `packages/ui` still does no I/O and
  still knows nothing about caches or ViewModels — the widgets take an optional URL string and
  hand it to `img()`. The existing `cover_placeholder` fill stays as the box behind the image, so
  the loading, empty and failed states are the exact rectangle that renders today.

- **Real covers appear on Home shelf cards, Collection track rows, search results and the player
  bar.** Designed placeholder content keeps its tints, because those cards stand for data that
  does not exist. The hero art stays a gradient.

- **BREAKING** for three shipped specs: `home-feed`, `collection-library` and `player-bar` each
  assert in SHALL language that no remote image is fetched. Those requirements are replaced.

Out of scope, and stated so a later change can pick each up cleanly:

- The queue popover's rows keep flat covers. `player_view.rs:666-676` builds one `TrackRow` per
  queued track with no windowing, bounded only by `max_h` and `overflow_y_scroll`, so after a
  play-all over 1369 liked tracks it would request 1369 covers in one frame. Covers land there
  when that list is windowed, not before.
- The account avatar keeps its initials and its bundled fallback. `ymapi::AccountSummary` carries
  no avatar field because the vendor model has none — `grep -ri avatar` over `yandex-music-0.7.0`
  returns zero hits — so there is no URL to resolve. `ui::Avatar::src` already accepts one and
  will resolve through this cache the day an endpoint provides it.
- Album, artist and playlist *detail* screens. Collection's `Альбомы`/`Плейлисты`/`Артисты` tabs
  are declared placeholders with no implementation. When they arrive they render through
  `ui::ShelfCard`, which this change teaches to draw a cover, so they inherit it for free.

## Capabilities

### New Capabilities

- `cover-art`: how remote artwork is addressed, fetched, decoded, cached in memory and on disk,
  bounded, evicted, and rendered — including the loading, empty and failed states, the demand
  rule that ties a request to a laid-out element, and the layering rule that keeps the cache out
  of the ViewModel graph and out of `packages/ui`.

### Modified Capabilities

- `home-feed`: "Covers render as flat tints in this change" is false once this lands. Shelf cards
  built from landing entities draw their own artwork; designed placeholder cards and the hero art
  do not.
- `collection-library`: "Tracks render as full-width TrackRows identical to Home's" gains a cover
  that is an image rather than a fill, and the sameness clause now binds the whole cover
  treatment — geometry, size request and fallback — across both screens.
- `player-bar`: "Now Playing shows the current track from the API model" gains the cover square as
  a real image, and the empty state's `#FFFFFF14` fill becomes the stated fallback rather than
  the only rendering.

## Impact

**Packages touched:** `packages/ymapi`, `packages/desktop`, `packages/ui`.

- `packages/ymapi` — new `cover` module (`CoverSize`, `cover_url`, `fetch_cover`), re-exported
  from `lib.rs`. Reuses `runtime::run` and `client_headers`. No new dependency.
- `packages/desktop` — new `CoverCache` (a `gpui::ImageCache`, not a ViewModel), a `CoverSource`
  trait with a `ymapi`-backed live implementation and a fake for tests, a disk store under
  `dirs::cache_dir()`, one mount point in `AppLayout::render`, and cover arguments at the
  `TrackRow`/`ShelfCard`/player-bar call sites in `views/home.rs`, `views/collection.rs`,
  `features/search/search_bar.rs` and `features/player/player_view.rs`.
- `packages/ui` — `TrackRow::cover` and `ShelfCard::cover` builders and one `img()` child in each
  widget. `packages/ui` gains no dependency and still cannot fetch anything.

**No new crates.** `dirs` is already a `packages/desktop` dependency (used for the preferences
file), `reqwest` is already a `packages/ymapi` dependency, and image decoding is done by GPUI's
own `gpui::Image::to_image_data`, so the `image` crate stays transitive. Nothing is added to the
workspace manifest.

**Depends on / interacts with:**

- `render-performance` (in flight, 74/84). Collection's `v_virtual_list` is what makes track
  covers demand-loaded rather than 1369-at-once; this change assumes that windowing has landed
  and must not disturb `ui::TRACK_ROW_HEIGHT`, which is a declared constant pinned by two tests.
- `audio-playback` (in flight). Touches `player_view.rs`; the cover square is a different region
  of the same function, so the edits are adjacent but not overlapping.
