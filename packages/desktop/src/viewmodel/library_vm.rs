use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, Context, Entity, EventEmitter, Global, Subscription, Task};
use ymapi::{
    AccessToken, AlbumSummary, ApiError, ArtistSummary, CollectionSnapshot, ContextRef,
    PlaylistRef, PlaylistSummary, YMApi,
};

use crate::model::{HydrationState, LibrarySnapshotState, PlaylistCell, ProvisionalId};
use crate::viewmodel::SessionVm;

/// How many album ids one batch request carries.
///
/// The same number [`crate::viewmodel::CollectionVm`] batches track metadata at,
/// and for the same reason: the id list arrives whole and can be hundreds long.
const ALBUM_BATCH: usize = 100;

/// How many artists one chunk asks about.
///
/// Smaller than [`ALBUM_BATCH`] and not because of payload size: the vendored
/// crate exposes no batch form for artists, so a chunk of eight is **eight
/// separate connections** issued together. It is a politeness bound on an
/// unofficial API, and it is also what makes the grid fill progressively — a
/// collection of 120 artists publishes fifteen times rather than once.
pub(crate) const ARTIST_CHUNK: usize = 8;

type SnapshotFuture = Pin<Box<dyn Future<Output = Result<CollectionSnapshot, ApiError>>>>;
type ArtistsFuture = Pin<Box<dyn Future<Output = Result<Vec<ArtistSummary>, ApiError>>>>;
type AlbumsFuture = Pin<Box<dyn Future<Output = Result<Vec<AlbumSummary>, ApiError>>>>;
type PlaylistsFuture = Pin<Box<dyn Future<Output = Result<Vec<PlaylistSummary>, ApiError>>>>;

/// Where the account's collection comes from.
///
/// A seam, for the same reason [`crate::viewmodel::LikesBackend`] is one: the
/// in-flight guard, the latest-wins cancellation and every partial-hydration
/// path are consequences of *when* an answer arrives, and none of them is
/// reachable against the live service inside `cargo test`. Production is
/// [`LiveLibrary`]; the headless suite supplies its own.
///
/// The token is a parameter rather than state, because the session can change
/// under a long-lived entity and a client built once would keep using the token
/// the app started with.
pub trait LibraryBackend: 'static {
    fn snapshot(&self, token: AccessToken) -> SnapshotFuture;

    fn artists(&self, token: AccessToken, ids: Vec<u64>) -> ArtistsFuture;

    fn albums(&self, token: AccessToken, ids: Vec<u64>) -> AlbumsFuture;

    fn own_playlists(&self, token: AccessToken) -> PlaylistsFuture;

    /// The playlists this account has liked, which belong to other owners.
    ///
    /// Here rather than in the tab that draws them so that change consumes this
    /// interface instead of widening it.
    fn liked_playlists(&self, token: AccessToken, refs: Vec<PlaylistRef>) -> PlaylistsFuture;
}

/// The real service.
pub struct LiveLibrary;

impl LibraryBackend for LiveLibrary {
    fn snapshot(&self, token: AccessToken) -> SnapshotFuture {
        Box::pin(async move {
            let api = YMApi::authenticated(&token)?;

            // No `account()` here: `collection/sync` is account-bound but not
            // uid-addressed, so a bound token is all it needs.
            api.collection_snapshot().await
        })
    }

    fn artists(&self, token: AccessToken, ids: Vec<u64>) -> ArtistsFuture {
        Box::pin(async move {
            let api = YMApi::authenticated(&token)?;

            api.artists(&ids).await
        })
    }

    fn albums(&self, token: AccessToken, ids: Vec<u64>) -> AlbumsFuture {
        Box::pin(async move {
            let api = YMApi::authenticated(&token)?;

            api.albums(&ids).await
        })
    }

    fn own_playlists(&self, token: AccessToken) -> PlaylistsFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, and not for tidiness: this endpoint is
            // addressed by the account's own uid, which the client learns only
            // from account status, and a client that has not asked is refused
            // before a request goes out — which would render as a failure and
            // read as a bug for a user who is plainly signed in.
            api.account().await?;
            api.own_playlists().await
        })
    }

    fn liked_playlists(&self, token: AccessToken, refs: Vec<PlaylistRef>) -> PlaylistsFuture {
        Box::pin(async move {
            let api = YMApi::authenticated(&token)?;

            // Addressed by each playlist's *owner*, which the ref states, so
            // this account's own uid is not needed.
            api.liked_playlists(&refs).await
        })
    }
}

/// The library changed in a way a surface may have cached something across.
///
/// Emitted when the snapshot lands, when a part finishes hydrating, and on
/// [`LibraryVm::clear`]. Reading this ViewModel in `render` is already the
/// subscription, so a grid that reads through needs none of this; the event
/// exists for the one case reading cannot serve — a surface that *memoises*
/// something derived from the list, such as a row partition, and must invalidate
/// it once rather than re-derive it per frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryChanged {
    /// The snapshot landed, so every part now knows what it expects.
    Snapshot,
    /// One part finished hydrating.
    Part(LibraryPart),
    /// Everything was forgotten.
    Cleared,
}

/// Which part of the collection an event is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryPart {
    Artists,
    Albums,
    OwnPlaylists,
    LikedPlaylists,
}

impl EventEmitter<LibraryChanged> for LibraryVm {}

/// The one answer to "what is in this account's collection", for every surface
/// that draws a card of it.
///
/// Installed as a global that wraps the entity, the way [`SessionVm`] and
/// [`crate::viewmodel::LikesVm`] are: a global holding the data directly is not
/// auto-tracked, and a grid reading it in `render` would silently never repaint.
///
/// It does **not** implement `Render`. That absence is the whole of what makes
/// it a ViewModel rather than a view.
///
/// Four parts rather than one aggregate state: albums can fail while artists
/// succeed, and one enum over all four would force a shared verdict on four
/// independent fetches.
pub struct LibraryVm {
    snapshot: LibrarySnapshotState,
    artists: HydrationState<ArtistSummary>,
    albums: HydrationState<AlbumSummary>,
    own_playlists: HydrationState<PlaylistSummary>,
    liked_playlists: HydrationState<PlaylistSummary>,
    /// The playlists this app made in this session, newest first, ahead of the
    /// own-playlists group.
    ///
    /// A separate list rather than a splice into `own_playlists`, because a
    /// playlist the service has not confirmed has no `(uid, kind)` and
    /// `HydrationState` is keyed by exactly that. A confirmed creation stays
    /// here too: it replaces its provisional entry **in place**, so the card the
    /// user is looking at does not move, and the next `ensure_loaded` finds it
    /// again in the service's own list — where the grid's dedup rule drops the
    /// second copy.
    created: Vec<PlaylistCell>,
    /// The next token to hand out. Monotonic and never reused, which is what
    /// makes two creations in flight at once unambiguous.
    next_provisional: u64,
    backend: Rc<dyn LibraryBackend>,
    /// Retained: dropping a `Task` cancels the work. Reassigning drops the
    /// previous one, which is where latest-wins comes from — there is nothing to
    /// compare a late response against, because a superseded one never arrives.
    snapshot_task: Option<Task<()>>,
    artists_task: Option<Task<()>>,
    albums_task: Option<Task<()>>,
    own_playlists_task: Option<Task<()>>,
    liked_playlists_task: Option<Task<()>>,
    /// Retained: binding a `Subscription` to `_` drops it immediately and
    /// delivery stops with no error, no warning and no panic.
    session_watch: Option<Subscription>,
}

impl LibraryVm {
    pub fn new(backend: Rc<dyn LibraryBackend>) -> Self {
        Self {
            snapshot: LibrarySnapshotState::Idle,
            artists: HydrationState::Idle,
            albums: HydrationState::Idle,
            own_playlists: HydrationState::Idle,
            liked_playlists: HydrationState::Idle,
            created: Vec::new(),
            next_provisional: 0,
            backend,
            snapshot_task: None,
            artists_task: None,
            albums_task: None,
            own_playlists_task: None,
            liked_playlists_task: None,
            session_watch: None,
        }
    }

    // --- Reads -------------------------------------------------------------

    pub fn snapshot(&self) -> &LibrarySnapshotState {
        &self.snapshot
    }

    pub fn artists(&self) -> &HydrationState<ArtistSummary> {
        &self.artists
    }

    pub fn albums(&self) -> &HydrationState<AlbumSummary> {
        &self.albums
    }

    /// The playlists this account owns, in the order the service lists them.
    pub fn own_playlists(&self) -> &HydrationState<PlaylistSummary> {
        &self.own_playlists
    }

    /// The playlists this account has liked, in the snapshot's ref order.
    pub fn liked_playlists(&self) -> &HydrationState<PlaylistSummary> {
        &self.liked_playlists
    }

    /// The playlists this session created, newest first. They are drawn ahead of
    /// [`Self::own_playlists`].
    pub fn created_playlists(&self) -> &[PlaylistCell] {
        &self.created
    }

    // --- Commands ----------------------------------------------------------

    /// Command: make sure the collection is loaded, and load it if not.
    ///
    /// Idempotent by design. Four tabs and a session watch may all ask in the
    /// same frame, and only one request may go out; `Loading` is what makes that
    /// true, so it is set *before* the spawn rather than inside the task.
    ///
    /// A previous `Failed` is not sticky, which is what makes this the retry as
    /// well as the load.
    ///
    /// **Never called from `render`.** A redraw requested during the draw phase
    /// is discarded; the tabs call this from their route-arrival path.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        if self.snapshot.is_loaded() || self.snapshot.is_loading() {
            return;
        }

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous: no request is issued at all, and no state is claimed.
            // Every collection surface renders its sign-in invitation, which is
            // the truth.
            return;
        };

        // Set and notified before the first await, so the pending form is
        // visible rather than appearing only once the network answers. The parts
        // are `Loading` too: there is nothing to count until the snapshot says
        // what it expects.
        self.snapshot = LibrarySnapshotState::Loading;
        self.artists = HydrationState::Loading;
        self.albums = HydrationState::Loading;
        self.own_playlists = HydrationState::Loading;
        self.liked_playlists = HydrationState::Loading;
        cx.notify();

        let backend = self.backend.clone();

        self.snapshot_task = Some(cx.spawn(async move |this, cx| {
            let answered = backend.snapshot(token).await;

            this.update(cx, |this, cx| match answered {
                Ok(snapshot) => this.publish(snapshot, cx),
                Err(_) => {
                    // A failure is a state, never an unwrap, and never an empty
                    // collection. Every part fails with it, because without the
                    // snapshot there are no ids to hydrate.
                    this.snapshot = LibrarySnapshotState::Failed;
                    this.artists = HydrationState::Failed;
                    this.albums = HydrationState::Failed;
                    this.own_playlists = HydrationState::Failed;
                    this.liked_playlists = HydrationState::Failed;
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Command: try the load again after a failure.
    ///
    /// One command recovers either kind of failure — a snapshot that never
    /// arrived, or a part whose hydration failed — because a surface renders
    /// both with the same copy and one button.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.snapshot = LibrarySnapshotState::Idle;
        self.ensure_loaded(cx);
    }

    /// Command: forget this account's collection.
    ///
    /// Every task goes too. Dropping them cancels the work, which is what stops
    /// an answer for the previous account from landing on the next one.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.snapshot_task = None;
        self.artists_task = None;
        self.albums_task = None;
        self.own_playlists_task = None;
        self.liked_playlists_task = None;

        self.snapshot = LibrarySnapshotState::Idle;
        self.artists = HydrationState::Idle;
        self.albums = HydrationState::Idle;
        self.own_playlists = HydrationState::Idle;
        self.liked_playlists = HydrationState::Idle;
        // Including the provisional cards. A creation still in flight resolves
        // into nothing after this: `resolve_provisional_playlist` finds no entry
        // for its token and does nothing, so a response for the previous account
        // draws no card and reports no failure.
        self.created.clear();

        cx.notify();
        cx.emit(LibraryChanged::Cleared);
    }

    /// Command: put a card for a playlist the service has not confirmed yet at
    /// the head of the account's own playlists, and answer with its token.
    ///
    /// Called **before** the request is issued, so the card is on screen in the
    /// same frame the dialog closes rather than a round trip later. The token is
    /// how [`Self::resolve_provisional_playlist`] finds this entry again, and it
    /// is never reused, so two creations in flight cannot resolve into each
    /// other's cards.
    pub fn insert_provisional_playlist(
        &mut self,
        title: impl Into<String>,
        cx: &mut Context<Self>,
    ) -> ProvisionalId {
        let id = ProvisionalId(self.next_provisional);
        self.next_provisional += 1;

        // At the head: newest first, and the position the confirmed card will
        // keep.
        self.created.insert(
            0,
            PlaylistCell::Provisional {
                id,
                title: title.into(),
            },
        );
        cx.notify();

        id
    }

    /// Command: settle a provisional card — into the real playlist on `Some`, or
    /// out of the grid entirely on `None`.
    ///
    /// The replacement is **in place**, at the same index, so a success does not
    /// move the card the user is looking at and no other card shifts.
    ///
    /// An id [`Self::clear`] has already dropped is a no-op rather than a
    /// re-insertion: the account went away, and a response that arrives
    /// afterwards may not put a card back on screen.
    pub fn resolve_provisional_playlist(
        &mut self,
        id: ProvisionalId,
        playlist: Option<PlaylistSummary>,
        cx: &mut Context<Self>,
    ) {
        let Some(at) = self.created.iter().position(
            |cell| matches!(cell, PlaylistCell::Provisional { id: token, .. } if *token == id),
        ) else {
            return;
        };

        match playlist {
            Some(playlist) => self.created[at] = PlaylistCell::Playlist(playlist),
            None => {
                self.created.remove(at);
            }
        }

        cx.notify();
    }

    /// Command: watch the session, so the collection follows the account.
    ///
    /// Called once from the app's construction site, after the session global is
    /// installed. Reacts to the *transitions*, not the state: signing in loads,
    /// signing out drops everything, and an unrelated notify on `SessionVm` — of
    /// which there are many, since it also carries the playback limit — must not
    /// re-issue a fetch.
    pub fn watch_session(&mut self, cx: &mut Context<Self>) {
        let session = SessionVm::global(cx);
        let mut was_authenticated = session.read(cx).is_authenticated();

        self.session_watch = Some(cx.observe(&session, move |this, session, cx| {
            let is_authenticated = session.read(cx).is_authenticated();

            if is_authenticated && !was_authenticated {
                this.ensure_loaded(cx);
            } else if was_authenticated && !is_authenticated {
                this.clear(cx);
            }

            was_authenticated = is_authenticated;
        }));
    }

    /// The snapshot landed: publish it, plan every part from it, and start the
    /// four hydrations.
    ///
    /// A part is `Loaded` with an empty list from here on rather than once its
    /// first answer arrives, so a header's count is the snapshot's from the
    /// first frame instead of creeping upward.
    fn publish(&mut self, snapshot: CollectionSnapshot, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Signed out between the request and its answer. Nothing from the
            // previous account may be published.
            return;
        };

        let artist_ids = snapshot.liked_artist_ids.clone();
        let album_ids = snapshot.liked_album_ids.clone();
        let liked_refs = snapshot.liked_playlists.clone();

        self.artists = HydrationState::planned(artist_ids.clone());
        self.albums = HydrationState::planned(
            album_ids
                .iter()
                .map(|id| ContextRef::Album { id: *id })
                .collect(),
        );
        // The own-playlist list is not planned from the snapshot: the service
        // answers *which* playlists this account owns in the same call that
        // hydrates them, so the plan is not known until the answer arrives.
        self.own_playlists = HydrationState::planned(Vec::new());
        self.liked_playlists =
            HydrationState::planned(liked_refs.iter().copied().map(Into::into).collect());

        self.snapshot = LibrarySnapshotState::Loaded(snapshot);
        cx.notify();
        cx.emit(LibraryChanged::Snapshot);

        self.hydrate_artists(artist_ids, token.clone(), cx);
        self.hydrate_albums(album_ids, token.clone(), cx);
        self.hydrate_own_playlists(token.clone(), cx);
        self.hydrate_liked_playlists(liked_refs, token, cx);
    }

    /// Hydrate the liked artists, a chunk at a time, publishing each chunk as it
    /// lands.
    fn hydrate_artists(&mut self, ids: Vec<u64>, token: AccessToken, cx: &mut Context<Self>) {
        if ids.is_empty() {
            self.finish(LibraryPart::Artists, cx);
            return;
        }

        let backend = self.backend.clone();

        self.artists_task = Some(cx.spawn(async move |this, cx| {
            for chunk in ids.chunks(ARTIST_CHUNK) {
                let answered = backend.artists(token.clone(), chunk.to_vec()).await;

                let Ok(answered) = answered else {
                    // A chunk that failed ends *this* part's hydration and
                    // leaves what arrived on screen: the count is already right
                    // and the grid is usable, so this is not a failure of the
                    // collection. A first chunk that failed with nothing
                    // published is the one case that reads as a failed part.
                    this.update(cx, |this, cx| this.give_up(LibraryPart::Artists, cx))
                        .ok();
                    return;
                };

                let spliced = this.update(cx, |this, cx| {
                    let Some(next) = this.artists.with_batch(answered) else {
                        // Cleared, failed or reloaded underneath this task.
                        // Publishing the rest would resurrect it.
                        return false;
                    };

                    this.artists = next;
                    cx.notify();
                    true
                });

                if !matches!(spliced, Ok(true)) {
                    return;
                }
            }

            this.update(cx, |this, cx| this.finish(LibraryPart::Artists, cx))
                .ok();
        }));
    }

    /// Hydrate the liked albums, a batch at a time.
    fn hydrate_albums(&mut self, ids: Vec<u64>, token: AccessToken, cx: &mut Context<Self>) {
        if ids.is_empty() {
            self.finish(LibraryPart::Albums, cx);
            return;
        }

        let backend = self.backend.clone();

        self.albums_task = Some(cx.spawn(async move |this, cx| {
            for batch in ids.chunks(ALBUM_BATCH) {
                let Ok(answered) = backend.albums(token.clone(), batch.to_vec()).await else {
                    this.update(cx, |this, cx| this.give_up(LibraryPart::Albums, cx))
                        .ok();
                    return;
                };

                let spliced = this.update(cx, |this, cx| {
                    let Some(next) = this.albums.with_batch(answered) else {
                        return false;
                    };

                    this.albums = next;
                    cx.notify();
                    true
                });

                if !matches!(spliced, Ok(true)) {
                    return;
                }
            }

            this.update(cx, |this, cx| this.finish(LibraryPart::Albums, cx))
                .ok();
        }));
    }

    /// Hydrate the account's own playlists — one call, which answers the plan
    /// and its contents at once.
    fn hydrate_own_playlists(&mut self, token: AccessToken, cx: &mut Context<Self>) {
        let backend = self.backend.clone();

        self.own_playlists_task = Some(cx.spawn(async move |this, cx| {
            let answered = backend.own_playlists(token).await;

            this.update(cx, |this, cx| match answered {
                Ok(answered) => {
                    // Cleared, failed or reloaded underneath this task, in which
                    // case publishing would resurrect it.
                    if !this.own_playlists.is_loaded() {
                        return;
                    }

                    // The plan *is* the answer here — the service says which
                    // playlists this account owns in the same call that
                    // describes them — so it is established now rather than
                    // from the snapshot.
                    this.own_playlists = HydrationState::planned(
                        answered.iter().map(|summary| summary.context).collect(),
                    );

                    if let Some(next) = this.own_playlists.with_batch(answered) {
                        this.own_playlists = next;
                    }

                    this.finish(LibraryPart::OwnPlaylists, cx);
                }
                Err(_) => this.give_up(LibraryPart::OwnPlaylists, cx),
            })
            .ok();
        }));
    }

    /// Hydrate the playlists this account has liked, from the snapshot's refs.
    fn hydrate_liked_playlists(
        &mut self,
        refs: Vec<PlaylistRef>,
        token: AccessToken,
        cx: &mut Context<Self>,
    ) {
        if refs.is_empty() {
            self.finish(LibraryPart::LikedPlaylists, cx);
            return;
        }

        let backend = self.backend.clone();

        self.liked_playlists_task = Some(cx.spawn(async move |this, cx| {
            let answered = backend.liked_playlists(token, refs).await;

            this.update(cx, |this, cx| match answered {
                Ok(answered) => {
                    let Some(next) = this.liked_playlists.with_batch(answered) else {
                        // Cleared, failed or reloaded underneath this task.
                        return;
                    };

                    this.liked_playlists = next;
                    this.finish(LibraryPart::LikedPlaylists, cx);
                }
                Err(_) => this.give_up(LibraryPart::LikedPlaylists, cx),
            })
            .ok();
        }));
    }

    /// Declare one part's hydration finished with whatever arrived.
    fn finish(&mut self, part: LibraryPart, cx: &mut Context<Self>) {
        match part {
            LibraryPart::Artists => self.artists = self.artists.completed(),
            LibraryPart::Albums => self.albums = self.albums.completed(),
            LibraryPart::OwnPlaylists => self.own_playlists = self.own_playlists.completed(),
            LibraryPart::LikedPlaylists => self.liked_playlists = self.liked_playlists.completed(),
        }

        cx.notify();
        cx.emit(LibraryChanged::Part(part));
    }

    /// One part's fetch failed.
    ///
    /// A part that has already published something is *completed* rather than
    /// failed: the cards that arrived are real, the count is right, and throwing
    /// them away to show a retry would be a worse rendering of what happened.
    /// A part with nothing published has nothing to show, so it fails.
    fn give_up(&mut self, part: LibraryPart, cx: &mut Context<Self>) {
        let published = match part {
            LibraryPart::Artists => !self.artists.items().is_empty(),
            LibraryPart::Albums => !self.albums.items().is_empty(),
            LibraryPart::OwnPlaylists => !self.own_playlists.items().is_empty(),
            LibraryPart::LikedPlaylists => !self.liked_playlists.items().is_empty(),
        };

        if published {
            self.finish(part, cx);
            return;
        }

        match part {
            LibraryPart::Artists => self.artists = HydrationState::Failed,
            LibraryPart::Albums => self.albums = HydrationState::Failed,
            LibraryPart::OwnPlaylists => self.own_playlists = HydrationState::Failed,
            LibraryPart::LikedPlaylists => self.liked_playlists = HydrationState::Failed,
        }

        cx.notify();
        cx.emit(LibraryChanged::Part(part));
    }
}

/// Discovery for the collection: a global that *wraps* the entity rather than
/// holding the data, exactly as `LikesVm` does.
///
/// Globals are not auto-tracked — a view reading one in `render` does not
/// re-render when it mutates. Wrapping an entity keeps the auto-tracking, while
/// the global saves four tabs and two shelves from being handed the entity by
/// whatever happens to own them.
struct GlobalLibrary(Entity<LibraryVm>);

impl Global for GlobalLibrary {}

impl LibraryVm {
    /// Install the collection as the app-wide source of truth.
    pub fn set_global(library: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalLibrary(library));
    }

    /// The app-wide collection. Panics if it was never installed, which would be
    /// a startup-order bug rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalLibrary>().0.clone()
    }
}
