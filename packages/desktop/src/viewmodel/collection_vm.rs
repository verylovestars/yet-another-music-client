use std::collections::HashMap;

use gpui::{Context, Subscription, Task};
use ymapi::{TrackSummary, YMApi};

use crate::model::{CollectionTab, LibraryState, LikedTracks, RemovedTrack};
use crate::viewmodel::{LikeChanged, LikeRefused, LikesVm, SessionVm};

/// How many ids one metadata request carries.
///
/// The id list arrives whole and can be hundreds long; one request per track is
/// not viable, and one request for all of them is not either.
const BATCH: usize = 100;

/// State for the Collection route.
///
/// Route-scoped: the selected tab and the loaded library are meaningful only
/// while Collection is open.
///
/// It does not fetch the liked ids. [`LikesVm`] owns that answer for the whole
/// app, and this ViewModel hydrates metadata for the ids that entity publishes —
/// which is what makes opening Collection one request rather than two, and what
/// makes a heart toggled from search or the player bar agree with the row here.
pub struct CollectionVm {
    tab: CollectionTab,
    library: LibraryState,
    /// The message shown when a mutation failed, e.g. an unlike the service
    /// refused. Separate from `LibraryState` because the list is still loaded
    /// and usable — the failure is about one row, not about the collection.
    notice: Option<&'static str>,
    /// Retained: dropping a `Task` cancels the work mid-flight. Reassigning is
    /// latest-wins, which is what a second load should be.
    task: Option<Task<()>>,
    /// Retained: waits for [`LikesVm`] to publish the ids when Collection was
    /// opened while the fetch was still in flight. Binding a `Subscription` to
    /// `_` drops it immediately and delivery stops with no error.
    ids_watch: Option<Subscription>,
    /// Retained for the same reason: these two are how a like made anywhere in
    /// the app reaches this list.
    like_changed: Option<Subscription>,
    like_refused: Option<Subscription>,
    /// How to undo each optimistic removal, keyed by the id it removed.
    ///
    /// Populated when a `LikeChanged { liked: false }` takes a row out and
    /// consumed by the matching `LikeRefused`. Keyed rather than kept as one
    /// field because two unlikes can be in flight at once.
    restores: HashMap<String, RemovedTrack>,
}

impl Default for CollectionVm {
    fn default() -> Self {
        Self {
            tab: CollectionTab::default(),
            library: LibraryState::Idle,
            notice: None,
            task: None,
            ids_watch: None,
            like_changed: None,
            like_refused: None,
            restores: HashMap::new(),
        }
    }
}

impl CollectionVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tab(&self) -> CollectionTab {
        self.tab
    }

    pub fn library(&self) -> &LibraryState {
        &self.library
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show a different tab.
    pub fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        self.notice = None;
        cx.notify();
    }

    /// Command: load the account's liked tracks.
    ///
    /// The ids are not fetched here. [`LikesVm::ensure_loaded`] is asked for
    /// them — idempotent, so an open that races the session watch or a second
    /// open issues no second request — and this ViewModel hydrates metadata for
    /// whatever that entity publishes. When the ids are already loaded the
    /// hydration starts in this call; when they are still on their way it starts
    /// from [`Self::ids_watch`] the moment they land, and until then the tab
    /// renders its ordinary loading state.
    pub fn load_tracks(&mut self, cx: &mut Context<Self>) {
        // Armed here rather than in `new`, which has no context to arm them
        // with: this ViewModel is constructed with `cx.new(|_| ..)`, and the
        // first thing the view does with it is call this command.
        self.watch_likes(cx);

        if SessionVm::global(cx).read(cx).account_token().is_none() {
            // Anonymous: no request is issued at all, and the body is the
            // sign-in invitation rather than an empty list.
            self.task = None;
            self.ids_watch = None;
            self.library = LibraryState::Idle;
            self.notice = None;
            cx.notify();
            return;
        }

        // Set and notified before the first await, so the pending form is
        // visible rather than appearing only once the network answers.
        self.library = LibraryState::Loading;
        self.notice = None;
        cx.notify();

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| likes.ensure_loaded(cx));

        // The ids may already be there, may be in flight, or may have failed.
        // The watch covers the second case and costs nothing in the other two:
        // it acts only while this library is still `Loading`, so every later
        // notify on `LikesVm` — of which a toggle produces one per click —
        // falls through it.
        self.ids_watch = Some(cx.observe(&likes, |this, likes, cx| {
            if !this.library.is_loading() {
                return;
            }

            let published = likes.read(cx).state().clone();
            this.hydrate(&published, cx);
        }));

        let published = likes.read(cx).state().clone();
        self.hydrate(&published, cx);
    }

    /// Fill in the rows for a published set of liked ids.
    ///
    /// A set that has not answered yet leaves the tab loading; a set that failed
    /// fails the tab, because the ids are the collection and there is nothing
    /// partial to show without them.
    fn hydrate(&mut self, published: &LikedTracks, cx: &mut Context<Self>) {
        if published.has_failed() {
            self.task = None;
            self.library = LibraryState::Failed;
            cx.notify();
            return;
        }

        if !published.is_loaded() {
            return;
        }

        // Shared, not copied. The count is right from here on: it is the id
        // list's length, not the number of hydrated rows.
        let ids = published.shared_ids();

        self.library = LibraryState::Loaded {
            ids: ids.clone(),
            rows: Vec::new().into(),
        };
        cx.notify();

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };

        self.task = Some(cx.spawn(async move |this, cx| {
            let Ok(api) = YMApi::authenticated(&token) else {
                return;
            };

            // `ids` is the *request plan* and nothing else: which ids to ask
            // about, in which batches. It is deliberately not published again —
            // the list it describes is live, and a user can unlike a row
            // between two batches. Each answered batch is spliced into whatever
            // the library is by then instead.
            //
            // `tracks` is addressed by ids alone and needs no uid, which is what
            // lets the metadata pass use a fresh client that has never read
            // account status.
            for batch in ids.chunks(BATCH) {
                let Ok(answered) = api.tracks(batch).await else {
                    // A batch that failed leaves the rows that did arrive on
                    // screen: the count is already right and the list is
                    // usable, so this is not a whole-collection failure.
                    break;
                };

                match this.update(cx, |this, cx| this.apply_batch(answered, cx)) {
                    // The library was cleared, failed or reloaded underneath
                    // this task. Publishing the rest would resurrect it.
                    Ok(false) => return,
                    Err(_) => return,
                    Ok(true) => {}
                }
            }
        }));
    }

    /// Splice one batch of freshly fetched metadata into the current library.
    ///
    /// `false` when there is no loaded library left to splice into, which ends
    /// the hydration.
    fn apply_batch(&mut self, answered: Vec<TrackSummary>, cx: &mut Context<Self>) -> bool {
        let Some(next) = self.library.with_rows(answered) else {
            return false;
        };

        self.library = next;
        cx.notify();
        true
    }

    /// Command: try the load again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.load_tracks(cx);
    }

    /// Command: forget the loaded library.
    ///
    /// Called when the session leaves `Authenticated`, so no track from the
    /// previous account survives on screen or in state. `LikesVm` drops its own
    /// set on the same transition; the two do not fight, because this one owns
    /// only the metadata it hydrated and never writes back to the set.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        self.ids_watch = None;
        self.restores.clear();
        self.library = LibraryState::Idle;
        self.notice = None;
        cx.notify();
    }

    /// React to likes made anywhere in the app.
    ///
    /// The heart in `Треки` is not a Collection command: it calls
    /// [`LikesVm::toggle`], which owns the optimistic flip and the request, and
    /// this list follows the events it emits. So an unlike made from the search
    /// overlay or the player bar takes the row out of an open Collection too,
    /// and a refusal puts it back — one path for all three surfaces rather than
    /// three that can disagree.
    ///
    /// A like is deliberately not handled: splicing a row in would need metadata
    /// this ViewModel has not fetched, and re-entering Collection reloads.
    fn watch_likes(&mut self, cx: &mut Context<Self>) {
        if self.like_changed.is_some() {
            return;
        }

        let likes = LikesVm::global(cx);

        self.like_changed = Some(cx.subscribe(
            &likes,
            |this, _likes, LikeChanged { id, liked }, cx| {
                if *liked {
                    return;
                }

                let Some((without, removed)) = this.library.without(id) else {
                    return;
                };

                this.library = without;
                this.notice = None;
                this.restores.insert(id.clone(), removed);
                cx.notify();
            },
        ));

        self.like_refused = Some(cx.subscribe(
            &likes,
            |this, _likes, LikeRefused { id, attempted }, cx| {
                if *attempted {
                    return;
                }

                let Some(removed) = this.restores.remove(id) else {
                    return;
                };

                this.library = this.library.restoring(&removed);
                this.notice = Some(UNLIKE_FAILED);
                cx.notify();
            },
        ));
    }
}

/// The message shown when the service refused an unlike.
pub const UNLIKE_FAILED: &str = "Не удалось убрать трек из коллекции";

#[cfg(test)]
impl CollectionVm {
    /// Put a loaded library in place with no network round-trip.
    pub fn load_for_test(
        &mut self,
        ids: Vec<String>,
        rows: Vec<TrackSummary>,
        cx: &mut Context<Self>,
    ) {
        self.library = LibraryState::Loaded {
            ids: ids.into(),
            rows: rows.into(),
        };
        cx.notify();
    }

    pub fn fail_for_test(&mut self, cx: &mut Context<Self>) {
        self.library = LibraryState::Failed;
        cx.notify();
    }

    /// Whether the load left work outstanding — either the wait for the ids or
    /// the metadata hydration they start. Both are the same claim to a caller:
    /// something is still on its way.
    pub fn has_task(&self) -> bool {
        self.task.is_some() || self.ids_watch.is_some()
    }

    /// Land one hydration batch, exactly as the metadata task lands it.
    ///
    /// The batches themselves come from `YMApi::authenticated`, which no test
    /// has an account for, so this is the seam that makes "a batch arrives"
    /// reachable — the interesting case being a batch that arrives *after* the
    /// user has changed the list it was requested from.
    pub fn apply_batch_for_test(
        &mut self,
        answered: Vec<TrackSummary>,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_batch(answered, cx)
    }
}
