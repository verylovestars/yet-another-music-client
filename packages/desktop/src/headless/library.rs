use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

use gpui::{AppContext as _, BackgroundExecutor, Entity, Render, TestAppContext};
use std::time::Duration;
use ymapi::{
    AccessToken, AlbumSummary, ApiError, ArtistSummary, CollectionSnapshot, ContextRef,
    PlaylistSummary,
};

use crate::model::LibrarySnapshotState;
use crate::viewmodel::{
    ARTIST_CHUNK, LibraryBackend, LibraryChanged, LibraryPart, LibraryVm, SessionVm,
};

use super::support::{Probe, account};

// --- The account's collection ----------------------------------------------

/// A library backend that answers from what a test put in it, and records what
/// was asked.
///
/// The same seam `FakeLikes` provides, for the same reason: the in-flight guard,
/// latest-wins cancellation and every partial-hydration path are about *when* an
/// answer arrives and *what* it said, and none of them is reachable against the
/// live service inside `cargo test`.
pub(super) struct FakeLibrary {
    snapshot: RefCell<CollectionSnapshot>,
    /// How many snapshot requests were issued — the number the "no second
    /// request" tests are about.
    pub(super) snapshots: Cell<usize>,
    /// Every artist chunk asked about, in order, so the chunking rule is
    /// observable rather than assumed.
    pub(super) artist_chunks: RefCell<Vec<Vec<u64>>>,
    album_batches: RefCell<Vec<Vec<u64>>>,
    /// Artist ids the fake refuses to answer for, as a whole chunk.
    refuse_artists_from: Cell<Option<usize>>,
    pub(super) refuse_snapshot: Cell<bool>,
    refuse_albums: Cell<bool>,
    refuse_own_playlists: Cell<bool>,
    own_playlists: RefCell<Vec<PlaylistSummary>>,
    /// How long a response waits on the test clock. `None` answers within the
    /// same poll; a duration is what makes "while it is still in flight" a real
    /// state rather than a task that never started.
    pub(super) delay: Cell<Option<Duration>>,
    pub(super) executor: BackgroundExecutor,
}

impl FakeLibrary {
    pub(super) fn new(executor: BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            snapshot: RefCell::new(CollectionSnapshot::default()),
            snapshots: Cell::new(0),
            artist_chunks: RefCell::new(Vec::new()),
            album_batches: RefCell::new(Vec::new()),
            refuse_artists_from: Cell::new(None),
            refuse_snapshot: Cell::new(false),
            refuse_albums: Cell::new(false),
            refuse_own_playlists: Cell::new(false),
            own_playlists: RefCell::new(Vec::new()),
            delay: Cell::new(None),
            executor,
        })
    }

    pub(super) fn answer_with(&self, artists: &[u64], albums: &[u64]) {
        *self.snapshot.borrow_mut() = CollectionSnapshot {
            liked_artist_ids: artists.to_vec(),
            liked_album_ids: albums.to_vec(),
            liked_playlists: Vec::new(),
            liked_tracks_updated_at: None,
        };
    }

    /// Which playlists the account owns. The service answers *which* in the same
    /// call that describes them, so this is not part of the snapshot.
    pub(super) fn own_playlists_are(&self, kinds: &[u64]) {
        *self.own_playlists.borrow_mut() = kinds.iter().copied().map(fake_playlist).collect();
    }

    /// The playlists the account saved from other people, as the snapshot names
    /// them: an owner and a per-owner number.
    pub(super) fn liked_playlists_are(&self, refs: &[(u64, u64)]) {
        self.snapshot.borrow_mut().liked_playlists = refs
            .iter()
            .map(|&(uid, kind)| ymapi::PlaylistRef { uid, kind })
            .collect();
    }
}

pub(super) fn fake_artist(id: u64) -> ArtistSummary {
    ArtistSummary {
        id,
        name: format!("artist {id}"),
        cover_uri: None,
    }
}

pub(super) fn fake_album(id: u64) -> AlbumSummary {
    AlbumSummary {
        context: ContextRef::Album { id },
        title: format!("album {id}"),
        artists: String::new(),
        cover_uri: None,
    }
}

pub(super) fn fake_playlist(kind: u64) -> PlaylistSummary {
    PlaylistSummary {
        context: ContextRef::Playlist { uid: 7, kind },
        title: format!("playlist {kind}"),
        cover_uri: None,
        owner_name: None,
        track_count: Some(3),
    }
}

impl LibraryBackend for FakeLibrary {
    fn snapshot(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<CollectionSnapshot, ApiError>>>> {
        self.snapshots.set(self.snapshots.get() + 1);
        let snapshot = self.snapshot.borrow().clone();
        let refuse = self.refuse_snapshot.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(snapshot)
            }
        })
    }

    fn artists(
        &self,
        _token: AccessToken,
        ids: Vec<u64>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ArtistSummary>, ApiError>>>> {
        let answered = self.artist_chunks.borrow().len();
        self.artist_chunks.borrow_mut().push(ids.clone());
        let refuse = self
            .refuse_artists_from
            .get()
            .is_some_and(|from| answered >= from);
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(ids.into_iter().map(fake_artist).collect())
            }
        })
    }

    fn albums(
        &self,
        _token: AccessToken,
        ids: Vec<u64>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<AlbumSummary>, ApiError>>>> {
        self.album_batches.borrow_mut().push(ids.clone());
        let refuse = self.refuse_albums.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(ids.into_iter().map(fake_album).collect())
            }
        })
    }

    fn own_playlists(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<PlaylistSummary>, ApiError>>>> {
        let answered = self.own_playlists.borrow().clone();
        let refuse = self.refuse_own_playlists.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(ApiError::Service("refused".to_string()))
            } else {
                Ok(answered)
            }
        })
    }

    fn liked_playlists(
        &self,
        _token: AccessToken,
        refs: Vec<ymapi::PlaylistRef>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<PlaylistSummary>, ApiError>>>> {
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            Ok(refs
                .into_iter()
                .map(|reference| PlaylistSummary {
                    context: reference.into(),
                    title: format!("liked {}", reference.kind),
                    cover_uri: None,
                    owner_name: Some(format!("owner {}", reference.uid)),
                    track_count: None,
                })
                .collect())
        })
    }
}

/// A `LibraryVm` wired to a fake backend, with the session global it reads
/// installed and its session watch armed.
pub(super) fn library_vm(
    cx: &mut TestAppContext,
) -> (Entity<LibraryVm>, Entity<SessionVm>, Rc<FakeLibrary>) {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let backend = FakeLibrary::new(executor);
        let library = cx.new(|_| LibraryVm::new(backend.clone()));
        LibraryVm::set_global(library.clone(), cx);
        library.update(cx, |library, cx| library.watch_session(cx));

        (library, session, backend)
    })
}

pub(super) fn sign_in(session: &Entity<SessionVm>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
}

/// `Render` is what makes an entity a view, so its absence is what makes one a
/// ViewModel. Checked here rather than left to the eye: the inherent method
/// applies only when `T: Render`, and an inherent method wins over a trait one,
/// so the answer is decided at compile time.
pub(super) struct ViewProbe<T>(std::marker::PhantomData<T>);

trait MaybeAView {
    fn renders(&self) -> bool {
        false
    }
}

impl<T> MaybeAView for ViewProbe<T> {}

impl<T: Render> ViewProbe<T> {
    fn renders(&self) -> bool {
        true
    }
}

impl<T> ViewProbe<T> {
    pub(super) fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

/// Not vacuous: the same probe answers `true` for something that *is* a view.
#[gpui::test]
pub(super) async fn the_library_view_model_does_not_render(_cx: &mut TestAppContext) {
    assert!(
        !ViewProbe::<LibraryVm>::new().renders(),
        "LibraryVm implements Render, which makes it a view rather than a ViewModel"
    );
    assert!(
        ViewProbe::<Probe>::new().renders(),
        "the probe cannot tell a view from a ViewModel, so it proves nothing"
    );
}

/// Four tabs opening at once is four calls in one frame. Only one request may go
/// out, and `Loading` is what makes that true.
#[gpui::test]
pub(super) async fn a_second_collection_load_while_the_first_is_in_flight_issues_no_second_request(
    cx: &mut TestAppContext,
) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1, 2], &[10]);
    backend.delay.set(Some(Duration::from_secs(5)));

    sign_in(&session, cx);
    cx.run_until_parked();

    assert_eq!(
        backend.snapshots.get(),
        1,
        "signing in did not load the collection"
    );
    library.read_with(cx, |library, _| {
        assert!(library.snapshot().is_loading());
        assert!(
            library.artists().is_loading(),
            "a part claimed a count before the snapshot named one"
        );
    });

    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.ensure_loaded(cx);
            library.ensure_loaded(cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(backend.snapshots.get(), 1, "a second request went out");

    // …and once it has landed, asking again still issues nothing.
    backend.delay.set(None);
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    cx.update(|cx| library.update(cx, |library, cx| library.ensure_loaded(cx)));
    cx.run_until_parked();

    assert_eq!(backend.snapshots.get(), 1);
}

/// Anonymous issues nothing and claims nothing — not loading, not failed, and
/// not a loaded empty collection, which would read as "you like nothing".
#[gpui::test]
pub(super) async fn an_anonymous_session_asks_for_no_collection(cx: &mut TestAppContext) {
    let (library, _session, backend) = library_vm(cx);
    backend.answer_with(&[1], &[10]);

    cx.update(|cx| library.update(cx, |library, cx| library.ensure_loaded(cx)));
    cx.run_until_parked();

    assert_eq!(backend.snapshots.get(), 0);
    library.read_with(cx, |library, _| {
        assert!(matches!(library.snapshot(), LibrarySnapshotState::Idle));
        assert!(!library.artists().is_loading());
        assert!(!library.artists().has_failed());
        assert!(!library.artists().is_empty_collection());
    });
}

/// The count is the snapshot's from the first frame after it lands, and the
/// artists arrive a chunk at a time rather than all at the end.
#[gpui::test]
pub(super) async fn the_count_is_right_before_the_covers_are(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    let ids: Vec<u64> = (1..=20).collect();
    backend.answer_with(&ids, &[10, 11]);
    backend.own_playlists.borrow_mut().push(fake_playlist(1000));

    sign_in(&session, cx);
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert_eq!(library.artists().expected(), 20);
        assert_eq!(library.artists().items().len(), 20);
        assert!(library.artists().is_complete());
        assert_eq!(library.albums().expected(), 2);
        assert_eq!(library.own_playlists().items().len(), 1);
        assert!(library.own_playlists().is_complete());
    });

    assert_eq!(
        backend
            .artist_chunks
            .borrow()
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        vec![ARTIST_CHUNK, ARTIST_CHUNK, 4],
        "the artists were not asked for a chunk at a time"
    );
    assert_eq!(
        backend.album_batches.borrow().len(),
        1,
        "the albums were not asked for in one batch"
    );
}

/// An account that likes nothing is a loaded, finished, empty part — never a
/// failure and never a skeleton that stays forever.
#[gpui::test]
pub(super) async fn an_account_with_nothing_liked_loads_empty(cx: &mut TestAppContext) {
    let (library, session, _backend) = library_vm(cx);

    sign_in(&session, cx);
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(library.snapshot().is_loaded());
        for empty in [
            library.artists().is_empty_collection(),
            library.albums().is_empty_collection(),
            library.own_playlists().is_empty_collection(),
            library.liked_playlists().is_empty_collection(),
        ] {
            assert!(empty, "an empty collection did not finish loading");
        }
        assert!(!library.artists().has_failed());
    });
}

/// A chunk that fails part-way keeps the cards that arrived: the count is
/// already right and the grid is usable, so this is not a failure.
#[gpui::test]
pub(super) async fn a_mid_hydration_failure_keeps_what_arrived(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&(1..=20).collect::<Vec<_>>(), &[]);
    // The first chunk answers; everything after it refuses.
    backend.refuse_artists_from.set(Some(1));

    sign_in(&session, cx);
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert_eq!(library.artists().items().len(), ARTIST_CHUNK);
        assert_eq!(library.artists().expected(), 20);
        assert!(
            library.artists().is_complete(),
            "a hydration that gave up did not say so, so the grid skeletons forever"
        );
        assert!(
            !library.artists().has_failed(),
            "cards that arrived were thrown away for a retry button"
        );
    });
}

/// A first chunk that fails with nothing published is the one case that reads as
/// a failed part — and it fails alone.
#[gpui::test]
pub(super) async fn one_part_failing_leaves_the_others_loaded(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1, 2], &[10, 11]);
    backend.refuse_albums.set(true);

    sign_in(&session, cx);
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(library.albums().has_failed());
        assert_eq!(library.artists().items().len(), 2);
        assert!(library.artists().is_complete());
        assert!(
            library.snapshot().is_loaded(),
            "one part's failure failed the whole collection"
        );
    });
}

/// The snapshot itself failing is a failure and not an empty collection, and one
/// retry recovers it.
#[gpui::test]
pub(super) async fn a_failed_snapshot_is_not_an_empty_collection_and_retry_recovers_it(
    cx: &mut TestAppContext,
) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1], &[]);
    backend.refuse_snapshot.set(true);

    sign_in(&session, cx);
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(library.snapshot().has_failed());
        assert!(library.artists().has_failed());
        assert!(
            !library.artists().is_empty_collection(),
            "a failure rendered as an empty collection"
        );
    });

    backend.refuse_snapshot.set(false);
    cx.update(|cx| library.update(cx, |library, cx| library.retry(cx)));
    cx.run_until_parked();

    assert_eq!(backend.snapshots.get(), 2, "retry issued no request");
    library.read_with(cx, |library, _| {
        assert!(library.snapshot().is_loaded());
        assert_eq!(library.artists().items().len(), 1);
    });
}

/// Signing out mid-flight leaves nothing from the previous account readable, and
/// the answer that was on its way lands nowhere.
#[gpui::test]
pub(super) async fn signing_out_mid_flight_forgets_the_account(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1, 2, 3], &[10]);
    backend.delay.set(Some(Duration::from_secs(5)));

    sign_in(&session, cx);
    cx.run_until_parked();
    assert_eq!(backend.snapshots.get(), 1);

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();
    // Long enough that the cancelled answer would have landed.
    cx.executor().advance_clock(Duration::from_secs(10));
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(matches!(library.snapshot(), LibrarySnapshotState::Idle));
        assert!(library.artists().items().is_empty());
        assert!(library.albums().items().is_empty());
        assert_eq!(library.artists().expected(), 0);
        assert!(
            library.snapshot().snapshot().is_none(),
            "an id from the previous account was still readable"
        );
    });
}

/// Four tabs and two shelves reach this state through the global rather than by
/// being handed the entity, so the global has to answer with the same entity the
/// commands mutate.
#[gpui::test]
pub(super) async fn the_collection_is_reachable_through_the_global(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1, 2], &[]);

    sign_in(&session, cx);
    cx.run_until_parked();

    let through_global = cx.update(|cx| LibraryVm::global(cx));

    assert_eq!(
        through_global.entity_id(),
        library.entity_id(),
        "the global answered with a different entity than the one that loaded"
    );
    through_global.read_with(cx, |library, _| {
        assert_eq!(library.artists().items().len(), 2);
    });
}

/// `SessionVm` notifies for many reasons — it carries the playback limit too —
/// and only a change of authentication may re-issue a request.
#[gpui::test]
pub(super) async fn an_unrelated_session_notify_asks_for_nothing(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1], &[]);

    cx.update(|cx| {
        session.update(cx, |session, cx| session.notify_for_test(cx));
    });
    cx.run_until_parked();

    assert_eq!(backend.snapshots.get(), 0);
    library.read_with(cx, |library, _| {
        assert!(matches!(library.snapshot(), LibrarySnapshotState::Idle));
    });
}

/// The event a surface that memoises something derived from the list listens to:
/// one for the snapshot landing, one per part finishing, one for a clear.
#[gpui::test]
pub(super) async fn the_library_says_when_the_snapshot_and_each_part_land(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[1, 2], &[10]);

    let seen = Rc::new(RefCell::new(Vec::new()));
    let recorder = seen.clone();
    let subscription = cx.update(|cx| {
        cx.subscribe(&library, move |_, event: &LibraryChanged, _| {
            recorder.borrow_mut().push(*event);
        })
    });

    sign_in(&session, cx);
    cx.run_until_parked();

    let events = seen.borrow().clone();
    assert_eq!(
        events
            .iter()
            .filter(|e| **e == LibraryChanged::Snapshot)
            .count(),
        1,
        "the snapshot landing was not announced exactly once"
    );
    for part in [
        LibraryPart::Artists,
        LibraryPart::Albums,
        LibraryPart::OwnPlaylists,
        LibraryPart::LikedPlaylists,
    ] {
        assert_eq!(
            events
                .iter()
                .filter(|e| **e == LibraryChanged::Part(part))
                .count(),
            1,
            "{part:?} did not announce finishing exactly once"
        );
    }

    drop(subscription);
}
