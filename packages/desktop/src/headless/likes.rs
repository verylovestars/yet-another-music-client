use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{AppContext as _, BackgroundExecutor, Entity, TestAppContext};
use std::time::Duration;
use ymapi::{AccessToken, ApiError};

use crate::viewmodel::{
    DislikeChanged, DislikeRefused, LikeChanged, LikeRefused, LikesBackend, LikesVm, SessionVm,
};

use super::support::{Probe, account};

// --- The liked set ---------------------------------------------------------

use super::track_rows::install_likes;

/// A likes backend that answers from what a test put in it, and records what was
/// asked.
///
/// The same seam `SearchBackend` and `PlayerBackend` provide: the in-flight
/// guard, the latest-wins cancellation and the revert-on-refusal path are all
/// about *when* a response arrives and *what* it said, and none of them is
/// reachable against a live service inside `cargo test`.
pub(super) struct FakeLikes {
    /// What an id fetch answers with.
    pub(super) ids: RefCell<Vec<String>>,
    /// How many id fetches were issued. The number the "no second request"
    /// tests are about.
    pub(super) fetches: Cell<usize>,
    /// Every mutation asked for, in order, as `(id, liked)`.
    mutations: RefCell<Vec<(String, bool)>>,
    /// What a disliked-id fetch answers with.
    disliked_ids: RefCell<Vec<String>>,
    /// How many disliked-id fetches were issued, counted apart from the liked
    /// ones so "one request each" is a real assertion.
    dislike_fetches: Cell<usize>,
    /// Every dislike mutation asked for, in order, as `(id, disliked)`.
    dislike_mutations: RefCell<Vec<(String, bool)>>,
    /// When set, the disliked-id fetch fails while the liked one still answers,
    /// which is the only way to reach "one set failed, the other loaded".
    pub(super) fail_dislike_fetch: Cell<bool>,
    /// When set, every mutation is refused. The revert path is only reachable
    /// from here.
    pub(super) refuse: Cell<bool>,
    /// How long a response waits on the test clock before it lands. `None`
    /// answers within the same task poll, which is what most tests want; a
    /// duration is what makes "while the first is still in flight" a real
    /// state rather than a task that never started.
    pub(super) delay: Cell<Option<Duration>>,
    /// The clock the delay is measured on, so a test advances it explicitly and
    /// nothing waits on wall time.
    pub(super) executor: BackgroundExecutor,
}

impl FakeLikes {
    pub(super) fn new(executor: BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            ids: RefCell::new(Vec::new()),
            fetches: Cell::new(0),
            mutations: RefCell::new(Vec::new()),
            disliked_ids: RefCell::new(Vec::new()),
            dislike_fetches: Cell::new(0),
            dislike_mutations: RefCell::new(Vec::new()),
            fail_dislike_fetch: Cell::new(false),
            refuse: Cell::new(false),
            delay: Cell::new(None),
            executor,
        })
    }

    pub(super) fn answer_with(&self, ids: &[&str]) {
        *self.ids.borrow_mut() = ids.iter().map(ToString::to_string).collect();
    }

    pub(super) fn mutations(&self) -> Vec<(String, bool)> {
        self.mutations.borrow().clone()
    }

    fn answer_dislikes_with(&self, ids: &[&str]) {
        *self.disliked_ids.borrow_mut() = ids.iter().map(ToString::to_string).collect();
    }

    pub(super) fn dislike_mutations(&self) -> Vec<(String, bool)> {
        self.dislike_mutations.borrow().clone()
    }
}

impl LikesBackend for FakeLikes {
    fn liked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>> {
        self.fetches.set(self.fetches.get() + 1);
        let ids = self.ids.borrow().clone();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }
            Ok(ids)
        })
    }

    fn set_liked(
        &self,
        _token: AccessToken,
        track_id: String,
        liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        self.mutations.borrow_mut().push((track_id, liked));
        let refuse = self.refuse.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(())
            }
        })
    }

    fn disliked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>> {
        self.dislike_fetches.set(self.dislike_fetches.get() + 1);
        let ids = self.disliked_ids.borrow().clone();
        let fails = self.fail_dislike_fetch.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if fails {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(ids)
            }
        })
    }

    fn set_disliked(
        &self,
        _token: AccessToken,
        track_id: String,
        disliked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        self.dislike_mutations
            .borrow_mut()
            .push((track_id, disliked));
        let refuse = self.refuse.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(())
            }
        })
    }
}

/// A `LikesVm` wired to a fake backend, with the session global it reads
/// installed and its session watch armed.
pub(super) fn likes_vm(
    cx: &mut TestAppContext,
) -> (Entity<LikesVm>, Entity<SessionVm>, Rc<FakeLikes>) {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let backend = install_likes(executor.clone(), cx);

        (LikesVm::global(cx), session, backend)
    })
}

/// Install only the liked set, leaving whatever session global is already in
/// place alone.
///
/// [`likes_vm`] installs a fresh `SessionVm` too, which is right for a test
/// about `LikesVm` itself and wrong for a test about a view: `wired_player` has
/// already installed the session those views read, and replacing it would
/// silently detach the player from the session under test. Search needs the
/// likes global because every result row is a `TrackRow` and every `TrackRow`
/// draws a heart, so the route cannot render a result without one.
pub(super) fn likes_for_search(cx: &mut TestAppContext) -> Rc<FakeLikes> {
    let backend = FakeLikes::new(cx.executor());

    cx.update(|cx| {
        let likes = cx.new(|_| LikesVm::new(backend.clone()));
        LikesVm::set_global(likes, cx);
    });

    backend
}

pub(super) fn liked_order(likes: &LikesVm) -> Vec<String> {
    likes.liked().ids().to_vec()
}

pub(super) fn disliked_order(likes: &LikesVm) -> Vec<String> {
    likes.disliked().ids().to_vec()
}

/// Collection opens, the session watch fires and something else asks — all in
/// the same second. Only one request may go out, and `Loading` is what makes
/// that true.
#[gpui::test]
pub(super) async fn a_second_load_while_the_first_is_in_flight_issues_no_second_request(
    cx: &mut TestAppContext,
) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["1", "2"]);
    // Long enough that the first fetch is genuinely still in flight when the
    // second call arrives, rather than a task that never started.
    backend.delay.set(Some(Duration::from_secs(5)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    // The watch already issued one. Let the task start and block on the clock.
    cx.run_until_parked();
    assert_eq!(backend.fetches.get(), 1, "signing in did not load the set");
    likes.read_with(cx, |likes, _| assert!(likes.liked().is_loading()));

    // Two more askers, while the answer is still on its way.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
        likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
    });
    cx.run_until_parked();

    assert_eq!(
        backend.fetches.get(),
        1,
        "a load while one was in flight issued a second request"
    );

    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(liked_order(likes), ["1", "2"]);
        assert!(likes.liked().contains("1"));
    });

    // And a load once it is there is still not a request.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.ensure_loaded(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.fetches.get(),
        1,
        "a load of an already-loaded set issued a request"
    );
}

/// The set follows the account with no surface asking it to: signing out empties
/// it, signing back in refills it.
#[gpui::test]
pub(super) async fn the_liked_set_follows_the_session_with_no_manual_call(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1", "2", "3"],
            "signing in did not load"
        );
    });

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().is_loaded(),
            "the previous account's likes survived the sign-out"
        );
        assert!(likes.liked().ids().is_empty());
        assert!(!likes.liked().contains("1"));
    });

    // The next account gets its own answer, not the previous one's.
    backend.answer_with(&["7"]);
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(liked_order(likes), ["7"], "signing back in did not refill");
    });
    assert_eq!(backend.fetches.get(), 2, "one fetch per sign-in, no more");
}

/// A refused toggle puts that one id back the way it was — at its own index
/// when it was a removal — and leaves every other id alone.
#[gpui::test]
pub(super) async fn a_refused_toggle_reverts_only_that_id(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.refuse.set(true);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(
                ["1", "2", "3", "4"]
                    .iter()
                    .map(ToString::to_string)
                    .collect(),
                cx,
            );
        });
    });

    // The middle id, so a restore at either end would be visible.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("3", cx)));

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1", "2", "4"],
            "the unlike was not applied optimistically"
        );
        assert!(!likes.liked().contains("3"));
    });

    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1", "2", "3", "4"],
            "the refused unlike did not come back at its own index"
        );
        assert!(
            likes.liked().contains("3"),
            "a refused unlike stayed unliked"
        );
    });

    // The other direction, from the state the revert left behind: a refused
    // like goes away again and takes nothing else with it.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("9", cx)));

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["9", "1", "2", "3", "4"],
            "a new like did not land at the front of a newest-first order"
        );
    });

    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(!likes.liked().contains("9"), "a refused like stayed liked");
        assert_eq!(
            liked_order(likes),
            ["1", "2", "3", "4"],
            "the refused like disturbed an id it was never about"
        );
    });

    assert_eq!(
        backend.mutations(),
        [("3".to_string(), false), ("9".to_string(), true)],
        "the requests did not match the activations"
    );
}

/// An anonymous session has nothing to toggle. Nothing changes and nothing is
/// asked of the service.
#[gpui::test]
pub(super) async fn an_anonymous_toggle_mutates_nothing_and_issues_no_request(
    cx: &mut TestAppContext,
) {
    let (likes, _session, backend) = likes_vm(cx);

    // A set left over from a previous session, so the assertion is about the
    // session check and not about there being nothing to change.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string()], cx);
        });
        likes.update(cx, |likes, cx| likes.toggle("1", cx));
        likes.update(cx, |likes, cx| likes.toggle("9", cx));
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1"],
            "an anonymous toggle changed the set"
        );
        assert!(!likes.has_task_for("1"), "an anonymous toggle spawned work");
        assert!(!likes.has_task_for("9"));
    });
    assert!(
        backend.mutations().is_empty(),
        "an anonymous toggle reached the service"
    );

    // And an anonymous load asks for nothing either.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.ensure_loaded(cx)));
    cx.run_until_parked();
    assert_eq!(backend.fetches.get(), 0);
}

/// A task that already finished must stop counting as in-flight, by the next
/// activation if not sooner. Nothing prunes `tasks` besides `clear()`, so
/// without draining finished entries `has_task_for` would keep answering
/// `true` for an id whose mutation landed frames ago — and a later assertion
/// that a *different* activation for that same id "spawned nothing" would
/// pass no matter what that activation did, because the map was already
/// lying before it ran.
#[gpui::test]
pub(super) async fn a_finished_task_no_longer_counts_as_in_flight(cx: &mut TestAppContext) {
    let (likes, session, _backend) = likes_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string()], cx);
        });
    });

    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("1", cx)));

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.has_task_for("1"),
            "the activation did not spawn a task"
        );
    });

    cx.run_until_parked();

    // The request for "1" has already landed, but nothing has asked `tasks`
    // to drop it yet — the stale entry is expected to survive until the next
    // activation asks. A different id, so this activation cannot itself
    // remove the entry under test; only pruning at the top of `toggle` can.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.has_task_for("1"),
            "a finished task was never pruned from `tasks`"
        );
        assert!(
            likes.has_task_for("2"),
            "the new activation did not spawn a task"
        );
    });
}

/// Both opinions are fetched, once each, per session.
///
/// Two guards, not one: a loaded liked set must not suppress the dislike
/// request, and a second `ensure_loaded` in the same frame must add neither.
#[gpui::test]
pub(super) async fn both_opinion_sets_load_once_per_session(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["1"]);
    backend.answer_dislikes_with(&["9"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        backend.fetches.get(),
        1,
        "the liked set was not fetched once"
    );
    assert_eq!(
        backend.dislike_fetches.get(),
        1,
        "the disliked set was not fetched once"
    );

    likes.read_with(cx, |likes, _| {
        assert_eq!(liked_order(likes), ["1"]);
        assert_eq!(disliked_order(likes), ["9"]);
    });

    // Two more askers in the same frame, both sets already loaded.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
        likes.update(cx, |likes, cx| likes.ensure_loaded(cx));
    });
    cx.run_until_parked();

    assert_eq!(backend.fetches.get(), 1, "a loaded liked set was refetched");
    assert_eq!(
        backend.dislike_fetches.get(),
        1,
        "a loaded disliked set was refetched"
    );
}

/// The two sets do not gate each other. A dislike fetch that fails is a failed
/// *dislike* state — not an empty one, and not a disturbed liked set.
#[gpui::test]
pub(super) async fn a_failed_dislike_fetch_leaves_the_likes_loaded(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["1", "2"]);
    backend.fail_dislike_fetch.set(true);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().is_loaded(),
            "a failed dislike fetch took the likes down with it"
        );
        assert_eq!(liked_order(likes), ["1", "2"]);
        assert!(
            likes.disliked().has_failed(),
            "the failed dislike fetch is not a state — an empty set would read as \
             'nothing is disliked', which is a different claim"
        );
        assert!(!likes.disliked().is_loaded());
    });
}

/// Signing out drops both opinions, through the one session watch that already
/// exists.
#[gpui::test]
pub(super) async fn signing_out_clears_both_sets(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["1"]);
    backend.answer_dislikes_with(&["9"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().is_loaded());
        assert!(likes.disliked().is_loaded());
    });

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().is_loaded(),
            "the previous account's liked set survived the sign-out"
        );
        assert!(
            !likes.disliked().is_loaded(),
            "the previous account's disliked set survived the sign-out"
        );
        assert!(likes.disliked().ids().is_empty());
        assert!(!likes.disliked().contains("9"));
    });
}

/// A dislike is one command that applies both halves of the exclusive pair, and
/// it announces the like half through the event surfaces already consume.
#[gpui::test]
pub(super) async fn a_dislike_drops_the_like_in_one_notify(cx: &mut TestAppContext) {
    let (likes, session, _backend) = likes_vm(cx);

    let log: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let dislikes: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    // "One notify" is the claim in the name, so it is counted rather than
    // assumed: an observation of the ViewModel fires once per delivered notify,
    // and two would mean the command painted a frame between the two halves of
    // the exclusive pair.
    let notifies = Rc::new(Cell::new(0usize));
    let listener = cx.update(|cx| {
        let (probe, _) = Probe::new(|_| {});
        cx.new(|_| probe)
    });
    let subscriptions = cx.update(|cx| {
        let changed = log.clone();
        let recorded = dislikes.clone();
        let counted = notifies.clone();
        listener.update(cx, |_, cx| {
            (
                cx.subscribe(&likes, move |_, _, event: &LikeChanged, _| {
                    changed.borrow_mut().push((event.id.clone(), event.liked));
                }),
                cx.subscribe(&likes, move |_, _, event: &DislikeChanged, _| {
                    recorded
                        .borrow_mut()
                        .push((event.id.clone(), event.disliked));
                }),
                cx.observe(&likes, move |_, _, _| {
                    counted.set(counted.get() + 1);
                }),
            )
        })
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string(), "2".to_string()], cx);
            likes.load_dislikes_for_test(Vec::new(), cx);
        });
    });

    // The fixture's own notifies are not what is being counted.
    notifies.set(0);

    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_disliked("2", true, cx)));

    assert_eq!(
        notifies.get(),
        1,
        "the dislike and the un-like it implies were not one redraw request"
    );

    // Before any await: both halves have already moved.
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("2"),
            "the dislike was not applied"
        );
        assert!(
            !likes.liked().contains("2"),
            "the like survived the dislike, so a frame can draw both hearts"
        );
        assert_eq!(liked_order(likes), ["1"]);
    });

    assert_eq!(
        log.borrow().as_slice(),
        [("2".to_string(), false)],
        "the dislike did not announce the like half through the event the Liked \
         screen already subscribes to"
    );
    assert_eq!(
        dislikes.borrow().as_slice(),
        [("2".to_string(), true)],
        "the dislike itself was not announced"
    );

    cx.run_until_parked();
    drop(subscriptions);
}

/// A refusal reverts **both** halves: the dislike goes away and the like comes
/// back at the index it held, announced with the refusal event.
#[gpui::test]
pub(super) async fn a_refused_dislike_restores_the_like_at_its_index(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.refuse.set(true);

    let log: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let dislikes: Rc<RefCell<Vec<(String, bool)>>> = Rc::new(RefCell::new(Vec::new()));
    let listener = cx.update(|cx| {
        let (probe, _) = Probe::new(|_| {});
        cx.new(|_| probe)
    });
    let subscriptions = cx.update(|cx| {
        let refused = log.clone();
        let recorded = dislikes.clone();
        listener.update(cx, |_, cx| {
            (
                cx.subscribe(&likes, move |_, _, event: &LikeRefused, _| {
                    refused
                        .borrow_mut()
                        .push((event.id.clone(), event.attempted));
                }),
                cx.subscribe(&likes, move |_, _, event: &DislikeRefused, _| {
                    recorded
                        .borrow_mut()
                        .push((event.id.clone(), event.attempted));
                }),
            )
        })
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(
                ["1", "2", "3"].iter().map(ToString::to_string).collect(),
                cx,
            );
            likes.load_dislikes_for_test(Vec::new(), cx);
        });
    });

    // The middle id, so a restore at either end would be visible.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_disliked("2", true, cx)));
    likes.read_with(cx, |likes, _| assert_eq!(liked_order(likes), ["1", "3"]));

    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1", "2", "3"],
            "the refused dislike did not put the like back at its own index"
        );
        assert!(
            !likes.disliked().contains("2"),
            "a refused dislike stayed disliked"
        );
    });

    assert_eq!(
        log.borrow().as_slice(),
        [("2".to_string(), false)],
        "the refusal did not announce the un-like half, so a screen that removed \
         the row on the optimistic change never puts it back"
    );
    assert_eq!(
        dislikes.borrow().as_slice(),
        [("2".to_string(), true)],
        "the refused dislike itself was not announced"
    );

    drop(subscriptions);
}

/// The other direction of the same invariant.
#[gpui::test]
pub(super) async fn a_like_drops_the_dislike(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(vec!["7".to_string(), "8".to_string()], cx);
        });
    });

    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("8", true, cx)));

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().contains("8"));
        assert!(
            !likes.disliked().contains("8"),
            "the dislike survived the like"
        );
        assert_eq!(disliked_order(likes), ["7"]);
    });

    cx.run_until_parked();

    assert!(
        backend.dislike_mutations().is_empty(),
        "a like left a separate un-dislike request in flight; the service drops \
         the dislike itself"
    );
    assert_eq!(backend.mutations(), [("8".to_string(), true)]);
}

/// A command that would change nothing asks for nothing.
#[gpui::test]
pub(super) async fn disliking_an_already_disliked_track_asks_for_nothing(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(vec!["7".to_string()], cx);
        });
    });

    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_disliked("7", true, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(disliked_order(likes), ["7"], "the no-op moved the set");
        assert!(
            !likes.has_task_for("7"),
            "a no-op dislike spawned a request"
        );
    });
    assert!(
        backend.dislike_mutations().is_empty(),
        "a no-op dislike reached the service"
    );

    // And the same for a removal that removes nothing.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_disliked("9", false, cx)));
    cx.run_until_parked();
    assert!(backend.dislike_mutations().is_empty());
}

/// A repeated dislike is latest-wins: inserting the task for an id drops the
/// one already there, and dropping a `Task` cancels it, so the superseded
/// revert can never land.
#[gpui::test]
pub(super) async fn a_repeated_dislike_is_latest_wins(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    // Every request is refused, so a first attempt that survived cancellation
    // would revert the second one's state and the assertion would catch it.
    backend.refuse.set(true);
    // A response that cannot land in the same poll, so "while the first is
    // still in flight" is a real state.
    backend.delay.set(Some(Duration::from_secs(5)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(vec!["5".to_string()], cx);
        });
    });

    // Un-dislike, then dislike again, before anything is polled.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| likes.set_disliked("5", false, cx));
        likes.update(cx, |likes, cx| likes.set_disliked("5", true, cx));
    });

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("5"),
            "the last activation did not win"
        );
    });

    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();

    assert_eq!(
        backend.dislike_mutations(),
        [("5".to_string(), true)],
        "the cancelled first attempt still reached the service"
    );

    likes.read_with(cx, |likes, _| {
        // The surviving attempt was refused, so "5" goes back to where it stood
        // before *that* attempt — out of the set.
        assert!(
            !likes.disliked().contains("5"),
            "the refusal of the surviving attempt was not applied"
        );
    });
}
