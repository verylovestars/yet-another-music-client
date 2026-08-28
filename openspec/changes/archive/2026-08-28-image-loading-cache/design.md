## Context

The app draws no pictures. `ui::TrackRow` and `ui::ShelfCard` each render their cover as
`div().bg(self.tint.unwrap_or(tokens.cover_placeholder))` (`ui/src/track_row.rs:166-173`,
`ui/src/shelf_card.rs:101-115`), and the player bar renders its own literal fill
(`player_view.rs:313-340`). The two `img()` calls in the workspace are in `ui/src/avatar.rs` and
resolve through the rust-embed `AssetSource` registered at `main.rs:39`.

The addresses have been present since the first change and read by nobody:
`ymapi::TrackSummary::cover_uri` (`ymapi/src/track.rs:14`) and `ymapi::ShelfEntry::cover_uri`
(`ymapi/src/shelf.rs:17`). Both hold the service's size-templated path — a bare
`avatars.yandex.net/get-music-content/…/%%` with a literal `%%` where a `WxH` belongs and no
scheme. Nothing in the workspace substitutes it; `grep '%%'` finds only the doc comment that says
so.

Three things have to be built, and only one of them is "draw an image".

**Transport.** `main.rs:39` never calls `Application::with_http_client`, so `cx.http_client()` is
GPUI's `NullHttpClient`, whose `send` is `bail!("No HttpClient available")`
(`gpui-0.2.2/src/app.rs:2343-2357`). Meanwhile `packages/ymapi` already owns a pooled
`reqwest::Client` and a two-worker tokio runtime that exists precisely because "GPUI's executor is
not tokio, so awaiting a reqwest future directly on a GPUI task panics with 'no reactor running'"
(`ymapi/src/runtime.rs:9-14`). `packages/audio` owns a second such bridge for the same reason. A
third would be a defect.

**Bounding.** GPUI's default image path memoises every decoded bitmap in `App::loading_assets`, an
`FxHashMap` that is only ever emptied by an explicit `remove_asset`
(`gpui-0.2.2/src/app.rs:548, 1998-2024`). The one cache GPUI ships, `RetainAllImageCache`, is
documented as LRU and implemented as a `HashMap` with no eviction path at all
(`gpui-0.2.2/src/elements/image_cache.rs:227-228`). A liked collection of 1369 tracks scrolled end
to end would leave 1369 decoded RGBA bitmaps resident for the life of the process under either.

**Demand.** Collection's list is windowed (`v_virtual_list`, `views/collection.rs:255`) and its
builder is handed a range, so only visible rows are built. Home builds six cards. Search builds
about twenty rows. The queue popover builds every queued track with no windowing
(`player_view.rs:666-676`), which after a play-all over the liked collection is over a thousand
rows in one frame — the one surface where "one element, one request" is not a bound.

### GPUI constraints that shape this design

- **`render` is a pure function of state.** `app-state` states it in SHALL language: render "SHALL
  NOT mutate observable state, and it SHALL NOT request a redraw", and work discovered during a
  frame is "deferred to after the frame". A cache that is filled during layout has to be outside
  the observable-state graph, and its redraw has to be deferred.
- **A notify repaints the whole window view tree.** Splitting state to narrow redraw scope buys
  nothing, so per-cover entities are pointless. One cache, one notify.
- **Element state is keyed by `ElementId` and dropped when the element is not rendered.** Anything
  that must survive scrolling a row out of view cannot live in element state.
- **`img()` picks its source by parsing the string.** `From<SharedString>` yields
  `Resource::Uri` when `http_client::Uri::from_str` succeeds and `Resource::Embedded` otherwise
  (`gpui-0.2.2/src/elements/img.rs:52-79`). A widget therefore needs no new type to express "this
  is remote".
- **An `ImageCache` mounted on an ancestor serves every `img()` below it.**
  `Img::use_data` takes `self.image_cache … .or_else(|| window.image_cache_stack.last().cloned())`
  (`img.rs:305-311`), and `Div::image_cache` pushes onto that stack (`div.rs:1252`). Ambient
  mounting is the framework's own mechanism, not a trick.
- **`with_loading` needs element state; `with_fallback` does not.** The loading replacement is only
  built once `started_loading.elapsed() > LOADING_DELAY`, and `started_loading` lives in element
  state, which exists only when the element has an `.id(..)` (`img.rs:380-401`).
- **A loaded image sets `style.aspect_ratio` from its own pixels** (`img.rs:335-336`) and derives
  any `Length::Auto` dimension from it. An image in a box that must not change size has to be
  given both dimensions explicitly.
- **No z-index.** Paint order is child order, so the image is a child of the placeholder box and is
  painted after it. There is no stacking to declare.
- **No `position: sticky`, no backdrop filter, no transitions and no animations.** There is no
  cross-fade from placeholder to image; a cover appears drawn or not at all.
- **`svg()` rasterises to an alpha mask tinted by the element's own `text_color`.** Cover art is
  raster and goes through `img()`; the hero's glyph stays `svg()` and stays tinted.
- **`cx.drop_image(image, window)` removes a texture from the sprite atlas**
  (`gpui-0.2.2/src/app.rs:2071`). Forgetting a bitmap without calling it leaks GPU memory.

## Goals / Non-Goals

**Goals:**

- Real cover art on Home shelf cards, Collection track rows, search results and the player bar.
- One resolution point for the service's `%%` size template, in the crate that owns vendor shape.
- A memory footprint with a declared ceiling that does not grow with the size of the library.
- A disk cache, so a second launch draws known covers without touching the network.
- Requests caused by elements being laid out, capped in flight, and never repeated for a cover
  that already failed.
- No new crate in the graph, no second HTTP stack, no second TLS stack, no third tokio runtime.
- `packages/ui` still stateless, still network-free, still ignorant of ViewModels and caches.
- Row and card geometry byte-for-byte unchanged, including `ui::TRACK_ROW_HEIGHT`.

**Non-Goals:**

- Covers in the queue popover. It builds every queued track per frame with no windowing; covers
  land there when that list is windowed, in the change that windows it.
- A remote account avatar. `yandex_music::model::account::status::AccountStatus` has no avatar
  field — `grep -ri avatar` over `yandex-music-0.7.0` returns nothing — so there is no address to
  resolve. `ui::Avatar::src` already accepts one and will resolve through this cache when an
  endpoint provides one.
- Album, artist and playlist detail screens. They do not exist; when they do they will use
  `ui::ShelfCard`, which this change teaches to draw a cover.
- Fade-in, skeleton shimmer, blur-up or any other transition. The app has no animation vocabulary
  and this change does not invent one.
- Resizing, cropping or recolouring artwork locally. The service offers named sizes; we ask for
  the right one.
- Colour extraction from artwork. `player-bar` explicitly forbids deriving the bar's background
  from a cover, and that stays true.
- Prefetching, speculative loading, or warming the cache from a collection load.
- Registering an `HttpClient` with GPUI. The seam stays unused so that no code path can quietly
  start fetching through it.

## Decisions

### The `%%` template and the cover fetch both live in `packages/ymapi`

`packages/ymapi` exists "so no other package imports the vendor's models" (`ymapi/src/account.rs:5`)
and already owns every other piece of URL shape. It gains a `cover` module with a `CoverSize` enum,
`cover_url(cover_uri: &str, size: CoverSize) -> Option<String>` which substitutes `%%` and prepends
`https://`, and `fetch_cover(url: String) -> Result<Vec<u8>, ApiError>` which issues the request on
the crate's own runtime through `ymapi::run` and returns the encoded bytes. The cover host needs no
token, so the fetch uses a process-wide anonymous `reqwest::Client` built with the crate's existing
`client_headers()` and held in a `OnceLock` — one connection pool, reused.

*Alternative considered — a `cover_url` helper in `packages/desktop`.* Rejected: it would put a
piece of undocumented vendor URL shape in a second crate, and the spec asserts the template appears
exactly once. *Alternative considered — building the URL in `ShelfEntry::from_entity` so the model
carries a ready URL.* Rejected: the size is a property of the slot that draws it, not of the entity,
and the same entity is drawn at two sizes.

### Three named sizes, chosen per slot, carried in the URL

`CoverSize::Row` = `100x100`, `CoverSize::Bar` = `200x200`, `CoverSize::Card` = `400x400`. The track
row cover is 40 px, which is 80 device px at 2×, so 100 is the smallest named size that covers it.
The player bar cover is 52 px, 104 device px, so 200. Shelf cards are 140 px on Home and 158 px by
default, 280–316 device px, so 400. Because the size is substituted into the path, the resolved URL
differs per size and the cache key — which is the URL — separates them with no extra bookkeeping.

*Alternative considered — one size for everything.* Rejected in both directions: a single small size
is visibly soft on a 158 px card, and a single large size costs 16× the bytes and 16× the decoded
memory for a 40 px row. *Alternative considered — deriving the size from the window's scale factor
at request time.* Rejected: it makes the cache key depend on which display the window is on, and the
app has no 1× target worth optimising for.

### The cache implements `gpui::ImageCache` and is mounted once on the shell's root

`CoverCache` lives in `packages/desktop`, is created in `AppLayout::new`, and is mounted in
`AppLayout::render` as `.image_cache(self.covers.clone())` on the root `v_flex`. `Entity<T>` where
`T: ImageCache` already implements `ImageCacheProvider` (`image_cache.rs:221-225`), so the mount is
one method call. Every `img()` anywhere under the shell — every route, the player bar, popovers —
resolves through it with no plumbing at any call site, and a future view inherits covers for free.

The consequence to handle deliberately: the mount intercepts *every* image below it, including
`ui::Avatar`'s two embedded assets. `CoverCache::load` therefore matches on the `Resource` variant.
`Resource::Uri` goes down the cover pipeline. `Resource::Embedded` and `Resource::Path` are handed
to GPUI's own `ImageAssetLoader` and stored as pinned entries that eviction skips — there are two
of them and they are as long-lived as the window.

*Alternative considered — passing an `ImageSource::Custom` closure from each view into each widget.*
Rejected: it allocates an `Rc` per row per frame and puts cache knowledge into every call site, when
the framework already provides an ambient mechanism. *Alternative considered — mounting per route.*
Rejected: the same cover is drawn on Home and in Collection, and per-route caches would fetch and
decode it twice.

### The cache is not a ViewModel and is not observable state

`ImageCache::load` is called during `request_layout`, i.e. inside the frame, and it mutates the
cache. That is legal here for a reason worth writing down: `CoverCache` is not read by any
`Render::render`, is not registered as a global, and is not part of the ViewModel graph, so no view
is subscribed to it and mutating it changes nothing observable. The redraw that a completed fetch
needs is requested with `cx.on_next_frame(|_, cx| cx.notify(view))`, exactly as GPUI's own
`RetainAllImageCache` does (`image_cache.rs:273-283`) — deferred to a later frame, which is what
`app-state`'s "Work discovered during render is deferred" scenario requires.

*Alternative considered — a `CoverVm` ViewModel that views ask for covers in render.* Rejected
twice over: a view reading it in render would subscribe to it, so every completed cover would
notify and the read itself would be a mutation; and `app-state` forbids a view spawning the task.

### Bytes are decoded in memory; the disk cache stores encoded bytes, not decoded ones

The pipeline for a miss is: fetch encoded bytes (`ymapi`), write them to the disk cache and decode
them, both on `cx.background_executor()`. Decoding uses GPUI's own
`gpui::Image::from_bytes(format, bytes).to_image_data(cx.svg_renderer())`
(`gpui-0.2.2/src/platform.rs:1702, 1743`), which is the same code `ImageAssetLoader` runs, so the
`image` crate stays transitive and no decoder is written here. The pipeline for a disk hit is the
same minus the fetch. Nothing is ever written to disk in decoded form: a 400×400 RGBA bitmap is
640 KB where its JPEG is perhaps 30 KB.

The format is determined by sniffing the leading bytes — `FF D8 FF` JPEG, `89 50 4E 47` PNG,
`RIFF….WEBP` WebP, `GIF8` GIF — into a `gpui::ImageFormat`. One sniff serves both the network path
and the disk path, and unrecognised leading bytes are a decode failure rather than a guess.

*Alternative considered — writing bytes to disk and then handing GPUI a `Resource::Path`.*
Rejected: it makes the first load do a pointless write-then-read round trip, and it routes the
result back into GPUI's unbounded `loading_assets` map, which is the thing being avoided.
*Alternative considered — trusting the response's `Content-Type`.* Rejected: the disk path has no
response to consult, so it would need the sniff anyway, and two mechanisms that can disagree is one
too many.

### The in-memory cache is a byte-budgeted LRU with an explicit texture drop

`CoverCache` holds a `HashMap<u64, Entry>` keyed by `gpui::hash` of the resource, where an entry is
`Loading(Shared<Task<…>>)`, `Loaded { image, bytes, last_used }`, `Failed { last_used }` or
`Pinned(..)`. A loaded entry's cost is computed from the bitmap itself —
`size(frame).width * size(frame).height * 4`, summed over `frame_count()` — not from the encoded
bytes, because the encoded size is irrelevant to what is resident. The budget is **64 MiB**. When
admitting an entry would exceed it, entries are evicted in ascending `last_used` order until it
fits, and each eviction calls `cx.drop_image(image, Some(window))` before dropping the `Arc`.

64 MiB is chosen against the largest working set a single frame can have. Collection shows about
24 rows of `100x100` — 960 KB. Home shows six cards of `400x400` — 3.8 MB. Search shows about
twenty rows — 800 KB. The worst realistic frame is under 5 MB, so the budget is more than 12× the
working set, and an entry cannot be evicted and immediately re-requested within one frame.

Eviction scans the map for the minimum `last_used` rather than maintaining an intrusive list.
Eviction is rare, the map is bounded in the hundreds, and an `lru` crate would be a new package in
the graph for an O(n) scan that never runs in a hot path.

*Alternative considered — `RetainAllImageCache`.* Rejected: it has no eviction at all, despite its
doc comment. *Alternative considered — a count budget rather than a byte budget.* Rejected: 500
entries means 20 MB of `100x100` rows or 320 MB of `400x400` cards, so a count does not bound
anything that matters.

### Failures are cached, and fetches are capped at six in flight

A fetch that fails — refused, 404, timeout, unreachable, undecodable — records a `Failed` entry.
`load` returns that error to the element, which draws its fallback, and no further request is made
while the record is resident. Without this, a missing cover issues one request per frame forever.
A `Failed` entry is evicted like any other, and the request is retried the next time it is laid out
after eviction.

Concurrency is capped at six in flight, with the rest held in a bounded pending queue. Six matches
the per-host connection limit reqwest's pool would settle on anyway, and it keeps a burst — the
first frame of a freshly scrolled range — from opening a connection per row.

*Alternative considered — no cap, letting reqwest's pool queue.* Rejected: the pool queues the
connections but not the tasks, so a thousand-row frame still allocates a thousand futures and a
thousand cache entries. *Alternative considered — retrying failures with backoff.* Rejected: the
failure modes here are a missing cover and a dead network; the first never resolves, and the second
resolves on the next navigation, which re-lays out the element after its record has aged out.

### The disk cache is a flat directory of hash-named files, pruned at launch

`dirs::cache_dir()/YandexMusic/covers/<16-hex-digit hash of the URL>`. `dirs` is already a
`packages/desktop` dependency, used for the preferences file (`model/preferences.rs:87`), so this
adds no edge. The name is `gpui::hash` of the URL rendered as fixed-width hex: no sanitisation, no
path-length question, no collision with the file system's opinions about `/` and `%`. No extension,
because the format is sniffed from the bytes on the way in and on the way out.

The budget is **256 MiB**, enforced by one prune pass spawned on the background executor at launch:
list the directory, sum the sizes, and if over budget delete oldest-`mtime` first until under it.
Pruning at launch rather than per write means the steady state is one directory walk per run rather
than one `stat` storm per scroll.

Every disk operation is best-effort. A directory that cannot be created, a file that cannot be
read, a write that fails, a prune that errors — each is ignored and the network path is used. A
cover must never fail to render because a cache failed, and the user must never be told about it.
This follows the precedent already set for the preferences store, whose every load failure returns
`Preferences::default()` "with no panic and no error surfaced".

*Alternative considered — an `mtime`-based LRU updated on every read.* Rejected: it turns every
cache hit into a write, and the eviction quality gained is not worth the I/O. *Alternative
considered — a size-tracking index file.* Rejected: a second source of truth that can disagree with
the directory, for a number that one walk per launch can compute exactly.

### `packages/ui` widgets take an address, not an image

`TrackRow::cover(Option<SharedString>)` and `ShelfCard::cover(Option<SharedString>)` take a
resolved URL. Where the widget draws its placeholder box today, it keeps drawing it, and when a
cover is present it adds one child: `img(url).size_full().rounded(<the box's radius>)
.object_fit(ObjectFit::Cover)`. Both dimensions are explicit, so the loaded image's aspect ratio
cannot resize the box. No `with_loading` (it needs element state and there is no loading visual to
show anyway) and no `with_fallback` (an errored `Img` with no fallback paints nothing, and the box
behind it is already the fallback). This is exactly the shape `ui::Avatar` already uses at
`avatar.rs:152-157`, where the placeholder colour is the image element's own `bg`.

`packages/ui` gains no dependency, keeps its four, and still contains no HTTP, no file system access
and no reference to any ViewModel or cache type.

*Alternative considered — the widget taking `Option<Arc<RenderImage>>`.* Rejected: the view would
then have to ask the cache during `render`, which is the mutation-in-render the layering forbids.
*Alternative considered — a new `ui::Cover` widget wrapping the box.* Rejected: three call sites
with three different radii, sizes and fallback fills, and the player bar's fallback is deliberately
not the themed token. A shared widget would have to be parameterised into the same three cases.

### The fetch is injected, so covers are testable headlessly

`CoverCache` takes an `Arc<dyn CoverSource>` whose one method returns
`Pin<Box<dyn Future<Output = Result<Vec<u8>, CoverError>> + Send>>` — `std` types only, no `futures`
dependency. `LiveCoverSource` calls `ymapi::fetch_cover`. Tests inject a fake that answers from a
map and counts calls, which is the same seam `PlayerVm`/`LiveBackend` and `SearchVm`/`SearchBackend`
already use. That makes the load-once, cap, negative-cache and eviction rules assertable in
`#[gpui::test]` without a network, and it is the only way to test them: a behavioural test cannot
distinguish a cache that works from one that refetches every frame, since both draw the same pixels.
This is the same argument `render-performance` makes for pinning sharing contracts with
`Rc::ptr_eq` rather than with rendered output.

## Risks / Trade-offs

- **The mount intercepts every image in the app, not just covers.** If `Resource::Embedded` were
  mishandled, the default avatar and the Plus ring would vanish with no error — GPUI draws nothing
  for an errored image. → Embedded and path resources are delegated to `ImageAssetLoader`
  unchanged and pinned against eviction, and a test asserts the avatar still resolves with the
  cache mounted.

- **The queue popover is left without covers and that will look inconsistent.** A track has a cover
  in Collection and a grey square in the queue. → Deliberate and stated in the spec as a surface
  that opts out. The alternative is a thousand requests in one frame. The unblocking condition is
  windowing that list, which is one change away.

- **`img()` sets `aspect_ratio` from the decoded image** (`img.rs:335-336`), so an image in a box
  with any `Length::Auto` dimension resizes it — and a track row that changes height silently
  corrupts a windowed list's scroll extent, with no panic and no warning. → Both dimensions are
  given explicitly via `size_full()` inside a fixed box, and `ui::TRACK_ROW_HEIGHT` keeps its two
  existing tests plus a new one that renders a row with a cover and asserts the height is unchanged.

- **Eviction during a frame could drop a bitmap the current frame is drawing.** → The budget is
  more than twelve times the largest possible single-frame working set, the margin is recorded in
  the spec, and a test admits far more than the budget and asserts the accounted size holds.

- **`cx.drop_image` is easy to forget, and forgetting it leaks GPU texture memory invisibly.**
  Host memory falls when the `Arc` drops; the sprite atlas entry does not. → Eviction and the
  cache's release hook both call it, and it is the one thing the eviction test asserts beyond the
  byte count.

- **A cold library scroll is a lot of small requests.** 1369 tracks scrolled fast is 1369 covers,
  even six at a time. → Each is a small JPEG, they are disk-cached after the first run, and the
  cap keeps the connection count flat. If it proves slow it is slow in a bounded, observable way,
  which is the property that matters.

- **`dirs::cache_dir()` is a location the OS may clear without telling us.** → That is the correct
  semantics for this data, and every disk miss falls through to the network.

- **The disk cache is opaque: hash-named files with no extension.** Debugging "why is this cover
  wrong" means computing a hash. → Accepted for the file-system safety it buys; the hash is
  `gpui::hash` of the URL, which is one line to reproduce.

- **Two changes are in flight over the same files.** `render-performance` owns Collection's
  windowing and `TRACK_ROW_HEIGHT`; `audio-playback` owns the player's transport. → This change
  touches the cover square in `player_view.rs` and the `TrackRow` construction in
  `collection.rs`, both adjacent to but not overlapping those edits, and it must not modify
  `TRACK_ROW_HEIGHT`, `COVER`, or the item-size vector.

## Open Questions

- **Are `100x100`, `200x200` and `400x400` all served for every cover?** The API is unofficial and
  the size set is not documented. The resolver substitutes whatever it is given, so an unserved
  size shows up as a 404, which is negative-cached and renders the placeholder — a soft failure.
  Confirmed by observation during implementation, not by a document.
- **Does a mosaic playlist cover behave the same?** `ShelfEntry::from_entity` already falls back to
  the first of `items_uri` when `cover.uri` is empty (`ymapi/src/shelf.rs:42-48`), which yields a
  single track cover rather than the four-up mosaic the web player draws. Whether that reads as
  wrong is a design question, not a loading one.
- **Should the memory budget scale with the display?** A 5K display shows more rows, but the
  working-set margin is over 12×, so probably not. Revisit only if a measurement says so.
- **Does the player bar want a larger size when a future full-screen player exists?** `CoverSize`
  is an enum precisely so a fourth entry costs one line.
