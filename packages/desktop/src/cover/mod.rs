//! Cover art: how a URL becomes a decoded bitmap, and what bounds that costs.
//!
//! Two tiers. [`CoverStore`] holds encoded bytes in a directory that survives a
//! restart; [`CoverCache`] holds decoded `Arc<RenderImage>`s under a byte budget
//! for as long as they are being drawn. The cache implements [`gpui::ImageCache`]
//! and is mounted once, on the shell's root element, so every `img()` anywhere
//! beneath it resolves through it with no plumbing at any call site
//! (`gpui-0.2.2/src/elements/img.rs:305-311`, `.../div.rs:1252`).
//!
//! **This is not a ViewModel and not observable state.** `ImageCache::load` is
//! called during `request_layout` — inside the frame — and it mutates the cache.
//! That is legal here only because nothing reads the cache in a `Render::render`
//! body, it is not registered as a global, and it is not in the ViewModel graph:
//! no view is subscribed to it, so mutating it changes nothing observable. The
//! redraw a completed load needs is requested with
//! `cx.on_next_frame(|_, cx| cx.notify(view))`, exactly as GPUI's own
//! `RetainAllImageCache` does (`image_cache.rs:273-283`), which is what
//! `app-state`'s "work discovered during render is deferred" rule requires.
//!
//! **Why not `RetainAllImageCache`.** It is documented as LRU and implemented as
//! a `HashMap` with no eviction path at all (`image_cache.rs:227-228`), and
//! GPUI's default `img()` path memoises every decoded bitmap in
//! `App::loading_assets`, which is only ever emptied by an explicit
//! `remove_asset` (`app.rs:548, 1998-2024`). Under either, a liked collection of
//! 1369 tracks scrolled end to end leaves 1369 decoded RGBA bitmaps resident for
//! the life of the process.
//!
//! **Why the fetch is injected.** A behavioural test cannot tell a cache that
//! works from one that refetches on every frame: both draw the same pixels. The
//! load-once rule, the concurrency cap, the negative cache and eviction are only
//! assertable against a fake that counts calls, which is the same seam
//! `PlayerVm`/`LiveBackend` already uses.

mod cover_store;

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use gpui::{
    App, AppContext as _, Asset as _, AssetLogger, Entity, EntityId, Image, ImageAssetLoader,
    ImageCache, ImageCacheError, ImageFormat, RenderImage, Resource, SharedString, Task,
    WeakEntity, Window,
};

use cover_store::CoverStore;

/// How many bytes of decoded bitmap may be resident at once.
///
/// Sized against the largest working set a single frame can have, not against
/// the size of the library. Collection shows about 24 rows of `100x100` — 960 KB.
/// Home shows six cards of `400x400` — 3.8 MB. Search shows about twenty rows —
/// 800 KB. The worst realistic frame is under 5 MB, so 64 MiB is more than
/// twelve times the working set, and the margin is the thing that matters: an
/// entry cannot be evicted and then immediately re-requested inside one frame,
/// which would be a fetch loop that renders correctly and never settles.
///
/// A count budget was rejected: 500 entries is 20 MB of `100x100` rows or 320 MB
/// of `400x400` cards, so a count bounds nothing worth bounding.
pub const MEMORY_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// How many cover fetches may be outstanding at once.
///
/// Six is what reqwest's pool would settle on for a single host anyway, and it
/// keeps a burst — the first frame of a freshly scrolled range — from opening a
/// connection per row. Leaving it uncapped was rejected: the pool queues
/// connections but not tasks, so a thousand-row frame would still allocate a
/// thousand futures.
const MAX_IN_FLIGHT: usize = 6;

/// A cover fetch that failed, in a shape that can be cloned into every element
/// that asks for the same cover.
///
/// A string rather than the underlying error, because `reqwest::Error` — which
/// is what `ymapi::ApiError` wraps — is not `Clone`, and a negative cache entry
/// has to be returnable to an unbounded number of later callers. Nothing
/// branches on the text; it exists so a failure that reaches a log is legible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverError(SharedString);

impl CoverError {
    /// A failure described by its message.
    #[must_use]
    pub fn new(message: impl Into<SharedString>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for CoverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CoverError {}

impl From<CoverError> for ImageCacheError {
    fn from(error: CoverError) -> Self {
        // `Asset` rather than `Other`, because that variant carries a
        // `SharedString` directly and needs no `anyhow::Error` allocation to
        // wrap a message we already have.
        ImageCacheError::Asset(error.0)
    }
}

/// The future a [`CoverSource`] hands back.
///
/// Boxed and pinned with `std` types only. `packages/desktop` does not depend on
/// the `futures` crate and must not gain one for this, so the trait cannot be
/// written with `-> impl Future` (it would stop being object-safe) or with any
/// `futures` combinator in its signature.
pub type CoverFuture = Pin<Box<dyn Future<Output = Result<Vec<u8>, CoverError>> + Send>>;

/// Where encoded cover bytes come from.
///
/// `Send + Sync` because the fetch runs on `cx.background_executor()`, which is
/// a real thread pool.
pub trait CoverSource: Send + Sync + 'static {
    /// The encoded bytes at this URL.
    fn fetch(&self, url: String) -> CoverFuture;
}

/// The real service.
///
/// The request goes out through `packages/ymapi`, which already owns a pooled
/// `reqwest::Client` and the tokio bridge that exists because "GPUI's executor
/// is not tokio, so awaiting a reqwest future directly on a GPUI task panics
/// with 'no reactor running'" (`ymapi/src/runtime.rs:9-14`). GPUI's own
/// `HttpClient` seam is deliberately left unregistered, so no code path can
/// quietly start fetching through `NullHttpClient` instead.
pub struct LiveCoverSource;

impl CoverSource for LiveCoverSource {
    fn fetch(&self, url: String) -> CoverFuture {
        Box::pin(async move {
            ymapi::fetch_cover(url)
                .await
                .map_err(|error| CoverError::new(error.to_string()))
        })
    }
}

/// The image format the leading bytes claim to be.
///
/// Sniffed rather than taken from the response's `Content-Type`, because the
/// disk path has no response to consult and would need the sniff anyway — and
/// two mechanisms free to disagree about the same fact is one too many.
/// Unrecognised bytes are `None`, which the pipeline turns into a decode
/// failure: a guess here would hand the decoder a format it cannot read and
/// produce a worse error further away from the cause.
fn sniff(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return Some(ImageFormat::Png);
    }
    // WebP is a RIFF container: the four-character code at offset 8 is what
    // distinguishes it from a RIFF wave file, so both halves are required.
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    // `GIF8` covers both `GIF87a` and `GIF89a` without caring which.
    if bytes.starts_with(b"GIF8") {
        return Some(ImageFormat::Gif);
    }
    None
}

/// Decode encoded bytes into a bitmap GPUI can paint.
///
/// `gpui::Image::to_image_data` is the same call `ImageAssetLoader` makes
/// (`gpui-0.2.2/src/platform.rs:1743`), so the `image` crate stays transitive
/// and no decoder is written here.
///
/// The renderer is a type parameter rather than a named `gpui::SvgRenderer`
/// because that struct is re-exported by a glob over a private module
/// (`gpui-0.2.2/src/gpui.rs:98`) and so cannot be written down outside the
/// crate. `Fn(gpui::Image) -> _` is not expressible either, so the decode is
/// parameterised on the whole "turn an `Image` into a bitmap" step and the one
/// caller supplies `cx.svg_renderer()` through a closure.
fn decode<Decoder>(decoder: Decoder, bytes: Vec<u8>) -> Result<Arc<RenderImage>, CoverError>
where
    Decoder: Fn(Image) -> anyhow::Result<Arc<RenderImage>>,
{
    let format = sniff(&bytes)
        .ok_or_else(|| CoverError::new("the bytes are not a recognised image format"))?;

    decoder(Image::from_bytes(format, bytes)).map_err(|error| CoverError::new(error.to_string()))
}

/// What one frame of a bitmap costs to keep resident, in bytes.
///
/// GPUI's decoded frames are BGRA8: four bytes per pixel, whatever the encoded
/// form was. The encoded size is irrelevant — a 30 KB JPEG and a 640 KB PNG of
/// the same artwork occupy exactly the same texture.
fn frame_cost(width: i32, height: i32) -> usize {
    // Clamped rather than cast blindly: `DevicePixels` wraps a signed `i32`, and
    // a negative dimension would wrap to an enormous `usize` and make the budget
    // evict the whole cache on one bad frame.
    let width = width.max(0) as usize;
    let height = height.max(0) as usize;

    // Saturating for the same reason one step further along: two `i32::MAX`
    // dimensions multiply out past `u64`, which is a debug-build panic in a
    // module whose stated standard is that nothing panics. Saturating costs
    // nothing at these sizes and turns an absurd header into "too big to admit",
    // which `settle` already rejects.
    width.saturating_mul(height).saturating_mul(4)
}

/// What a whole bitmap costs, summed over its frames.
///
/// Animated covers are not expected, but a GIF has more than one frame and each
/// one is a texture; charging for the first alone would let a long animation sit
/// outside the budget entirely.
fn image_cost(image: &RenderImage) -> usize {
    // `fold` with a saturating add rather than `sum`, which would panic on
    // overflow in a debug build the moment the frames added up past `usize` —
    // the same standard `frame_cost` holds itself to one line above.
    (0..image.frame_count()).fold(0usize, |total, frame| {
        let size = image.size(frame);
        total.saturating_add(frame_cost(size.width.0, size.height.0))
    })
}

/// One cover's state in the cache.
enum Entry {
    /// Requested, but waiting for one of the [`MAX_IN_FLIGHT`] slots. Recorded
    /// rather than left absent so the next frame neither queues it twice nor
    /// starts a second fetch for it.
    Queued,
    /// A fetch or a decode is running. Carries no task handle — see
    /// [`CoverCache::deliver`] for why the task is detached instead.
    Loading,
    /// Resident and drawable.
    Loaded {
        image: Arc<RenderImage>,
        /// Charged against [`MEMORY_BUDGET_BYTES`]. Stored rather than
        /// recomputed on eviction, because eviction happens after the decision
        /// to evict and must subtract exactly what was added.
        cost: usize,
        last_used: u64,
    },
    /// A bundled asset — the default avatar, the Plus ring — loaded through
    /// GPUI's own `ImageAssetLoader`. Never evicted: there are two of them, they
    /// are as long-lived as the window, and cover pressure must not make the
    /// avatar disappear. They are also not charged against the budget, so the
    /// budget describes exactly the pool it governs.
    Pinned(Arc<RenderImage>),
    /// Fetched or decoded and failed. Returned to every later request without
    /// re-fetching, because without this a missing cover costs one request per
    /// frame, forever.
    Failed {
        error: ImageCacheError,
        last_used: u64,
    },
}

/// A cover whose fetch is waiting for a free slot.
struct Pending {
    key: u64,
    url: String,
    /// The view that was drawing the cover when it was queued, so the redraw can
    /// be aimed at it when the fetch finally completes.
    view: EntityId,
}

/// The two-tier cover cache: a byte-budgeted LRU of decoded bitmaps over a
/// directory of encoded bytes.
pub struct CoverCache {
    entries: HashMap<u64, Entry>,
    source: Arc<dyn CoverSource>,
    /// Shared by `Arc` because every fetch task moves a handle to it onto the
    /// background executor.
    store: Arc<CoverStore>,
    /// The sum of `cost` over [`Entry::Loaded`] entries, and nothing else.
    /// Maintained incrementally rather than recomputed, because it is read on
    /// every admission.
    resident_bytes: usize,
    in_flight: usize,
    pending: VecDeque<Pending>,
    /// A monotonic counter used as the LRU stamp.
    ///
    /// Not a clock: `Instant::now()` on every `load` would be a syscall per
    /// image per frame, and the only thing eviction needs is an order.
    clock: u64,
    /// A handle back to the entity holding this cache, so a completed fetch can
    /// write its own result home. `Weak`, because the task outlives the cache
    /// when the window closes and a strong handle would keep it alive.
    this: WeakEntity<Self>,
}

impl CoverCache {
    /// The real cache, over the real disk store.
    pub fn new(source: Arc<dyn CoverSource>, cx: &mut App) -> Entity<Self> {
        Self::with_store(source, CoverStore::new(), cx)
    }

    /// The cache over a given store, so a test can point the disk tier at a
    /// scratch directory — or at nowhere — instead of the user's real one.
    fn with_store(source: Arc<dyn CoverSource>, store: CoverStore, cx: &mut App) -> Entity<Self> {
        let store = Arc::new(store);

        // One prune per launch, on the background executor. Per-write pruning
        // was rejected: it turns every cover into a directory walk, where this
        // is one walk per run. It is spawned rather than awaited because a
        // directory of thousands of files takes long enough to stat that doing
        // it on the main thread would delay the first frame.
        let pruning = store.clone();
        cx.background_executor()
            .spawn(async move { pruning.prune() })
            .detach();

        let cache = cx.new(|cx| Self {
            entries: HashMap::new(),
            source,
            store,
            resident_bytes: 0,
            in_flight: 0,
            pending: VecDeque::new(),
            clock: 0,
            this: cx.weak_entity(),
        });

        // Mirrors `RetainAllImageCache::new` (`image_cache.rs:243-250`). Dropping
        // the `Arc<RenderImage>` frees host memory but leaves the sprite atlas
        // entry behind, so every resident image has to be handed to
        // `cx.drop_image` explicitly or the GPU memory leaks with nothing to
        // show for it. `None` for the window because the cache outliving its
        // window is exactly the case this hook exists for.
        cx.observe_release(&cache, |cache: &mut Self, cx| {
            for (_, entry) in std::mem::take(&mut cache.entries) {
                if let Some(image) = entry.into_image() {
                    cx.drop_image(image, None);
                }
            }
            cache.resident_bytes = 0;
        })
        .detach();

        cache
    }

    /// The next LRU stamp.
    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    /// Start the cover pipeline for one URL: disk, then network, then decode.
    ///
    /// All three steps run on one background task. Splitting them would mean
    /// hopping to the main thread twice to decide what to do next, for a
    /// decision the task can make itself.
    fn start_cover(
        &mut self,
        key: u64,
        url: String,
        view: EntityId,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.in_flight += 1;
        self.entries.insert(key, Entry::Loading);

        let source = self.source.clone();
        let store = self.store.clone();
        // Captured on the main thread because `cx` cannot cross onto the
        // executor. The renderer itself is `Send` and cheap to clone — two
        // `Arc`s — so the decode step runs entirely off the main thread.
        let svg_renderer = cx.svg_renderer();
        let decoder = move |image: Image| image.to_image_data(svg_renderer.clone());

        let work = cx.background_executor().spawn(async move {
            // The disk tier first, and a cached file that will not decode is
            // treated as a miss rather than as a failure: the spec requires a
            // corrupt cache to degrade to the network, not to negative-cache a
            // cover that the service would happily serve. The refetch overwrites
            // the bad file on its way past.
            if let Some(bytes) = store.read(&url)
                && let Ok(image) = decode(&decoder, bytes)
            {
                return Ok(image);
            }

            let bytes = source.fetch(url.clone()).await?;
            store.write(&url, &bytes);
            decode(&decoder, bytes)
        });

        self.deliver(key, work, view, window, cx);
    }

    /// Start a bundled asset through GPUI's own loader.
    ///
    /// `Resource::Embedded` and `Resource::Path` are not covers. The mount
    /// intercepts *every* image below it, including `ui::Avatar`'s two embedded
    /// assets, and mishandling them would make the default avatar and the Plus
    /// ring vanish with no error at all — GPUI draws nothing for an errored
    /// image. So they are handed to `AssetLogger::<ImageAssetLoader>` exactly as
    /// `RetainAllImageCache` does (`image_cache.rs:269`) and pinned.
    ///
    /// They are deliberately outside the [`MAX_IN_FLIGHT`] cap: the cap exists
    /// to bound outbound connections, and these read from the binary or the
    /// local disk. Queueing them behind a scroll's worth of covers would delay
    /// the avatar for no gain.
    fn start_bundled(
        &mut self,
        key: u64,
        resource: Resource,
        view: EntityId,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.entries.insert(key, Entry::Loading);

        // Built before the executor is borrowed: `Asset::load` takes `&mut App`
        // and `background_executor()` holds a shared borrow of the same value.
        let loading = AssetLogger::<ImageAssetLoader>::load(resource, cx);
        let work = cx.background_executor().spawn(loading);

        let cache = self.this.clone();
        window
            .spawn(cx, async move |cx| {
                let result = work.await;
                cache
                    .update(cx, |cache, _| cache.settle_bundled(key, result))
                    .ok();
                cx.on_next_frame(move |_, cx| cx.notify(view));
            })
            .detach();
    }

    /// Await a load and write its result back into the cache.
    ///
    /// **On task ownership.** The change's task list says to store the shared
    /// task in the entry, as GPUI does: `ImageCacheItem::Loading` holds a
    /// `Shared<Task<..>>` and `ImageCacheItem::get` polls it with
    /// `now_or_never()`. That shape is not reachable here. `Shared`, `.shared()`
    /// and `.now_or_never()` all come from the `futures` crate, which
    /// `packages/desktop` does not depend on and must not gain for this;
    /// `gpui::FutureExt` is `util`'s timeout helper, not `futures`', and gpui
    /// re-exports the `ImageLoadingTask` *alias* without re-exporting anything
    /// that can construct one.
    ///
    /// So the completed task writes its own result home through a
    /// [`WeakEntity`] instead, and the entry stays [`Entry::Loading`] until it
    /// does. The task is **detached** rather than parked in the entry: the
    /// completion handler replaces that very entry, which would drop the task
    /// handle from inside the task's own poll — a cancellation hazard that
    /// happens to work only because nothing awaits after it. A detached task is
    /// not cancelled either, and `Loading` entries are never eviction
    /// candidates, so the load is just as safe from being dropped as it would be
    /// held.
    ///
    /// The redraw is `cx.on_next_frame(|_, cx| cx.notify(view))` — never a
    /// notify inside the frame that started the load — mirroring
    /// `RetainAllImageCache::load` (`image_cache.rs:273-283`).
    fn deliver(
        &mut self,
        key: u64,
        work: Task<Result<Arc<RenderImage>, CoverError>>,
        view: EntityId,
        window: &mut Window,
        cx: &mut App,
    ) {
        let cache = self.this.clone();
        window
            .spawn(cx, async move |cx| {
                let result = work.await;
                cache
                    .update_in(cx, |cache, window, cx| {
                        cache.settle(key, result, window, cx)
                    })
                    .ok();
                cx.on_next_frame(move |_, cx| cx.notify(view));
            })
            .detach();
    }

    /// Record a finished cover and let the next queued one start.
    fn settle(
        &mut self,
        key: u64,
        result: Result<Arc<RenderImage>, CoverError>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.in_flight = self.in_flight.saturating_sub(1);
        let stamp = self.tick();

        match result {
            Ok(image) => {
                let cost = image_cost(&image);
                if cost > MEMORY_BUDGET_BYTES {
                    // A single bitmap larger than the whole budget cannot be
                    // admitted without breaking the invariant the budget exists
                    // to state. Recording it as a failure is the honest outcome:
                    // it renders the placeholder and is never refetched, where
                    // admitting it would put the cache permanently over budget
                    // and evicting it immediately would be a fetch loop.
                    self.entries.insert(
                        key,
                        Entry::Failed {
                            error: CoverError::new("the cover is larger than the memory budget")
                                .into(),
                            last_used: stamp,
                        },
                    );
                } else {
                    // The budget is a ceiling with one bounded exception, and it
                    // is worth writing down rather than discovering.
                    //
                    // `make_room` gives up when `lru_victim` finds nothing —
                    // every remaining entry is `Loading`, `Queued` or `Pinned`,
                    // none of which may be reclaimed — and this line then adds
                    // `cost` regardless. So `resident_bytes` can finish above
                    // `MEMORY_BUDGET_BYTES`.
                    //
                    // The overshoot is bounded by the set that can settle before
                    // any of them is evictable: at most `MAX_IN_FLIGHT` bitmaps,
                    // each of them already rejected above if it alone exceeds the
                    // budget. With real covers that is six `400x400` bitmaps —
                    // 3.8 MB against a 64 MiB budget, under 6 %.
                    //
                    // Neither alternative is better. Refusing the admission would
                    // throw away a cover that has already been fetched and
                    // decoded, and negative-cache it, so the element would draw
                    // its placeholder forever for a cover that is sitting in
                    // hand. Evicting a `Loading` entry would drop the record a
                    // second requester is waiting on and start a duplicate fetch
                    // for the same URL. A small, bounded, transient overshoot is
                    // the cheapest of the three.
                    self.make_room(cost, window, cx);
                    self.resident_bytes += cost;
                    self.entries.insert(
                        key,
                        Entry::Loaded {
                            image,
                            cost,
                            last_used: stamp,
                        },
                    );
                }
            }
            Err(error) => {
                self.entries.insert(
                    key,
                    Entry::Failed {
                        error: error.into(),
                        last_used: stamp,
                    },
                );
            }
        }

        self.drain_pending(window, cx);
    }

    /// Record a finished bundled asset.
    fn settle_bundled(&mut self, key: u64, result: Result<Arc<RenderImage>, ImageCacheError>) {
        let stamp = self.tick();
        let entry = match result {
            Ok(image) => Entry::Pinned(image),
            // A bundled asset that will not load is recorded like any other
            // failure, so a broken name costs one attempt rather than one per
            // frame. It is evictable, which means it is also retried, which is
            // the right behaviour for the one case that could be transient — a
            // `Resource::Path` whose file was not there yet.
            Err(error) => Entry::Failed {
                error,
                last_used: stamp,
            },
        };
        self.entries.insert(key, entry);
    }

    /// Evict until an entry of `incoming` bytes fits inside the budget, or until
    /// there is nothing left that may be evicted.
    ///
    /// The victim is found by scanning for the smallest `last_used` rather than
    /// by maintaining an intrusive list. Eviction is rare, the map is bounded in
    /// the hundreds, and pulling in an `lru` crate would add a package to the
    /// graph for an O(n) scan that never runs in a hot path.
    ///
    /// This is best-effort, not a guarantee: it can return with the budget still
    /// unmet. `settle` admits the entry anyway, and the comment there states the
    /// bound on the resulting overshoot and why it is the cheapest option.
    fn make_room(&mut self, incoming: usize, window: &mut Window, cx: &mut App) {
        while self.resident_bytes + incoming > MEMORY_BUDGET_BYTES {
            // Nothing evictable is left: every remaining entry is `Loading`,
            // `Queued` or `Pinned`. Giving up here rather than looping is what
            // makes the ceiling soft — see `settle`.
            let Some(victim) = self.lru_victim() else {
                break;
            };

            // Only a `Loaded` victim frees bytes. A `Failed` one is evicted just
            // the same — it takes its turn in the LRU order, so a negative record
            // never becomes immortal — but it holds no bitmap, so the loop frees
            // nothing this pass and simply moves on to the next victim.
            if let Some(Entry::Loaded { image, cost, .. }) = self.entries.remove(&victim) {
                self.resident_bytes = self.resident_bytes.saturating_sub(cost);
                // Not merely dropping the `Arc`: that frees the host copy and
                // leaves the sprite atlas entry behind (`app.rs:2071`).
                // Forgetting this call leaks GPU texture memory invisibly.
                cx.drop_image(image, Some(window));
            }
        }
    }

    /// The key of the least recently used evictable entry, if there is one.
    ///
    /// `Loading` and `Queued` are excluded because there is nothing to reclaim
    /// and dropping the record would start a second fetch for the same cover.
    /// `Pinned` is excluded because bundled assets must survive cover pressure.
    fn lru_victim(&self) -> Option<u64> {
        self.entries
            .iter()
            .filter_map(|(key, entry)| match entry {
                Entry::Loaded { last_used, .. } | Entry::Failed { last_used, .. } => {
                    Some((*last_used, *key))
                }
                Entry::Queued | Entry::Loading | Entry::Pinned(_) => None,
            })
            .min()
            .map(|(_, key)| key)
    }

    /// Start as many queued fetches as there are free slots.
    fn drain_pending(&mut self, window: &mut Window, cx: &mut App) {
        while self.in_flight < MAX_IN_FLIGHT {
            let Some(next) = self.pending.pop_front() else {
                break;
            };
            // A queued key whose entry is no longer `Queued` was resolved by
            // some other path — or the cache was cleared under it — and starting
            // a fetch for it now would overwrite a resident bitmap with a second
            // download of the same thing.
            if !matches!(self.entries.get(&next.key), Some(Entry::Queued)) {
                continue;
            }
            self.start_cover(next.key, next.url, next.view, window, cx);
        }
    }
}

impl Entry {
    /// The bitmap this entry is holding, if it is holding one.
    fn into_image(self) -> Option<Arc<RenderImage>> {
        match self {
            Entry::Loaded { image, .. } | Entry::Pinned(image) => Some(image),
            Entry::Queued | Entry::Loading | Entry::Failed { .. } => None,
        }
    }
}

impl ImageCache for CoverCache {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        let key = gpui::hash(resource);
        let stamp = self.tick();

        match self.entries.get_mut(&key) {
            Some(Entry::Loaded {
                image, last_used, ..
            }) => {
                *last_used = stamp;
                return Some(Ok(image.clone()));
            }
            // Pinned entries carry no stamp: they are not eviction candidates,
            // so there is no order for them to hold a place in.
            Some(Entry::Pinned(image)) => return Some(Ok(image.clone())),
            Some(Entry::Failed { error, last_used }) => {
                *last_used = stamp;
                return Some(Err(error.clone()));
            }
            // In flight or waiting for a slot. `None` means "still loading" to
            // the element, which draws the box behind the image and nothing else.
            Some(Entry::Queued | Entry::Loading) => return None,
            None => {}
        }

        // Captured here rather than inside the task, because `current_view` is
        // only meaningful during a draw and asserts as much
        // (`window.rs:3361-3364`).
        //
        // **The redraw is aimed at the first requester, and only at it.** A
        // second view that lays out the same cover while it is `Queued` or
        // `Loading` returns `None` above without re-aiming, so it never becomes
        // the notify target. That is reachable in ordinary use: Collection and
        // Search both resolve `CoverSize::Row` for the same track and therefore
        // share one entry, keyed by URL.
        //
        // It is harmless while every cover-drawing view outlives its fetches.
        // `App::notify` looks up the window invalidators registered for the
        // entity and dirties the whole window tree (`app.rs:2034-2042`), and a
        // notify repaints every view in it, not just the named one — so whoever
        // is drawing now gets the cover regardless of who asked. Today every such
        // view (`Home`, `Collection`, `Settings`, `Player`, `AccountMenu`) is
        // held by `AppLayout` for the life of the process, so the target is
        // always alive.
        //
        // It stops being harmless the moment a cover is drawn from a *transient*
        // view. If the named entity is released before the fetch settles,
        // `notify` finds no invalidator, falls through to `pending_notifications`
        // and invalidates no window: the cover stays blank until unrelated input
        // happens to repaint. A popover, a modal, or the queue list once it is
        // windowed would each make that reachable. The fix then is to re-aim on
        // every `load` — keep the requester set on the entry, or notify the
        // current view as well — not to move this line.
        let view = window.current_view();

        match resource {
            Resource::Uri(uri) => {
                let url = uri.to_string();
                if self.in_flight >= MAX_IN_FLIGHT {
                    self.entries.insert(key, Entry::Queued);
                    self.pending.push_back(Pending { key, url, view });
                } else {
                    self.start_cover(key, url, view, window, cx);
                }
            }
            Resource::Embedded(_) | Resource::Path(_) => {
                self.start_bundled(key, resource.clone(), view, window, cx);
            }
        }

        None
    }
}

#[cfg(test)]
impl CoverCache {
    /// The accounted total the budget governs.
    fn resident_bytes(&self) -> usize {
        self.resident_bytes
    }

    /// Whether this resource is resident as a drawable bitmap.
    fn is_loaded(&self, resource: &Resource) -> bool {
        matches!(
            self.entries.get(&gpui::hash(resource)),
            Some(Entry::Loaded { .. })
        )
    }

    /// Whether this resource is resident as a bundled asset eviction skips.
    fn is_pinned(&self, resource: &Resource) -> bool {
        matches!(
            self.entries.get(&gpui::hash(resource)),
            Some(Entry::Pinned(_))
        )
    }

    /// Whether this resource is holding a negative record.
    fn is_failed(&self, resource: &Resource) -> bool {
        matches!(
            self.entries.get(&gpui::hash(resource)),
            Some(Entry::Failed { .. })
        )
    }

    /// Run the real eviction loop as though an entry of this size were being
    /// admitted, so a test can force eviction without decoding a budget's worth
    /// of bitmaps first. The production path is the one being exercised.
    fn make_room_for(&mut self, incoming: usize, window: &mut Window, cx: &mut App) {
        self.make_room(incoming, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::fs;
    use std::path::PathBuf;
    use std::sync::Mutex;
    use std::task::{Context as TaskContext, Poll, Waker};

    use gpui::{
        AssetSource as _, Context, ImageSource, InteractiveElement as _, IntoElement,
        ParentElement as _, Pixels, Render, SharedString, Styled as _, TestAppContext,
        VisualTestContext, div, img, point, px, size,
    };
    use ui::{Assets, ShelfCard};

    // ---- the fake source -------------------------------------------------

    /// A gate a fake fetch parks on until a test opens it.
    ///
    /// Hand-rolled because `packages/desktop` has no `futures` dependency and so
    /// no oneshot channel. A blocking `mpsc::recv` was rejected outright: it
    /// would occupy a thread of the test executor and deadlock
    /// `run_until_parked`. Registering the waker rather than re-waking on every
    /// poll matters for the same reason — a self-waking future never lets the
    /// executor park, so the test would spin instead of finishing.
    #[derive(Default)]
    struct Latch {
        inner: Mutex<LatchInner>,
    }

    #[derive(Default)]
    struct LatchInner {
        open: bool,
        waiting: Vec<Waker>,
    }

    impl Latch {
        fn release(&self) {
            let mut inner = self.inner.lock().expect("the latch is not poisoned");
            inner.open = true;
            for waker in inner.waiting.drain(..) {
                waker.wake();
            }
        }
    }

    struct LatchWait(Arc<Latch>);

    impl Future for LatchWait {
        type Output = ();

        fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<()> {
            let mut inner = self.0.inner.lock().expect("the latch is not poisoned");
            if inner.open {
                Poll::Ready(())
            } else {
                inner.waiting.push(cx.waker().clone());
                Poll::Pending
            }
        }
    }

    /// A source that answers from a map and counts what it was asked for.
    ///
    /// The same seam `PlayerVm` takes its `PlayerBackend` through, for the same
    /// reason: the rules worth testing here — fetched once, capped at six, never
    /// refetched after a failure — are invisible in rendered output.
    struct FakeSource {
        answers: HashMap<String, Result<Vec<u8>, CoverError>>,
        calls: Mutex<Vec<String>>,
        gate: Option<Arc<Latch>>,
    }

    impl FakeSource {
        fn new(answers: impl IntoIterator<Item = (String, Result<Vec<u8>, CoverError>)>) -> Self {
            Self {
                answers: answers.into_iter().collect(),
                calls: Mutex::new(Vec::new()),
                gate: None,
            }
        }

        fn gated(mut self, gate: Arc<Latch>) -> Self {
            self.gate = Some(gate);
            self
        }

        fn calls(&self) -> usize {
            self.calls
                .lock()
                .expect("the counter is not poisoned")
                .len()
        }

        /// How many times one URL specifically was asked for, so a test with
        /// both a failing and a succeeding cover can hold each to its own rule.
        fn calls_for(&self, url: &str) -> usize {
            self.calls
                .lock()
                .expect("the counter is not poisoned")
                .iter()
                .filter(|called| *called == url)
                .count()
        }
    }

    impl CoverSource for FakeSource {
        fn fetch(&self, url: String) -> CoverFuture {
            self.calls
                .lock()
                .expect("the counter is not poisoned")
                .push(url.clone());

            let answer = self.answers.get(&url).cloned().unwrap_or_else(|| {
                Err(CoverError::new(
                    "the fake source was asked for an unknown cover",
                ))
            });
            let gate = self.gate.clone();

            Box::pin(async move {
                if let Some(gate) = gate {
                    LatchWait(gate).await;
                }
                answer
            })
        }
    }

    // ---- a view that draws covers ---------------------------------------

    /// The smallest thing that lays out images under a mounted cache.
    ///
    /// Drawing is the only way to reach `ImageCache::load` honestly:
    /// `window.current_view()` asserts it is inside a draw, so calling `load`
    /// directly would exercise a path production never takes.
    struct CoverProbe {
        covers: Entity<CoverCache>,
        sources: Vec<ImageSource>,
    }

    impl Render for CoverProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .image_cache(self.covers.clone())
                .children(self.sources.iter().cloned().map(|source| {
                    // Both dimensions explicit, exactly as the real cover slots
                    // give them, so a decoded image's aspect ratio cannot resize
                    // the box (`img.rs:335-336`).
                    img(source).w(px(8.)).h(px(8.))
                }))
        }
    }

    /// One laid-out frame.
    fn frame(cx: &mut VisualTestContext, probe: &Entity<CoverProbe>) {
        let probe = probe.clone();
        cx.draw(point(px(0.), px(0.)), size(px(400.), px(400.)), |_, _| {
            probe.into_any_element()
        });
    }

    // ---- a view that draws Home's real shelf row ------------------------

    /// The element key `debug_bounds` looks the measured row up by.
    const ROW_SELECTOR: &str = "shelf-row-probe";

    /// The title the service actually returns for one of the two landing
    /// playlists, and the string that was observed rendering as eight stacked
    /// letters. One line at the card's real width.
    const CARD_TITLE: &str = "Премьера";

    /// Home's own card width (`views/home.rs:49`).
    const CARD_WIDTH: Pixels = px(140.);

    /// The gap the design gives this row (§4.2, `views/home.rs`).
    const CARD_GAP: Pixels = px(20.);

    /// Roughly the width of the content card Home draws inside
    /// (`archive/2026-08-26-home-feed/design.md:175` measures it at about 959),
    /// so the row has the real amount of free space around two cards. The amount
    /// of free space is not incidental — see the test below.
    const ROW_WIDTH: Pixels = px(959.);

    /// Home's shelf row, built the way `views/home.rs::shelf_section` builds it,
    /// under the mounted cache.
    ///
    /// The row is reproduced rather than simplified because the collapse this
    /// guards against is not a property of the card alone: a `ShelfCard` in a
    /// plain block `div` lays out correctly with either width rule, so a probe
    /// that drew one card in isolation would pass whatever the widget did. The
    /// missing ingredient is the flex row with free space in it.
    ///
    /// The selector is on the row, and `items_start` makes the row's height the
    /// tallest card's height, so the cards stay direct flex children exactly as
    /// they are in Home and no wrapper perturbs the layout. `packages/ui` gains
    /// no test hook.
    struct ShelfRowProbe {
        covers: Entity<CoverCache>,
        cover: Option<SharedString>,
        cards: usize,
    }

    impl Render for ShelfRowProbe {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let cover = self.cover.clone();

            div().image_cache(self.covers.clone()).child(
                gpui_component::h_flex()
                    .debug_selector(|| ROW_SELECTOR.to_string())
                    .w_full()
                    .items_start()
                    .gap(CARD_GAP)
                    .children((0..self.cards).map(|index| {
                        ShelfCard::new(("probe", index), CARD_TITLE)
                            .width(CARD_WIDTH)
                            .cover(cover.clone())
                    })),
            )
        }
    }

    fn row_frame(cx: &mut VisualTestContext, probe: &Entity<ShelfRowProbe>) {
        let probe = probe.clone();
        cx.draw(point(px(0.), px(0.)), size(ROW_WIDTH, px(600.)), |_, _| {
            probe.into_any_element()
        });
    }

    fn row_height(cx: &mut VisualTestContext) -> Pixels {
        cx.debug_bounds(ROW_SELECTOR)
            .expect("the shelf row was laid out")
            .size
            .height
    }

    /// Draw the row with no cover, then with one, and return both heights.
    ///
    /// Three frames after the cover is set, on purpose. The first reaches
    /// `ImageCache::load`, which misses and spawns the fetch; `run_until_parked`
    /// settles the fetch and the decode; the third lays the row out with the
    /// bitmap resident, which is the only frame where the aspect ratio exists.
    fn heights_without_and_with_cover(
        cx: &mut VisualTestContext,
        probe: &Entity<ShelfRowProbe>,
        url: &str,
    ) -> (Pixels, Pixels) {
        row_frame(cx, probe);
        let without = row_height(cx);

        let url = url.to_string();
        cx.update(|_, cx| {
            probe.update(cx, |probe, cx| {
                probe.cover = Some(url.into());
                cx.notify();
            });
        });

        row_frame(cx, probe);
        cx.run_until_parked();
        row_frame(cx, probe);

        (without, row_height(cx))
    }

    /// A cover arriving must not change the height of Home's shelf row.
    ///
    /// This is the regression guard for the third defect behind "Home draws no
    /// artwork", and the only one of the three that this change introduced rather
    /// than exposed: `ui::ShelfCard`'s text column sized itself with `w_full()`,
    /// a cross-axis percentage, and next to a *loaded* image it collapsed to the
    /// width of one glyph — `Премьера` rendered as eight stacked letters and the
    /// section below Home's shelf was pushed off the page. It could not happen
    /// before this change, because no cover had ever loaded beside it.
    ///
    /// The row is measured twice in one window, so nothing depends on a rem size,
    /// a font metric or a designed number: the same row with no cover is the
    /// expected height. `ui::shelf_card`'s own
    /// `a_cover_does_not_change_the_card_geometry` asserts the same intent at
    /// construction, which cannot see this — the collapse is a layout result, not
    /// a field.
    ///
    /// Two assertions exist only to stop this from passing vacuously, and both
    /// earned their place by catching a first version of this test that did:
    ///
    /// - The cover must be **decoded and resident**, not merely requested.
    ///   `Img::request_layout` sets `style.aspect_ratio` from the bitmap's own
    ///   pixels only on the branch where the data arrived
    ///   (`gpui-0.2.2/src/elements/img.rs:335-336`), so a cover that failed to
    ///   load lays out correctly either way. `resident_bytes` is therefore checked
    ///   against `frame_cost` before the heights are compared.
    /// - The row must be the **real** row. A `ShelfCard` drawn in a plain block
    ///   `div` lays out correctly with either width rule; the first version of
    ///   this test did exactly that and passed with `w_full()` restored. The
    ///   missing ingredient is the flex row with free space in it, which is why
    ///   `ShelfRowProbe` reproduces `shelf_section`'s container rather than
    ///   simplifying it.
    #[gpui::test]
    async fn a_loaded_cover_does_not_collapse_the_card_text(cx: &mut TestAppContext) {
        // Square, like every size the service names, so the aspect ratio is 1 and
        // the crop cannot resize the box even in principle. The collapse does not
        // need a lopsided bitmap.
        const SIDE: u32 = 64;

        let url = "https://example.test/cover/card/400x400".to_string();
        let source = Arc::new(FakeSource::new([(url.clone(), Ok(png(SIDE, SIDE, 0x40)))]));
        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        // Two cards, which is what the live service actually returned for this
        // account, and therefore the amount of free space the row really has.
        let (probe, cx) = cx.add_window_view(|_, _| ShelfRowProbe {
            covers: cache.clone(),
            cover: None,
            cards: 2,
        });

        let (without_cover, with_cover) = heights_without_and_with_cover(cx, &probe, &url);

        assert!(
            without_cover > px(0.),
            "the row measured no height at all, so nothing below is meaningful"
        );
        assert_eq!(
            source.calls_for(&url),
            1,
            "the cover was never fetched, so this test proves nothing"
        );
        cache.read_with(cx, |cache, _| {
            assert_eq!(
                cache.resident_bytes(),
                frame_cost(SIDE as i32, SIDE as i32),
                "the cover did not decode, so no aspect ratio was ever set and \
                 the collapse could not have been reached"
            );
        });

        assert_eq!(
            with_cover, without_cover,
            "a loaded cover changed the row's height: the card's text column \
             collapsed and the title wrapped"
        );
    }

    // ---- hand-rolled PNG ------------------------------------------------
    //
    // A bitmap of a known size has to come from somewhere, and `image` is not a
    // dependency of this package — it reaches the decoder only through
    // `gpui::Image::to_image_data`. Writing the smallest legal PNG by hand is
    // cheaper than adding a dev dependency for it, and it is the only way to
    // make the eviction test's arithmetic exact: the decoded cost is
    // `width * height * 4` and nothing else.

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn adler32(bytes: &[u8]) -> u32 {
        let (mut a, mut b) = (1u32, 0u32);
        for byte in bytes {
            a = (a + u32::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        (b << 16) | a
    }

    /// A zlib stream of deflate "stored" blocks: no compression, no Huffman
    /// tables, no encoder. Legal deflate, and about fifty lines shorter than
    /// anything that compresses.
    fn zlib_stored(raw: &[u8]) -> Vec<u8> {
        // 0x78 0x01: deflate, 32 KiB window, no preset dictionary, and a check
        // byte that makes the pair divisible by 31.
        let mut out = vec![0x78, 0x01];

        let mut chunks = raw.chunks(0xFFFF).peekable();
        if raw.is_empty() {
            out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
        }
        while let Some(chunk) = chunks.next() {
            let final_block = u8::from(chunks.peek().is_none());
            let len = chunk.len() as u16;
            out.push(final_block);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }

        out.extend_from_slice(&adler32(raw).to_be_bytes());
        out
    }

    fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);

        let mut crc_input = Vec::with_capacity(4 + data.len());
        crc_input.extend_from_slice(kind);
        crc_input.extend_from_slice(data);
        out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
    }

    /// A solid 8-bit greyscale PNG of exactly this size.
    ///
    /// Greyscale rather than RGB because the encoded form is then a quarter the
    /// size, and the *decoded* form — the thing the budget counts — is BGRA8
    /// either way.
    fn png(width: u32, height: u32, shade: u8) -> Vec<u8> {
        let mut raw = Vec::with_capacity((height * (width + 1)) as usize);
        for _ in 0..height {
            raw.push(0u8); // filter type 0: none
            raw.extend(std::iter::repeat_n(shade, width as usize));
        }

        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

        let mut header = Vec::with_capacity(13);
        header.extend_from_slice(&width.to_be_bytes());
        header.extend_from_slice(&height.to_be_bytes());
        // depth 8, colour type 0 (greyscale), deflate, adaptive filtering, no
        // interlacing.
        header.extend_from_slice(&[8, 0, 0, 0, 0]);

        png_chunk(&mut out, b"IHDR", &header);
        png_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
        png_chunk(&mut out, b"IEND", &[]);
        out
    }

    fn scratch(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("music-cover-cache-{name}-{}", std::process::id()))
    }

    fn uri(url: &str) -> Resource {
        Resource::Uri(url.to_string().into())
    }

    // ---- the tests -------------------------------------------------------

    /// The cost of a bitmap is its own pixels, four bytes each. Charging the
    /// encoded size instead would let a 30 KB JPEG and the 640 KB PNG of the
    /// same artwork be accounted differently while occupying identical textures.
    #[test]
    fn a_bitmap_costs_four_bytes_for_every_pixel_it_has() {
        assert_eq!(frame_cost(100, 100), 40_000);
        assert_eq!(frame_cost(400, 400), 640_000);
        assert_eq!(frame_cost(0, 0), 0);
        // A dimension the platform reported as negative must not wrap into a
        // budget-clearing number.
        assert_eq!(frame_cost(-4, 100), 0);
    }

    /// Each magic number the pipeline claims to know, and nothing else.
    #[test]
    fn only_the_four_declared_magic_numbers_are_recognised() {
        assert_eq!(
            sniff(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(
            sniff(&[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A]),
            Some(ImageFormat::Png)
        );
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageFormat::Webp));
        assert_eq!(sniff(b"GIF89a\0"), Some(ImageFormat::Gif));
        assert_eq!(sniff(b"GIF87a\0"), Some(ImageFormat::Gif));

        assert_eq!(sniff(&[]), None, "an empty buffer");
        assert_eq!(sniff(&[0xFF, 0xD8]), None, "a truncated JPEG magic");
        // A RIFF container that is not WebP — a wave file, say — must not be
        // handed to an image decoder.
        assert_eq!(sniff(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(sniff(b"RIFF"), None, "RIFF with no four-character code");
        assert_eq!(
            sniff(b"<svg xmlns="),
            None,
            "text that is not a raster image"
        );
    }

    /// Once loads have settled the budget holds, the evicted textures are
    /// released, and the bundled asset survives the sweep.
    ///
    /// Six 2048×2048 bitmaps are 96 MiB of decoded pixels against a 64 MiB
    /// budget, so exactly four fit and two have to go. The sizes are chosen so
    /// the arithmetic is exact rather than approximately over.
    ///
    /// The name says "once loads have settled" because that is exactly what is
    /// checked, and the code guarantees no more: `make_room` cannot reclaim a
    /// `Loading` entry, so several bitmaps completing in one pass can leave
    /// `resident_bytes` transiently above the budget by at most `MAX_IN_FLIGHT`
    /// admissions. That bound and its justification live at the admission site
    /// in `settle`. Every assertion here runs after `run_until_parked`, with
    /// nothing in flight, which is the state the ceiling is exact in.
    ///
    /// This deliberately breaks the margin the design relies on — the real
    /// budget is over twelve times the largest single frame — so the covers
    /// thrash: every frame evicts and re-requests. That is the documented
    /// consequence of laying out more than the budget at once, and it is why
    /// the fetch count is not asserted here.
    #[gpui::test]
    fn the_accounted_size_is_within_budget_once_loads_settle_and_the_pinned_asset_survives(
        cx: &mut TestAppContext,
    ) {
        const SIDE: u32 = 2048;
        const COVERS: usize = 6;
        // 2048 × 2048 × 4 = 16 MiB, so exactly four fill the budget.
        const FITS: usize = MEMORY_BUDGET_BYTES / (SIDE as usize * SIDE as usize * 4);

        let bundled_path = scratch("pinned").with_extension("png");
        fs::write(&bundled_path, png(16, 16, 0x40)).expect("the scratch file is writable");

        let urls: Vec<String> = (0..COVERS)
            .map(|index| format!("https://example.test/cover/{index}/400x400"))
            .collect();
        let source =
            Arc::new(FakeSource::new(urls.iter().enumerate().map(
                |(index, url)| (url.clone(), Ok(png(SIDE, SIDE, index as u8))),
            )));

        // `nowhere` so a test never writes 25 MB of scratch PNGs into the user's
        // real cache directory.
        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let mut sources: Vec<ImageSource> = vec![bundled_path.as_path().into()];
        sources.extend(urls.iter().map(|url| ImageSource::from(url.clone())));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources,
        });

        let bundled = Resource::Path(bundled_path.as_path().into());

        // Checked after every round rather than only at the end, so a budget
        // that is respected once and blown on the next admission is caught.
        // Each check runs after `run_until_parked`, so nothing is in flight and
        // the ceiling is exact — see the doc comment above.
        for round in 0..6 {
            frame(cx, &probe);
            cx.run_until_parked();

            cx.update(|_, app| {
                let cache = cache.read(app);
                assert!(
                    cache.resident_bytes() <= MEMORY_BUDGET_BYTES,
                    "round {round} ran over budget at {} bytes",
                    cache.resident_bytes()
                );
                let resident = urls.iter().filter(|url| cache.is_loaded(&uri(url))).count();
                assert!(
                    resident <= FITS,
                    "round {round} held {resident} bitmaps where only {FITS} fit"
                );
            });
        }

        cx.update(|_, app| {
            let cache = cache.read(app);

            let resident = urls.iter().filter(|url| cache.is_loaded(&uri(url))).count();
            assert!(
                resident < COVERS,
                "nothing was evicted, so the budget bounded nothing"
            );
            assert!(
                source.calls() > COVERS,
                "no cover was ever re-requested, so nothing was actually evicted"
            );
            assert!(
                cache.is_pinned(&bundled),
                "the bundled asset was evicted by cover pressure"
            );
        });

        fs::remove_file(&bundled_path).ok();
    }

    /// A burst of requests is not a burst of connections.
    ///
    /// Twelve covers are laid out in one frame against a cap of six. The fake
    /// parks every fetch on a latch, so the count observed before the latch
    /// opens is exactly the number in flight.
    #[gpui::test]
    fn at_most_six_fetches_are_in_flight_at_once(cx: &mut TestAppContext) {
        let gate = Arc::new(Latch::default());
        let urls: Vec<String> = (0..12)
            .map(|index| format!("https://example.test/cover/{index}/100x100"))
            .collect();
        let source = Arc::new(
            FakeSource::new(urls.iter().map(|url| (url.clone(), Ok(png(8, 8, 0x20)))))
                .gated(gate.clone()),
        );

        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources: urls
                .iter()
                .map(|url| ImageSource::from(url.clone()))
                .collect(),
        });

        frame(cx, &probe);
        cx.run_until_parked();

        assert_eq!(
            source.calls(),
            MAX_IN_FLIGHT,
            "the cap did not hold: {} fetches were issued at once",
            source.calls()
        );

        // A further frame while the first six are still parked must not issue a
        // seventh — the queued entries are recorded, not re-requested.
        frame(cx, &probe);
        cx.run_until_parked();
        assert_eq!(source.calls(), MAX_IN_FLIGHT, "a redraw re-issued fetches");

        gate.release();
        cx.run_until_parked();

        assert_eq!(
            source.calls(),
            urls.len(),
            "the queue did not drain as slots freed"
        );
    }

    /// A missing cover costs one request, not one per frame — and is tried again
    /// once its record has been evicted.
    ///
    /// A cover that loads is laid out beside the missing one, so eviction can be
    /// driven by real memory pressure rather than by a contrived call: the
    /// resident bitmap is what makes `make_room` have anything to do, and the
    /// negative record then takes its turn in the same LRU order.
    #[gpui::test]
    fn a_failed_cover_is_fetched_once_and_again_after_eviction(cx: &mut TestAppContext) {
        let missing = "https://example.test/cover/missing/100x100".to_string();
        let present = "https://example.test/cover/present/100x100".to_string();
        let source = Arc::new(FakeSource::new([
            (missing.clone(), Err(CoverError::new("404"))),
            (present.clone(), Ok(png(32, 32, 0x60))),
        ]));

        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources: vec![
                ImageSource::from(missing.clone()),
                ImageSource::from(present.clone()),
            ],
        });

        for _ in 0..10 {
            frame(cx, &probe);
            cx.run_until_parked();
        }

        cx.update(|_, app| {
            assert_eq!(
                source.calls_for(&missing),
                1,
                "ten frames issued {} requests for one missing cover",
                source.calls_for(&missing)
            );
            assert!(cache.read(app).is_failed(&uri(&missing)));
        });

        // The real admission path: make room for one more bitmap when the budget
        // is already full. The loop sweeps in LRU order, and the negative record
        // is in that order like anything else.
        cx.update(|window, app| {
            cache.update(app, |cache, cx| {
                cache.make_room_for(MEMORY_BUDGET_BYTES, window, cx);
            });
        });

        cx.update(|_, app| {
            assert!(
                !cache.read(app).is_failed(&uri(&missing)),
                "the negative record survived eviction, so it could never be retried"
            );
        });

        frame(cx, &probe);
        cx.run_until_parked();

        assert_eq!(
            source.calls_for(&missing),
            2,
            "the cover was not retried after its record was evicted"
        );
    }

    /// The disk directory is pruned once at launch, on a background task.
    ///
    /// The budget is lowered for the test rather than seeding 256 MiB, and the
    /// assertion is made only after the executor has run — before that the
    /// directory is still over budget, which is itself the proof that no
    /// synchronous prune happened during construction.
    #[gpui::test]
    fn the_disk_directory_is_pruned_at_launch_off_the_main_thread(cx: &mut TestAppContext) {
        let dir = scratch("launch-prune");
        fs::remove_dir_all(&dir).ok();
        fs::create_dir_all(&dir).expect("the scratch directory is creatable");
        for name in ["a", "b", "c"] {
            fs::write(dir.join(name), vec![0u8; 100]).expect("the scratch file is writable");
        }

        let store = CoverStore::at(&dir).with_budget(150);
        let source = Arc::new(FakeSource::new([]));

        let cache = cx.update(|cx| CoverCache::with_store(source, store, cx));

        let before = total_size(&dir);
        assert_eq!(
            before, 300,
            "construction pruned synchronously on the main thread"
        );

        cx.run_until_parked();

        let after = total_size(&dir);
        assert!(
            after <= 150,
            "the launch prune left the directory at {after} bytes"
        );

        drop(cache);
        fs::remove_dir_all(&dir).ok();
    }

    fn total_size(dir: &PathBuf) -> u64 {
        fs::read_dir(dir)
            .expect("the scratch directory is readable")
            .flatten()
            .filter_map(|entry| entry.metadata().ok())
            .map(|metadata| metadata.len())
            .sum()
    }

    /// A resident cover is served from memory. Without this the cache would be a
    /// download manager that happens to keep bitmaps.
    #[gpui::test]
    fn a_resident_cover_is_served_without_a_second_fetch(cx: &mut TestAppContext) {
        let url = "https://example.test/cover/resident/100x100".to_string();
        let source = Arc::new(FakeSource::new([(url.clone(), Ok(png(32, 32, 0x80)))]));

        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources: vec![ImageSource::from(url.clone())],
        });

        for _ in 0..5 {
            frame(cx, &probe);
            cx.run_until_parked();
        }

        cx.update(|_, app| {
            let cache = cache.read(app);
            assert_eq!(source.calls(), 1, "the cover was fetched more than once");
            assert!(cache.is_loaded(&uri(&url)));
            assert_eq!(cache.resident_bytes(), frame_cost(32, 32));
        });
    }

    // ---- the bundled-asset arm -------------------------------------------
    //
    // The mount sits on the shell's root element (`main.rs:277`), so it
    // intercepts every `img()` in the app and not only the covers. `ui::Avatar`
    // draws two bundled assets through it — `images/default-avatar.webp` when an
    // account has no initials to show (`avatar.rs:152`) and `images/plus.svg`
    // behind the `is_plus` flag (`avatar.rs:187`) — and both arrive as
    // `Resource::Embedded`, because `img()` turns any string that is not a URI
    // into one (`gpui-0.2.2/src/elements/img.rs:72-79`).
    //
    // **What a headless test cannot reach here, and why.** Resolving an embedded
    // name needs the app's `AssetSource`, and a `TestAppContext` cannot be given
    // one in gpui 0.2.2. `TestAppContext::build` hard-codes the unit source,
    // `Arc::new(())` (`app/test_context.rs:129,134`); `App::asset_source` is a
    // private field with no setter (`app.rs:549`); `App::new_app`, the only
    // constructor that takes a source, is `pub(crate)` (`app.rs:596`); and
    // `with_assets` exists solely on `Application` (`app.rs:155`), which is built
    // over a real platform and started with `run`, so it is not constructible
    // inside a test binary. `ui::Assets` therefore cannot be installed under
    // `#[gpui::test]`, and an embedded *name* resolves to nothing there.
    //
    // So the arm is covered in two halves that meet in the middle:
    //
    //   * the first test drives the genuine `Resource::Embedded` and pins the
    //     routing — the thing that would send the avatar down the cover
    //     pipeline and out to the network — under the unit asset source;
    //   * the second takes the real bytes `ui::Assets` holds for those two
    //     names and proves they decode, pin, and survive cover pressure,
    //     driving them in as `Resource::Path`: the other half of the same
    //     `match` arm in `load`, through the same `start_bundled` and the same
    //     `settle_bundled`.
    //
    // The single link left unasserted is that the source GPUI consults in
    // production *is* `ui::Assets` — `main.rs:42`,
    // `Application::new().with_assets(Assets)`, one line with no branch in it.

    /// A bundled asset is handed to GPUI's loader, never to the cover source.
    ///
    /// This is the failure the mount makes possible and nothing else in the
    /// suite would catch: `images/default-avatar.webp` is not a URL, so a
    /// `Resource::Embedded` that fell through to `start_cover` would be handed
    /// to `ymapi::fetch_cover` as one. The assertion is on the fake source's
    /// call count, because that is the only place the mistake is visible — the
    /// element draws nothing either way.
    ///
    /// Under the unit asset source the name cannot resolve, so the outcome
    /// recorded is `Failed` rather than `Pinned`; the second test below supplies
    /// the bytes this one cannot. What `Failed` does prove is the once-only
    /// rule: `load` returns the record on every later frame without starting a
    /// second loader task, which is why ten frames leave the entry untouched.
    #[gpui::test]
    fn an_embedded_asset_is_routed_to_the_loader_and_never_to_the_cover_source(
        cx: &mut TestAppContext,
    ) {
        // The literal `ui::Avatar` draws. Repeated rather than imported because
        // `DEFAULT_AVATAR` is private to `avatar.rs:17`; the assertion just below
        // is what keeps the copy honest, since a rename in `packages/ui` would
        // leave this name resolving to nothing and fail here.
        const AVATAR: &str = "images/default-avatar.webp";

        assert!(
            Assets.load(AVATAR).ok().flatten().is_some(),
            "`{AVATAR}` is not embedded, so `ui::Avatar` draws a name nothing can resolve"
        );

        // Built through the same `From<String>` the widget's `img()` call goes
        // through, so the test cannot pass by constructing a resource variant
        // the production path never produces.
        let drawn = ImageSource::from(AVATAR.to_string());
        assert!(
            matches!(drawn, ImageSource::Resource(Resource::Embedded(_))),
            "the avatar's own string stopped becoming an embedded resource"
        );

        let source = Arc::new(FakeSource::new([]));
        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources: vec![drawn],
        });

        for _ in 0..10 {
            frame(cx, &probe);
            cx.run_until_parked();
        }

        let embedded = Resource::Embedded(AVATAR.into());
        cx.update(|_, app| {
            let cache = cache.read(app);

            assert_eq!(
                source.calls(),
                0,
                "a bundled asset reached the cover pipeline: the mount would try to \
                 fetch `{AVATAR}` over the network as though it were a cover URL"
            );
            assert!(
                cache.is_failed(&embedded),
                "the embedded asset left no record, so every frame restarts its load"
            );
            // Bundled assets are outside the budget by design, whichever way they
            // resolve — see `Entry::Pinned`. A charge appearing here would mean
            // the avatar had been admitted as a cover.
            assert_eq!(cache.resident_bytes(), 0);
        });
    }

    /// The bytes behind both bundled names decode, pin, and outlive a sweep.
    ///
    /// The two assets take different branches of GPUI's loader: the portrait is
    /// a WebP and goes through `image::guess_format`, the Plus ring is an SVG
    /// and goes through the SVG renderer (`img.rs:634,693-707`). Exercising one
    /// would leave the other's decode unproven, and the ring is the one nobody
    /// can currently see on screen — no call site sets `Avatar::plus`, so it is
    /// drawn by no surface today (`account_menu.rs:180-182`).
    ///
    /// They are driven in as `Resource::Path` because the embedded name cannot
    /// resolve headlessly — see the note above this test. The bytes are the real
    /// ones, taken from `ui::Assets` rather than from a fixture, so a bundled
    /// file that GPUI cannot decode fails here rather than on someone's screen.
    ///
    /// A real cover is laid out beside them so the sweep has something to
    /// reclaim: `make_room` exits immediately when the budget is already met, so
    /// without a resident bitmap "the pinned assets survived" would be true of a
    /// sweep that never ran.
    #[gpui::test]
    fn the_real_bundled_asset_bytes_decode_and_pin_and_survive_cover_pressure(
        cx: &mut TestAppContext,
    ) {
        // Both names `ui::Avatar` draws, from `avatar.rs:17-18`, plus the
        // gradient app mark `ui::Navbar` draws through `img()` — an svg with
        // `<linearGradient>` is the one shape the alpha-mask `svg()` path never
        // exercised, so it needs its own proof that the image loader decodes it.
        const BUNDLED: [&str; 3] = [
            "images/default-avatar.webp",
            "images/plus.svg",
            "images/app-icon.svg",
        ];

        // Written out and read back as files because `Resource::Path` is the only
        // arm a headless app can resolve. The extension is left off deliberately:
        // GPUI's loader sniffs the bytes and never consults the name, so a file
        // called `...-0` proves the decode came from the content.
        let paths: Vec<PathBuf> = BUNDLED
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let bytes = Assets
                    .load(name)
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| panic!("`{name}` is not embedded in `ui::Assets`"));
                let path = scratch(&format!("bundled-{index}"));
                fs::write(&path, bytes).expect("the scratch file is writable");
                path
            })
            .collect();

        let url = "https://example.test/cover/pressure/400x400".to_string();
        let source = Arc::new(FakeSource::new([(url.clone(), Ok(png(32, 32, 0x50)))]));
        let cache =
            cx.update(|cx| CoverCache::with_store(source.clone(), CoverStore::nowhere(), cx));

        let mut sources: Vec<ImageSource> =
            paths.iter().map(|path| path.as_path().into()).collect();
        sources.push(ImageSource::from(url.clone()));

        let (probe, cx) = cx.add_window_view(|_, _| CoverProbe {
            covers: cache.clone(),
            sources,
        });

        frame(cx, &probe);
        cx.run_until_parked();

        let bundled: Vec<Resource> = paths
            .iter()
            .map(|path| Resource::Path(path.as_path().into()))
            .collect();

        cx.update(|_, app| {
            let cache = cache.read(app);
            for (name, resource) in BUNDLED.iter().zip(&bundled) {
                assert!(
                    cache.is_pinned(resource),
                    "`{name}` did not decode: the avatar draws nothing, with no error \
                     anywhere, because GPUI paints an errored image as empty"
                );
            }
            assert!(
                cache.is_loaded(&uri(&url)),
                "the cover beside them never loaded"
            );
            assert_eq!(
                source.calls(),
                1,
                "the bundled assets were fetched as covers as well as loaded"
            );
        });

        // The production eviction loop, asked to admit a budget's worth. It
        // sweeps every evictable entry and must reach none of the pinned ones.
        cx.update(|window, app| {
            cache.update(app, |cache, cx| {
                cache.make_room_for(MEMORY_BUDGET_BYTES, window, cx);
            });
        });

        cx.update(|_, app| {
            let cache = cache.read(app);
            assert!(
                !cache.is_loaded(&uri(&url)),
                "the sweep reclaimed nothing, so it proves nothing about what survived it"
            );
            for (name, resource) in BUNDLED.iter().zip(&bundled) {
                assert!(
                    cache.is_pinned(resource),
                    "cover pressure evicted `{name}`: scrolling a library would make the \
                     avatar disappear"
                );
            }
        });

        for path in &paths {
            fs::remove_file(path).ok();
        }
    }
}
