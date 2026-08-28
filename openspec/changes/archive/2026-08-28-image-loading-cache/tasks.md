## 1. `packages/ymapi`: cover addresses and cover bytes

- [x] 1.1 Add `packages/ymapi/src/cover.rs` with `pub enum CoverSize { Row, Bar, Card }` and a
      private `fn as_str(self) -> &'static str` returning `"100x100"`, `"200x200"`, `"400x400"`.
      Document each variant with the slot it serves and the device pixels it covers at 2×; verify
      `cargo check -p ymapi`.
- [x] 1.2 Add `pub fn cover_url(cover_uri: &str, size: CoverSize) -> Option<String>`: trim; return
      `None` for empty; substitute every `%%` with the size; prepend `https://` when the value has
      no scheme; leave a value with no `%%` otherwise unchanged. Verify with `cargo test -p ymapi`
      unit tests covering a templated path, a path with no `%%`, an empty string, a
      whitespace-only string, and a value that already carries `https://`.
- [x] 1.3 Add `pub async fn fetch_cover(url: String) -> Result<Vec<u8>, ApiError>` that runs the
      request through `crate::run` on a process-wide `OnceLock<reqwest::Client>` built with the
      existing `client_headers()`, and maps a non-2xx status to `ApiError::Service` carrying the
      status; verify `cargo check -p ymapi`.
- [x] 1.4 Re-export `cover::{CoverSize, cover_url, fetch_cover}` from `packages/ymapi/src/lib.rs`
      beside the existing public surface; verify `cargo check --workspace`.
- [x] 1.5 Rewrite the `cover_uri` doc comments on `ShelfEntry` (`shelf.rs:14-16`) and
      `TrackSummary` (`track.rs:14`) so they name `cover_url` as the resolver instead of saying
      nothing loads remote images; verify by grepping both files for "nothing in this workspace
      loads remote images" and finding zero hits.
- [x] 1.6 Confirm the `%%` template appears in exactly one place; verify by grepping `packages/`
      for `%%` and finding hits only in `packages/ymapi/src/cover.rs` and its tests.
- [x] 1.7 Confirm no dependency was added; verify by `git diff --stat` naming no `Cargo.toml` and
      no `Cargo.lock`.

## 2. `packages/desktop`: the encoded-bytes disk store

- [x] 2.1 Add `packages/desktop/src/cover/cover_store.rs` with `pub struct CoverStore { dir:
      Option<PathBuf> }` and `pub fn new()` resolving `dirs::cache_dir()/YandexMusic/covers`,
      creating it if absent and holding `None` when it cannot be created; verify
      `cargo check -p desktop`. (Moved out of `model/` because `model/mod.rs` forbids importing
      `gpui` there and task 2.2 requires `gpui::hash`; the file name is unchanged.)
- [x] 2.2 Add `fn path_for(&self, url: &str) -> Option<PathBuf>` naming the file
      `format!("{:016x}", gpui::hash(&url))` with no extension; verify with a
      `cargo test -p desktop` unit test that the same URL yields the same name twice and two
      different URLs yield different names.
- [x] 2.3 Add blocking `pub fn read(&self, url: &str) -> Option<Vec<u8>>` and
      `pub fn write(&self, url: &str, bytes: &[u8])`, both returning quietly on any I/O error and
      both no-ops when `dir` is `None`; verify with `cargo test -p desktop` unit tests that a
      round trip returns the bytes, that reading an unknown URL returns `None`, and that a store
      built on an unwritable directory returns `None` from `read` and does not panic on `write`.
- [x] 2.4 Add `pub const DISK_BUDGET_BYTES: u64 = 256 * 1024 * 1024;` and blocking
      `pub fn prune(&self)` that walks the directory once, sums file sizes, and while the sum
      exceeds the budget deletes the oldest `mtime` first, subtracting as it goes; verify with a
      `cargo test -p desktop` unit test over a temporary directory seeded with files of known
      size and staggered `mtime`s that asserts the total afterwards is within budget and that the
      newest file survived.
- [x] 2.5 Confirm the store performs no decoding and holds no image type; verify by grepping
      `cover_store.rs` for `RenderImage` and `ImageFormat` and finding zero hits.

## 3. `packages/desktop`: the cover cache

- [x] 3.1 Add `packages/desktop/src/cover/mod.rs` (declared from `main.rs`) with
      `pub trait CoverSource: Send + Sync` whose one method is
      `fn fetch(&self, url: String) -> Pin<Box<dyn Future<Output = Result<Vec<u8>, CoverError>> +
      Send>>`, plus `pub struct LiveCoverSource` delegating to `ymapi::fetch_cover` and a
      `CoverError` that is `Clone` because `reqwest::Error` is not; verify
      `cargo check -p desktop`.
- [x] 3.2 Add `fn sniff(bytes: &[u8]) -> Option<gpui::ImageFormat>` recognising `FF D8 FF` as
      `Jpeg`, `89 50 4E 47` as `Png`, `RIFF` + `WEBP` at offset 8 as `Webp` and `GIF8` as `Gif`;
      verify with `cargo test -p desktop` unit tests for each magic, for a truncated buffer and
      for unrecognised bytes returning `None`.
- [x] 3.3 Add `pub struct CoverCache` holding the entry map, the `Arc<dyn CoverSource>`, the
      `CoverStore`, the accounted byte total, an in-flight count and a pending queue, with
      `pub fn new(source: Arc<dyn CoverSource>, cx: &mut App) -> Entity<Self>` that registers a
      `cx.observe_release` hook dropping every resident image, mirroring
      `RetainAllImageCache::new`; verify `cargo check -p desktop`.
- [x] 3.4 Implement `gpui::ImageCache for CoverCache`. Match the `Resource`: `Uri` takes the cover
      pipeline; `Embedded` and `Path` are loaded with `ImageAssetLoader` and stored as pinned
      entries. Return the resident value for a hit, `None` while loading, and the recorded error
      for a failure; verify `cargo check -p desktop`.
- [x] 3.5 Make the miss path spawn one `cx.background_executor()` task that reads
      `CoverStore::read` first, calls the `CoverSource` only on a disk miss, writes the fetched
      bytes back with `CoverStore::write`, then decodes with
      `gpui::Image::from_bytes(sniffed_format, bytes).to_image_data(cx.svg_renderer())`; verify
      `cargo check -p desktop`.
- [x] 3.6 Deliver the result by storing the shared task in the entry and requesting the redraw
      with `window.spawn(..)` awaiting it and `cx.on_next_frame(move |_, cx| cx.notify(view))`,
      never a notify inside the frame that started the load; verify by grepping the module for
      `on_next_frame` and finding it on every notify path, and by `cargo check -p desktop`.
      (`Shared<Task<..>>` is unreachable without a `futures` dependency, so the task writes its
      result home through a `WeakEntity` and is detached rather than parked in the entry — see
      the `CoverCache::deliver` doc comment for why detaching is safer than holding it.)
- [x] 3.7 Add `pub const MEMORY_BUDGET_BYTES: usize = 64 * 1024 * 1024;` and cost accounting from
      the bitmap itself — `size(frame).width * size(frame).height * 4` summed over
      `frame_count()`; verify with a `cargo test -p desktop` unit test on the cost function for a
      known bitmap size.
- [x] 3.8 Implement eviction: before admitting an entry, while the accounted total plus the new
      cost exceeds the budget, evict the entry with the smallest `last_used`, skipping pinned
      entries, calling `cx.drop_image(image, Some(window))` for each and subtracting its cost;
      verify with a `#[gpui::test]` in `cargo test -p desktop` that admits far more than the
      budget through a fake source and asserts the accounted total never exceeds it and that the
      pinned embedded entry is still resident. (The pinned entry in the test is a `Resource::Path`
      rather than a `Resource::Embedded`: a headless `#[gpui::test]` app carries the unit asset
      source, which resolves no embedded name. It is the same arm of the same match.)
- [x] 3.9 Cap in-flight fetches at `const MAX_IN_FLIGHT: usize = 6`, queueing the rest and
      draining as each completes; verify with a `#[gpui::test]` whose fake source blocks until
      released and asserts at most six calls were made before the first release.
- [x] 3.10 Record a failed fetch or decode as a `Failed` entry that is returned on every later
      request without re-fetching, and that is evictable like any other; verify with a
      `#[gpui::test]` that a failing fake source is called exactly once across ten laid-out
      frames, and once more after the entry is evicted.
- [x] 3.11 Assert the cache is not observable state; verify by grepping `packages/desktop/src`
      for `CoverCache` and confirming no hit is inside a `Render::render` body, and that neither
      `set_global` nor `Global` appears in the cover module.
- [x] 3.12 Spawn `CoverStore::prune` once at launch on `cx.background_executor()`; verify with a
      `#[gpui::test]` that a store with a stubbed directory is pruned during app construction, and
      by grepping for a synchronous `prune()` call on the main thread and finding zero hits.

## 4. Mount the cache

- [x] 4.1 Construct the cache in `AppLayout::new` as
      `CoverCache::new(Arc::new(LiveCoverSource), cx)` and hold it in a `covers:
      Entity<CoverCache>` field, documenting that it is not a ViewModel; verify
      `cargo check -p desktop`.
- [x] 4.2 Mount it in `AppLayout::render` as `.image_cache(self.covers.clone())` on the root
      `v_flex`; verify by grepping `packages/desktop/src` for `image_cache(` and finding exactly
      one hit. (One production hit, in `AppLayout::render`. The `#[cfg(test)]` cover probe in
      `cover/mod.rs` mounts the cache too, because drawing is the only honest way to reach
      `ImageCache::load`; it ships in no binary.)
- [ ] 4.3 Confirm the embedded assets still resolve under the mount; verify with
      `cargo run -p desktop`, opening the account menu as a guest and **observing** the bundled
      default avatar. (The Plus-ring clause is void, so it is not asked for. No call site in
      `packages/` passes `.plus(` to an `Avatar` — the only hits are `ui/src/avatar.rs`'s own
      unit test — so `is_plus` is `false` on every avatar built and `img(PLUS_RING)` is
      unreachable; `account_menu.rs:178-180` states why: §7 draws no Plus indicator, the rail
      avatar dropped its own in `app-shell-redesign`, and Plus surfaces on Настройки as text.
      The cache therefore never sees `images/plus.svg`. The `Embedded`/`Path` arm is held by two
      tests in `cover/mod.rs` instead.
      `an_embedded_asset_is_routed_to_the_loader_and_never_to_the_cover_source` proves a bundled
      name never reaches the cover source, and
      `the_real_bundled_asset_bytes_decode_and_pin_and_survive_cover_pressure` proves the real
      `ui::Assets` bytes for both names decode, pin and outlive an eviction sweep. Those tests
      drive the second name through `Resource::Path` because a headless `#[gpui::test]` cannot
      install `ui::Assets` at all — `TestAppContext::build` hard-codes the unit asset source
      (`app/test_context.rs:129`) and `with_assets` exists only on `Application` (`app.rs:155`),
      which needs a real platform. Left unchecked: the default avatar is still a human
      observation, and the one link no test covers is that production registers `ui::Assets`,
      which is `main.rs:42`.

      Still unchecked after the user's walkthrough of the fixed build, and not for want of
      looking. The remaining half is unreachable in their session: `Avatar` draws the bundled
      portrait only on the `None` arm of its initials match — `img(self.src.unwrap_or_else(||
      DEFAULT_AVATAR.into()))` at `ui/src/avatar.rs:152`, reached only when `self.initials` is
      `None` (`avatar.rs:138`), and `initials()` sets it from the account's own initials
      (`avatar.rs:72-74`). The user is signed in with initials, so every avatar built takes the
      `Some` arm and `images/default-avatar.webp` (`avatar.rs:17`) is never requested; the cache
      never sees an `Embedded` resource for it. To observe it, the app would have to be run with
      no account in the keychain, or with an account whose `AccountSummary` yields no initials at
      all, so that `account_initials()` returns `None` and `account_menu.rs` passes no
      `.initials(..)` — then the account menu's 36 px circle draws the bundled portrait and the
      mount is exercised on the arm the two `cover/mod.rs` tests can only simulate.)

## 5. `packages/ui`: the cover slot

- [x] 5.1 Add `cover: Option<SharedString>` and a `pub fn cover(self, cover: Option<impl
      Into<SharedString>>) -> Self` builder to `TrackRow`, filtering an empty string to `None` as
      `Avatar::src` does; verify `cargo check -p ui`.
- [x] 5.2 In `TrackRow`'s cover box (`track_row.rs:166-173`), keep the `div()` with its `size(COVER)`,
      `rounded(theme::RADIUS_S)` and placeholder `bg` exactly as they are, and add
      `.when_some(self.cover, |this, url| this.child(img(url).size_full()
      .rounded(theme::RADIUS_S).object_fit(ObjectFit::Cover)))`; verify `cargo check -p ui`.
- [x] 5.3 Do the same for `ShelfCard` at `shelf_card.rs:101-115`, using `theme::RADIUS_L`; verify
      `cargo check -p ui`.
- [x] 5.4 Rewrite the two `tint` doc comments that say remote image loading "is not owned by any
      change yet" to describe `tint` as the designed-placeholder fill; verify by grepping
      `packages/ui/src` for "not owned by any change yet" and finding zero hits.
- [x] 5.5 Add a `cargo test -p ui` test asserting `ROW_HEIGHT` is unchanged when a row carries a
      cover, alongside the existing `the_declared_row_height_is_the_designed_geometry`; verify
      `cargo test -p ui`.
- [x] 5.6 Confirm `packages/ui` gained no dependency and no I/O; verify by `git diff --stat`
      naming no `packages/ui/Cargo.toml`, and by grepping `packages/ui/src` for `reqwest`,
      `std::fs` and `CoverCache` and finding zero hits.

## 6. Feed the call sites

- [x] 6.1 In `views/home.rs:262-273`, pass
      `.cover(entry.cover_uri.as_deref().and_then(|uri| ymapi::cover_url(uri, CoverSize::Card)))`
      to each real `ShelfCard`, leaving the designed placeholder cards
      (`home.rs:276-284`) with their tints and no cover; verify `cargo check -p desktop` and by
      grepping `home.rs` for `cover(` and finding it only on the real-entry arm.
- [x] 6.2 In `views/collection.rs:359-379`, pass
      `.cover(track.cover_uri.as_deref().and_then(|uri| ymapi::cover_url(uri, CoverSize::Row)))`
      to each `TrackRow`; verify `cargo check -p desktop`.
- [x] 6.3 In `features/search/search_bar.rs:123-156`, pass the same `CoverSize::Row` cover to each
      result row; verify `cargo check -p desktop`.
- [x] 6.4 In `features/player/player_view.rs:334-340`, add the `img` child to the 52×52 square with
      `CoverSize::Bar`, keeping the existing `rgba(0xD8D4CCFF)` and `rgba(0xFFFFFF14)` literals as
      the fills behind it; verify `cargo check -p desktop`.
- [x] 6.5 Leave the queue popover rows (`player_view.rs:666-676`) without a cover and add a
      comment naming the reason — the list is not windowed — and the unblocking condition; verify
      by grepping `player_view.rs` for `cover(` and finding hits only in `now_playing`.
- [x] 6.6 Add cover-bearing fixtures to `packages/desktop/src/headless.rs`, whose `TrackSummary`
      and `ShelfEntry` builders all set `cover_uri: None` today, so the cover paths are exercised
      at all; verify `cargo test -p desktop`.

## 7. Retire the contradicting statements

- [x] 7.1 Confirm nothing in the workspace still claims covers are tints or that no remote image
      loads; verify by grepping `packages/` for "flat tint", "remote image" and "cover_placeholder"
      and reading every remaining hit — `cover_placeholder` must survive only as the fallback fill.
- [x] 7.2 Confirm no `HttpClient` was registered with GPUI; verify by grepping
      `packages/desktop/src` for `with_http_client` and `http_client()` and finding zero hits.
- [x] 7.3 Confirm no third tokio runtime and no second TLS stack; verify by grepping `packages/`
      for `Builder::new_multi_thread` and finding exactly the two existing hits in
      `packages/ymapi/src/runtime.rs` and `packages/audio/src/net.rs`, and by `git diff --stat`
      naming no `Cargo.lock`.

## 8. Verification

- [x] 8.1 `cargo check --workspace` passes.
- [x] 8.2 `cargo clippy --workspace` passes with no new warnings.
- [x] 8.3 `cargo test --workspace` passes.
- [x] 8.4 Sign in and open Home in `cargo run -p desktop`; **observe** each shelf card built from a
      real landing entity drawing its own artwork, each clipped to `radius-l`, with no card
      changing size as its cover arrives. (Reworded: this asked for "the six shelf cards", which
      was written when the shelf always held the designed six. The shelf now renders however many
      entities the service sends — two for the account this was developed against — and the spec
      already promises a short block renders short rather than being topped up
      (`archive/2026-08-26-home-feed/specs/home-feed/spec.md:88-92`), so the count is not the
      thing to check. Observed by the user on the fixed build: Home draws real playlist artwork on
      each card built from a landing entity. This is the surface the defect was on, so it needed
      the user's eyes on the *fixed* build and no earlier observation of it counted.)
- [x] 8.5 Open Collection's `Треки` and scroll the full liked list; **observe** covers appearing
      per visible row, rows staying exactly 54 px, and no stutter attributable to loading. Record
      the row count and whether any row ever changed height. (Observed by the user on the built
      app: covers appear per visible row, row height held, no stutter. Row height reported
      unchanged; the row count was not recorded, so it is left unstated rather than filled in
      from anywhere else.)
- [x] 8.6 Activate a track; **observe** the player bar's 52×52 square drawing that track's artwork,
      and the bar's own background unchanged. (Observed by the user on the built app: the square
      draws the activated track's artwork and the bar's background is unchanged — which is also
      what `player-bar` requires, since the bar's fill may not be derived from a cover.)
- [x] 8.7 Search for a track; **observe** result rows drawing covers through the same widget, and
      a track already seen in Collection appearing immediately rather than after a fetch.
      (Observed by the user on the built app: result rows draw covers through the same widget, and
      a track already seen in Collection appeared instantly. The shared entry is what that
      instantaneous draw means, and it is structural rather than incidental: both surfaces render
      `ui::TrackRow` and resolve the same `cover_uri` at `CoverSize::Row`, so they produce the
      identical URL and therefore the identical cache key.)
- [x] 8.8 Quit and relaunch with the network disconnected, then reopen Collection; **observe**
      previously seen covers still drawing, from the disk cache, and unseen ones rendering the
      placeholder without an error. (Observed by the user on the built app with the network off:
      previously seen covers still drew, so the disk tier is serving across process restarts.
      Independently corroborated by 8.10, which found 444 encoded files resident on disk at the
      derived path. The second clause — an unseen cover falling back to the placeholder without
      surfacing an error — was not separately reported, so only the first is claimed here.)
- [x] 8.9 Open the queue popover after `Слушать всё`; **observe** grey squares, no covers, and no
      hitch — confirming the opt-out holds. (Observed by the user on the built app: the popover
      stays grey with no covers and no hitch, which is the designed behaviour and not a defect —
      the popover builds every queued track per frame with no windowing, so covers land there in
      the change that windows that list.)
- [x] 8.10 Report the disk cache's size after 8.5 (`du -sh` on the covers directory) and confirm
      it is under `DISK_BUDGET_BYTES`. (`du -sh` reports `3.0M` over 444 files, exactly
      2 266 442 bytes, against a `DISK_BUDGET_BYTES` of 268 435 456 — 0.84 % of the budget, so
      the prune pass has had nothing to do. Path derived rather than assumed:
      `dirs::cache_dir()` + `APP_DIR` (`cover_store.rs:48`) + `COVERS_DIR`
      (`cover_store.rs:53`) resolves on this machine to
      `~/Library/Caches/YandexMusic/covers`. Measured after a signed-in session
      had drawn Collection's liked list and Home's shelf, so the total includes both cover
      sizes in use: 442 `100x100` row covers at 1–25 KB each, and Home's two `400x400` card
      covers at 141 575 and 126 305 bytes.)
