use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context as PollContext, Waker};

use gpui::{App, Context, Entity, EventEmitter, Global, Subscription, Task};
use ymapi::{AccessToken, ApiError, YMApi};

use crate::model::{RemovedId, TrackIdSet};
use crate::viewmodel::SessionVm;

type IdsFuture = Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>>;
type MutationFuture = Pin<Box<dyn Future<Output = Result<(), ApiError>>>>;

/// Where the liked ids come from and where a like goes.
///
/// A seam, for the same reason [`crate::viewmodel::PlayerBackend`] is one: the
/// in-flight guard, the latest-wins cancellation and the revert-on-refusal path
/// are all consequences of *when* a response arrives and *what* it said, and
/// none of them is reachable against a live service inside `cargo test`.
/// Production is [`LiveLikes`]; the headless suite supplies its own.
///
/// The token is a parameter rather than state, because the session can change
/// under a long-lived entity and a client built once would keep using the token
/// the app started with.
pub trait LikesBackend: 'static {
    /// Every liked track id, newest first.
    fn liked_ids(&self, token: AccessToken) -> IdsFuture;

    /// Like or unlike one track. `liked` is the state being asked for, not the
    /// state being left, so the two directions are one call site here and one
    /// branch in the implementation.
    fn set_liked(&self, token: AccessToken, track_id: String, liked: bool) -> MutationFuture;

    /// Every disliked track id, in the order the service answers them.
    fn disliked_ids(&self, token: AccessToken) -> IdsFuture;

    /// Record or remove one track's dislike. `disliked` is the state being
    /// asked for, the same way [`LikesBackend::set_liked`] reads.
    fn set_disliked(&self, token: AccessToken, track_id: String, disliked: bool) -> MutationFuture;
}

/// The real service.
pub struct LiveLikes;

impl LikesBackend for LiveLikes {
    fn liked_ids(&self, token: AccessToken) -> IdsFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, and not for tidiness: every likes endpoint is
            // addressed by a uid the client learns only from account status, and
            // a client that has not asked refuses with `RequiresAccount` before
            // a request goes out — which would render as a failure and read as a
            // bug for a user who is plainly signed in.
            api.account().await?;
            api.liked_track_ids().await
        })
    }

    fn set_liked(&self, token: AccessToken, track_id: String, liked: bool) -> MutationFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            api.account().await?;

            if liked {
                api.like_track(&track_id).await
            } else {
                api.unlike_track(&track_id).await
            }
        })
    }

    fn disliked_ids(&self, token: AccessToken) -> IdsFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            // `account()` first, for the reason `liked_ids` states: the dislike
            // endpoints are addressed by a uid the client learns only from
            // account status.
            api.account().await?;
            api.disliked_track_ids().await
        })
    }

    fn set_disliked(&self, token: AccessToken, track_id: String, disliked: bool) -> MutationFuture {
        Box::pin(async move {
            let mut api = YMApi::authenticated(&token)?;

            api.account().await?;

            if disliked {
                api.dislike_track(&track_id).await
            } else {
                api.undislike_track(&track_id).await
            }
        })
    }
}

/// A like landed, optimistically. `liked` is the state the id is now in.
///
/// Emitted before the request goes out, because the whole point of the
/// optimistic toggle is that the answer is on screen in the frame the click
/// happened in.
#[derive(Debug, Clone)]
pub struct LikeChanged {
    pub id: String,
    pub liked: bool,
}

/// The service refused a like, and this ViewModel has already put its own state
/// back. `attempted` is the state that was asked for and did not happen, so a
/// subscriber can tell a refused like from a refused unlike without keeping a
/// copy of what it emitted.
///
/// `from_dislike` says which command the refusal came out of. A dislike drops
/// the like in the same command, so a refused *dislike* has to announce the
/// like half through this same event — that is what puts a removed row back —
/// but it is not a refused un-like, and a surface that reports one to the user
/// must not report it here. The state half of the event is identical either
/// way; only the wording a subscriber may show is not.
#[derive(Debug, Clone)]
pub struct LikeRefused {
    pub id: String,
    pub attempted: bool,
    pub from_dislike: bool,
}

/// A dislike landed, optimistically. `disliked` is the state the id is now in.
///
/// The dislike's twin of [`LikeChanged`], and emitted for the same reason: the
/// glyph answers in the frame the click happened in.
///
/// No shipped surface subscribes to it yet — every dislike-aware view reads the
/// set in `render`, which is its own subscription — so the fields are read by
/// the suite alone. Emitted anyway, because a state change announced for one
/// opinion and silent for the other is the asymmetry the next subscriber would
/// have to discover the hard way.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct DislikeChanged {
    pub id: String,
    pub disliked: bool,
}

/// The service refused a dislike, and this ViewModel has already put its own
/// state back. `attempted` is the state that was asked for and did not happen.
///
/// Read by the suite alone, for the reason [`DislikeChanged`] states.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone)]
pub struct DislikeRefused {
    pub id: String,
    pub attempted: bool,
}

impl EventEmitter<LikeChanged> for LikesVm {}
impl EventEmitter<LikeRefused> for LikesVm {}
impl EventEmitter<DislikeChanged> for LikesVm {}
impl EventEmitter<DislikeRefused> for LikesVm {}

/// The one answer to "is this track id liked" and to "is this track id
/// disliked", for every surface that draws a heart.
///
/// It owns **both** opinions, because the service applies them as one exclusive
/// pair: recording a dislike drops the like and recording a like drops the
/// dislike. Holding the two sets in one place is what lets a single command do
/// both halves before one `cx.notify()`, and what lets it announce the like half
/// through the events surfaces already consume.
///
/// Installed as a global that wraps the entity, the way [`SessionVm`] is: a
/// global holding the set directly would not be tracked, and a view reading it
/// in `render` would silently never repaint.
///
/// It does **not** implement `Render`. That absence is the whole of what makes
/// it a ViewModel rather than a view.
pub struct LikesVm {
    liked: TrackIdSet,
    /// The other opinion, guarded independently of [`LikesVm::liked`]: each set
    /// answers its own "already loaded or already loading" question and records
    /// its own failure, so a failed dislike fetch cannot present as an empty
    /// dislike set and cannot disturb the likes.
    disliked: TrackIdSet,
    backend: Rc<dyn LikesBackend>,
    /// Retained: dropping a `Task` cancels the work. Also the in-flight guard's
    /// other half — the `Loading` state is what [`Self::ensure_loaded`] tests,
    /// and this is what keeps the fetch alive long enough for that to be true.
    load_task: Option<Task<()>>,
    /// The dislike fetch's own handle, a named field for the same reason
    /// [`LikesVm::load_task`] is one.
    dislikes_load_task: Option<Task<()>>,
    /// One in-flight mutation per track id.
    ///
    /// Keyed by id rather than kept as one field, so a like on track A cannot
    /// cancel a like on track B. Inserting drops whatever was there for that id,
    /// and dropping a GPUI task cancels it — which is where latest-wins comes
    /// from, with no generation counter and nothing to compare a late response
    /// against.
    tasks: HashMap<String, Task<()>>,
    /// Retained: binding a `Subscription` to `_` drops it immediately and
    /// delivery stops with no error, no warning and no panic.
    session_watch: Option<Subscription>,
}

impl LikesVm {
    pub fn new(backend: Rc<dyn LikesBackend>) -> Self {
        Self {
            liked: TrackIdSet::Idle,
            disliked: TrackIdSet::Idle,
            backend,
            load_task: None,
            dislikes_load_task: None,
            tasks: HashMap::new(),
            session_watch: None,
        }
    }

    pub fn liked(&self) -> &TrackIdSet {
        &self.liked
    }

    pub fn disliked(&self) -> &TrackIdSet {
        &self.disliked
    }

    // --- Commands ---------------------------------------------------------

    /// Command: make sure the liked ids are loaded, and load them if not.
    ///
    /// Idempotent by design. Collection asks on every open, the session watch
    /// asks on every sign-in, and both may happen in the same frame; a second
    /// call while a first is in flight must issue no second request. `Loading`
    /// is what makes that true, so it is set *before* the spawn rather than
    /// inside the task.
    ///
    /// A previous `Failed` is not sticky, which is what makes this the retry as
    /// well as the load: nothing else has to exist for a failed set to be asked
    /// for again.
    pub fn ensure_loaded(&mut self, cx: &mut Context<Self>) {
        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            // Anonymous: no request is issued at all, and no state is claimed.
            // Every heart in the app reads unliked, which is the truth.
            return;
        };

        // Two fetches, two guards, two states. Each is skipped on its own
        // answer, so a loaded liked set cannot suppress the dislike request and
        // a failed dislike fetch cannot stop the likes being retried.
        let load_liked = !(self.liked.is_loaded() || self.liked.is_loading());
        let load_disliked = !(self.disliked.is_loaded() || self.disliked.is_loading());

        if !(load_liked || load_disliked) {
            return;
        }

        if load_liked {
            self.liked = TrackIdSet::Loading;
        }

        if load_disliked {
            self.disliked = TrackIdSet::Loading;
        }

        // One notify for both pending states: two would paint an extra frame
        // for a single command, and nothing can observe the set between them.
        cx.notify();

        if load_liked {
            let backend = self.backend.clone();
            let token = token.clone();

            self.load_task = Some(cx.spawn(async move |this, cx| {
                let ids = backend.liked_ids(token).await;

                this.update(cx, |this, cx| {
                    this.liked = match ids {
                        Ok(ids) => TrackIdSet::loaded(ids),
                        // A failure is a state, never an unwrap, and never an
                        // empty library.
                        Err(_) => TrackIdSet::Failed,
                    };
                    cx.notify();
                })
                .ok();
            }));
        }

        if load_disliked {
            let backend = self.backend.clone();

            self.dislikes_load_task = Some(cx.spawn(async move |this, cx| {
                let ids = backend.disliked_ids(token).await;

                this.update(cx, |this, cx| {
                    this.disliked = match ids {
                        Ok(ids) => TrackIdSet::loaded(ids),
                        Err(_) => TrackIdSet::Failed,
                    };
                    cx.notify();
                })
                .ok();
            }));
        }
    }

    /// Command: watch the session, so the set follows the account.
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

    /// Command: forget both opinions this account held.
    ///
    /// Every task field goes too. Dropping them cancels the work, which is what
    /// stops a response for the previous account from landing on the next one.
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.load_task = None;
        self.dislikes_load_task = None;
        self.tasks.clear();
        self.liked = TrackIdSet::Idle;
        self.disliked = TrackIdSet::Idle;
        cx.notify();
    }

    /// Command: like the track if it is not liked, unlike it if it is.
    ///
    /// The row's heart, which is one control with two states. The menu's named
    /// pair goes through [`LikesVm::set_liked`] instead.
    ///
    /// The whole mutation happens before the first await — flip, notify, emit,
    /// *then* spawn — so the heart answers in the frame the click happened in
    /// rather than a round trip later. The task is keyed by the track id, so
    /// inserting it drops any in-flight request for the same id and cancels it:
    /// a double activation is latest-wins for free.
    ///
    /// A no-op when the set is not loaded or the session is anonymous. In
    /// neither case is there a truthful optimistic state to show.
    ///
    /// Latest-wins is a **local** guarantee, not an end-to-end one: dropping
    /// the superseded `Task` stops its revert from ever landing, but the
    /// superseded request has already left for the service by the time the
    /// second activation cancels it. Double-click fast enough — unlike, then
    /// like, before the first response arrives — and both requests are in
    /// flight; if the service happens to apply them out of order, the account
    /// ends up unliked while this set (and every heart reading it) still says
    /// liked, and there is no local state left to revert from. Closing that
    /// gap needs a request id or a sequence number the service echoes back,
    /// which does not exist yet.
    pub fn toggle(&mut self, track_id: &str, cx: &mut Context<Self>) {
        // What the click asks for, which is the opposite of what is true now.
        let liked = !self.liked.contains(track_id);
        self.set_liked(track_id, liked, cx);
    }

    /// Command: make the track liked, or make it not liked.
    ///
    /// The direction-taking form of [`LikesVm::toggle`], which the track menu
    /// needs: `Нравится` and `Не нравится` are two named outcomes the user
    /// picked off a list, not one control activated twice, and a menu item that
    /// undid the state it names would be a lie about what it does.
    ///
    /// Already in the asked-for state is a no-op, because `with`/`without`
    /// answer `None` when nothing would change — which is what makes
    /// `Нравится` on an already-liked track leave it liked.
    ///
    /// Everything the doc comment on [`LikesVm::toggle`] says about ordering,
    /// cancellation and the end-to-end gap applies here, because that method is
    /// this one with the direction computed.
    pub fn set_liked(&mut self, track_id: &str, liked: bool, cx: &mut Context<Self>) {
        // A task that finished does not remove itself from `tasks` — dropping
        // the `Task` from inside the closure it is running in would cancel
        // that closure mid-execution. Draining here instead means the map
        // never grows past the number of ids with a mutation truly in
        // flight, and `has_task_for` never lies about an id whose request
        // landed frames ago.
        self.prune_finished_tasks();

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return;
        };

        // `removed` is kept for the refusal path only: putting the id back at
        // its own index is the difference between a revert and a reorder, and on
        // a newest-first list a reorder is a visible lie.
        let (next, removed) = if liked {
            match self.liked.with(track_id) {
                Some(next) => (next, None),
                None => return,
            }
        } else {
            match self.liked.without(track_id) {
                Some((next, removed)) => (next, Some(removed)),
                None => return,
            }
        };

        self.liked = next;

        // Mutual exclusion, applied here rather than awaited from the service:
        // a like removes the dislike, in this same command, before the single
        // notify and before the first await, so no frame can draw both.
        let dropped_dislike = if liked {
            match self.disliked.without(track_id) {
                Some((next, removed)) => {
                    self.disliked = next;
                    Some(removed)
                }
                None => None,
            }
        } else {
            None
        };

        cx.notify();

        let id = track_id.to_string();
        cx.emit(LikeChanged {
            id: id.clone(),
            liked,
        });

        if dropped_dislike.is_some() {
            cx.emit(DislikeChanged {
                id: id.clone(),
                disliked: false,
            });
        }

        let backend = self.backend.clone();
        let request_id = id.clone();

        let task = cx.spawn(async move |this, cx| {
            if backend.set_liked(token, request_id, liked).await.is_ok() {
                return;
            }

            this.update(cx, |this, cx| {
                this.revert_like(&id, liked, removed.as_ref(), dropped_dislike.as_ref(), cx);
            })
            .ok();
        });

        self.tasks.insert(track_id.to_string(), task);
    }

    /// Command: record a dislike for the track, or take one away.
    ///
    /// [`LikesVm::set_liked`] for the other opinion, and it carries the same
    /// ordering guarantee: both sets are mutated, the notify is requested and
    /// both events are emitted before the first await, so the two glyphs answer
    /// in the frame the click happened in and no frame ever draws them both
    /// active. The task is keyed by the track id in the same map, so a dislike
    /// of A cannot cancel a like of B and a repeated dislike of A is
    /// latest-wins.
    ///
    /// A no-op when the disliked set is not loaded, when the session is
    /// anonymous, or when the track is already in the asked-for state —
    /// `with`/`without` answer `None` and nothing is requested.
    ///
    /// Answers **whether it applied**: `true` when the set moved and a request
    /// went out, `false` for every no-op above. Callers that do something else
    /// on the strength of a dislike must key it on that answer rather than on
    /// their own intent, because "the user asked" and "the account now says so"
    /// are different facts whenever the set never loaded.
    ///
    /// The skip that follows a dislike of the *playing* track is not decided
    /// here: this ViewModel has no queue. See
    /// [`crate::viewmodel::PlayerVm::set_track_disliked`].
    pub fn set_disliked(&mut self, track_id: &str, disliked: bool, cx: &mut Context<Self>) -> bool {
        self.prune_finished_tasks();

        let Some(token) = SessionVm::global(cx).read(cx).account_token() else {
            return false;
        };

        let (next, removed) = if disliked {
            match self.disliked.with(track_id) {
                Some(next) => (next, None),
                None => return false,
            }
        } else {
            match self.disliked.without(track_id) {
                Some((next, removed)) => (next, Some(removed)),
                None => return false,
            }
        };

        self.disliked = next;

        // The other half of the exclusive pair: a dislike removes the like.
        let dropped_like = if disliked {
            match self.liked.without(track_id) {
                Some((next, removed)) => {
                    self.liked = next;
                    Some(removed)
                }
                None => None,
            }
        } else {
            None
        };

        cx.notify();

        let id = track_id.to_string();
        cx.emit(DislikeChanged {
            id: id.clone(),
            disliked,
        });

        // Announced through the event the liked set already emits, so the Liked
        // screen drops the row with the handler it already has and needs no
        // second subscription.
        if dropped_like.is_some() {
            cx.emit(LikeChanged {
                id: id.clone(),
                liked: false,
            });
        }

        let backend = self.backend.clone();
        let request_id = id.clone();

        let task = cx.spawn(async move |this, cx| {
            if backend
                .set_disliked(token, request_id, disliked)
                .await
                .is_ok()
            {
                return;
            }

            this.update(cx, |this, cx| {
                this.revert_dislike(&id, disliked, removed.as_ref(), dropped_like.as_ref(), cx);
            })
            .ok();
        });

        self.tasks.insert(track_id.to_string(), task);

        true
    }

    /// Put one id back the way it was, and say so.
    ///
    /// One id and nothing else: a refused like on track A must leave a
    /// successful like on track B alone, which is why the revert is expressed as
    /// `with`/`restoring` on the *current* state rather than as a saved snapshot
    /// of the whole set being put back.
    ///
    /// `dropped_dislike` is the other half of the exclusive pair. A refusal
    /// reverts **both** halves together, because the optimistic change made both.
    ///
    /// The set the attempt *added* to is undone **before** the set it took
    /// from is restored. Nothing between these statements can draw a frame, but
    /// the ordering is what makes "no id is ever in both sets" a property of the
    /// code rather than of the scheduler.
    fn revert_like(
        &mut self,
        id: &str,
        attempted: bool,
        removed: Option<&RemovedId>,
        dropped_dislike: Option<&RemovedId>,
        cx: &mut Context<Self>,
    ) {
        let reverted = match removed {
            // The attempt was a removal, so the id goes back at its index.
            Some(removed) => Some(self.liked.restoring(removed)),
            // The attempt was an addition, so taking it out again is the
            // revert. `without` answering `None` means the id is already gone —
            // a sign-out, a refetch — and there is nothing to undo.
            None => self.liked.without(id).map(|(next, _)| next),
        };

        let applied = reverted.is_some();

        if let Some(next) = reverted {
            self.liked = next;
        }

        if let Some(dropped) = dropped_dislike {
            self.disliked = self.disliked.restoring(dropped);
            cx.emit(DislikeRefused {
                id: id.to_string(),
                attempted: false,
            });
        }

        cx.notify();

        if applied {
            cx.emit(LikeRefused {
                id: id.to_string(),
                attempted,
                from_dislike: false,
            });
        }
    }

    /// [`LikesVm::revert_like`] for the other opinion. `dropped_like` is the
    /// like this dislike took away, restored at its own index and announced with
    /// the refusal event the Liked screen already consumes, so a row it removed
    /// on the optimistic change comes back where it was.
    ///
    /// The order is [`LikesVm::revert_like`]'s, for the same reason: the id
    /// leaves the disliked set before it goes back into the liked one, so it is
    /// never in both.
    fn revert_dislike(
        &mut self,
        id: &str,
        attempted: bool,
        removed: Option<&RemovedId>,
        dropped_like: Option<&RemovedId>,
        cx: &mut Context<Self>,
    ) {
        let reverted = match removed {
            Some(removed) => Some(self.disliked.restoring(removed)),
            None => self.disliked.without(id).map(|(next, _)| next),
        };

        let applied = reverted.is_some();

        if let Some(next) = reverted {
            self.disliked = next;
        }

        if let Some(dropped) = dropped_like {
            self.liked = self.liked.restoring(dropped);
            // `from_dislike`, because this is the like half of a refused
            // dislike and not a refused un-like: the row goes back, and the
            // screen that puts it back says nothing about an un-like it never
            // asked for.
            cx.emit(LikeRefused {
                id: id.to_string(),
                attempted: false,
                from_dislike: true,
            });
        }

        cx.notify();

        if applied {
            cx.emit(DislikeRefused {
                id: id.to_string(),
                attempted,
            });
        }
    }

    /// Drop every entry in `tasks` whose work already completed.
    ///
    /// Polled with a no-op waker rather than awaited: the executor drives a
    /// spawned task to completion on its own, so this only asks whether that
    /// has already happened — the same question an `.await` would ask,
    /// without actually suspending here to wait for the answer. `Poll::Ready`
    /// on a `Task<()>` is discarded on purpose; the only thing this method
    /// reports is which ids are still in flight.
    fn prune_finished_tasks(&mut self) {
        self.tasks.retain(|_, task| {
            let mut cx = PollContext::from_waker(Waker::noop());
            Pin::new(task).poll(&mut cx).is_pending()
        });
    }
}

#[cfg(test)]
impl LikesVm {
    /// Put a loaded liked set in place with no network round-trip.
    pub fn load_for_test(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.liked = TrackIdSet::loaded(ids);
        cx.notify();
    }

    /// Put a loaded disliked set in place with no network round-trip.
    pub fn load_dislikes_for_test(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.disliked = TrackIdSet::loaded(ids);
        cx.notify();
    }

    /// Whether a mutation is still in flight for `id`. Used to assert that a
    /// rejected activation spawns nothing at all.
    pub fn has_task_for(&self, id: &str) -> bool {
        self.tasks.contains_key(id)
    }
}

/// Discovery for the liked set: a global that *wraps* the entity rather than
/// holding the data, exactly as `SessionVm` does.
///
/// Globals are not auto-tracked — a view reading one in `render` does not
/// re-render when it mutates. Wrapping an entity keeps the auto-tracking, while
/// the global saves every row, every search result and the player bar from being
/// handed the entity by whatever happens to own them.
struct GlobalLikes(Entity<LikesVm>);

impl Global for GlobalLikes {}

impl LikesVm {
    /// Install the liked set as the app-wide source of truth.
    pub fn set_global(likes: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalLikes(likes));
    }

    /// The app-wide liked set. Panics if it was never installed, which would be
    /// a startup-order bug rather than anything a user can cause.
    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalLikes>().0.clone()
    }
}
