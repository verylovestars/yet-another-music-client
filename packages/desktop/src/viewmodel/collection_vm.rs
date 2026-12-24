use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{App, ClipboardItem, Context, Entity, Subscription, Task};
use ya_music::{AccessToken, Client, Error, Track, Tracklist, TracklistId};

use crate::model::{CollectionTab, EntityPlay, seed_from_clock, shuffled};
use crate::viewmodel::{LibraryVm, LikesVm, PlayerVm, SessionVm};

type DetailFuture = Pin<Box<dyn Future<Output = Result<Tracklist, Error>>>>;
type EntityMutationFuture = Pin<Box<dyn Future<Output = Result<(), Error>>>>;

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

/// What a card or a hero can *do* to one album or playlist.
///
/// A seam, for the same reason [`crate::viewmodel::LikesBackend`] is one: every
/// state these commands have — pending, done, refused — is a consequence of
/// *when* a response arrives and *what* it said, and none of them is reachable
/// against a live service inside `cargo test`.
///
/// Distinct from [`crate::viewmodel::LibraryBackend`], which answers *what the
/// account has*. This one never lists anything: `LibraryVm`'s `collection/sync`
/// snapshot is the app's one answer to that question, and a second listing seam
/// here would be a second answer with a different fetch time.
///
/// The token is a parameter rather than state, because the session can change
/// under a long-lived entity.
pub trait EntityBackend: 'static {
    /// One entity's tracks, so a card's play control can hand the player the
    /// same ordered queue the entity's own screen would.
    ///
    /// Not account-bound — `context_detail` succeeds without a token — but it
    /// takes one anyway so a signed-in user's request carries their session,
    /// exactly as the detail screen's does.
    fn context_detail(&self, token: Option<AccessToken>, context: TracklistId) -> DetailFuture;

    /// Put one album or playlist into the account's library, or take it out.
    ///
    /// `liked` is the state being asked for, not the state being left, so both
    /// directions are one call site here — the rule
    /// [`crate::viewmodel::LikesBackend::set_liked`] already states for tracks.
    fn set_entity_liked(
        &self,
        token: AccessToken,
        context: TracklistId,
        liked: bool,
    ) -> EntityMutationFuture;
}

/// The real service.
pub struct LiveEntities;

impl EntityBackend for LiveEntities {
    fn context_detail(&self, token: Option<AccessToken>, context: TracklistId) -> DetailFuture {
        Box::pin(async move {
            let api = match token {
                Some(token) => Client::authenticated(&token)?,
                None => Client::anonymous()?,
            };

            api.tracklist(context).await
        })
    }

    fn set_entity_liked(
        &self,
        token: AccessToken,
        context: TracklistId,
        liked: bool,
    ) -> EntityMutationFuture {
        Box::pin(async move {
            let api = Client::authenticated(&token)?;

            // `account()` first, for the reason `liked_albums` gives above and
            // with a sharper edge here: the like endpoints are addressed by the
            // account's own uid, a fresh client has not learned it, and
            // `like_album` refuses with `AccountNotLoaded` before anything
            // goes out. Without this line every «Убрать из любимых» in the app
            // fails for a user who is plainly signed in, and no test with a fake
            // library can see it.
            api.account().await?;

            match context {
                TracklistId::Album(id) if liked => api.like_album(id).await,
                TracklistId::Album(id) => api.unlike_album(id).await,
                TracklistId::Playlist(id) if liked => api.like_playlist(id).await,
                TracklistId::Playlist(id) => api.unlike_playlist(id).await,
            }
        })
    }
}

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
    preview_meta: HashMap<String, Track>,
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
    /// The message shown when a command on one entity failed, or reported what
    /// it did. Separate from any load state because the screen is still loaded
    /// and usable — the notice is about one action, not about the collection.
    notice: Option<&'static str>,
    /// What a card or a hero can do to one album or playlist. See
    /// [`EntityBackend`].
    entity_backend: Rc<dyn EntityBackend>,
    /// Which card's play control is waiting on its entity's tracks.
    ///
    /// ViewModel state rather than view state, and one field rather than a set:
    /// at most one such fetch is outstanding, so starting a second supersedes
    /// the first and the superseded response is dropped on arrival. A user who
    /// clicks a second card has changed their mind, and two queues racing to the
    /// player is the failure that would let the one they did *not* choose win.
    playing: Option<TracklistId>,
    /// Which entity the outstanding track fetch is for, whatever the user asked
    /// to have done with it.
    ///
    /// Separate from [`Self::playing`] because that one is a *drawing* fact —
    /// the spinner in place of the play glyph — and only the play control earns
    /// it. This one is the supersede guard, and it has to hold for «Слушать
    /// далее» and «Перемешать» too: a guard read off the spinner would drop
    /// every menu-driven response as though it had been superseded.
    queueing: Option<TracklistId>,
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
    like_tasks: HashMap<TracklistId, Task<()>>,
}

impl CollectionVm {
    pub fn new(entity_backend: Rc<dyn EntityBackend>) -> Self {
        Self {
            tab: CollectionTab::default(),
            preview_meta: HashMap::new(),
            requested: HashSet::new(),
            task: None,
            likes_watch: None,
            notice: None,
            entity_backend,
            playing: None,
            queueing: None,
            play_task: None,
            like_tasks: HashMap::new(),
        }
    }

    /// What the last command on one entity had to say, if anything.
    pub fn notice(&self) -> Option<&'static str> {
        self.notice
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
    pub fn preview(&self, cx: &App) -> Vec<Track> {
        let ids = LikesVm::global(cx).read(cx).liked().shared_ids();

        ids.iter()
            .take(PREVIEW_ROWS)
            .map_while(|id| self.preview_meta.get(id).cloned())
            .collect()
    }

    // --- Commands ---------------------------------------------------------

    /// Which card, if any, is waiting on the tracks its play control asked for.
    pub fn playing(&self) -> Option<TracklistId> {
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
        context: TracklistId,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        self.queue_entity(context, EntityPlay::FromStart, player, cx);
    }

    /// Command: «Перемешать» — the same tracks, in an order the user did not
    /// choose, starting immediately.
    pub fn shuffle_entity(
        &mut self,
        context: TracklistId,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        self.queue_entity(context, EntityPlay::Shuffled, player, cx);
    }

    /// Command: «Слушать далее» — the whole entity queued after the current
    /// track, in order, starting nothing.
    pub fn play_next_entity(
        &mut self,
        context: TracklistId,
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
        context: TracklistId,
        disposition: EntityPlay,
        player: &Entity<PlayerVm>,
        cx: &mut Context<Self>,
    ) {
        let token = SessionVm::global(cx).read(cx).account_token();
        let player = player.clone();
        let backend = Rc::clone(&self.entity_backend);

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
                                // The same ids, in the entity's own order: the
                                // queue is ids, and the panel's metadata cache
                                // is dropped by the insertion and refetched.
                                EntityPlay::Next => player.play_next_all(ids, cx),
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
    /// The collection reloads on success; see the reload site below for why.
    pub fn unlike_entity(&mut self, context: TracklistId, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };
        let backend = Rc::clone(&self.entity_backend);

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
                    // The whole collection reloads rather than the card being
                    // removed locally. A local removal would be the optimistic
                    // update the liked *tracks* do, and they earn it by having a
                    // `RemovedTrack` undo path behind them; there is none here,
                    // and a grid that dropped a card the service kept would be
                    // lying about somebody's library until the next visit.
                    //
                    // One reload for both kinds, because one request answers the
                    // whole collection: the artists tab and the Overview read the
                    // same snapshot, and refreshing only the grid the user is
                    // looking at would leave the other two stale.
                    Ok(()) => LibraryVm::global(cx).update(cx, |library, cx| library.retry(cx)),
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
    pub fn share_entity(&mut self, context: TracklistId, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(context.web_url()));
        self.notice = Some(LINK_COPIED);
        cx.notify();
    }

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
        let ids = LikesVm::global(cx).read(cx).liked().shared_ids();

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
            let Ok(api) = Client::authenticated(&token) else {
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
        // The entity commands go too: a queue fetch or an unlike issued for the
        // previous account must not land on the next one.
        self.play_task = None;
        self.like_tasks.clear();
        self.playing = None;
        self.queueing = None;
        self.notice = None;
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
    pub fn hydrate_for_test(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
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
