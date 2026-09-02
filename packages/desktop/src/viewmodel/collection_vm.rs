use std::collections::{HashMap, HashSet};

use gpui::{App, Context, Subscription, Task};
use ymapi::{TrackSummary, YMApi};

use crate::model::CollectionTab;
use crate::viewmodel::{LibraryVm, LikesVm, SessionVm};

/// How many liked tracks the Overview's card previews (design §6).
pub const PREVIEW_ROWS: usize = 6;

/// State for the Collection route.
///
/// Route-scoped in the narrowest sense: which tab is selected, and the metadata
/// of the six liked tracks the Overview's `Мне нравится` card previews. The
/// liked library it used to own — the `LibraryState`, the batched hydration, the
/// filter and its memo, the unlike notice and the two [`LikesVm`] subscriptions
/// — moved to [`LikedVm`](crate::viewmodel::LikedVm) with the screen those
/// things now belong to, so exactly one entity holds the liked library and it is
/// hydrated once. The Overview's two shelves are read straight off
/// [`LibraryVm`](crate::viewmodel::LibraryVm) by the view and are not
/// republished here either.
///
/// **The preview is derived, never stored as a sequence.** That is the whole
/// design: `preview` maps the first [`PREVIEW_ROWS`] ids `LikesVm` publishes
/// through a metadata cache, so an unlike made anywhere, a refused unlike, and
/// the promotion of the seventh id all fall out of the next derive with no
/// bookkeeping of removals and no restore map.
///
/// [`LikesVm`]: crate::viewmodel::LikesVm
pub struct CollectionVm {
    tab: CollectionTab,
    /// Metadata for ids the preview has asked about, keyed by id.
    ///
    /// Keyed rather than ordered because order is the liked set's answer, not
    /// this cache's: it is asked "what is this id" and nothing else.
    preview_meta: HashMap<String, TrackSummary>,
    /// Ids already requested, so a re-derive does not request them again.
    ///
    /// Distinct from `preview_meta`: an id that was asked about and never
    /// answered is in this set and not in that map, and asking again on every
    /// notify is what this prevents.
    requested: HashSet<String>,
    /// Retained: dropping a `Task` cancels the work mid-flight.
    task: Option<Task<()>>,
    /// Retained: this is how ids landing, an unlike and a refused unlike all
    /// reach the preview. Binding a `Subscription` to `_` drops it immediately
    /// and delivery stops with no error.
    likes_watch: Option<Subscription>,
}

impl Default for CollectionVm {
    fn default() -> Self {
        Self::new()
    }
}

impl CollectionVm {
    pub fn new() -> Self {
        Self {
            tab: CollectionTab::default(),
            preview_meta: HashMap::new(),
            requested: HashSet::new(),
            task: None,
            likes_watch: None,
        }
    }

    pub fn tab(&self) -> CollectionTab {
        self.tab
    }

    /// The first [`PREVIEW_ROWS`] liked tracks whose metadata has landed, in the
    /// service's own order.
    ///
    /// A **derive**, run per frame over at most six `HashMap` lookups — nothing
    /// about the preview is stored as a sequence. That is what makes every one
    /// of the card's liked-set cases fall out rather than being handled:
    ///
    /// * an unlike anywhere removes the id from [`LikesVm`], so the next derive
    ///   skips it and the seventh id becomes the sixth — no removal record, no
    ///   index to fix up;
    /// * a refused unlike puts the id back, so the next derive draws it again,
    ///   still from the cache and with no new request;
    /// * the count the card states is the id list's length and never the number
    ///   of hydrated rows, so it is right on the frame the ids land.
    ///
    /// It stops at the first id whose metadata has not arrived rather than
    /// skipping past it: the rows are a preview of the top of the list, and
    /// drawing the fifth where the second belongs would state a false order.
    pub fn preview(&self, cx: &App) -> Vec<TrackSummary> {
        let ids = LikesVm::global(cx).read(cx).state().shared_ids();

        ids.iter()
            .take(PREVIEW_ROWS)
            .map_while(|id| self.preview_meta.get(id).cloned())
            .collect()
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show a different tab.
    ///
    /// It no longer clears an unlike notice: the notice is the liked library's,
    /// and a tab switch has no opinion about it.
    ///
    /// A tab that draws the account's collection asks for it here, on the
    /// selection path, and never from the view's `render` — a redraw requested
    /// during the draw phase is silently discarded, and `app-state` forbids the
    /// mutation outright. `LibraryVm::ensure_loaded` is idempotent by
    /// `collection-sync-library`'s contract, so re-selecting the tab issues
    /// nothing and an anonymous session issues nothing either.
    pub fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        cx.notify();

        if tab.reads_library() {
            // A nested update on a *different* entity, which is fine; what
            // panics is reaching back into this one.
            LibraryVm::global(cx).update(cx, |library, cx| library.ensure_loaded(cx));
        }
    }

    /// Command: open the route.
    ///
    /// Arms the one watch that keeps the preview true — every [`LikesVm`] notify
    /// re-derives — asks the liked set to load, and requests the metadata for
    /// whichever of the first six ids it does not already hold. An anonymous
    /// session issues nothing at all: `ensure_loaded` returns without a request
    /// and there are no ids to ask about.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        // Armed here rather than in `new`, which has no context to arm it with,
        // and guarded so a second open does not arm a second one.
        if self.likes_watch.is_none() {
            let likes = LikesVm::global(cx);
            self.likes_watch = Some(cx.observe(&likes, |this, _, cx| this.refresh(cx)));
        }

        LikesVm::global(cx).update(cx, |likes, cx| likes.ensure_loaded(cx));

        self.refresh(cx);
    }

    /// Ask about the first six ids this cache cannot answer for.
    ///
    /// One request for the whole set of misses, never one per id, and none at
    /// all when there is nothing missing — which is the ordinary case on every
    /// notify after the first. The only case that issues a second request is the
    /// one that must: an unlike promoted an id nobody had asked about.
    ///
    /// There is no batching. Six ids never need splitting, so the chunking that
    /// the whole liked library needs went to `LikedVm` with the library.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let ids = LikesVm::global(cx).read(cx).state().shared_ids();

        let missing: Vec<String> = ids
            .iter()
            .take(PREVIEW_ROWS)
            .filter(|id| !self.preview_meta.contains_key(*id) && !self.requested.contains(*id))
            .cloned()
            .collect();

        if missing.is_empty() {
            return;
        }

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous: nothing is requested and nothing is marked requested,
            // so signing in asks for the same ids rather than believing it
            // already had.
            return;
        };

        self.requested.extend(missing.iter().cloned());

        self.task = Some(cx.spawn(async move |this, cx| {
            let Ok(api) = YMApi::authenticated(&token) else {
                return;
            };

            // Addressed by ids alone, so the metadata pass needs no uid — the
            // same call `LikedVm` hydrates the whole library with.
            let Ok(answered) = api.tracks(&missing).await else {
                // A failure is not a state here: the card's own state follows
                // the liked *set*, and a preview row that never arrives is a
                // shorter preview, not a broken card. The ids stay marked
                // requested, so a notify does not retry in a loop; `retry`
                // clears the mark.
                return;
            };

            this.update(cx, |this, cx| {
                for track in answered {
                    this.preview_meta.insert(track.id.clone(), track);
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: try again after a failed load.
    ///
    /// Drops the requested marks, so ids that were asked about and never
    /// answered are asked about again — without which a retry would find nothing
    /// missing and issue nothing.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.requested.clear();
        self.load(cx);
    }

    /// Command: forget everything this account's preview held.
    ///
    /// Called when the session leaves `Authenticated`, so no track from the
    /// previous account survives on screen or in state. Dropping the task
    /// cancels the work, which is what stops a response for the previous account
    /// landing on the next one.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        self.likes_watch = None;
        self.preview_meta.clear();
        self.requested.clear();
        cx.notify();
    }
}

#[cfg(test)]
impl CollectionVm {
    /// Fold a batch of metadata in, as an answered request would.
    ///
    /// The metadata pass itself is a live request no test has an account for, so
    /// this is how a test gets rows into the cache. It is the same fold the task
    /// performs, kept to one place so a test cannot exercise a different one.
    pub fn hydrate_for_test(&mut self, tracks: Vec<TrackSummary>, cx: &mut Context<Self>) {
        for track in tracks {
            self.preview_meta.insert(track.id.clone(), track);
        }
        cx.notify();
    }

    /// Which ids have been asked about, so a test can assert that a second
    /// derive asks for nothing.
    pub fn requested_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self.requested.iter().cloned().collect();
        ids.sort();
        ids
    }

    pub fn has_task(&self) -> bool {
        self.task.is_some()
    }

    /// Drop the task the first load left behind, so a later [`Self::has_task`]
    /// can only be answering about a *second* request.
    pub fn clear_task_for_test(&mut self) {
        self.task = None;
    }

    pub fn is_watching_likes(&self) -> bool {
        self.likes_watch.is_some()
    }
}
