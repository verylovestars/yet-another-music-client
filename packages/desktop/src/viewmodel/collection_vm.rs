use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{ClipboardItem, Context, Entity, Subscription, Task};
use ymapi::{AccessToken, ApiError, ContextDetail, ContextRef, LibraryEntry, TrackSummary, YMApi};

use crate::model::{
    CollectionTab, EntityPlay, LibraryEntries, LibraryState, LikedTracks, RemovedTrack,
    seed_from_clock, shuffled,
};
use crate::viewmodel::{LikeChanged, LikeRefused, LikesVm, PlayerVm, SessionVm};

type EntriesFuture = Pin<Box<dyn Future<Output = Result<Vec<LibraryEntry>, ApiError>>>>;
type DetailFuture = Pin<Box<dyn Future<Output = Result<ContextDetail, ApiError>>>>;
type EntityMutationFuture = Pin<Box<dyn Future<Output = Result<(), ApiError>>>>;

/// Shown when a card's play control could not get the entity's tracks.
///
/// Reuses the `notice` channel rather than adding a second one, for the reason
/// that channel exists: the tab is still loaded and still usable, and the
/// failure is about one action, not about the library.
pub const PLAY_FAILED: &str = "Не удалось начать воспроизведение";

/// Shown when the account's own copy of an album or a playlist could not be
/// removed. Distinct wording from the track form ([`UNLIKE_FAILED`]) because it
/// is a different noun and the user is looking at a grid of covers, not a list
/// of tracks.
pub const ENTITY_UNLIKE_FAILED: &str = "Не удалось убрать из коллекции";

/// Shown after «Поделиться» put the entity's address on the clipboard.
///
/// The app has no share sheet and the design's item does not promise one; what
/// it can honestly do is hand over the link, and the only way that is visible is
/// to say so.
pub const LINK_COPIED: &str = "Ссылка скопирована";

/// Where the account's albums and playlists come from.
///
/// A seam, for the same reason [`crate::viewmodel::LikesBackend`] is one: every
/// state this tab has — loading, loaded, empty, failed, retry — is a consequence
/// of *when* a response arrives and *what* it said, and none of them is
/// reachable against a live service inside `cargo test`.
///
/// The tracks tab deliberately keeps its inline `YMApi::authenticated`
/// ([`CollectionVm::hydrate`]) rather than being converted here: that is a
/// separate change with its own risk, and this one does not need it. The
/// consequence is visible and worth stating — `apply_batch_for_test` exists
/// precisely because the tracks path has no seam, and the tabs added here need
/// no such stand-in.
///
/// The token is a parameter rather than state, because the session can change
/// under a long-lived entity.
pub trait LibraryBackend: 'static {
    fn liked_albums(&self, token: AccessToken) -> EntriesFuture;

    /// The account's own playlists and the ones it saved, own first.
    fn playlists(&self, token: AccessToken) -> EntriesFuture;

    /// One entity's tracks, so a card's play control can hand the player the
    /// same ordered queue the entity's own screen would.
    ///
    /// Not account-bound — `context_detail` succeeds without a token — but it
    /// takes one anyway so a signed-in user's request carries their session,
    /// exactly as the detail screen's does.
    fn context_detail(&self, token: Option<AccessToken>, context: ContextRef) -> DetailFuture;

    /// Put one album or playlist into the account's library, or take it out.
    ///
    /// `liked` is the state being asked for, not the state being left, so both
    /// directions are one call site here — the rule
    /// [`crate::viewmodel::LikesBackend::set_liked`] already states for tracks.
    fn set_entity_liked(
        &self,
        token: AccessToken,
        context: ContextRef,
        liked: bool,
    ) -> EntityMutationFuture;
}

/// The real service.
pub struct LiveLibrary;

impl LibraryBackend for LiveLibrary {
    fn liked_albums(&self, token: AccessToken) -> EntriesFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, and not for tidiness: these endpoints are
            // addressed by a uid the client learns only from account status, and
            // a client that has not asked refuses with `RequiresAccount` before
            // a request goes out — which would render as a failure and read as a
            // bug for a user who is plainly signed in. Same reason `LiveLikes`
            // does it (`likes_vm.rs:44-50`).
            api.account().await?;
            api.liked_albums().await
        })
    }

    fn playlists(&self, token: AccessToken) -> EntriesFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            api.account().await?;
            api.playlists().await
        })
    }

    fn context_detail(&self, token: Option<AccessToken>, context: ContextRef) -> DetailFuture {
        Box::pin(async move {
            let api = match token {
                Some(token) => YMApi::authenticated(&token)?,
                None => YMApi::anonymous()?,
            };

            api.context_detail(context).await
        })
    }

    fn set_entity_liked(
        &self,
        token: AccessToken,
        context: ContextRef,
        liked: bool,
    ) -> EntityMutationFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, for the reason `liked_albums` gives above and
            // with a sharper edge here: the like endpoints are addressed by the
            // account's own uid, a fresh client has not learned it, and
            // `set_album_liked` refuses with `RequiresAccount` before anything
            // goes out. Without this line every «Убрать из любимых» in the app
            // fails for a user who is plainly signed in, and no test with a fake
            // library can see it.
            api.account().await?;

            match context {
                ContextRef::Album { id } => api.set_album_liked(id, liked).await,
                ContextRef::Playlist { uid, kind } => {
                    api.set_playlist_liked(uid, kind, liked).await
                }
            }
        })
    }
}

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
    /// What the filter field holds, as it was last typed.
    ///
    /// Written by one command and read by the memo below. Nothing writes it
    /// back into the field: the field's buffer is the only writer of this, so
    /// the two cannot drift apart (`design.md` Decision 2).
    filter: String,
    /// The rows the filter leaves visible and the ids of exactly those rows,
    /// recomputed when the filter changes or the library is replaced — never
    /// during rendering.
    ///
    /// The Collection page reads this once per frame and, for the queue, once
    /// per row. Filtering 1370 rows into a fresh `Vec` there would be paid every
    /// frame of every scroll, which is the shape `queue_ids` already exists to
    /// avoid (`model/library.rs`). With an empty filter these *are* the
    /// library's own handles, so the unfiltered screen allocates nothing.
    visible: (Rc<[TrackSummary]>, Rc<[String]>),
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
    /// `Альбомы`, and `Плейлисты`, each with their own four-state machine.
    ///
    /// Two fields rather than one keyed by tab, so a failure in one is
    /// structurally incapable of showing in the other and switching tabs cannot
    /// discard what the other already loaded.
    albums: LibraryEntries,
    playlists: LibraryEntries,
    /// Retained, and separate from `task`: the tracks hydration and a card
    /// tab's load are different work and neither should cancel the other.
    albums_task: Option<Task<()>>,
    playlists_task: Option<Task<()>>,
    /// Where the card tabs' content comes from. See [`LibraryBackend`].
    library_backend: Rc<dyn LibraryBackend>,
    /// Which card's play control is waiting on its entity's tracks.
    ///
    /// ViewModel state rather than view state, and one field rather than a set:
    /// at most one such fetch is outstanding, so starting a second supersedes
    /// the first and the superseded response is dropped on arrival. A user who
    /// clicks a second card has changed their mind, and two queues racing to the
    /// player is the failure that would let the one they did *not* choose win.
    playing: Option<ContextRef>,
    /// Which entity the outstanding track fetch is for, whatever the user asked
    /// to have done with it.
    ///
    /// Separate from [`Self::playing`] because that one is a *drawing* fact —
    /// the spinner in place of the play glyph — and only the play control earns
    /// it. This one is the supersede guard, and it has to hold for «Слушать
    /// далее» and «Перемешать» too: a guard read off the spinner would drop
    /// every menu-driven response as though it had been superseded.
    queueing: Option<ContextRef>,
    /// Retained: dropping cancels. Separate from the tab tasks for the same
    /// reason those are separate from each other.
    play_task: Option<Task<()>>,
    /// The outstanding «Убрать из любимых», one per entity.
    ///
    /// A map rather than the single slot every *read* on this ViewModel uses,
    /// and the difference is the difference between a read and a write.
    /// Superseding a read is right: the answer nobody is waiting for any more
    /// must not win a race. Superseding a write cancels it — dropping a `Task`
    /// drops its future — so a second unlike within the first one's round trip
    /// would silently leave the first entity in the library while the grid
    /// reloaded without it. Keyed by entity, so a repeat on the *same* card
    /// still supersedes, and cleared when the request answers.
    like_tasks: HashMap<ContextRef, Task<()>>,
}

impl CollectionVm {
    pub fn new(library_backend: Rc<dyn LibraryBackend>) -> Self {
        Self {
            tab: CollectionTab::default(),
            library: LibraryState::Idle,
            filter: String::new(),
            visible: (Rc::from([]), Rc::from([])),
            notice: None,
            task: None,
            ids_watch: None,
            like_changed: None,
            like_refused: None,
            restores: HashMap::new(),
            albums: LibraryEntries::default(),
            playlists: LibraryEntries::default(),
            albums_task: None,
            playlists_task: None,
            library_backend,
            playing: None,
            queueing: None,
            play_task: None,
            like_tasks: HashMap::new(),
        }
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

    /// The query in force, empty when there is none.
    ///
    /// Read by tests asserting that the state and the field agree; the page
    /// itself asks [`Self::is_filtered`] and reads the memo.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// Whether a query is in force. `true` is what makes the count, the queue
    /// and the no-matches body describe the filtered set rather than the
    /// library.
    pub fn is_filtered(&self) -> bool {
        !self.filter.trim().is_empty()
    }

    /// The rows to draw, shared rather than copied.
    pub fn visible_rows(&self) -> Rc<[TrackSummary]> {
        Rc::clone(&self.visible.0)
    }

    /// The ids the play-all pill and a row activation queue, in rendered order.
    pub fn visible_ids(&self) -> Rc<[String]> {
        Rc::clone(&self.visible.1)
    }

    /// Replace the library and re-derive what is visible from it.
    ///
    /// **The only writer of `library`.** The memo would otherwise have to be
    /// refreshed at each of the places that replace the library — the initial
    /// load, every metadata batch, an unlike, its restore, a retry and a clear —
    /// and the next one, added later, would be the one that forgot.
    fn set_library(&mut self, library: LibraryState, cx: &mut Context<Self>) {
        self.visible = library.filtered(&self.filter);
        self.library = library;
        cx.notify();
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show a different tab.
    ///
    /// The card tabs load from here, and the tracks tab still does not. The
    /// asymmetry is deliberate rather than an oversight: `Треки` is loaded by
    /// the view at construction and on every session change
    /// (`views/collection.rs:206,224`) because its ids are the app-wide liked
    /// set that other surfaces read too, whereas an album list is wanted by
    /// nobody until its tab is looked at. Loading all three at startup would
    /// issue three requests for a screen showing one.
    ///
    /// Idempotent: the load commands return early when the tab already holds
    /// content, so returning to a loaded tab issues nothing.
    pub fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        self.notice = None;
        cx.notify();

        match tab {
            CollectionTab::Albums => self.load_albums(cx),
            CollectionTab::Playlists => self.load_playlists(cx),
            CollectionTab::Tracks | CollectionTab::Artists => {}
        }
    }

    /// What the given card tab holds. `Треки` has no entries of this kind and
    /// answers `Idle`, which is the honest answer rather than a panic.
    pub fn entries(&self, tab: CollectionTab) -> &LibraryEntries {
        match tab {
            CollectionTab::Albums => &self.albums,
            CollectionTab::Playlists => &self.playlists,
            _ => &LibraryEntries::IDLE,
        }
    }

    /// Command: load the account's liked albums.
    pub fn load_albums(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.spawn_entries(
            |vm| &mut vm.albums,
            |backend, token| backend.liked_albums(token),
            cx,
        ) else {
            return;
        };

        self.albums_task = Some(task);
    }

    /// Command: load the account's own and saved playlists.
    pub fn load_playlists(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.spawn_entries(
            |vm| &mut vm.playlists,
            |backend, token| backend.playlists(token),
            cx,
        ) else {
            return;
        };

        self.playlists_task = Some(task);
    }

    /// The half of a card tab's load that is the same for both tabs.
    ///
    /// `None` means nothing was started, and there are three ways to get it:
    /// anonymous, already loading, and already loaded. Written as one function
    /// because the two tabs differing only in which field and which endpoint is
    /// exactly the shape that drifts when it is written twice.
    fn spawn_entries(
        &mut self,
        field: fn(&mut Self) -> &mut LibraryEntries,
        request: fn(&Rc<dyn LibraryBackend>, AccessToken) -> EntriesFuture,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous: no request is issued at all, and the body is the
            // sign-in invitation rather than an empty list.
            *field(self) = LibraryEntries::Idle;
            cx.notify();
            return None;
        };

        let current = field(self);
        if current.is_loading() || matches!(current, LibraryEntries::Loaded(_)) {
            // Re-selecting a tab that already has content, or one whose request
            // is still out, issues nothing. A failed tab is *not* in this list:
            // returning to it should try again.
            return None;
        }

        // Set and notified before the first await, so the pending form is
        // visible rather than appearing only once the network answers.
        *field(self) = LibraryEntries::Loading;
        cx.notify();

        let backend = Rc::clone(&self.library_backend);

        Some(cx.spawn(async move |this, cx| {
            let result = request(&backend, token).await;

            this.update(cx, |this, cx| {
                // The session may have gone while this was in flight, and a
                // previous account's library must not land in a signed-out
                // screen. `clear` puts the field back to `Idle`, so anything
                // other than `Loading` means this response is stale.
                if !field(this).is_loading() {
                    return;
                }

                *field(this) = LibraryEntries::for_result(result);
                cx.notify();
            })
            .ok();
        }))
    }

    /// Which card, if any, is waiting on the tracks its play control asked for.
    pub fn playing(&self) -> Option<ContextRef> {
        self.playing
    }

    /// Command: play a whole album or playlist from its card.
    ///
    /// Not a shortcut to the entity's screen. The route does not change, and
    /// what plays is what that screen would play — every track, in order, from
    /// the first — because the card and the screen must agree about what playing
    /// this thing means.
    /// The player is passed in rather than held, because this ViewModel does not
    /// own one: the shell builds one `PlayerVm` and hands it to every view, and
    /// a second handle rooted here would be a second thing to keep in step with
    /// the session.
    pub fn play_entity(
        &mut self,
        context: ContextRef,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        self.queue_entity(context, EntityPlay::FromStart, player, cx);
    }

    /// Command: «Перемешать» — the same tracks, in an order the user did not
    /// choose, starting immediately.
    pub fn shuffle_entity(
        &mut self,
        context: ContextRef,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        self.queue_entity(context, EntityPlay::Shuffled, player, cx);
    }

    /// Command: «Слушать далее» — the whole entity queued after the current
    /// track, in order, starting nothing.
    pub fn play_next_entity(
        &mut self,
        context: ContextRef,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        self.queue_entity(context, EntityPlay::Next, player, cx);
    }

    /// The one fetch behind all three, because all three want the same thing —
    /// this entity's tracks, in the entity's own order — and differ only in what
    /// they hand the player afterwards. Three copies of the supersede rule below
    /// would be three chances to get the race wrong.
    fn queue_entity(
        &mut self,
        context: ContextRef,
        disposition: EntityPlay,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        let token = SessionVm::global(cx).read(cx).account_token();
        let player = player.clone();
        let backend = Rc::clone(&self.library_backend);

        // Set and notified before the first await, so the pending form is on the
        // card in the frame the click happened in.
        //
        // Only for the play control's own disposition. `playing` is what draws
        // the spinner *in place of the play glyph*, and «Слушать далее» and
        // «Перемешать» come from the menu: showing their work on a control the
        // user did not touch tells them the wrong thing about what is busy.
        self.notice = None;
        self.playing = matches!(disposition, EntityPlay::FromStart).then_some(context);
        self.queueing = Some(context);
        cx.notify();

        self.play_task = Some(cx.spawn(async move |this, cx| {
            let result = backend.context_detail(token, context).await;

            this.update(cx, |this, cx| {
                // Superseded, cleared by a sign-out, or arrived for a card that
                // is no longer the one waiting. Dropping it is the whole point:
                // the queue the user did not choose must not win a race.
                if this.queueing != Some(context) {
                    return;
                }

                this.queueing = None;
                this.playing = None;

                match result {
                    Ok(detail) => {
                        let ids: Rc<[String]> = detail
                            .tracks
                            .iter()
                            .map(|track| track.id.clone())
                            .collect::<Vec<_>>()
                            .into();

                        if ids.is_empty() {
                            // An entity with nothing playable is not a failure
                            // of the request, but silently doing nothing would
                            // read as a broken button.
                            this.notice = Some(PLAY_FAILED);
                        } else {
                            player.update(cx, |player, cx| match disposition {
                                EntityPlay::FromStart => player.play_queue(ids, 0, cx),
                                // Seeded here rather than inside `shuffled`, so
                                // the permutation itself stays a pure function
                                // the tests can pin.
                                EntityPlay::Shuffled => player.play_queue(
                                    shuffled(&ids, seed_from_clock()).into(),
                                    0,
                                    cx,
                                ),
                                // The tracks rather than the ids: the queue
                                // panel draws what is coming, and an insertion
                                // of bare ids would leave it with nothing to
                                // draw them from.
                                EntityPlay::Next => player.play_next_all(detail.tracks, cx),
                            });
                        }
                    }
                    // The player's current queue is untouched: nothing was
                    // handed to it, so whatever was playing keeps playing.
                    Err(_) => this.notice = Some(PLAY_FAILED),
                }

                cx.notify();
            })
            .ok();
        }));
    }

    /// Command: «Убрать из любимых» — take this album or playlist out of the
    /// account's library.
    ///
    /// The tab reloads on success rather than the card being removed locally.
    /// A local removal would be the optimistic update the tracks tab does, and
    /// it earns that by having a [`RemovedTrack`] undo path behind it; there is
    /// no undo here, and a grid that removed a card the service kept would be
    /// lying about somebody's library until the next visit.
    pub fn unlike_entity(&mut self, context: ContextRef, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };
        let backend = Rc::clone(&self.library_backend);

        self.notice = None;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            let result = backend.set_entity_liked(token, context, false).await;

            this.update(cx, |this, cx| {
                // Dropped here rather than left to accumulate: the map is a
                // record of what is *outstanding*, and an entry that outlived
                // its request would make a later unlike of the same entity look
                // like a supersede of a live one.
                this.like_tasks.remove(&context);

                match result {
                    Ok(()) => match context {
                        ContextRef::Album { .. } => {
                            this.albums = LibraryEntries::Idle;
                            this.load_albums(cx);
                        }
                        ContextRef::Playlist { .. } => {
                            this.playlists = LibraryEntries::Idle;
                            this.load_playlists(cx);
                        }
                    },
                    Err(_) => this.notice = Some(ENTITY_UNLIKE_FAILED),
                }

                cx.notify();
            })
            .ok();
        });

        self.like_tasks.insert(context, task);
    }

    /// Command: «Поделиться» — put this entity's public address on the
    /// clipboard and say so.
    ///
    /// Synchronous, and deliberately not a task: nothing is requested. The URL
    /// is built from the identity the card already carries
    /// (`design.md` decision 9), because the service has no share-link endpoint
    /// to ask.
    pub fn share_entity(&mut self, context: ContextRef, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(ymapi::share_url(context)));
        self.notice = Some(LINK_COPIED);
        cx.notify();
    }

    /// Command: try a failed card tab again.
    pub fn retry_entries(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        match tab {
            CollectionTab::Albums => {
                self.albums = LibraryEntries::Idle;
                self.load_albums(cx);
            }
            CollectionTab::Playlists => {
                self.playlists = LibraryEntries::Idle;
                self.load_playlists(cx);
            }
            CollectionTab::Tracks | CollectionTab::Artists => {}
        }
    }

    /// Command: narrow the list to what matches `query`.
    ///
    /// No debounce and no task, unlike `SearchVm`: nothing is being scheduled,
    /// so a pause here would only delay a local recompute behind the keystroke
    /// that caused it.
    pub fn filter_changed(&mut self, query: String, cx: &mut Context<Self>) {
        if self.filter == query {
            return;
        }

        self.filter = query;
        self.visible = self.library.filtered(&self.filter);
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
            self.notice = None;
            self.set_library(LibraryState::Idle, cx);
            return;
        }

        // Set and notified before the first await, so the pending form is
        // visible rather than appearing only once the network answers.
        self.notice = None;
        self.set_library(LibraryState::Loading, cx);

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
            self.set_library(LibraryState::Failed, cx);
            return;
        }

        if !published.is_loaded() {
            return;
        }

        // Shared, not copied. The count is right from here on: it is the id
        // list's length, not the number of hydrated rows.
        let ids = published.shared_ids();

        self.set_library(
            LibraryState::Loaded {
                ids: ids.clone(),
                rows: Vec::new().into(),
            },
            cx,
        );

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

        self.set_library(next, cx);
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
        self.notice = None;
        // Dropped, not merely replaced: a card tab's response landing after the
        // session ended would put the previous account's library on a signed-out
        // screen. Setting the state back to `Idle` is also what makes the
        // in-flight guard in `spawn_entries` reject that response if it is
        // already on its way.
        self.albums_task = None;
        self.playlists_task = None;
        self.albums = LibraryEntries::Idle;
        self.playlists = LibraryEntries::Idle;
        self.play_task = None;
        self.playing = None;
        self.queueing = None;
        self.like_tasks.clear();
        self.set_library(LibraryState::Idle, cx);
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

                this.notice = None;
                this.restores.insert(id.clone(), removed);
                this.set_library(without, cx);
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

                let restored = this.library.restoring(&removed);
                this.notice = Some(UNLIKE_FAILED);
                this.set_library(restored, cx);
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
        self.set_library(
            LibraryState::Loaded {
                ids: ids.into(),
                rows: rows.into(),
            },
            cx,
        );
    }

    pub fn fail_for_test(&mut self, cx: &mut Context<Self>) {
        self.set_library(LibraryState::Failed, cx);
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
