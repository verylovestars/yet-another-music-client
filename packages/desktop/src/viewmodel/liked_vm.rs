use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task};
use ymapi::{AccessToken, ApiError, GenreTitle, TrackSummary, YMApi};

use crate::model::{
    GENRE_CHIP_CAP, GenreChip, LibraryState, RemovedTrack, TrackIdSet, duration_line, genre_chips,
    liked_total, track_count,
};
use crate::viewmodel::{LikeChanged, LikeRefused, LikesVm, PlayerVm, SessionVm};

type GenresFuture = Pin<Box<dyn Future<Output = Result<Vec<GenreTitle>, ApiError>>>>;

/// Where the genre catalogue comes from.
///
/// A seam, for the same reason [`crate::viewmodel::LikesBackend`] is one: the
/// once-per-process guard and the "a failed catalogue is not a failed screen"
/// rule are both consequences of *when* a response arrives and *what* it said,
/// and neither is reachable against a live service inside `cargo test`.
/// Production is [`LiveGenres`]; the headless suite supplies its own.
///
/// The token is a parameter rather than state for the reason `LikesBackend`
/// gives: the session can change under a long-lived entity. It is an `Option`
/// because the catalogue is not addressed by a uid — the bearer is sent when
/// there is one and the request is made either way.
pub trait GenresBackend: 'static {
    fn genres(&self, token: Option<AccessToken>) -> GenresFuture;
}

/// The real service.
pub struct LiveGenres;

impl GenresBackend for LiveGenres {
    fn genres(&self, token: Option<AccessToken>) -> GenresFuture {
        Box::pin(async move {
            let api = match token {
                Some(token) => YMApi::authenticated(&token)?,
                None => YMApi::anonymous()?,
            };

            // No `account()` first, unlike every likes endpoint: the catalogue
            // is the same list for every listener and is not addressed by a uid.
            api.genres().await
        })
    }
}

/// The genre catalogue, as this entity knows it.
///
/// Held here rather than inside `YMApi` because a cache there would be no cache
/// at all: every caller in this app builds a fresh client per request, so the
/// answer has to be retained by something that outlives one.
enum GenreTitles {
    Idle,
    Loading,
    /// `id -> title`, shared: the chip memo reads it on every recompute and the
    /// map is the whole catalogue.
    Loaded(Rc<HashMap<String, String>>),
    /// Retried on the next load of the screen and nowhere else. Nothing reports
    /// it — a screen without chips is a complete screen.
    Failed,
}

/// How many ids one metadata request carries.
///
/// The id list arrives whole and can be hundreds long; one request per track is
/// not viable, and one request for all of them is not either.
const BATCH: usize = 100;

/// The account's liked tracks: the library behind [`Route::Liked`].
///
/// **One owner for one library.** This entity is built once by the shell and
/// handed to every surface that draws hydrated liked rows, so the ids are
/// hydrated once per session and an unlike is applied once. A second instance
/// would fetch the same hundreds of ids twice and let two lists disagree the
/// moment a heart was toggled anywhere.
///
/// It does not fetch the liked ids. [`LikesVm`] owns that answer for the whole
/// app, and this ViewModel hydrates metadata for the ids that entity publishes —
/// which is what makes opening the screen one request rather than two, and what
/// makes a heart toggled from search or the player bar agree with the row here.
///
/// [`Route::Liked`]: crate::model::Route::Liked
pub struct LikedVm {
    /// The player the hero's actions and a row activation set a queue on.
    ///
    /// Held rather than reached for, exactly as `PlaylistVm` holds it: the queue
    /// is derived from state this entity owns, so the command that builds it
    /// belongs beside that state rather than in the view that draws the pill.
    player: Entity<PlayerVm>,
    library: LibraryState,
    /// What the filter field holds, as it was last typed.
    ///
    /// Written by one command and read by the memo below. Nothing writes it
    /// back into the field: the field's buffer is the only writer of this, so
    /// the two cannot drift apart.
    filter: String,
    /// The genre chip in force, as the service's own id — never a title. `None`
    /// is `"Всё"`, which is a label for "no genre" rather than a genre.
    ///
    /// Written by one command ([`Self::select_genre`]) and by the reset in
    /// [`Self::set_library`], and by nothing else. A view never assigns to it.
    genre: Option<String>,
    /// Where the catalogue comes from, and what it answered. Retained across
    /// [`Self::clear`]: the catalogue is not account-bound and does not change
    /// when the account does.
    genres: Rc<dyn GenresBackend>,
    titles: GenreTitles,
    /// Retained: dropping a `Task` cancels the work mid-flight, which here would
    /// leave `titles` on `Loading` forever and never request it again.
    titles_task: Option<Task<()>>,
    /// The chips to draw, recomputed in the same places `visible` is and never
    /// during rendering — the list is thousands of rows long and `render` runs
    /// every frame of every scroll.
    genre_chips: Rc<[GenreChip]>,
    /// The rows the filter leaves visible and the ids of exactly those rows,
    /// recomputed when the filter changes or the library is replaced — never
    /// during rendering.
    ///
    /// The screen reads this once per frame and, for the queue, once per row.
    /// Filtering 1370 rows into a fresh `Vec` there would be paid every frame of
    /// every scroll, which is the shape `queue_ids` already exists to avoid
    /// (`model/library.rs`). With an empty filter these *are* the library's own
    /// handles, so the unfiltered screen allocates nothing.
    visible: (Rc<[TrackSummary]>, Rc<[String]>),
    /// The message shown when a mutation failed, e.g. an unlike the service
    /// refused. Separate from `LibraryState` because the list is still loaded
    /// and usable — the failure is about one row, not about the library.
    notice: Option<&'static str>,
    /// Retained: dropping a `Task` cancels the work mid-flight. Reassigning is
    /// latest-wins, which is what a second load should be.
    task: Option<Task<()>>,
    /// Retained: waits for [`LikesVm`] to publish the ids when the screen was
    /// arrived at while the fetch was still in flight. Binding a `Subscription`
    /// to `_` drops it immediately and delivery stops with no error.
    ids_watch: Option<Subscription>,
    /// Retained for the same reason: these two are how a like made anywhere in
    /// the app reaches this list.
    like_changed: Option<Subscription>,
    like_refused: Option<Subscription>,
    /// Retained for the same reason again: this is what fills the list when the
    /// user signs in and empties it when they sign out, with no re-navigation.
    ///
    /// It lives here rather than on a view because the library has **one**
    /// owner: two surfaces each watching the session would each call
    /// [`Self::load`] on the same transition and hydrate the same ids twice.
    session_watch: Option<Subscription>,
    /// How to undo each optimistic removal, keyed by the id it removed.
    ///
    /// Populated when a `LikeChanged { liked: false }` takes a row out and
    /// consumed by the matching `LikeRefused`. Keyed rather than kept as one
    /// field because two unlikes can be in flight at once.
    restores: HashMap<String, RemovedTrack>,
}

impl LikedVm {
    pub fn new(player: Entity<PlayerVm>, genres: Rc<dyn GenresBackend>) -> Self {
        Self {
            player,
            library: LibraryState::Idle,
            filter: String::new(),
            genre: None,
            genres,
            titles: GenreTitles::Idle,
            titles_task: None,
            genre_chips: Rc::from([]),
            visible: (Rc::from([]), Rc::from([])),
            notice: None,
            task: None,
            ids_watch: None,
            like_changed: None,
            like_refused: None,
            session_watch: None,
            restores: HashMap::new(),
        }
    }

    pub fn library(&self) -> &LibraryState {
        &self.library
    }

    pub fn notice(&self) -> Option<&'static str> {
        self.notice
    }

    /// The query in force, empty when there is none.
    ///
    /// Read by tests asserting that the state and the field agree; the screen
    /// itself asks [`Self::is_filtered`] and reads the memo.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn filter(&self) -> &str {
        &self.filter
    }

    /// The genre in force, as the service's id. `None` is `"Всё"`.
    pub fn genre(&self) -> Option<&str> {
        self.genre.as_deref()
    }

    /// The chips to draw after `"Всё"`, shared rather than copied.
    ///
    /// Empty means **no chip row at all**, not a row holding `"Всё"` alone: a
    /// lone `"Всё"` is a control that filters nothing.
    pub fn genre_chips(&self) -> Rc<[GenreChip]> {
        Rc::clone(&self.genre_chips)
    }

    /// Whether either filter is in force. `true` is what makes the count, the
    /// queue and the no-matches body describe the filtered set rather than the
    /// library.
    pub fn is_filtered(&self) -> bool {
        !self.filter.trim().is_empty() || self.genre.is_some()
    }

    /// The rows to draw, shared rather than copied.
    pub fn visible_rows(&self) -> Rc<[TrackSummary]> {
        Rc::clone(&self.visible.0)
    }

    /// The ids the hero's actions and a row activation queue, in rendered order.
    pub fn visible_ids(&self) -> Rc<[String]> {
        Rc::clone(&self.visible.1)
    }

    /// The hero's metadata line, as the parts the app actually has a source for.
    ///
    /// Joined by the caller with `" · "`. **A part with no source is dropped**
    /// rather than filled in, which is the whole rule this method exists to hold
    /// in one place:
    ///
    /// * the owner is the account's display label, absent when the service named
    ///   neither a display name nor a login;
    /// * the count is the number of rows the filter leaves visible, or the id
    ///   count when there is no filter — so it is right from the frame the ids
    ///   land and does not climb as metadata arrives;
    /// * the total duration is [`liked_total`], which is `None` until **every**
    ///   id has a hydrated row carrying a duration. A total that climbed while
    ///   batches landed would be wrong on every frame but the last;
    /// * there is **no** `Обновлён …` part. Its only source is the liked-tracks
    ///   timestamp `collection-sync-library` fetches, and a date taken from the
    ///   clock or from the newest track would be a fabricated fact rendered as a
    ///   service fact.
    pub fn meta_parts(&self, cx: &App) -> Vec<String> {
        let mut parts = Vec::new();

        if let Some(owner) = SessionVm::global(cx).read(cx).account_label() {
            parts.push(owner.to_string());
        }

        // The owner describes the library rather than the query, so it stays
        // while a filter narrows the count beside it.
        let count = if self.is_filtered() {
            self.visible.0.len()
        } else {
            self.library.ids().len()
        };
        parts.push(track_count(count));

        if let Some(total) = self.total() {
            parts.push(duration_line(total));
        }

        parts
    }

    /// The library's total playing time, or `None` while any of it is still on
    /// its way.
    ///
    /// Split out from [`Self::meta_parts`] so the all-or-nothing rule is
    /// assertable without an account to produce an owner part.
    pub fn total(&self) -> Option<Duration> {
        liked_total(self.library.ids(), self.library.rows())
    }

    /// Replace the library and re-derive what is visible from it.
    ///
    /// **The only writer of `library`.** The memo would otherwise have to be
    /// refreshed at each of the places that replace the library — the initial
    /// load, every metadata batch, an unlike, its restore, a retry and a clear —
    /// and the next one, added later, would be the one that forgot.
    fn set_library(&mut self, library: LibraryState, cx: &mut Context<Self>) {
        // A selection no hydrated row carries any more — the last such track
        // unliked, or a different account's library — is an invisible filter
        // over a list that then looks empty, which is exactly the lie
        // `LibraryState`'s four variants exist to prevent. Cleared here rather
        // than in `render`, where a redraw request would be discarded.
        //
        // Only once the library is **fully** hydrated: while batches are landing
        // "no row carries it" and "its rows have not arrived" are the same shape,
        // and resetting on the first batch would clear the selection on every
        // reload.
        if let Some(genre) = self.genre.as_deref()
            && library.is_fully_hydrated()
            && !library
                .rows()
                .iter()
                .any(|row| row.genre.as_deref() == Some(genre))
        {
            self.genre = None;
        }

        self.visible = library.filtered(&self.filter, self.genre.as_deref());
        self.library = library;
        self.refresh_chips();
        cx.notify();
    }

    /// Recompute the chip memo from the rows and the catalogue as they now are.
    ///
    /// Called wherever either changes and nowhere else — never from `render`.
    /// Until the catalogue lands the set is empty, which draws no row: a chip
    /// that cannot be titled is not drawn as its raw id.
    fn refresh_chips(&mut self) {
        let GenreTitles::Loaded(titles) = &self.titles else {
            self.genre_chips = Rc::from([]);
            return;
        };

        self.genre_chips = genre_chips(
            self.library.rows(),
            titles,
            self.genre.as_deref(),
            GENRE_CHIP_CAP,
        )
        .into();
    }

    // --- Commands ---------------------------------------------------------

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
        self.visible = self.library.filtered(&self.filter, self.genre.as_deref());
        cx.notify();
    }

    /// Command: narrow the list to one genre, or to none for `"Всё"`.
    ///
    /// No request and no debounce: everything it needs is already hydrated, so
    /// there is nothing to schedule and a pause would only delay a local
    /// recompute behind the click that caused it.
    ///
    /// Re-selecting the active chip is a no-op that does **not** notify. A chip
    /// is still a control when it is already selected, so the click is accepted
    /// and then costs nothing — rather than repainting a screen that has not
    /// changed.
    ///
    /// The chips are recomputed as well as the rows, because the selected genre
    /// is pinned into the row when it has fallen below the cap: an active filter
    /// that is not on screen cannot be cleared.
    pub fn select_genre(&mut self, genre: Option<String>, cx: &mut Context<Self>) {
        if self.genre == genre {
            return;
        }

        self.genre = genre;
        self.visible = self.library.filtered(&self.filter, self.genre.as_deref());
        self.refresh_chips();
        cx.notify();
    }

    /// Command: play the visible list, starting at `start`.
    ///
    /// The queue is the **visible** ids in the rendered order, so a filtered
    /// list plays exactly what it shows: queueing 128 tracks under a list the
    /// user narrowed to three would play what they filtered away. `Слушать`
    /// passes 0 and a row passes its own index in that list.
    pub fn play(&mut self, start: usize, cx: &mut Context<Self>) {
        let ids = self.visible_ids();

        self.player
            .update(cx, |player, cx| player.play_queue(ids, start, cx));
    }

    /// Command: play the visible list in a fresh random order.
    ///
    /// The Shuffle button beside `Слушать`. The queue is the same
    /// [`Self::visible_ids`] the ordinary [`Self::play`] hands over, so the two
    /// hero actions can never disagree about what "the liked tracks" means
    /// under a filter. Shuffling is not a mode and nothing here records it: the
    /// randomness lives in [`PlayerVm::play_queue_shuffled`] and the next
    /// ordinary activation plays in list order again.
    pub fn play_shuffled(&mut self, cx: &mut Context<Self>) {
        let ids = self.visible_ids();

        self.player
            .update(cx, |player, cx| player.play_queue_shuffled(ids, cx));
    }

    /// Command: load the account's liked tracks.
    ///
    /// The ids are not fetched here. [`LikesVm::ensure_loaded`] is asked for
    /// them — idempotent, so an arrival that races the session watch or a second
    /// arrival issues no second request — and this ViewModel hydrates metadata
    /// for whatever that entity publishes. When the ids are already loaded the
    /// hydration starts in this call; when they are still on their way it starts
    /// from [`Self::ids_watch`] the moment they land, and until then the surface
    /// renders its ordinary loading state.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        // Armed here rather than in `new`, which has no context to arm them
        // with: this ViewModel is constructed with `cx.new(|_| ..)`, and the
        // first thing a surface does with it is call this command.
        self.watch_likes(cx);
        self.watch_session(cx);

        if SessionVm::global(cx).read(cx).account_token().is_none() {
            // Anonymous: no request is issued at all, and the body is the
            // sign-in invitation rather than an empty list.
            self.task = None;
            self.ids_watch = None;
            self.notice = None;
            self.set_library(LibraryState::Idle, cx);
            return;
        }

        self.ensure_titles(cx);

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

            let published = likes.read(cx).liked().clone();
            this.hydrate(&published, cx);
        }));

        let published = likes.read(cx).liked().clone();
        self.hydrate(&published, cx);
    }

    /// Request the genre catalogue, unless it is already here or on its way.
    ///
    /// **At most once per process** in the ordinary case: the answer is retained
    /// for the life of this entity, including across [`Self::clear`], because the
    /// catalogue is the same list for every listener and does not change when
    /// the account does. A failure is the one state that is asked again, and only
    /// by the next load of the screen — nothing retries it on its own and nothing
    /// reports it, because the list, the field and every hero action work
    /// without it.
    fn ensure_titles(&mut self, cx: &mut Context<Self>) {
        if matches!(self.titles, GenreTitles::Loading | GenreTitles::Loaded(_)) {
            return;
        }

        self.titles = GenreTitles::Loading;

        let token = SessionVm::global(cx).read(cx).account_token();
        let request = self.genres.genres(token);

        self.titles_task = Some(cx.spawn(async move |this, cx| {
            let answered = request.await;

            this.update(cx, |this, cx| {
                this.titles = match answered {
                    Ok(titles) => GenreTitles::Loaded(Rc::new(
                        titles
                            .into_iter()
                            .map(|entry| (entry.id, entry.title))
                            .collect(),
                    )),
                    Err(_) => GenreTitles::Failed,
                };

                // The catalogue and the first batch race, and the chips appear
                // at whichever lands second. Until then the field alone is
                // drawn, which is a valid state of the screen rather than a
                // flicker of a wrong one.
                this.refresh_chips();
                cx.notify();
            })
            .ok();
        }));
    }

    /// Fill in the rows for a published set of liked ids.
    ///
    /// A set that has not answered yet leaves the surface loading; a set that
    /// failed fails it, because the ids are the library and there is nothing
    /// partial to show without them.
    fn hydrate(&mut self, published: &TrackIdSet, cx: &mut Context<Self>) {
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
                    // usable, so this is not a whole-library failure.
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
        self.load(cx);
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
        self.set_library(LibraryState::Idle, cx);
    }

    /// Follow the session, so the list fills on a sign-in and empties on a
    /// sign-out with no manual refresh and no re-navigation.
    ///
    /// It reacts to the *transition*, not to every notify, the way
    /// [`LikesVm::watch_session`] does: `SessionVm` also carries the playback
    /// limit, and recording one after an activation notifies this observer too.
    /// Reloading there would refetch the whole library on a click.
    ///
    /// Armed from [`Self::load`] rather than from `new`, which has no context to
    /// arm it with, and guarded so the second surface to call `load` does not
    /// arm a second one.
    fn watch_session(&mut self, cx: &mut Context<Self>) {
        if self.session_watch.is_some() {
            return;
        }

        let session = SessionVm::global(cx);
        let mut was_signed_in = session.read(cx).is_authenticated();

        self.session_watch = Some(cx.observe(&session, move |this, session, cx| {
            let signed_in = session.read(cx).is_authenticated();
            if signed_in == was_signed_in {
                return;
            }
            was_signed_in = signed_in;

            if signed_in {
                this.load(cx);
            } else {
                this.clear(cx);
            }
        }));
    }

    /// React to likes made anywhere in the app.
    ///
    /// The heart on a row is not this ViewModel's command: it calls
    /// [`LikesVm::toggle`], which owns the optimistic flip and the request, and
    /// this list follows the events it emits. So an unlike made from the search
    /// overlay or the player bar takes the row out of an open liked list too,
    /// and a refusal puts it back — one path for all three surfaces rather than
    /// three that can disagree.
    ///
    /// A like is deliberately not handled: splicing a row in would need metadata
    /// this ViewModel has not fetched, and re-arriving reloads.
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
            |this,
             _likes,
             LikeRefused {
                 id,
                 attempted,
                 from_dislike,
             },
             cx| {
                if *attempted {
                    return;
                }

                let Some(removed) = this.restores.remove(id) else {
                    return;
                };

                let restored = this.library.restoring(&removed);
                // The row always comes back; the notice does not. A refused
                // *dislike* also un-liked the track optimistically, so it
                // arrives here — but "Не удалось убрать трек из коллекции"
                // names an operation the user never asked for, and the
                // dislike's own report is its reverted glyph.
                if !*from_dislike {
                    this.notice = Some(UNLIKE_FAILED);
                }
                this.set_library(restored, cx);
            },
        ));
    }
}

/// The message shown when the service refused an unlike.
pub const UNLIKE_FAILED: &str = "Не удалось убрать трек из коллекции";

#[cfg(test)]
impl LikedVm {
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
