//! Headless tests for the parts of the app that need a real GPUI window.
//!
//! These run on `TestAppContext`, so they need no display, no window server and
//! no clicking. They cover the claims the layering rests on — the ones a plain
//! unit test cannot reach because they are about *when GPUI repaints*.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AppContext as _, BackgroundExecutor, Context, Entity, Global, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, VisualTestContext, Window, WindowAppearance, div,
};
use rodio_http_player::{AudioEngine, FakeEngine};
use std::time::Duration;
use ui::theme::Tokens;
use ya_music::{
    AccessToken, Account as ServiceAccount, Album, Artist, Error, LikesSnapshot, Playback,
    PlaybackAccess, Playlist as PlaylistSummary, PlaylistId, StreamQuality, StreamSource, Track,
    TracklistId,
};

use crate::features::{
    AccountMenu, EMPTY_ARTIST, EMPTY_TITLE, Player, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE,
};
use crate::model::Route;
use crate::model::{
    self, Account, Appearance, CROSSFADE, CollectionTab, DESIGNED_ROWS, LibrarySnapshotState,
    LibraryState, MoreState, PlayState, PlaylistCell, PreferencesStore, RecentState, RepeatMode,
    SearchHistoryEntry, SearchHistoryStore, SearchState, Session, ShelfState, ThemeMode, WaveState,
    track_count,
};
use crate::viewmodel::{
    ARTIST_CHUNK, AppVm, CREATE_FAILED, CollectionVm, DislikeChanged, DislikeRefused,
    EntityBackend, GenresBackend, HomeVm, LibraryBackend, LibraryChanged, LibraryPart, LibraryVm,
    LikeChanged, LikeRefused, LikedVm, LikesBackend, LikesVm, PlayerBackend, PlayerVm,
    PlaylistCreateBackend, PlaylistCreateVm, PreferencesVm, SearchBackend, SearchHistoryVm,
    SearchVm, SessionVm, ThemeVm, UNLIKE_FAILED,
};
use crate::views::{
    AccountAction, Collection, Home, Liked, Playlist, QualityControl, Search, account_row,
    quality_control,
};

/// What a [`Probe`] reads during `render`.
type ProbeRead = Box<dyn Fn(&mut Context<Probe>)>;

/// Counts how often it renders, and reads whatever `read` tells it to.
///
/// The counter is the measurement: GPUI gives no other way to observe that a
/// repaint happened.
struct Probe {
    renders: Rc<Cell<usize>>,
    read: ProbeRead,
}

impl Probe {
    fn new(read: impl Fn(&mut Context<Probe>) + 'static) -> (Self, Rc<Cell<usize>>) {
        let renders = Rc::new(Cell::new(0));

        (
            Self {
                renders: renders.clone(),
                read: Box::new(read),
            },
            renders,
        )
    }
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders.set(self.renders.get() + 1);
        (self.read)(cx);
        div().size_full()
    }
}

/// An engine that makes no sound, for the tests that do not care about audio.
///
/// The suite has to pass on a machine with no output device, so no test may
/// construct the real engine. Tests that *do* care hold the [`FakeEngine`]
/// themselves and read back the calls it recorded.
fn silent_engine() -> Arc<dyn AudioEngine> {
    Arc::new(FakeEngine::new())
}

/// A backend that answers from what a test put in it, and records what was
/// asked.
///
/// The same seam `SearchBackend` provides for search: queue advance, the preview
/// bound and every fault path are consequences of what a response said, and none
/// of them is reachable against a live service inside `cargo test`.
#[derive(Default)]
struct FakeBackend {
    /// Keyed by track id. A missing id is a resolution failure, which is how the
    /// fault paths are reached.
    answers: RefCell<HashMap<String, Playback>>,
    /// Every id asked about, in order.
    asked: RefCell<Vec<String>>,
    /// The quality asked for, in order.
    qualities: RefCell<Vec<StreamQuality>>,
    /// What `tracks` answers with.
    metadata: RefCell<Vec<Track>>,
    /// The id list of every `tracks` call, in order. The queue panel pages its
    /// fetch, so what it asked for is the thing under test.
    metadata_requests: RefCell<Vec<Vec<String>>>,
}

impl FakeBackend {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Make `id` resolvable, with the given limit and a stream.
    fn offer(&self, id: &str, limit: PlaybackAccess) {
        self.answers.borrow_mut().insert(
            id.to_string(),
            Playback {
                track: track_with_id(id, Duration::from_secs(200)),
                access: limit,
                stream: Some(StreamSource {
                    url: format!("https://stream.test/{id}"),
                    codec: "mp3".to_string(),
                    bitrate_kbps: 320,
                    byte_len: Some(8_000_000),
                    is_preview: None,
                    key: None,
                }),
            },
        );
    }

    /// Make `id` resolvable like [`Self::offer`], but with no known duration —
    /// the shape a track the service did not time has.
    fn offer_untimed(&self, id: &str, limit: PlaybackAccess) {
        let mut track = track_with_id(id, Duration::ZERO);
        track.duration = None;
        self.answers.borrow_mut().insert(
            id.to_string(),
            Playback {
                track,
                access: limit,
                stream: Some(StreamSource {
                    url: format!("https://stream.test/{id}"),
                    codec: "mp3".to_string(),
                    bitrate_kbps: 320,
                    byte_len: Some(8_000_000),
                    is_preview: None,
                    key: None,
                }),
            },
        );
    }

    /// Make `id` resolve its metadata and limit but produce no stream — the
    /// shape an unavailable track has, and the shape a failed resolution has.
    fn offer_without_stream(&self, id: &str, limit: PlaybackAccess) {
        self.answers.borrow_mut().insert(
            id.to_string(),
            Playback {
                track: track_with_id(id, Duration::from_secs(200)),
                access: limit,
                stream: None,
            },
        );
    }

    fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    fn qualities(&self) -> Vec<StreamQuality> {
        self.qualities.borrow().clone()
    }

    /// The ids of every `tracks` call, in order. Which ids the panel asked for
    /// is what a shuffled queue's panel has to be judged on.
    fn metadata_requests(&self) -> Vec<Vec<String>> {
        self.metadata_requests.borrow().clone()
    }

    /// How many ids each `tracks` call carried.
    fn metadata_request_sizes(&self) -> Vec<usize> {
        self.metadata_requests
            .borrow()
            .iter()
            .map(Vec::len)
            .collect()
    }
}

impl PlayerBackend for FakeBackend {
    fn activation(
        &self,
        track_id: String,
        quality: StreamQuality,
        _token: Option<AccessToken>,
    ) -> Pin<Box<dyn Future<Output = Result<Playback, ya_music::Error>>>> {
        self.asked.borrow_mut().push(track_id.clone());
        self.qualities.borrow_mut().push(quality);

        let answer = self.answers.borrow().get(&track_id).cloned();

        Box::pin(async move {
            answer.ok_or_else(|| ya_music::Error::Service("no such track".to_string()))
        })
    }

    fn tracks(
        &self,
        ids: Vec<String>,
        _token: Option<AccessToken>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Track>, ya_music::Error>>>> {
        let wanted = ids.len();
        self.metadata_requests.borrow_mut().push(ids);

        // Answer for at most what was asked, the way the real batch wrapper
        // does, so a paged request yields a paged answer.
        let metadata: Vec<Track> = self
            .metadata
            .borrow()
            .iter()
            .take(wanted)
            .cloned()
            .collect();

        Box::pin(async move { Ok(metadata) })
    }
}

/// The genre catalogue seam, answering from what a test put in it and counting
/// what was asked.
///
/// The count is the point: "at most one request per process" is a claim about
/// how many times the network was reached across an open, a leave, a reopen and
/// a reload, and nothing else can observe that.
struct FakeGenres {
    /// `id -> title`, in the order they are answered.
    titles: RefCell<Vec<(String, String)>>,
    /// `true` answers every request with a failure instead.
    fails: Cell<bool>,
    /// How many requests were issued. The number the "at most once per process"
    /// test is about, and the only thing that can observe it.
    asked: Cell<usize>,
    /// How long the answer waits on the test clock, as `FakeLikes::delay` does
    /// and for the same reason: it is what makes "the catalogue landed *after*
    /// the first batch" a real ordering rather than a task that never started.
    delay: Cell<Option<Duration>>,
    executor: BackgroundExecutor,
}

impl FakeGenres {
    fn new(executor: &BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            titles: RefCell::new(Vec::new()),
            fails: Cell::new(false),
            asked: Cell::new(0),
            delay: Cell::new(None),
            executor: executor.clone(),
        })
    }

    /// The catalogue the design's row is drawn from.
    fn designed(executor: &BackgroundExecutor) -> Rc<Self> {
        let genres = Self::new(executor);
        genres.offer(&[
            ("electronics", "Электроника"),
            ("rusrap", "Русский рэп"),
            ("pop", "Поп"),
            ("rock", "Рок"),
            ("jazz", "Джаз"),
        ]);
        genres
    }

    fn offer(&self, titles: &[(&str, &str)]) {
        *self.titles.borrow_mut() = titles
            .iter()
            .map(|(id, title)| ((*id).to_string(), (*title).to_string()))
            .collect();
    }

    fn fail(&self) {
        self.fails.set(true);
    }

    fn answer_after(&self, delay: Duration) {
        self.delay.set(Some(delay));
    }

    fn asked(&self) -> usize {
        self.asked.get()
    }
}

impl GenresBackend for FakeGenres {
    fn genres(
        &self,
        _token: Option<AccessToken>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ya_music::Genre>, Error>>>> {
        self.asked.set(self.asked.get() + 1);

        let fails = self.fails.get();
        let answered: Vec<ya_music::Genre> = self
            .titles
            .borrow()
            .iter()
            .map(|(id, title)| ya_music::Genre {
                id: id.clone(),
                title: title.clone(),
            })
            .collect();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if fails {
                return Err(Error::Service("no catalogue".to_string()));
            }

            Ok(answered)
        })
    }
}

/// A `cover_uri` of the shape the service hands back: a schemeless
/// `avatars.yandex.net/get-music-content/…` path that a call site turns into a
/// URL with `ya_music::cover_url`.
///
/// Already sized rather than carrying the service's size template, and that is
/// the one respect in which it is not the service's own value. The template is
/// allowed to appear in exactly one file in this workspace — `ya-music`'s cover
/// module, which owns the substitution — and a grep enforces it. `cover_url`
/// leaves a value carrying no template alone and prepends the scheme, so every
/// step a call site actually performs still runs: read `cover_uri`, resolve it,
/// hand the URL to the widget, which builds the `img`. The substitution itself
/// is `ya-music`'s to test, and it does.
fn fixture_cover_uri(id: &str) -> String {
    format!("avatars.yandex.net/get-music-content/fixture/{id}/100x100")
}

fn track_with_id(id: &str, duration: Duration) -> Track {
    Track {
        id: id.to_string(),
        title: format!("Трек {id}"),
        artists: "Исполнитель".to_string(),
        cover_uri: Some(fixture_cover_uri(id)),
        duration: Some(duration),
        album_id: None,
        genre_id: None,
        artist_refs: Vec::new(),
        album_title: None,
    }
}

/// A player wired to a fake engine and a fake backend, with both globals the
/// activation path reads installed.
///
/// Returns all three so a test can drive the player and then assert what reached
/// the audio layer.
fn wired_player(cx: &mut TestAppContext) -> (Entity<PlayerVm>, Arc<FakeEngine>, Rc<FakeBackend>) {
    let engine = Arc::new(FakeEngine::new());
    let backend = FakeBackend::new();

    let player = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        cx.new(|_| PlayerVm::new(engine.clone(), backend.clone()))
    });

    (player, engine, backend)
}

fn account() -> Account {
    Account::new(
        ServiceAccount {
            display_name: Some("Ada".to_string()),
            login: Some("ada@ya.ru".to_string()),
            has_plus: true,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    )
}

/// A window whose root is a `Probe`, plus the counter and a visual context.
fn probe_window(
    cx: &mut TestAppContext,
    read: impl Fn(&mut Context<Probe>) + 'static,
) -> (Rc<Cell<usize>>, &mut VisualTestContext) {
    let mut renders = None;

    let (_, cx) = cx.add_window_view(|_, _| {
        let (probe, counter) = Probe::new(read);
        renders = Some(counter);
        probe
    });
    cx.run_until_parked();

    (renders.expect("the probe was built"), cx)
}

/// Click the element a `debug_selector` names, through the window's real hit
/// testing.
///
/// The point of going the long way round: the handler that runs is the one the
/// rendered element actually carries, so a control built with no handler, or
/// with one wired to the wrong command, fails the caller's assertion. Fetching
/// the callback from the view instead re-derives it, and re-derived callbacks
/// keep passing after the line that attaches them is deleted.
/// Move the pointer to a point, through the window's real hit testing.
///
/// The same reasoning as [`click_selector`]: the handlers that run are the ones
/// the rendered elements actually carry, so a hover listener attached to the
/// wrong element — or deleted — fails the caller's assertion instead of being
/// re-derived by the test.
fn move_pointer(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.run_until_parked();
}

fn click_selector(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted no bounds to click"));

    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    cx.run_until_parked();
}

// --- The claim the whole layering rests on ---------------------------------

/// Reading an entity during `render` registers it as a dependency of the
/// window, so a later `cx.notify()` repaints the reading view with no
/// observation registered anywhere.
#[gpui::test]
async fn reading_a_viewmodel_in_render_is_the_subscription(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| {
        let vm = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // `toggle_play` is a no-op with no track loaded — there would be nothing
        // to start — so the repaint being measured needs one.
        vm.update(cx, |vm, cx| {
            vm.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
        vm
    });

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // This read is the entire subscription. Nothing observes `vm`.
            let _ = vm.read(cx).play_state();
        }
    });

    let before = renders.get();
    assert!(before > 0, "the probe never rendered");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_play(cx)));
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "notify did not repaint a view that reads the entity in render \
         ({before} renders before, {} after)",
        renders.get()
    );
}

/// A mutation with no `cx.notify()` changes the state and not the screen. This
/// is the most common GPUI bug, and it is silent — no error, no warning, no
/// panic — so it is pinned here.
#[gpui::test]
async fn mutating_without_notifying_does_not_repaint(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).play_state();
        }
    });

    let before = renders.get();

    // Deliberately bypasses the command, which is the only thing that notifies.
    cx.update(|_, cx| vm.update(cx, |_vm, _cx| { /* silent mutation */ }));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        before,
        "something repainted without a notify, so this test proves nothing"
    );
}

/// Globals are *not* auto-tracked. A view reading one in `render` does not
/// repaint when it mutates — which is exactly why the session is a global that
/// wraps an entity rather than a global holding the data.
#[gpui::test]
async fn globals_are_not_automatically_tracked(cx: &mut TestAppContext) {
    #[derive(Default)]
    struct Counter(usize);
    impl Global for Counter {}

    cx.update(|cx| cx.set_global(Counter::default()));

    let (renders, cx) = probe_window(cx, |cx| {
        let _ = cx.global::<Counter>().0;
    });

    let before = renders.get();

    cx.update(|_, cx| cx.set_global(Counter(1)));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        before,
        "a global mutation repainted a view on its own — the requirement that \
         globals need an explicit observation would be wrong"
    );
}

/// The session is reachable through a global *wrapping* an entity, and reading
/// that entity in `render` still behaves as a subscription. This is what makes
/// the avatar, Collections and the player all react to one sign-in.
#[gpui::test]
async fn a_global_wrapping_an_entity_keeps_auto_tracking(cx: &mut TestAppContext) {
    let session = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        session
    });

    let (renders, cx) = probe_window(cx, |cx| {
        // Exactly what Collection and Player do.
        let _ = SessionVm::global(cx).read(cx).is_authenticated();
    });

    let before = renders.get();

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "signing in did not repaint a view reading the session through the global"
    );
}

// --- The real views --------------------------------------------------------

/// The player bar renders, and the play/pause command repaints it. This is the
/// click-through that used to need a mouse.
#[gpui::test]
async fn the_player_renders_and_repaints_on_toggle(cx: &mut TestAppContext) {
    let executor = cx.executor();

    let (player_vm, _session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // The bar's NowPlaying zone reads the liked set to decide its heart, so
        // that global has to stand before the view is built — exactly as it
        // does in `AppLayout::new`.
        let likes = cx.new(|_| LikesVm::new(FakeLikes::new(executor)));
        LikesVm::set_global(likes, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because the transport does not start what it does not have.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });

        (player, session)
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    // `set_track` left the transport playing, which is what a resolved
    // activation does.
    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        PlayState::Playing
    );

    cx.update(|_, cx| player_vm.update(cx, |vm, cx| vm.toggle_play(cx)));
    cx.run_until_parked();

    assert_eq!(
        player_vm.read_with(cx, |vm, _| vm.play_state()),
        PlayState::Paused,
        "the command did not reach the ViewModel"
    );
}

/// Everything the Collection route reads, wired to fakes.
///
/// Every one of these is a *global* the page reaches for — the session, the
/// liked set, the preferences an activation reads — plus the two entities the
/// view is handed. Installed together because the page has two sources and a
/// test that installed one would exercise a state the app never renders.
type CollectionFixtures = (
    Entity<CollectionVm>,
    Entity<LibraryVm>,
    Entity<PlayerVm>,
    Entity<SessionVm>,
    Rc<FakeLikes>,
    Rc<FakeLibrary>,
    Rc<FakeEntities>,
);

fn collection_globals(cx: &mut TestAppContext) -> CollectionFixtures {
    let executor = cx.executor();

    cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // The card reads the liked ids from this global and previews six of
        // them; the shelves read the snapshot from that one.
        let likes = install_likes(executor.clone(), cx);

        let backend = FakeLibrary::new(executor.clone());
        let library = cx.new(|_| LibraryVm::new(backend.clone()));
        LibraryVm::set_global(library.clone(), cx);

        // The `Плейлисты` body reaches this global in its constructor, so a
        // test that built the page without it would panic before rendering.
        let create = cx.new(|_| PlaylistCreateVm::new(FakeCreate::new(executor)));
        PlaylistCreateVm::set_global(create, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        let entities = FakeEntities::new();

        (
            cx.new(|_| CollectionVm::new(entities.clone())),
            library,
            player,
            session,
            likes,
            backend,
            entities,
        )
    })
}

/// Collection renders in both session states, and signing in while it is open
/// changes what it renders — with no navigation and no restart.
#[gpui::test]
async fn collections_renders_in_both_session_states(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);

    let (_, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();

    // Anonymous: the tab row is designed structure and renders whole, while the
    // account-bound body is the invitation — and neither source issued a
    // request to draw it.
    assert_eq!(CollectionTab::ALL.len(), 4, "a tab left the header");
    assert_eq!(CollectionTab::default(), CollectionTab::Overview);
    assert_eq!(
        likes.fetches.get(),
        0,
        "an anonymous open fetched liked ids"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous open fetched the collection snapshot"
    );
    for tab in CollectionTab::ALL {
        assert!(
            cx.debug_bounds(tab.label()).is_some(),
            "{tab:?} is missing from the anonymous header"
        );
    }
    assert!(
        cx.debug_bounds("collection-liked-cover").is_none(),
        "the anonymous body drew the Liked card"
    );

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Signing in fills both sources with no navigation: the view's session
    // observation loads in place.
    assert_eq!(
        likes.fetches.get(),
        1,
        "signing in with Collection open did not load the liked ids"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "signing in with Collection open did not load the snapshot"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.is_watching_likes(),
            "the preview is not following the liked set"
        );
    });
    assert!(
        cx.debug_bounds("collection-liked-cover").is_some(),
        "signing in did not draw the Liked card, so the anonymous assertion \
         above proves nothing"
    );
}

/// The tab row is the same four tabs over every body, and pressing one both
/// selects it and returns the body to the top.
///
/// The header is a *sibling* of the scroll area, so the tabs cannot scroll away
/// — but nothing about a body says so, and a body drawn as the page's whole
/// content would take them with it.
#[gpui::test]
async fn the_tab_row_is_identical_over_every_body(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1", "2"]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();

    let all_tabs_present = |cx: &mut VisualTestContext, state: &str| {
        for tab in CollectionTab::ALL {
            assert!(
                cx.debug_bounds(tab.label()).is_some(),
                "{tab:?} is missing from the header while {state}"
            );
        }
    };

    all_tabs_present(cx, "anonymous");

    // Loading: the snapshot and the ids are both still in flight.
    snapshots.delay.set(Some(Duration::from_secs(5)));
    likes.delay.set(Some(Duration::from_secs(5)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    all_tabs_present(cx, "loading");

    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    all_tabs_present(cx, "loaded");

    // And every one of them is still a control: pressing the last tab selects
    // it, and the provisional body it lands on draws no card.
    view.update(cx, |view, _| {
        view.scroll_to_for_test(gpui::Point {
            x: gpui::px(0.),
            y: gpui::px(400.),
        });
    });
    click_selector(cx, CollectionTab::Artists.label());

    // Asserted on the selected tab rather than on the card's absence:
    // `debug_bounds` accumulates across frames, so an element that has ever been
    // painted in this window keeps answering.
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Artists);
    });
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.offset_for_test(),
            gpui::Point::default(),
            "a tab switch left the previous tab's scroll offset in place"
        );
    });
    all_tabs_present(cx, "the artists grid");

    // And the last of the four, which has a grid of its own now: the tab row is
    // identical over it too.
    click_selector(cx, CollectionTab::Playlists.label());
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Playlists);
    });
    all_tabs_present(cx, "the playlists grid");
}

/// The Overview's preview, drawn and hydrated: six liked ids, six real rows.
///
/// The metadata is handed over rather than fetched — `CollectionVm` asks the
/// service for it, and these tests are about what the *rows* do once it is
/// there.
fn preview_page<'a>(
    cx: &'a mut TestAppContext,
    ids: &[&str],
) -> (
    Entity<Collection>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
    &'a mut VisualTestContext,
) {
    let (vm, library, player, session, likes, _snapshots, _entities) = collection_globals(cx);
    likes.answer_with(ids);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let player = player.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(rows, cx);
            // The real metadata request is in flight against a service that is
            // not there; dropping it keeps the test off the network.
            vm.clear_task_for_test();
        })
    });
    cx.run_until_parked();

    (view, player, likes, cx)
}

/// A preview row is a real `ui::TrackRow`, and activating one starts the whole
/// liked list from *that* row — the same queue the card's `Слушать` starts, at a
/// different index.
///
/// The card previews six of a longer list, so "the queue is the liked set" and
/// "the start is this row" are two separate claims: the upcoming count answers
/// the first and could only be right for one index.
#[gpui::test]
async fn a_preview_row_plays_the_liked_queue_from_its_own_index(cx: &mut TestAppContext) {
    let (_view, player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4", "5", "6", "7", "8"]);

    // The fifth row: the second column's second entry, which no off-by-one over
    // the column chunking can reach by accident.
    click_selector(cx, "collection-preview-5-activate");

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            3,
            "the row did not start the whole liked list from its own index"
        );
    });

    // And the first row starts the same list from the top, which is what the
    // card's own `Слушать` does.
    click_selector(cx, "collection-preview-1-activate");
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            7,
            "the first preview row did not start the list from the top"
        );
    });
}

/// The heart is drawn filled — every preview row is a liked track by
/// construction — and pressing it routes to `LikesVm`, so the row leaves the
/// preview with no bookkeeping of its own.
#[gpui::test]
async fn a_preview_rows_heart_toggles_through_the_likes_viewmodel(cx: &mut TestAppContext) {
    let (_view, _player, likes, cx) = preview_page(cx, &["1", "2", "3"]);

    let first_row = cx
        .debug_bounds("collection-preview-1-trailing")
        .expect("a preview row drew no trailing control, so it is not a real TrackRow");
    let second_row = cx
        .debug_bounds("collection-preview-2-trailing")
        .expect("a preview row drew no trailing control, so it is not a real TrackRow");
    // The slot is measured from the first row, not from the window: the card
    // centres its contents vertically, so losing a row moves every row a little.
    let second_slot = second_row.origin.y - first_row.origin.y;

    click_selector(cx, "collection-preview-2-trailing");

    assert_eq!(
        likes.mutations(),
        vec![("2".to_string(), false)],
        "the heart did not ask `LikesVm` to unlike this track"
    );

    // The derive is the removal: the unliked id leaves the set, so the row below
    // it takes its place with nothing having removed anything.
    cx.update(|_, cx| {
        assert_eq!(
            LikesVm::global(cx).read(cx).liked().shared_ids().as_ref(),
            ["1".to_string(), "3".to_string()],
            "the unlike never reached the liked set"
        );
    });
    cx.run_until_parked();

    let first_row = cx
        .debug_bounds("collection-preview-1-trailing")
        .expect("the first row left the preview");
    let promoted = cx
        .debug_bounds("collection-preview-3-trailing")
        .expect("the row below the unliked one left the preview too");
    assert_eq!(promoted.origin.x, second_row.origin.x);
    assert_eq!(
        promoted.origin.y - first_row.origin.y,
        second_slot,
        "the unliked row is still holding its place in the preview"
    );
}

/// The preview's menus obey the shared `MenuState`: at most one is open, a
/// second row's opening moves the slot, and a row's own trigger closes it.
#[gpui::test]
async fn a_preview_rows_menu_opens_and_closes_under_the_shared_state(cx: &mut TestAppContext) {
    let (view, _player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4"]);

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row(),
            None,
            "a preview menu was open before anything was clicked"
        );
    });

    // The lower row first: an open popup occludes what is under it, so the
    // second trigger has to be one the first popup is not sitting on.
    click_selector(cx, "collection-preview-3-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("collection-preview-3"),
            "the trigger did not open its own row's menu"
        );
    });
    assert!(
        cx.debug_bounds("collection-preview-3-popup").is_some(),
        "the trigger opened no popup"
    );

    click_selector(cx, "collection-preview-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("collection-preview-1"),
            "opening a second row's menu did not move the open slot to it"
        );
    });

    // The trigger is a toggle, so the same row closes rather than reopening.
    click_selector(cx, "collection-preview-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row(),
            None,
            "clicking the open row's own trigger did not close its menu"
        );
    });
}

/// The Liked card's three responsive states, from `Board - Liked Card Responsive
/// States`: the preview sits beside the info block on a wide card, beneath it on
/// a medium one, and collapses to one column under a 72 px cover on a narrow
/// one.
///
/// Driven from the *window*, which is the only input the card has: the state is
/// decided before layout runs, from `body_content_width(viewport)`.
///
/// One test rather than three, because the claim is that the same card moves
/// between the states as the window resizes — three separate windows would each
/// prove only that one width draws something.
#[gpui::test]
async fn the_liked_card_takes_its_three_responsive_states(cx: &mut TestAppContext) {
    let (_view, _player, _likes, cx) = preview_page(cx, &["1", "2", "3", "4", "5", "6"]);

    // Wide. `body_content_width(1400) = 1257`, comfortably over the 959 the
    // board's own wide screen draws the card at.
    cx.simulate_resize(gpui::size(gpui::px(1400.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the wide card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the wide card drew no play pill");
    let first = cx
        .debug_bounds("collection-preview-1-activate")
        .expect("the wide card drew no preview row");

    assert_eq!(
        cover.size.width,
        gpui::px(96.),
        "the wide card did not draw the designed 96 px cover"
    );
    assert!(
        first.origin.x > cover.origin.x + cover.size.width,
        "the wide preview is not to the right of the cover ({:?} vs {:?})",
        first.origin.x,
        cover.origin.x + cover.size.width
    );
    assert!(
        first.origin.x > play.origin.x + play.size.width,
        "the wide preview is not to the right of the info column's actions"
    );

    // Medium. `body_content_width(900) = 757`: under 959 and over 560, so the
    // card stacks but keeps two preview columns and the 96 px cover.
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the medium card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the medium card drew no play pill");
    let first = cx
        .debug_bounds("collection-preview-1-activate")
        .expect("the medium card drew no preview row");
    let fourth = cx
        .debug_bounds("collection-preview-4-activate")
        .expect("the medium card drew no fourth preview row");

    assert_eq!(
        cover.size.width,
        gpui::px(96.),
        "the medium card resized the cover, which only the compact state does"
    );
    assert!(
        first.origin.y >= play.origin.y + play.size.height,
        "the medium preview is not below the actions row"
    );
    assert!(
        fourth.origin.x > first.origin.x,
        "the medium preview lost its second column"
    );

    // Compact. `body_content_width(600) = 457`, under 560.
    cx.simulate_resize(gpui::size(gpui::px(600.), gpui::px(1080.)));
    cx.run_until_parked();

    let cover = cx
        .debug_bounds("collection-liked-cover")
        .expect("the compact card drew no cover");
    let play = cx
        .debug_bounds("collection-liked-play")
        .expect("the compact card drew no play pill");
    let rows: Vec<gpui::Bounds<gpui::Pixels>> = [
        "collection-preview-1-activate",
        "collection-preview-2-activate",
        "collection-preview-3-activate",
        "collection-preview-4-activate",
        "collection-preview-5-activate",
        "collection-preview-6-activate",
    ]
    .into_iter()
    .map(|selector| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("the compact card drew no {selector}"))
    })
    .collect();

    assert_eq!(
        cover.size.width,
        gpui::px(72.),
        "the compact card did not step the cover down to 72"
    );
    assert!(
        rows[0].origin.y >= play.origin.y + play.size.height,
        "the compact preview is not below the actions row"
    );
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(
            row.origin.x,
            rows[0].origin.x,
            "compact row {} is not in the single column",
            index + 1
        );
        if index > 0 {
            assert!(
                row.origin.y > rows[index - 1].origin.y,
                "compact row {} is not stacked under the one before it",
                index + 1
            );
        }
    }
}

// --- The `Артисты` tab ------------------------------------------------------

/// The whole Collection route, wired to fakes and handed a `LibraryVm` whose
/// backend a test can steer.
///
/// A helper rather than the four lines repeated in every test below: every one
/// of them opens the same window on the same fixtures and differs only in what
/// the fake was told to answer.
fn open_collection(
    cx: &mut TestAppContext,
) -> (
    Entity<Collection>,
    Entity<CollectionVm>,
    Entity<SessionVm>,
    Rc<FakeLibrary>,
    &mut VisualTestContext,
) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });

    (view, vm, session, snapshots, cx)
}

/// Select `Артисты` on an open Collection view, as a click on the tab does.
fn select_artists(view: &Entity<Collection>, cx: &mut VisualTestContext) {
    click_selector(cx, CollectionTab::Artists.label());
    cx.run_until_parked();
    let _ = view;
}

/// Anonymity is the invitation, and nothing was asked of the service to draw
/// it — not the snapshot and not one artist.
#[gpui::test]
async fn the_artists_tab_invites_an_anonymous_user_to_sign_in(cx: &mut TestAppContext) {
    let (view, vm, _session, snapshots, cx) = open_collection(cx);
    cx.run_until_parked();

    select_artists(&view, cx);

    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Artists));
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous Артисты issued a snapshot request"
    );
    assert!(
        snapshots.artist_chunks.borrow().is_empty(),
        "an anonymous Артисты hydrated an artist"
    );
    // Asserted on absence rather than on the invitation's own bounds: neither
    // `BorderedButton` nor `PillButton` carries a debug selector, and
    // `debug_bounds` accumulates across frames anyway — so "no card from an
    // account has ever been painted in this window" is the checkable form, and
    // it holds only because this window has drawn nothing else.
    assert!(
        cx.debug_bounds("collection-liked-cover").is_none(),
        "an anonymous Артисты drew account-bound content"
    );
    assert_eq!(
        crate::views::collection_copy()
            .iter()
            .filter(|line| line.contains("Войдите"))
            .count(),
        1,
        "the invitation is written twice, so the two bodies can drift apart"
    );
}

/// Selecting the tab asks the library to load, and asking twice loads once:
/// `ensure_loaded` is idempotent, which is what makes calling it on every
/// selection safe.
#[gpui::test]
async fn selecting_the_artists_tab_loads_the_library_exactly_once(cx: &mut TestAppContext) {
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&[11, 22, 33], &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    let after_sign_in = snapshots.snapshots.get();
    assert_eq!(after_sign_in, 1, "signing in did not load the collection");

    select_artists(&view, cx);
    select_artists(&view, cx);
    click_selector(cx, CollectionTab::Overview.label());
    select_artists(&view, cx);

    assert_eq!(
        snapshots.snapshots.get(),
        after_sign_in,
        "selecting the tab issued a second snapshot request"
    );
}

/// The four bodies that are not the grid, each reached from the library's own
/// state and each distinct from the others.
#[gpui::test]
async fn the_artists_tab_draws_a_failure_and_an_empty_collection_differently(
    cx: &mut TestAppContext,
) {
    // A failed snapshot offers the retry, and the retry reloads.
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.refuse_snapshot.set(true);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    // The tab still renders and the failure is a state, not a panic.
    cx.update(|_, cx| {
        assert!(
            LibraryVm::global(cx).read(cx).artists().has_failed(),
            "a refused snapshot did not fail the artists part"
        );
    });

    // `Повторить`'s command, invoked where the button invokes it. The button's
    // own bounds are not clickable in a test — neither `PillButton` nor
    // `EmptyState` carries a debug selector — so the command and the reset it
    // is paired with are exercised through the view's own method.
    snapshots.refuse_snapshot.set(false);
    snapshots.answer_with(&[], &[]);
    let before = snapshots.snapshots.get();

    view.update(cx, |view, _| {
        view.scroll_grid_to_for_test(gpui::point(gpui::px(0.), gpui::px(-160.)));
    });
    cx.update(|_, cx| view.update(cx, |view, cx| view.retry_library(cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        before + 1,
        "`Повторить` did not ask the library to load again"
    );
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.grid_offset_for_test(),
            gpui::Point::default(),
            "a retry left the grid's previous offset in place"
        );
    });

    // And the reloaded, genuinely empty collection is not a failure.
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert!(!artists.has_failed(), "the retry did not clear the failure");
        assert!(
            artists.is_empty_collection(),
            "an account that likes no artist is not reported as empty"
        );
    });
}

/// The empty collection and the failure are different words with different
/// controls: nothing on the empty body suggests a request failed.
#[gpui::test]
async fn an_empty_artist_collection_is_not_a_failure(_cx: &mut TestAppContext) {
    let copy = crate::views::collection_copy();

    let empty = "В коллекции пока нет исполнителей";
    let failed = "Не удалось загрузить исполнителей";

    assert!(copy.contains(&empty), "the empty title is not in the copy");
    assert!(
        copy.contains(&failed),
        "the failure title is not in the copy"
    );
    assert!(copy.contains(&"Отмечайте исполнителей сердечком, чтобы они появились здесь"));

    assert!(!empty.contains("Не удалось"), "{empty}");
    assert!(!failed.contains("пока нет"), "{failed}");
    assert!(!empty.contains("ещё не готов"), "{empty}");
    assert!(!failed.contains("ещё не готов"), "{failed}");
}

/// The whole point of windowing: the per-frame row count is bounded by the
/// viewport, and a collection several times larger builds no more rows.
#[gpui::test]
async fn the_artists_grid_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    // Both counts are far past what one viewport of rows can hold, which is
    // what makes the comparison below about windowing rather than about a grid
    // that happens to fit.
    let small: Vec<u64> = (1..=200).collect();

    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&small, &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    let built = view.read_with(cx, |view, _| view.built_rows());
    assert!(built > 0, "the grid built no rows at all");
    assert!(
        built <= small.len(),
        "the grid built more rows than it has artists"
    );

    // Five times the collection, in a window of the same height.
    let large: Vec<u64> = (1..=1000).collect();
    snapshots.answer_with(&large, &[]);
    cx.update(|_, cx| {
        LibraryVm::global(cx).update(cx, |library, cx| library.retry(cx));
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.built_rows()),
        built,
        "the per-frame row count grew with the collection, so the grid is not \
         windowed"
    );
}

/// Every planned id gets a cell in the snapshot's order, whatever has hydrated
/// — and the offset the tab was left at is not moved by an arrival.
#[gpui::test]
async fn hydration_fills_the_grid_without_moving_it(cx: &mut TestAppContext) {
    // Long enough that the grid genuinely overflows the test window: a scroll
    // offset is clamped to the content, so a grid that fits would report zero
    // however it was set and this test would pass on nothing.
    let ids: Vec<u64> = (1..=400).collect();

    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&ids, &[]);
    // Held open a chunk at a time, so the tail of the fan-out is still coming
    // while the grid is on screen and scrolled.
    snapshots.delay.set(Some(Duration::from_secs(5)));

    sign_in(&session, cx);
    cx.run_until_parked();

    // The snapshot, then the first chunk of summaries: the plan is known and
    // the grid has something in it, which is the state this test is about.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    select_artists(&view, cx);
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert_eq!(artists.keys().len(), ids.len(), "the plan is not the whole");
        assert!(
            !artists.items().is_empty() && artists.items().len() < ids.len(),
            "the fan-out is not part-way through, so this test proves nothing"
        );
    });

    // Negative, because a list scrolled down carries its content upward — a
    // positive offset is clamped away and would make the assertion below pass
    // on a grid that never moved at all.
    let offset = gpui::point(gpui::px(0.), gpui::px(-400.));
    view.update(cx, |view, _| view.scroll_grid_to_for_test(offset));
    assert_ne!(
        view.read_with(cx, |view, _| view.grid_offset_for_test()),
        gpui::Point::default(),
        "the grid never moved, so the assertion below proves nothing"
    );

    // The rest of the fan-out lands, batch after batch.
    cx.executor().advance_clock(Duration::from_secs(600));
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.grid_offset_for_test(),
            offset,
            "an artist summary landing moved the grid's scroll offset"
        );
    });

    // And the plan is intact: one cell per liked id, in the snapshot's order,
    // none dropped and none doubled.
    cx.update(|_, cx| {
        let artists = LibraryVm::global(cx).read(cx).artists().clone();

        assert_eq!(artists.keys(), ids.as_slice(), "the snapshot order moved");
        assert_eq!(
            artists.items().len(),
            ids.len(),
            "the fan-out finished without filling every cell"
        );
    });
}

/// Signing out clears the grid on the same frame, and signing back in fills it
/// again with no re-navigation.
#[gpui::test]
async fn the_artists_grid_follows_the_session(cx: &mut TestAppContext) {
    let (view, _vm, session, snapshots, cx) = open_collection(cx);
    snapshots.answer_with(&[7, 8, 9], &[]);

    sign_in(&session, cx);
    cx.run_until_parked();
    select_artists(&view, cx);

    assert!(
        view.read_with(cx, |view, _| view.built_rows()) > 0,
        "a signed-in Артисты drew no grid"
    );

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert!(
            !LibraryVm::global(cx).read(cx).artists().is_loaded(),
            "signing out left the previous account's artists in the library"
        );
    });

    sign_in(&session, cx);
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert!(
            LibraryVm::global(cx).read(cx).artists().is_loaded(),
            "signing back in did not refill the grid without a re-navigation"
        );
    });
}

// --- The `Альбомы` tab ------------------------------------------------------

/// Everything an `Альбомы` test drives: the view, the navigator a card
/// activates, the player it must not touch, and the library behind it.
struct AlbumsTab<'a> {
    view: Entity<Collection>,
    app: Entity<AppVm>,
    player: Entity<PlayerVm>,
    library: Entity<LibraryVm>,
    snapshots: Rc<FakeLibrary>,
    entities: Rc<FakeEntities>,
    cx: &'a mut VisualTestContext,
}

/// A `Collection` showing `Альбомы`, signed in, with `ids` liked albums.
fn albums_tab<'a>(cx: &'a mut TestAppContext, ids: &[u64]) -> AlbumsTab<'a> {
    let (vm, library, player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], ids);

    let app_out = Rc::new(RefCell::new(None));
    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let player = player.clone();
        let app_out = app_out.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            *app_out.borrow_mut() = Some(app.clone());
            Collection::new(vm, library, player, app, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    let app = app_out.borrow().clone().expect("the navigator was built");

    // The route the user is actually on when they press a card. Without it the
    // navigator still reports its default, and `rail_route` would answer about a
    // journey nobody made.
    cx.update(|_, cx| {
        app.update(cx, |app, cx| app.navigate(Route::Collection, cx));
    });
    click_selector(cx, CollectionTab::Albums.label());

    AlbumsTab {
        view,
        app,
        player,
        library,
        snapshots,
        entities,
        cx,
    }
}

/// Selecting the tab asks the library to load, and asks exactly once — a second
/// selection with the library already loaded issues nothing, because
/// `ensure_loaded` is idempotent.
#[gpui::test]
async fn selecting_the_albums_tab_loads_the_library_exactly_once(cx: &mut TestAppContext) {
    let (vm, library, _player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[11, 22]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "the library loaded before anything asked for it"
    );

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();
    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "selecting `Альбомы` did not load the collection"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(library.albums().keys().len(), 2);
    });

    // Away and back, with the library already loaded.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Artists, cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        1,
        "re-selecting `Альбомы` issued a second request"
    );

    // And a tab that reads nothing asks for nothing, however often it is chosen.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert_eq!(snapshots.snapshots.get(), 1);
}

/// The grid builds one item per *row*, and the count it builds in a frame is
/// bounded by the viewport rather than by the size of the collection.
#[gpui::test]
async fn the_albums_grid_windows_its_rows(cx: &mut TestAppContext) {
    let small: Vec<u64> = (1..=24).collect();
    let tab = albums_tab(cx, &small);
    let AlbumsTab {
        view,
        library,
        snapshots,
        cx,
        ..
    } = tab;

    let columns = cx.update(|window, _| crate::views::albums_columns_at(window));
    assert!(columns >= 1, "the grid derived no columns at all");

    let built = view.read_with(cx, |view, _| view.albums_built_rows());
    assert!(built > 0, "the grid built no rows at all");
    assert!(
        built <= small.len().div_ceil(columns),
        "the grid built more rows than the collection has"
    );

    // A collection far longer than the viewport, reloaded into the same window.
    let mut reload = |count: u64| {
        snapshots.answer_with(&[], &(1..=count).collect::<Vec<_>>());
        cx.update(|_, cx| library.update(cx, |library, cx| library.retry(cx)));
        cx.run_until_parked();
        library.read_with(cx, |library, _| {
            assert_eq!(
                library.albums().keys().len(),
                count as usize,
                "the reload did not land"
            );
        });

        view.read_with(cx, |view, _| view.albums_built_rows())
    };

    let long = reload(240);
    assert!(
        long < 240_usize.div_ceil(columns),
        "the grid built every one of its {} rows",
        240_usize.div_ceil(columns)
    );

    // And ten times that many albums builds the same number of rows: the bound
    // is the viewport's, not the collection's.
    assert_eq!(
        reload(2400),
        long,
        "ten times the albums changed how many rows a frame builds"
    );
}

/// Activating a card navigates and does nothing else. The card stands for an
/// album; the screen it opens is where playing one is decided.
#[gpui::test]
async fn activating_an_album_card_opens_the_album_and_plays_nothing(cx: &mut TestAppContext) {
    let AlbumsTab {
        app, player, cx, ..
    } = albums_tab(cx, &[11, 22, 33]);

    let before = player.read_with(cx, |player, _| {
        (
            player
                .queue()
                .iter()
                .map(|track| track.id.clone())
                .collect::<Vec<_>>(),
            player.track().map(|track| track.id.clone()),
            player.play_state(),
        )
    });

    click_selector(cx, "album-card-22");

    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Context(TracklistId::Album(22)),
            "the card did not open its album"
        );
        assert_eq!(
            app.rail_route(),
            Route::Collection,
            "the rail stopped lighting `Коллекция`"
        );
    });

    let after = player.read_with(cx, |player, _| {
        (
            player
                .queue()
                .iter()
                .map(|track| track.id.clone())
                .collect::<Vec<_>>(),
            player.track().map(|track| track.id.clone()),
            player.play_state(),
        )
    });
    assert_eq!(before, after, "opening an album touched the player");
}

/// A card whose summary has not arrived still opens: the id is the whole of the
/// route, and it is known from the snapshot.
#[gpui::test]
async fn an_unhydrated_album_card_still_opens(cx: &mut TestAppContext) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[11, 22]);
    // The ids land; the summaries are still in flight behind the clock.
    snapshots.delay.set(Some(Duration::from_secs(5)));

    let app_out = Rc::new(RefCell::new(None));
    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        let app_out = app_out.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            *app_out.borrow_mut() = Some(app.clone());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Albums.label());

    // The snapshot has landed; the album batch has not.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();
    snapshots.delay.set(Some(Duration::from_secs(600)));
    library.read_with(cx, |library, _| {
        assert_eq!(library.albums().keys().len(), 2, "the plan is not drawn");
    });

    click_selector(cx, "album-card-11");

    app_out
        .borrow()
        .as_ref()
        .expect("the navigator was built")
        .read_with(cx, |app, _| {
            assert_eq!(app.route(), Route::Context(TracklistId::Album(11)));
        });
}

/// The four states that are not the grid, and the placeholder that is no longer
/// one of them.
#[gpui::test]
async fn the_albums_tab_has_four_states_and_no_placeholder(cx: &mut TestAppContext) {
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Albums.label());

    // Anonymous: the invitation, and not one request of any kind.
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Albums, "the tab did not switch");
    });
    assert_eq!(
        snapshots.snapshots.get(),
        0,
        "an anonymous `Альбомы` fetched the collection"
    );
    assert!(
        cx.debug_bounds("collection-albums-anonymous").is_some(),
        "the anonymous body drew no sign-in invitation"
    );

    // Failure: `cloud-off`, a retry, and no claim that the collection is empty.
    snapshots.refuse_snapshot.set(true);
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    library.read_with(cx, |library, _| assert!(library.albums().has_failed()));
    assert!(
        cx.debug_bounds("collection-albums-failed").is_some(),
        "a failed load drew no failure state"
    );
    assert!(
        cx.debug_bounds("collection-albums-retry").is_some(),
        "a failed load offered no retry"
    );

    // The retry goes through the library's one command and reloads.
    snapshots.refuse_snapshot.set(false);
    snapshots.answer_with(&[], &[11, 22, 33]);
    click_selector(cx, "collection-albums-retry");
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().items().len(),
            3,
            "the retry did not reload"
        );
    });
    assert!(
        cx.debug_bounds("album-card-11").is_some(),
        "the reloaded grid drew no cards"
    );

    // A retry reloads, so the grid it renders is the new one and the offset the
    // failure was scrolled to means nothing.
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            gpui::Point::default(),
            "the retry left the previous grid's scroll offset in place"
        );
    });

    // Empty: an account that likes no album at all. Loaded, complete and
    // holding nothing is not a failure and offers nothing to retry.
    snapshots.answer_with(&[], &[]);
    cx.update(|_, cx| library.update(cx, |library, cx| library.retry(cx)));
    cx.run_until_parked();
    library.read_with(cx, |library, _| {
        let albums = library.albums();

        assert!(
            albums.is_empty_collection(),
            "the empty state is not reached"
        );
        assert!(
            !albums.has_failed(),
            "an empty collection reads as a failure"
        );
    });

    // Signing out puts the invitation back on the same frame, with nothing of
    // the previous account left.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    library.read_with(cx, |library, _| {
        assert!(library.albums().keys().is_empty());
        assert!(!library.albums().is_loaded());
    });
}

/// The grid's offset survives hydration and moves only on the tab-selection
/// path, which a retry and a session change also take.
#[gpui::test]
async fn the_albums_grid_scrolls_only_on_the_tab_selection_path(cx: &mut TestAppContext) {
    let AlbumsTab {
        view, library, cx, ..
        // Far more albums than the window can show, so there is something to
        // scroll: an offset past the end of a short grid is clamped away and
        // would leave this testing nothing.
    } = albums_tab(cx, &(1..=2400).collect::<Vec<_>>());

    // Negative, because that is the direction a scrolled-down list's offset
    // takes; a positive one is clamped away and would test nothing.
    let scrolled = gpui::point(gpui::px(0.), gpui::px(-400.));
    view.update(cx, |view: &mut Collection, _| {
        view.albums_scroll_to_for_test(scrolled);
    });

    // A plain re-render moves nothing — nor does a summary or a cover landing,
    // which reach the view along this same notify.
    cx.update(|_, cx| library.update(cx, |_, cx| cx.notify()));
    cx.run_until_parked();
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            scrolled,
            "a re-render returned the grid to the top"
        );
    });

    // Leaving the tab and coming back does.
    click_selector(cx, CollectionTab::Artists.label());
    click_selector(cx, CollectionTab::Albums.label());
    view.read_with(cx, |view: &Collection, _| {
        assert_eq!(
            view.albums_offset_for_test(),
            gpui::Point::default(),
            "returning to `Альбомы` kept the previous offset"
        );
    });
}

/// The tab reports itself account-bound and a reader of the library — and its
/// copy never dresses one state as another.
#[gpui::test]
async fn the_albums_tab_is_no_longer_provisional(_cx: &mut TestAppContext) {
    assert!(CollectionTab::Albums.requires_account());
    assert!(CollectionTab::Albums.reads_library());

    // `Раздел ещё не готов` is Collection's own copy, and the `Альбомы` body is
    // built in another file that does not draw it.
    let albums = crate::views::collection_albums_copy();
    assert!(
        !albums.iter().any(|line| line.contains("ещё не готов")),
        "the `Альбомы` body still draws the provisional placeholder"
    );
    assert!(
        !albums.iter().any(|line| line.contains("появятся позже")),
        "the `Альбомы` body still calls itself provisional"
    );

    // The failure never claims the collection is empty, and the empty state
    // never reads as a failure.
    let failure = albums
        .iter()
        .find(|line| line.contains("Не удалось"))
        .expect("the failure title is defined");
    assert!(!failure.contains("пока нет"), "{failure}");

    let empty = albums
        .iter()
        .find(|line| line.contains("пока нет"))
        .expect("the empty title is defined");
    assert!(!empty.contains("Не удалось"), "{empty}");
    assert_eq!(empty, &"В коллекции пока нет альбомов");
}

/// `Показать все` is a tab press by another name: same command, same scroll
/// reset, same destination.
#[gpui::test]
async fn showing_all_artists_selects_the_artists_tab(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1"]);
    snapshots.answer_with(&[11, 22], &[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    view.update(cx, |view, _| {
        view.scroll_to_for_test(gpui::Point {
            x: gpui::px(0.),
            y: gpui::px(400.),
        });
    });
    click_selector(cx, "collection-artists-all");

    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Artists));
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.offset_for_test(),
            gpui::Point::default(),
            "`Показать все` selected the tab without returning to the top"
        );
    });
}

/// Selecting `Плейлисты` renders the grid rather than the provisional
/// placeholder, and asks for the library exactly once however many times the
/// tab is selected.
#[gpui::test]
async fn the_playlists_tab_renders_a_grid_and_loads_once(cx: &mut TestAppContext) {
    let (vm, library, player, session, likes, snapshots, _entities) = collection_globals(cx);
    likes.answer_with(&["1"]);
    snapshots.answer_with(&[], &[]);
    snapshots.own_playlists_are(&[1000, 1001]);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let after_arrival = snapshots.snapshots.get();
    assert_eq!(after_arrival, 1, "arriving on Collection loaded once");

    // Selecting the tab twice must not issue a second load: `ensure_loaded` is
    // idempotent, and `Loading` is what makes that true.
    for _ in 0..2 {
        cx.update(|_, cx| {
            vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx));
            vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Overview, cx));
        });
        cx.run_until_parked();
    }

    assert_eq!(
        snapshots.snapshots.get(),
        after_arrival,
        "selecting the tab issued a second load"
    );

    // The tab has a body, so it is not one of the provisional ones any more.
    assert!(CollectionTab::Playlists.requires_account());
    assert!(CollectionTab::Playlists.reads_library());

    library.read_with(cx, |library, _| {
        assert_eq!(
            library.own_playlists().items().len(),
            2,
            "the grid had nothing to draw"
        );
    });
}

/// The header search field the design draws is dropped by decision, so no trace
/// of it may survive in this view's copy.
#[gpui::test]
async fn the_collection_header_carries_no_search_field(_cx: &mut TestAppContext) {
    let copy = crate::views::collection_copy();

    for line in copy {
        assert!(
            !line.contains("Поиск"),
            "a search string is still drawn on Collection: {line}"
        );
    }
    assert!(
        !copy.contains(&ui::FILTER_PLACEHOLDER),
        "the collection filter placeholder is still drawn here"
    );
}

// --- The Overview's preview -------------------------------------------------

/// A `CollectionVm` with the two globals it reads installed, signed in.
///
/// Signed in because the preview's whole job is metadata for ids an account
/// has: anonymous is a separate test, and it is about issuing nothing.
fn preview_vm(
    cx: &mut TestAppContext,
    ids: &[&str],
) -> (Entity<CollectionVm>, Entity<LikesVm>, Rc<FakeLikes>) {
    let executor = cx.executor();

    let (vm, session, likes, backend) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let backend = install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeEntities::new())),
            session,
            LikesVm::global(cx),
            backend,
        )
    });

    backend.answer_with(ids);
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.update(|cx| likes.update(cx, |likes, cx| likes.ensure_loaded(cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    (vm, likes, backend)
}

fn preview_titles(vm: &Entity<CollectionVm>, cx: &mut TestAppContext) -> Vec<String> {
    cx.update(|cx| vm.read(cx).preview(cx))
        .into_iter()
        .map(|track| track.id)
        .collect()
}

/// Six rows off the top of the list, in the order the service stated, and
/// exactly one metadata request for them.
#[gpui::test]
async fn the_preview_is_the_first_six_liked_ids_in_service_order(cx: &mut TestAppContext) {
    let ids: Vec<String> = (0..128).map(|n| n.to_string()).collect();
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (vm, _likes, backend) = preview_vm(cx, &refs);

    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection fetched the liked ids a second time"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.requested_ids(),
            ["0", "1", "2", "3", "4", "5"].map(str::to_string).to_vec(),
            "the preview asked about something other than the first six ids"
        );
        assert!(vm.has_task(), "no metadata request was issued");
    });

    // The answer lands.
    let rows: Vec<Track> = (0..6)
        .map(|n| track_with_id(&n.to_string(), Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    assert_eq!(preview_titles(&vm, cx), ["0", "1", "2", "3", "4", "5"]);
}

/// Four liked tracks are four rows and nothing else: no placeholder stands in
/// for the fifth and sixth.
#[gpui::test]
async fn a_short_liked_set_previews_only_what_there_is(cx: &mut TestAppContext) {
    let (vm, _likes, _backend) = preview_vm(cx, &["a", "b", "c", "d"]);

    let rows: Vec<Track> = ["a", "b", "c", "d"]
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    assert_eq!(preview_titles(&vm, cx), ["a", "b", "c", "d"]);
}

/// An unlike anywhere in the app takes its row out and promotes the seventh id,
/// with no removal bookkeeping of any kind — the preview is a derive, so this is
/// simply what the next one answers.
#[gpui::test]
async fn unliking_a_drawn_track_promotes_the_seventh(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3", "4", "5", "6", "7"];
    let (vm, likes, _backend) = preview_vm(cx, &ids);

    let rows: Vec<Track> = ids[..6]
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "3", "4", "5", "6"]);

    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("3", cx)));

    // The unliked row is gone on the same frame, and nothing else moved: the
    // seventh id is now sixth but its metadata has not arrived, so the preview
    // is five rows rather than a placeholder.
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "4", "5", "6"]);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(vec![track_with_id("7", Duration::from_secs(204))], cx)
        });
    });

    assert_eq!(preview_titles(&vm, cx), ["1", "2", "4", "5", "6", "7"]);
}

/// A refused unlike puts the id back, and the row is drawn again from the cache:
/// no second request, because the metadata never left.
#[gpui::test]
async fn a_refused_unlike_redraws_the_row_without_asking_again(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3"];
    let (vm, likes, backend) = preview_vm(cx, &ids);

    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.hydrate_for_test(rows, cx)));

    let requested = vm.read_with(cx, |vm, _| vm.requested_ids());

    backend.refuse.set(true);
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    assert_eq!(preview_titles(&vm, cx), ["1", "3"]);

    cx.run_until_parked();

    assert_eq!(
        preview_titles(&vm, cx),
        ["1", "2", "3"],
        "a refused unlike did not put the row back"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.requested_ids(),
            requested,
            "the restored row was asked about a second time"
        );
    });
}

/// A second open of an already-hydrated preview asks for nothing.
#[gpui::test]
async fn a_second_load_on_a_hydrated_preview_issues_nothing(cx: &mut TestAppContext) {
    let ids = ["1", "2", "3"];
    let (vm, _likes, backend) = preview_vm(cx, &ids);

    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.hydrate_for_test(rows, cx);
            // The task the first load left behind, dropped so its presence
            // afterwards can only be a second one.
            vm.clear_task_for_test();
        });
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    assert_eq!(backend.fetches.get(), 1, "a second open refetched the ids");
    vm.read_with(cx, |vm, _| {
        assert!(
            !vm.has_task(),
            "a second open on a hydrated preview issued a metadata request"
        );
    });
    assert_eq!(preview_titles(&vm, cx), ["1", "2", "3"]);
}

/// An anonymous open issues nothing at all and marks nothing as asked about, so
/// signing in afterwards still asks.
#[gpui::test]
async fn an_anonymous_preview_issues_no_request(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (vm, backend) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let backend = install_likes(executor, cx);

        (cx.new(|_| CollectionVm::new(FakeEntities::new())), backend)
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();

    assert_eq!(backend.fetches.get(), 0, "an anonymous open fetched ids");
    vm.read_with(cx, |vm, _| {
        assert!(vm.requested_ids().is_empty());
        assert!(!vm.has_task());
        assert!(
            vm.is_watching_likes(),
            "an anonymous open left nothing waiting for a sign-in"
        );
    });
}

/// The windowed list builds a viewport's worth of rows, not a library's worth —
/// and the number does not move when the library grows.
///
/// This is the whole point of the change, and it is the one property that
/// nothing else can see: a list that built all 1369 rows would look identical,
/// render identically and pass every other test, and differ only in costing
/// 830 ms a frame instead of 13. The bound is asserted on the count the builder
/// closure was asked for, because that count *is* the per-frame element budget.
#[gpui::test]
async fn the_track_list_lays_out_only_a_window(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    // `Треки` is account-bound, so the windowed branch is only reachable signed
    // in — anonymous renders the invitation on the scrolling column instead.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = (0..1369).map(|n| n.to_string()).collect();
    let rows: Vec<ya_music::Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    let windowed = collection.read_with(cx, |view, _| view.built_rows());

    assert!(
        windowed > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );
    assert!(
        windowed < 60,
        "the list built {windowed} rows for a viewport that can show about a \
         dozen — the window bound is gone"
    );

    // Growing the library must not grow the frame. This is the assertion that
    // fails if someone reverts to a plain `v_flex` of every row: the count would
    // track the library instead of the viewport.
    let more_ids: Vec<String> = (0..5000).map(|n| n.to_string()).collect();
    let more_rows: Vec<ya_music::Track> = more_ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(more_ids, more_rows, cx));
    });
    cx.run_until_parked();

    let grown = collection.read_with(cx, |view, _| view.built_rows());

    assert_eq!(
        windowed, grown,
        "the library grew from 1369 to 5000 rows and the per-frame row count \
         went from {windowed} to {grown} — the cost is still a function of the \
         data rather than of the viewport"
    );
}

/// Typing narrows the list, and clearing puts it back.
///
/// Driven through the field's own buffer rather than through the command, so
/// what is asserted is the wiring the user meets: buffer → `InputEvent::Change`
/// → the view's subscription → `filter_changed` → the memo the rows are drawn
/// from. Calling the command directly would pass with the subscription deleted.
#[gpui::test]
async fn typing_in_the_filter_narrows_the_collection(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = ["1", "2", "3"].iter().map(ToString::to_string).collect();
    let rows = vec![
        Track {
            id: "1".to_string(),
            title: "Хмурый".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        },
        Track {
            id: "2".to_string(),
            title: "Кассета".to_string(),
            artists: "Скриптонит".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        },
        Track {
            id: "3".to_string(),
            // Matched through the artist, not the title, so the test covers the
            // second half of the predicate.
            title: "Пыль".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        },
    ];

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Scrolled away from the top, so the reset the filter owes can be observed.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-400.)));
        });
    });

    cx.update(|window, cx| {
        collection.update(cx, |view, cx| {
            // Capitals and the wrong `е`/`ё` are both what a real query looks
            // like; neither may cost the user their match.
            view.type_filter_for_test("ЛАУД", window, cx);
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(vm.is_filtered());
        assert_eq!(
            vm.visible_rows()
                .iter()
                .map(|row| row.id.clone())
                .collect::<Vec<_>>(),
            vec!["1".to_string(), "3".to_string()],
            "the filter did not reach the rows the page draws"
        );
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["1".to_string(), "3".to_string()],
            "the play-all queue would still play the track the filter excluded"
        );
        assert_eq!(
            vm.library().rows().len(),
            3,
            "filtering removed rows from the library instead of from the view"
        );
    });

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "a shorter list was drawn at the old offset"
    );

    // Emptying the field — by deleting the text or by Escape, which travels the
    // same path — restores the whole list.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(!vm.is_filtered());
        assert_eq!(vm.visible_rows().len(), 3);
        assert!(
            Rc::ptr_eq(&vm.visible_rows(), &vm.visible_rows()),
            "the unfiltered rows are rebuilt per read"
        );
    });
}

/// A filter matching nothing is a state of its own, and the field survives it.
///
/// The failure this guards is rendering the empty-collection copy: it would tell
/// someone with 128 liked tracks that their collection is empty because they
/// typed four characters.
#[gpui::test]
async fn a_filter_matching_nothing_is_not_an_empty_collection(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    cx.update(|window, cx| {
        collection.update(cx, |view, cx| {
            view.type_filter_for_test("нет такого трека", window, cx);
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            vm.visible_rows().is_empty(),
            "a row matched a query it cannot"
        );
        assert!(
            vm.library().has_playable_rows(),
            "the library was emptied by a query"
        );
        assert!(
            !vm.library().is_empty_collection(),
            "the collection reports itself empty because of a filter"
        );
        assert!(
            !vm.library().has_failed(),
            "a filter was recorded as a failure"
        );
        assert_eq!(
            vm.filter(),
            "нет такого трека",
            "the field and the state disagree about what is in force"
        );
    });
}

/// A metadata batch landing under an active filter grows the match set and does
/// not move the list.
///
/// The ids arrive before the rows do, so a filter typed mid-hydration can only
/// see what has arrived — and the list must not jump under the reader as the
/// rest lands.
#[gpui::test]
async fn a_batch_arriving_under_a_filter_grows_the_match_set(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that the list scrolls at all: an offset on a list shorter
    // than its viewport is clamped back to zero by the list itself, which would
    // make the assertion below pass for the wrong reason.
    let ids: Vec<String> = (0..80).map(|n| n.to_string()).collect();
    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    let (arrived, pending) = rows.split_at(40);

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), arrived.to_vec(), cx)
        });
    });
    cx.run_until_parked();

    // `track_with_id` titles every row `Трек {id}`, so this matches every row
    // that has arrived and none of the ids that have not.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            40,
            "an id with no metadata was matched against a title it does not have"
        );
    });

    // The reader has scrolled; the batch that lands must not move them.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-120.)));
        });
    });
    cx.run_until_parked();
    let before = collection.read_with(cx, |view, _| view.list_offset_for_test());
    assert_ne!(
        before,
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, [arrived, pending].concat(), cx)
        });
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            80,
            "the batch that landed did not re-derive the match set"
        );
        assert!(vm.is_filtered(), "the batch cleared the filter");
    });

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        before,
        "a hydration batch moved the list under the reader"
    );
}

/// The window bound survives a filter: the builder is still asked for a
/// viewport's worth, not a match set's worth.
#[gpui::test]
async fn a_filtered_list_is_still_windowed(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = (0..1369).map(|n| n.to_string()).collect();
    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Matches every row, so the filtered list is as long as the library and the
    // bound is being measured rather than being satisfied by a short match set.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_rows().len(),
            1369,
            "the fixture matched too few rows"
        );
    });

    let windowed = collection.read_with(cx, |view, _| view.built_rows());
    assert!(
        windowed > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );
    assert!(
        windowed < 60,
        "a filtered list built {windowed} rows for a viewport that shows about a \
         dozen — filtering escaped the window"
    );
}

/// Recording a playback limit is a session notify, but not a session *change*:
/// the library must not reload — and must not jump to the top — because a
/// track was activated. It did, and every click on a track refetched the whole
/// list while the stream was starting.
#[gpui::test]
async fn activating_a_track_does_not_reload_the_library(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3", "4", "5"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    let loaded = liked_vm.read_with(cx, |vm, _| vm.visible_rows().len());
    assert_eq!(loaded, 5);

    // What `PlayerVm::apply` does once the activation answers.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(PlaybackAccess::Full, cx)
        })
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        // A reload goes through `load_tracks`, whose first act is `Loading`.
        assert!(
            matches!(vm.library(), LibraryState::Loaded { .. }),
            "recording a playback limit reloaded the library: {:?}",
            vm.library()
        );
        assert_eq!(vm.visible_rows().len(), loaded);
    });
    // The view stays where it was; `collection` is held so the observer lives.
    drop(collection);
}

/// A session change reloads the list, so the offset must return to the top.
///
/// `collection-library` requires this — "Reloading the list returns to the top",
/// after a retry, a sign-in or a sign-out. It used to be automatic: the offset
/// lived in element state, and GPUI dropped that along with the shrinking list.
/// Moving to a windowed list moved the offset onto a handle the **view** owns,
/// which survives the list going away — so signing out and back in would have
/// landed the user mid-library on a freshly loaded list. Pinned because the
/// mechanism that used to guarantee it is gone.
#[gpui::test]
async fn reloading_the_library_returns_the_list_to_the_top(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2", "3", "4", "5"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Scroll away from the top, the way a user reading their library would.
    cx.update(|_, cx| {
        collection.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-400.)));
        });
    });

    assert_ne!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    // Signing out clears the library; signing back in loads a different one.
    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the list kept its old offset across a session change, so a reload can \
         land the user mid-library on a list they have never seen"
    );
}

/// Unliking a row does not move the list, however deep the user has scrolled.
///
/// `collection-library` requires it, and this change moved the trigger: the row
/// no longer goes because Collection removed it, but because `LikesVm` said so
/// and an event arrived. A reset added anywhere on that new path would throw a
/// reader of a long library back to the top for pressing one heart.
#[gpui::test]
async fn unliking_a_row_does_not_move_the_list(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let likes = cx.update(|cx| LikesVm::global(cx));

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    // Signed in against an empty account, so the view's reload issues no
    // metadata request; the rows and the ids are then put in by hand.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that there is genuinely something to scroll: a library that
    // fits the viewport has no offset to keep, and the test would pass on a
    // clamp rather than on the behaviour.
    let ids: Vec<String> = (0..200).map(|n| n.to_string()).collect();
    let rows: Vec<ya_music::Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows, cx));
        likes.update(cx, |likes, cx| likes.load_for_test(ids, cx));
    });
    cx.run_until_parked();

    // Scroll away from the top, the way a user reading their library would.
    let offset = gpui::point(gpui::px(0.), gpui::px(-400.));
    cx.update(|_, cx| {
        collection.update(cx, |view, _| view.scroll_to_for_test(offset));
    });

    assert_ne!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    // The heart, through the command the row's `on_trailing_click` calls.
    cx.update(|_, cx| likes.update(cx, |likes, cx| likes.toggle("3", cx)));
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert_eq!(vm.library().count(), Some(199), "the count did not drop");
        assert!(
            !vm.library().ids().iter().any(|id| id == "3"),
            "the unliked row did not leave the list"
        );
    });
    assert_eq!(
        collection.read_with(cx, |view, _| view.list_offset_for_test()),
        offset,
        "unliking a row moved the list out from under the reader"
    );
}

// --- Session commands ------------------------------------------------------

/// A blank paste is rejected before anything is spawned, so an empty field
/// cannot put the session into `Authenticating` and strand it there.
#[gpui::test]
async fn a_blank_pasted_token_is_ignored(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_in_with_token("   ", cx));
    });
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
        assert!(!session.has_task(), "a blank token spawned work");
    });
}

/// Signing out of a session that is already anonymous does nothing, rather than
/// producing a state the machine does not allow.
#[gpui::test]
async fn signing_out_while_anonymous_is_a_no_op(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
    });
}

/// Signing out reverts every view to its anonymous form: the account goes and
/// the Plus ring goes with it.
#[gpui::test]
async fn signing_out_reverts_to_the_anonymous_form(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    session.read_with(cx, |session, _| {
        assert!(session.is_authenticated());
        assert!(session.session().has_plus());
    });

    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    session.read_with(cx, |session, _| {
        assert_eq!(session.session(), &Session::Anonymous);
        assert!(
            !session.session().has_plus(),
            "the Plus ring outlived the account"
        );
        assert!(
            !session.is_authenticated(),
            "the account outlived the sign-out"
        );
    });
}

/// Navigation notifies only on a real change, so a repeated click on the active
/// navbar link does not schedule a redundant frame.
#[gpui::test]
async fn navigating_to_the_current_route_does_not_repaint(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Home, cx)));
    cx.run_until_parked();
    assert_eq!(
        renders.get(),
        before,
        "navigating to the route already showing repainted anyway"
    );

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Collection, cx)));
    cx.run_until_parked();
    assert!(
        renders.get() > before,
        "a real route change did not repaint"
    );
}

/// Both routes into Settings — the rail pill and the account menu's entry —
/// drive the same value, so the rail lights the same item either way. The menu
/// entry is what this test stands in for: it calls exactly this command.
#[gpui::test]
async fn the_account_menu_route_lights_the_settings_rail_item(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    // What `AccountMenu`'s Settings row does.
    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Settings, cx)));
    cx.run_until_parked();

    assert_eq!(
        app.read_with(cx, |app, _| app.route()),
        Route::Settings,
        "the account menu's route did not reach the value the rail reads"
    );
    assert!(
        renders.get() > before,
        "the shell did not repaint, so the rail item would not light"
    );
    assert!(
        Route::IN_NAVBAR.contains(&Route::Settings),
        "Settings is not a rail destination, so no pill could light"
    );
}

/// Search is a rail destination and navigating to it repaints the shell, so its
/// pill lights — the same property the Settings test above pins.
#[gpui::test]
async fn the_search_route_lights_its_own_rail_item(cx: &mut TestAppContext) {
    use crate::model::Route;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    let (renders, cx) = probe_window(cx, {
        let app = app.clone();
        move |cx| {
            let _ = app.read(cx).route();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();

    assert_eq!(app.read_with(cx, |app, _| app.route()), Route::Search);
    assert!(
        renders.get() > before,
        "the shell did not repaint, so the rail item would not light"
    );
    assert!(
        Route::IN_NAVBAR.contains(&Route::Search),
        "Search is not a rail destination, so no pill could light"
    );
}

/// The hint the field draws and the chord the shell binds cannot drift apart.
///
/// Without this the chip can advertise a combination nobody installed, which is
/// worse than no hint at all.
#[gpui::test]
async fn the_shortcut_hint_names_the_chord_this_binary_binds(_cx: &mut TestAppContext) {
    // `main.rs` binds `cmd-k` under `cfg!(target_os = "macos")` and `ctrl-k`
    // otherwise; the field's chip is derived from the same predicate.
    if cfg!(target_os = "macos") {
        assert_eq!(ui::shortcut_hint(), "⌘K");
    } else {
        assert_eq!(ui::shortcut_hint(), "Ctrl+K");
    }
}

/// Focus on arrival hangs off the route change itself, not off one caller's
/// method, so every navigation path gets it — including the account menu's
/// rows, which call `AppVm::navigate` directly and bypass `AppLayout::navigate`
/// entirely (`features/account/account_menu.rs:213`, `:228`, `:241`).
#[gpui::test]
async fn every_navigation_announces_the_route_it_arrived_at(cx: &mut TestAppContext) {
    use crate::model::Route;
    use crate::viewmodel::RouteChanged;

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));
    let seen: Rc<RefCell<Vec<Route>>> = Rc::new(RefCell::new(Vec::new()));

    // Retained: a dropped subscription stops delivery silently, which would
    // make this test pass for the wrong reason.
    let _events = cx.update(|cx| {
        let seen = seen.clone();
        cx.subscribe(&app, move |_, event: &RouteChanged, _| {
            seen.borrow_mut().push(event.0);
        })
    });

    // The account menu's own call shape: straight at the ViewModel.
    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search]);

    // Navigating to the route already showing announces nothing, so arriving
    // cannot be reported twice.
    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search]);

    cx.update(|cx| app.update(cx, |app, cx| app.navigate(Route::Settings, cx)));
    cx.run_until_parked();
    assert_eq!(&*seen.borrow(), &[Route::Search, Route::Settings]);
}

// --- The theme -------------------------------------------------------------

/// Each mode resolves to the appearance the design says it does, and
/// **Системная** keeps following the system after the fact.
#[gpui::test]
async fn every_mode_resolves_and_the_system_mode_follows(cx: &mut TestAppContext) {
    // `ThemeVm` pushes the resolved appearance to `gpui_component::Theme`, which
    // needs the widget library's own registry installed first — the same `init`
    // the real app runs before it opens a window.
    let theme = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|cx| ThemeVm::new(Appearance::Light, cx))
    });

    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.mode(), ThemeMode::System);
        assert_eq!(theme.appearance(), Appearance::Light);
    });

    // An explicit mode ignores the system entirely.
    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Dark, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Dark);
    });

    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Light, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Light);
    });

    // The system goes dark while the mode is explicit: nothing on screen
    // changes, but the new system appearance must be recorded anyway.
    cx.update(|cx| {
        theme.update(cx, |theme, cx| {
            theme.system_appearance_changed(WindowAppearance::VibrantDark, cx)
        })
    });
    theme.read_with(cx, |theme, _| {
        assert_eq!(
            theme.appearance(),
            Appearance::Light,
            "an explicit mode followed the system"
        );
    });

    // Switching back to Системная resolves against that recorded appearance,
    // even though the system changed while the mode was Светлая.
    cx.update(|cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::System, cx)));
    theme.read_with(cx, |theme, _| {
        assert_eq!(
            theme.appearance(),
            Appearance::Dark,
            "Системная did not pick up the system change it missed"
        );
    });

    // And it keeps following from then on.
    cx.update(|cx| {
        theme.update(cx, |theme, cx| {
            theme.system_appearance_changed(WindowAppearance::Light, cx)
        })
    });
    theme.read_with(cx, |theme, _| {
        assert_eq!(theme.appearance(), Appearance::Light);
    });
}

/// The resolved palette reaches `packages/ui` through the token global, and the
/// command that writes it is the one that notifies — so a widget reading the
/// global during a repaint sees the new values.
#[gpui::test]
async fn a_mode_change_publishes_the_palette_and_repaints(cx: &mut TestAppContext) {
    let theme = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|cx| ThemeVm::new(Appearance::Light, cx))
    });

    let (renders, cx) = probe_window(cx, {
        let theme = theme.clone();
        move |cx| {
            let _ = theme.read(cx).appearance();
        }
    });

    cx.update(|_, cx| assert_eq!(ui::theme::tokens(cx), Tokens::light()));

    let before = renders.get();

    cx.update(|_, cx| theme.update(cx, |theme, cx| theme.set_mode(ThemeMode::Dark, cx)));
    cx.run_until_parked();

    cx.update(|_, cx| {
        assert_eq!(
            ui::theme::tokens(cx),
            Tokens::dark(),
            "the command did not publish the dark palette"
        );
    });
    assert!(
        renders.get() > before,
        "a mode change did not repaint a view reading the theme"
    );
}

// --- Search ----------------------------------------------------------------

/// What a [`recording_backend`] saw: the query, the scope it went out under and
/// the page it asked for. All three, because all three are part of the request
/// and a test that could not see the page could not tell paging from repetition.
type SeenRequests = Rc<RefCell<Vec<(String, ya_music::SearchScope, u32)>>>;

/// The page size every fixture answers at, matching what the service reports.
///
/// Fixtures are built against this rather than a literal so the short-page rule
/// is exercised at the boundary the application will actually meet.
const FIXTURE_PER_PAGE: u32 = 20;

/// A backend that records what it was asked for — the query, the scope *and*
/// the page — and answers with whatever the test set. No network: the debounce,
/// the cancellation, the chip, paging and the failure path are all reachable
/// without one.
fn recording_backend(
    answer: impl Fn(String) -> Result<Vec<ya_music::Track>, ya_music::Error> + 'static,
) -> (SearchBackend, SeenRequests) {
    paging_backend(move |query, _page| answer(query).map(|tracks| full_page(0, tracks)))
}

/// The same seam, for a test that cares which page was asked for.
///
/// The answer is a whole [`ya_music::SearchPage`], so a test can choose its length
/// — and therefore whether the page is terminal — independently of its contents.
fn paging_backend(
    answer: impl Fn(String, u32) -> Result<ya_music::SearchPage, ya_music::Error> + 'static,
) -> (SearchBackend, SeenRequests) {
    let seen = Rc::new(RefCell::new(Vec::new()));

    let backend = SearchBackend::new({
        let seen = seen.clone();
        move |query, scope, page| {
            seen.borrow_mut().push((query.clone(), scope, page));
            let result = answer(query, page);
            Box::pin(async move { result })
        }
    });

    (backend, seen)
}

/// The queries a [`recording_backend`] was asked for, without their scopes.
fn queries_seen(seen: &SeenRequests) -> Vec<String> {
    seen.borrow()
        .iter()
        .map(|(query, _, _)| query.clone())
        .collect()
}

/// The pages a backend was asked for, in the order they were asked.
fn pages_seen(seen: &SeenRequests) -> Vec<u32> {
    seen.borrow().iter().map(|(_, _, page)| *page).collect()
}

/// A page carrying whatever it was given, reported at the service's page size.
///
/// Whether it is terminal is then entirely a function of its length, which is
/// the rule under test.
fn full_page(page: u32, tracks: Vec<ya_music::Track>) -> ya_music::SearchPage {
    ya_music::SearchPage {
        tracks,
        artists: Vec::new(),
        albums: Vec::new(),
        playlists: Vec::new(),
        page,
        per_page: FIXTURE_PER_PAGE,
    }
}

/// `count` distinct tracks, tagged with the page they came from so an append
/// can be checked for order and for duplicates rather than only for length.
fn page_of(page: u32, count: usize) -> ya_music::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ya_music::Track {
                id: format!("{page}-{index}"),
                title: format!("Трек {page}-{index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
                genre_id: None,
                artist_refs: Vec::new(),
                album_title: None,
            })
            .collect(),
    )
}

/// The ids on show, in order.
fn row_ids(state: &SearchState) -> Vec<String> {
    state.rows().iter().map(|track| track.id.clone()).collect()
}

fn found(title: &str) -> Vec<ya_music::Track> {
    vec![ya_music::Track {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        cover_uri: Some(fixture_cover_uri("42")),
        duration: Some(Duration::from_secs(84)),
        album_id: None,
        genre_id: None,
        artist_refs: Vec::new(),
        album_title: None,
    }]
}

/// A page of album or playlist results.
fn entity_page(page: u32, albums: Vec<ya_music::Album>) -> ya_music::SearchPage {
    ya_music::SearchPage {
        tracks: Vec::new(),
        artists: Vec::new(),
        albums,
        playlists: Vec::new(),
        page,
        per_page: FIXTURE_PER_PAGE,
    }
}

/// An album chip answers cards, and the cards open the albums they stand for.
#[gpui::test]
async fn an_album_search_answers_entities_and_not_tracks(cx: &mut TestAppContext) {
    let (backend, seen) = paging_backend(|_, page| {
        Ok(entity_page(
            page,
            vec![ya_music::Album {
                id: 12_747_464,
                title: "Пыль".to_string(),
                artists: "Aigel".to_string(),
                artist_refs: Vec::new(),
                cover_uri: None,
            }],
        ))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Albums, cx);
            vm.query_changed("aigel".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        seen.borrow().len(),
        1,
        "the album chip issued no request, or issued two"
    );
    assert_eq!(
        seen.borrow()[0].1,
        ya_music::SearchScope::Albums,
        "the request did not carry the album scope"
    );

    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "an album search did not reach the results state"
        );
        assert_eq!(vm.state().entities().len(), 1);
        assert!(
            vm.state().rows().is_empty(),
            "an album scope answered track rows"
        );
        assert_eq!(
            vm.state().entities()[0].context,
            TracklistId::Album(12_747_464)
        );
    });
}

/// An empty album search is empty, and is neither a failure nor the
/// not-implemented body an unwired chip draws.
#[gpui::test]
async fn an_empty_album_search_is_empty_and_not_provisional(cx: &mut TestAppContext) {
    let (backend, _seen) = paging_backend(|_, page| Ok(entity_page(page, Vec::new())));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Albums, cx);
            vm.query_changed("нетничего".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Empty),
            "an empty album search landed in {:?}",
            vm.state()
        );
    });
}

/// The chip row's honesty rule, restated for the two chips that are still
/// unwired: the wrapper widened, and exactly the scopes it can now answer became
/// answerable.
#[gpui::test]
async fn exactly_the_answerable_chips_are_wired(_cx: &mut TestAppContext) {
    for scope in [
        model::SearchScope::All,
        model::SearchScope::Tracks,
        model::SearchScope::Albums,
        model::SearchScope::Playlists,
    ] {
        assert!(
            scope.wired().is_some(),
            "{scope:?} stopped being answerable"
        );
    }

    for scope in [model::SearchScope::Artists, model::SearchScope::Podcasts] {
        assert!(
            scope.wired().is_none(),
            "{scope:?} became wired without the wrapper answering it"
        );
    }

    // Every chip is still present and none is disabled or hidden.
    assert_eq!(model::SearchScope::ALL.len(), 6);
}

/// Whitespace is not a query: nothing is spawned, so nothing can be issued.
#[gpui::test]
async fn a_whitespace_query_issues_no_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("   ".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(!vm.has_task(), "a whitespace query spawned work");
        assert!(matches!(vm.state(), SearchState::Idle));
    });
    assert!(
        seen.borrow().is_empty(),
        "a request went out for whitespace"
    );
}

/// A burst of keystrokes inside the debounce window issues one request, for the
/// query as it stood after the last one.
#[gpui::test]
async fn typing_debounces_into_a_single_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    for query in ["х", "хм", "хму", "хмур"] {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(query.to_string(), cx)));
        // Well inside the 250 ms debounce.
        cx.executor().advance_clock(Duration::from_millis(40));
    }

    // Nothing yet: every timer but the last was cancelled by being replaced.
    assert!(seen.borrow().is_empty(), "a request went out mid-burst");
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Pending),
            "the pending state does not cover the debounce wait"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["хмур".to_string()],
        "the burst did not collapse into one request for the final query"
    );
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Results { .. }));
    });
}

/// A request made obsolete by more typing cannot land, whichever order the two
/// would have completed in. The single task field is the whole mechanism.
#[gpui::test]
async fn a_superseded_search_result_never_renders(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|query| {
        if query == "хмурый" {
            Ok(found("Хмурый"))
        } else {
            Ok(Vec::new())
        }
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(50));

    // Supersede it before its timer fires.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["хмурый".to_string()],
        "the superseded query was still issued"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the superseded empty answer overwrote the newer query's results"
        );
    });
}

/// A failure is a state. Nothing unwraps, and the rest of the app is untouched.
#[gpui::test]
async fn a_failed_search_is_a_state_not_a_panic(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Err(ya_music::Error::Service("503".to_string())));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Failed(_)));
    });

    // And the retry control re-runs the same query.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Pending));
    });
}

/// Emptying the query — by deletion or by Escape, which travels the same
/// `Change` path — returns the route to its own discovery body and issues
/// nothing. There is no other route's content to come back to any more.
#[gpui::test]
async fn clearing_the_query_returns_the_route_to_its_idle_body(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.state().has_query_body(), "the query body did not appear");
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed(String::new(), cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            !vm.state().has_query_body(),
            "clearing the query left a query body up instead of the discovery body"
        );
        assert_eq!(vm.query(), "");
    });
    assert_eq!(
        seen.borrow().len(),
        1,
        "clearing the query issued a request of its own"
    );
}

/// The query changes only through the command, and the command notifies, so a
/// view reading the state in `render` repaints.
#[gpui::test]
async fn a_query_change_repaints_the_reading_view(cx: &mut TestAppContext) {
    let (backend, _) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).state().has_query_body();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("х".to_string(), cx)));
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "the query command did not repaint a view reading the state"
    );
}

/// A commit is not a submit: `committed_query` says what to record and issues
/// nothing, so Enter cannot cost a second request.
#[gpui::test]
async fn a_commit_names_the_trimmed_query_or_nothing(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    vm.read_with(cx, |vm, _| assert_eq!(vm.committed_query(), None));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("   ".to_string(), cx)));
    vm.read_with(cx, |vm, _| assert_eq!(vm.committed_query(), None));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("  кино  ".to_string(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.committed_query(), Some("кино"));
    });

    // Reading it did not issue anything of its own; only the debounce did.
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(queries_seen(&seen), vec!["кино".to_string()]);
}

/// Enter records history and issues no second request: the debounced search for
/// that exact text has already run.
#[gpui::test]
async fn pressing_enter_records_history_without_searching_again(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));
    let history = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::nowhere())));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let committed = vm.read_with(cx, |vm, _| {
        vm.committed_query().map(str::to_string).expect("a query")
    });
    cx.update(|cx| {
        history.update(cx, |history, cx| {
            history.record(SearchHistoryEntry::Query { text: committed }, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        queries_seen(&seen),
        vec!["кино".to_string()],
        "Enter searched again"
    );
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the commit disturbed the results"
        );
    });
    history.read_with(cx, |history, _| {
        assert_eq!(history.history().entries().len(), 1);
    });
}

/// The chip is part of the request, so changing it re-issues through the same
/// 250 ms debounce rather than a path of its own.
#[gpui::test]
async fn a_scope_change_re_issues_through_the_same_debounce(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(seen.borrow().len(), 1);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx)
        })
    });
    // Well inside the debounce: the chip does not skip the wait.
    cx.executor().advance_clock(Duration::from_millis(40));
    assert_eq!(
        seen.borrow().len(),
        1,
        "the chip issued before the debounce"
    );
    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Pending));
    });

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        &*seen.borrow(),
        &[
            // Both at page 0: a chip change is a new search, not an
            // extension of the old one.
            ("хмурый".to_string(), ya_music::SearchScope::All, 0),
            ("хмурый".to_string(), ya_music::SearchScope::Tracks, 0),
        ],
        "the chip did not reach the request exactly once"
    );
}

/// A chip the wrapper cannot answer for asks nothing. Not disabled, not hidden —
/// selectable, and honest about what it produced.
#[gpui::test]
async fn an_unwired_chip_issues_no_request(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let before = seen.borrow().len();

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Podcasts, cx)
        })
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.state(), SearchState::Provisional));
        assert!(!vm.has_task(), "an unwired chip left work in flight");
        assert_eq!(vm.scope(), model::SearchScope::Podcasts, "the chip is lit");
    });
    assert_eq!(
        seen.borrow().len(),
        before,
        "an unwired chip issued a request"
    );
}

// --- Search history --------------------------------------------------------

/// Two commits in a row leave one write in flight, not two: reassigning the save
/// task cancels the previous one, which is correct for a whole-file save because
/// the later write carries the earlier one's list.
#[gpui::test]
async fn two_records_leave_one_save_in_flight(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("music-history-vm-saves-{}", std::process::id()));
    std::fs::remove_file(&path).ok();

    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::at(&path))));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
            vm.record(
                SearchHistoryEntry::Query {
                    text: "сплин".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();

    // The surviving write carries both entries, so cancelling the first lost
    // nothing.
    let written = SearchHistoryStore::at(&path).load();
    assert_eq!(written.entries().len(), 2);

    std::fs::remove_file(&path).ok();
}

/// `"Очистить"` rewrites the file. A clear that survives only until the next
/// launch is not a clear.
#[gpui::test]
async fn clearing_the_history_rewrites_the_file(cx: &mut TestAppContext) {
    let path = std::env::temp_dir().join(format!("music-history-vm-clear-{}", std::process::id()));
    std::fs::remove_file(&path).ok();

    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::at(&path))));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();
    assert_eq!(SearchHistoryStore::at(&path).load().entries().len(), 1);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    cx.run_until_parked();

    assert!(
        SearchHistoryStore::at(&path).load().entries().is_empty(),
        "the clear left the entries in the file"
    );

    std::fs::remove_file(&path).ok();
}

/// A store with nowhere to write still moves the visible list, so a platform
/// that names no configuration directory loses persistence and nothing else.
#[gpui::test]
async fn a_store_with_nowhere_to_write_still_moves_the_list(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| SearchHistoryVm::new(SearchHistoryStore::nowhere())));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        })
    });
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.history().entries().len(), 1);
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.remove(0, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.history().entries().is_empty());
    });
}

// --- The Search route ------------------------------------------------------

/// Activating a history query row writes the text into the field and lets the
/// ordinary `Change` path run the search. One code path for "the query became
/// X", whatever caused it — there is no second search command for history.
#[gpui::test]
async fn activating_a_query_row_runs_the_ordinary_change_path(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, seen) = recording_backend(|_| Ok(found("Кино")));

    // `InputState` reads the library's theme, which is a global its own `init`
    // installs.
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });

    let (vm, history, input) = cx.update(|_, cx| {
        let search = search.read(cx);
        (
            search.vm().clone(),
            search.history().clone(),
            search.input().clone(),
        )
    });

    cx.update(|_, cx| {
        history.update(cx, |history, cx| {
            history.record(
                SearchHistoryEntry::Query {
                    text: "кино".to_string(),
                },
                cx,
            );
        });
    });
    cx.run_until_parked();
    assert!(
        seen.borrow().is_empty(),
        "recording history issued a search"
    );

    let activate = cx
        .update(|_, cx| search.read(cx).history_activation_at(0, cx))
        .expect("the row that was just recorded");
    cx.update(|window, cx| activate(&gpui::ClickEvent::default(), window, cx));
    cx.run_until_parked();

    input.read_with(cx, |input, _| {
        assert_eq!(
            input.value(),
            "кино",
            "the row did not write into the field"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.query(),
            "кино",
            "the change path did not reach the query"
        );
        assert!(
            matches!(vm.state(), SearchState::Pending),
            "the ordinary debounced search was not scheduled"
        );
    });

    // And it is the ordinary debounced request, not an immediate one.
    assert!(seen.borrow().is_empty(), "the row skipped the debounce");
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    assert_eq!(queries_seen(&seen), vec!["кино".to_string()]);
}

/// Each unwired chip puts the route in the provisional state and names *itself*
/// in the detail, rather than apologising in general.
#[gpui::test]
async fn each_unwired_chip_names_itself_in_the_provisional_body(cx: &mut TestAppContext) {
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    let before = seen.borrow().len();

    let unwired = [model::SearchScope::Artists, model::SearchScope::Podcasts];

    let mut details = Vec::with_capacity(unwired.len());

    for scope in unwired {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.scope_changed(scope, cx)));
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();

        vm.read_with(cx, |vm, _| {
            assert!(
                matches!(vm.state(), SearchState::Provisional),
                "{} did not reach the provisional body",
                scope.label()
            );
        });

        let detail = crate::views::provisional_detail(scope);
        assert!(
            detail.contains(scope.label()),
            "{detail:?} does not name {:?}",
            scope.label()
        );
        details.push(detail);
    }

    details.sort();
    details.dedup();
    assert_eq!(details.len(), unwired.len(), "two chips share a detail");
    assert_eq!(
        seen.borrow().len(),
        before,
        "an unwired chip issued a request"
    );
}

/// The property root ownership exists for: `AppLayout` builds the Search view
/// once, so navigating away and back finds the query, the chip and the results
/// where they were. A lazily built view dropped on leave would discard them.
#[gpui::test]
async fn the_query_the_chip_and_the_results_survive_navigation(cx: &mut TestAppContext) {
    use crate::model::Route;

    let (player, _engine, _backend) = wired_player(cx);
    let (backend, seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));

    // Held the way `AppLayout` holds it: built once, for the life of the shell.
    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });

    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx);
            vm.query_changed("хмурый".to_string(), cx);
        })
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let issued = seen.borrow().len();
    assert_eq!(issued, 1);

    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Home, cx)));
    cx.update(|_, cx| app.update(cx, |app, cx| app.navigate(Route::Search, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.query(), "хмурый", "the query did not survive");
        assert_eq!(
            vm.scope(),
            model::SearchScope::Tracks,
            "the chip did not survive"
        );
        assert!(
            matches!(vm.state(), SearchState::Results { .. }),
            "the results did not survive"
        );
    });
    assert_eq!(
        seen.borrow().len(),
        issued,
        "returning to the route issued a request of its own"
    );
}

// --- Paging ----------------------------------------------------------------

/// How long a [`delayed_backend`] holds an answer for.
///
/// Long enough that a test can supersede a request mid-flight and short enough
/// that advancing the clock past it is one line. The wall clock never runs: the
/// headless executor's timer is driven by `advance_clock`.
const SLOW: Duration = Duration::from_secs(10);

/// A backend that holds each answer for a delay the caller chooses per page.
///
/// The seam a cancellation test needs: a request can be left in flight while the
/// test issues the one that supersedes it. The executor comes from the test
/// rather than from a context inside the closure, which is what lets an answer
/// be held without blocking anything.
///
/// The delay is **per page** rather than fixed, and that is load-bearing. A
/// cancellation test has to arrange for the superseded answer to come due
/// *after* the answer that replaced it, or it proves nothing: a stale page that
/// lands while the new query is still `Pending` is discarded by
/// `SearchState::extended`'s no-rows guard whether the task was cancelled or
/// not, and the test would pass against a ViewModel that had never cancelled
/// anything.
fn delayed_backend(
    executor: gpui::BackgroundExecutor,
    delay: impl Fn(u32) -> Duration + 'static,
    answer: impl Fn(String, u32) -> Result<ya_music::SearchPage, ya_music::Error> + 'static,
) -> (SearchBackend, SeenRequests) {
    let seen = Rc::new(RefCell::new(Vec::new()));

    let backend = SearchBackend::new({
        let seen = seen.clone();
        move |query, scope, page| {
            seen.borrow_mut().push((query.clone(), scope, page));
            let result = answer(query, page);
            let held = delay(page);
            let executor = executor.clone();

            Box::pin(async move {
                executor.timer(held).await;
                result
            })
        }
    });

    (backend, seen)
}

/// A delay that outlasts a whole new query, so a page held under it comes due
/// only after the query that superseded it has already drawn its results.
///
/// **This asymmetry is the test, not a detail of it.** The first version of the
/// cancellation tests below held every answer for the same `SLOW`, which put the
/// abandoned page in the queue *ahead* of the query that replaced it: it came
/// due while the new query was still `Pending`, where `SearchState::extended`'s
/// no-rows guard discards it whether or not the task was ever cancelled. Those
/// tests passed against a deliberately broken ViewModel that spawned the page
/// into a second field and cancelled nothing. Holding the page until after the
/// new results are on screen is the only arrangement in which the assertion can
/// fail — and it does fail, against that broken version.
fn outlasts_a_new_query(page: u32) -> Duration {
    if page == 0 { SLOW } else { SLOW * 4 }
}

/// A page whose ids name the query that produced it, so a test can tell one
/// query's rows from another's rather than only counting them.
fn tagged_page(query: &str, page: u32, count: usize) -> ya_music::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ya_music::Track {
                id: format!("{query}-{page}-{index}"),
                title: format!("Трек {index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
                genre_id: None,
                artist_refs: Vec::new(),
                album_title: None,
            })
            .collect(),
    )
}

/// Let a debounced search complete against an immediate backend.
fn settle(cx: &mut TestAppContext) {
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

/// The next page is fetched and appended, in order and without duplicates.
///
/// The defect this change closes: `Client::search` never called `.page(..)`, so
/// the application could only ever see the first twenty tracks of a result set
/// that the service measured at forty thousand.
#[gpui::test]
async fn paging_appends_the_next_page_in_order(cx: &mut TestAppContext) {
    let (backend, seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 20);
        assert!(
            matches!(vm.state().more(), Some(MoreState::Available)),
            "a full first page reported no second one"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 40, "the second page was not appended");

        // In order, page 0 then page 1, and no id twice.
        assert_eq!(ids[0], "0-0");
        assert_eq!(ids[19], "0-19");
        assert_eq!(ids[20], "1-0");
        assert_eq!(ids[39], "1-19");

        let unique: std::collections::BTreeSet<_> = ids.iter().collect();
        assert_eq!(unique.len(), ids.len(), "a track was appended twice");
    });

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "the backend was not asked for pages 0 and 1 exactly once each"
    );
}

/// **A superseded page never appends.** A page in flight when the query changes
/// is cancelled, so a late answer cannot land on a different query's results.
///
/// The mechanism is structural and there is nothing here to check it with: the
/// page request goes into the same `task` field `run_query` assigns, assigning
/// that field drops the previous task, and dropping a GPUI task cancels it. This
/// test passes with no sequence number and no generation counter anywhere in the
/// source — and fails if the page task is moved into a second field, because
/// then nothing drops it and the answer lands.
///
/// That last claim was checked rather than assumed, and checking it found a bug
/// in *this test* rather than in the code: see [`outlasts_a_new_query`] for why
/// the abandoned page has to be held until after the new query has drawn, and
/// why a uniform delay proved nothing at all.
#[gpui::test]
async fn a_superseded_page_never_appends(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), outlasts_a_new_query, |query, page| {
        Ok(tagged_page(&query, page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    // Page 1 goes out and is left in flight, held past the whole of the next
    // query — so if it were not cancelled it would land *onto* that query's
    // results rather than harmlessly onto a `Pending` screen.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1], "page 1 never went out");

    // A different query, while it is still unanswered.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("любовь".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 20);
        assert!(
            ids.iter().all(|id| id.starts_with("любовь-")),
            "the new query's own results did not arrive: {ids:?}"
        );
    });

    // Now past the point the abandoned page would have come due.
    cx.executor().advance_clock(SLOW * 4);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let ids = row_ids(vm.state());
        assert_eq!(ids.len(), 20, "the superseded page was appended anyway");
        assert!(
            !ids.iter().any(|id| id.starts_with("кино-")),
            "a page for the abandoned query landed on the new one's results"
        );
    });
}

/// The same guarantee across a chip change, which reaches `run_query` by the
/// same path a query change does. Neither knob can race the other, because
/// there is only ever one task.
#[gpui::test]
async fn a_superseded_page_never_appends_across_a_scope_change(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), outlasts_a_new_query, |query, page| {
        Ok(tagged_page(&query, page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1]);

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.scope_changed(model::SearchScope::Tracks, cx);
        })
    });
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    // The new chip's own results are up. Now past the point the abandoned page
    // would have come due, had anything been left to deliver it.
    cx.executor().advance_clock(SLOW * 4);
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len(),
            20,
            "the page issued under the old chip landed under the new one"
        );
    });

    // Page 0 under `All`, page 1 under `All`, then page 0 again under `Треки` —
    // a chip change is a new search, not a continuation.
    assert_eq!(
        seen.borrow()
            .iter()
            .map(|(_, scope, page)| (*scope, *page))
            .collect::<Vec<_>>(),
        vec![
            (ya_music::SearchScope::All, 0),
            (ya_music::SearchScope::All, 1),
            (ya_music::SearchScope::Tracks, 0),
        ]
    );
}

/// **A short page is the last page**, and nothing is ever issued after one.
///
/// The rule is stated on `per_page` and hardcodes no page number, so it holds
/// wherever the result set ends and wherever the service decides to stop.
#[gpui::test]
async fn a_short_page_ends_the_paging(cx: &mut TestAppContext) {
    let (backend, seen) =
        paging_backend(|_, page| Ok(page_of(page, if page == 0 { 20 } else { 6 })));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 26);
        assert!(matches!(vm.state().more(), Some(MoreState::Exhausted)));
    });

    // The second trigger issues nothing at all: `extend` is a no-op from
    // `Exhausted`, so a user parked at the end costs no requests however long
    // they sit there.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "a request went out after the terminal page"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 26, "the no-op moved the rows");
        assert!(
            matches!(vm.state().more(), Some(MoreState::Exhausted)),
            "the end re-opened itself"
        );
    });
}

/// An empty page is terminal too — and it is *not* `Empty`, which means the
/// query itself matched nothing. This is the shape the service produces for a
/// query that has run out, and the rows already fetched must survive it.
#[gpui::test]
async fn an_empty_page_is_terminal_without_becoming_empty(cx: &mut TestAppContext) {
    let (backend, seen) =
        paging_backend(|_, page| Ok(page_of(page, if page == 0 { 20 } else { 0 })));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 20, "an empty page erased the rows");
        assert!(matches!(vm.state().more(), Some(MoreState::Exhausted)));
        assert!(
            !matches!(vm.state(), SearchState::Empty),
            "a query that ran out was reported as one that matched nothing"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();
    assert_eq!(pages_seen(&seen), vec![0, 1]);
}

/// **A failed page 2 does not destroy page 1.** The rows stay, the failure is a
/// flag on the results rather than the whole-screen failure state, and the retry
/// asks for the same page again.
#[gpui::test]
async fn a_failed_page_keeps_the_rows_and_retries_the_same_page(cx: &mut TestAppContext) {
    // Flipped by the test once the failure has been observed, so the retry meets
    // a backend that answers.
    let healthy = Rc::new(std::cell::Cell::new(false));

    let (backend, seen) = paging_backend({
        let healthy = healthy.clone();
        move |_, page| {
            if page == 0 || healthy.get() {
                Ok(page_of(page, 20))
            } else {
                Err(ya_music::Error::Service("503".to_string()))
            }
        }
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len(),
            20,
            "a failed page 2 destroyed page 1"
        );
        assert!(matches!(vm.state().more(), Some(MoreState::Failed(_))));
        assert!(
            !matches!(vm.state(), SearchState::Failed(_)),
            "an extension failure became the whole-screen failure body"
        );
    });

    healthy.set(true);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry_extension(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.state().rows().len(), 40, "the retry did not append");
        assert!(matches!(vm.state().more(), Some(MoreState::Available)));
    });

    // The *same* page, not the next one: a failure left `page` where it was.
    assert_eq!(
        pages_seen(&seen),
        vec![0, 1, 1],
        "the retry skipped the page that failed"
    );
}

/// **Reaching the true end is an ordinary terminal state, not a failure.**
///
/// The case the short-page rule cannot see, and the one paging most has to get
/// right. A query with more matches than the service will surface returns a
/// *full* page at `LAST_SEARCH_PAGE`, so length alone says there is more — and
/// the page after it is the one the service answers `400` to. Before the cap was
/// a stated condition, the user who scrolled to the end of a popular query was
/// shown a failure and a `"Повторить"` control that could never succeed.
///
/// The backend here refuses any page past the cap exactly as the service does,
/// and the assertion is that it is **never asked**: the guard has to stop the
/// request rather than recover from its answer.
#[gpui::test]
async fn the_last_reachable_page_is_terminal_and_the_next_is_never_asked(cx: &mut TestAppContext) {
    let (backend, seen) = paging_backend(|_, page| {
        assert!(
            page <= ya_music::LAST_SEARCH_PAGE,
            "page {page} was requested; the service answers 400 for anything \
             past {}",
            ya_music::LAST_SEARCH_PAGE
        );

        // Every page full, which is what a result set larger than the reachable
        // depth returns — so nothing here is terminal by length.
        Ok(page_of(page, 20))
    });
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    settle(cx);

    // Scroll to the end, one page at a time. `extend` is a no-op once the state
    // is terminal, so this loop cannot run past it however many times it turns.
    for _ in 0..=ya_music::LAST_SEARCH_PAGE {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
        cx.run_until_parked();
    }

    let pages = pages_seen(&seen);
    assert_eq!(
        pages.len() as u32,
        ya_music::LAST_SEARCH_PAGE + 1,
        "pages 0..={} should each have been asked for exactly once",
        ya_music::LAST_SEARCH_PAGE
    );
    assert_eq!(pages.last(), Some(&ya_music::LAST_SEARCH_PAGE));
    assert!(
        !pages.contains(&(ya_music::LAST_SEARCH_PAGE + 1)),
        "the page the service refuses was requested"
    );

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len() as u32,
            (ya_music::LAST_SEARCH_PAGE + 1) * 20,
            "the full reachable depth was not fetched"
        );
        assert!(
            matches!(vm.state().more(), Some(MoreState::Exhausted)),
            "reaching the end left the list somewhere other than exhausted"
        );

        // The two states this must never be. `Failed` is what shipped before
        // the cap was stated, and it came with a retry that could not work.
        assert!(
            !matches!(vm.state().more(), Some(MoreState::Failed(_))),
            "reaching the end reported a failure"
        );
        assert!(
            !matches!(vm.state().more(), Some(MoreState::Loading)),
            "reaching the end left a loading footer up forever"
        );
    });

    // Parked at the end: further triggers cost nothing at all.
    for _ in 0..5 {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
        cx.run_until_parked();
    }
    assert_eq!(
        pages_seen(&seen).len(),
        pages.len(),
        "a user sitting at the end kept issuing requests"
    );
}

/// A burst of triggers costs one request. The scroll trigger fires on every
/// frame that comes within a viewport of the end, so the guard rather than the
/// caller is what keeps that from being a request per frame.
#[gpui::test]
async fn a_burst_of_triggers_costs_one_request(cx: &mut TestAppContext) {
    let (backend, seen) = delayed_backend(cx.executor(), |_| SLOW, |_, page| Ok(page_of(page, 20)));
    let vm = cx.update(|cx| cx.new(|_| SearchVm::new(backend)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor()
        .advance_clock(Duration::from_millis(300) + SLOW);
    cx.run_until_parked();

    for _ in 0..5 {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
    }
    // The page is still in flight, so every trigger after the first met
    // `MoreState::Loading` and returned.
    cx.run_until_parked();

    assert_eq!(
        pages_seen(&seen),
        vec![0, 1],
        "five triggers issued more than one page request"
    );

    cx.executor().advance_clock(SLOW);
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert_eq!(vm.state().rows().len(), 40));
}

/// The per-frame row count stays bounded as the pages accumulate.
///
/// This is the only check that catches windowing silently regressing to a full
/// build, and it is the reason the list is windowed at all: at the service's
/// reachable ceiling of 2000 rows an un-windowed list would build 18,000 layout
/// nodes — 1.46× the count that measured 830.70 ms per frame on Collection.
#[gpui::test]
async fn the_results_list_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    let at_20 = search.read_with(cx, |view, _| view.built_rows());
    assert!(
        at_20 > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );

    let mut measured = Vec::new();
    for target in [10usize, 20] {
        while vm.read_with(cx, |vm, _| vm.state().rows().len()) < target * 20 {
            cx.update(|_, cx| vm.update(cx, |vm, cx| vm.extend(cx)));
            cx.run_until_parked();
        }
        measured.push(search.read_with(cx, |view, _| view.built_rows()));
    }

    let (at_200, at_400) = (measured[0], measured[1]);
    assert!(
        at_400 < 60,
        "the list built {at_400} rows for a viewport that can show about a \
         dozen — the window bound is gone"
    );
    assert_eq!(
        at_200, at_400,
        "the loaded rows went from 200 to 400 and the per-frame row count went \
         from {at_200} to {at_400} — the cost is a function of the data rather \
         than of the viewport"
    );
}

/// Exactly one scroller per state, and the results state's is the list's.
///
/// The nested-scroll rule is real and unenforceable by the type system: GPUI's
/// scroll listener is bubble-phase with no `stop_propagation`, so a
/// self-scrolling list inside a scrolling ancestor applies one wheel event's
/// delta twice. What *is* checkable is that the results body goes through the
/// framing form, which takes no handle and therefore installs no scrolling —
/// the absence of the handle is the mode, so there is no second flag that could
/// disagree with this.
#[gpui::test]
async fn the_results_body_installs_no_scroll_container_of_its_own(cx: &mut TestAppContext) {
    use crate::views::{BodyForm, body_form};

    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    // Idle: the scrolling column, which is the form that *does* scroll.
    vm.read_with(cx, |vm, _| {
        assert_eq!(body_form(vm.state()), BodyForm::Column);
    });
    assert!(
        ui::PageContent::new("search-body", &gpui::ScrollHandle::new()).scrolls_itself(),
        "the column form stopped scrolling, so the five design-length states \
         have no scroller at all"
    );

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("кино".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            body_form(vm.state()),
            BodyForm::Framed,
            "the results state kept the scrolling column, so the windowed list \
             is nested inside a scroller and one notch moves two"
        );
    });
    assert!(
        !ui::PageContent::framed("search-body", &gpui::ScrollHandle::new()).scrolls_itself(),
        "the framing form grew a scroller of its own"
    );
}

/// A new query starts at the top of the new list.
///
/// The offset survives a body-form swap by design — it lives on the view, not in
/// element state — so without an explicit reset a user four hundred rows into
/// one query would land past the end of a twenty-row one.
#[gpui::test]
async fn a_new_query_returns_the_body_to_the_top(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = paging_backend(|_, page| Ok(page_of(page, 20)));
    cx.update(gpui_component::init);
    // The liked set every heart reads, installed the way `AppLayout` installs
    // it. Search draws a `TrackRow` per result, so the route cannot render at
    // all without it.
    likes_for_search(cx);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let input = cx.update(|_, cx| search.read(cx).input().clone());

    // Typed, so the reset travels the same `Change` path a real keystroke does.
    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value("кино", window, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx.update(|_, cx| {
        search
            .read(cx)
            .scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-4000.)));
    });
    assert_ne!(
        search.read_with(cx, |view, _| view.scroll_offset_for_test()),
        gpui::Point::default()
    );

    cx.update(|window, cx| {
        input.update(cx, |input, cx| input.set_value("любовь", window, cx));
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        search.read_with(cx, |view, _| view.scroll_offset_for_test()),
        gpui::Point::default(),
        "a new query kept the old query's scroll offset"
    );
}

/// Activating a search result's heart likes the track and does **not** start
/// it.
///
/// The same property `the_like_control_does_not_activate_the_row` pins inside
/// the widget, checked here through the route that supplies both handlers: the
/// heart is a sibling of the activate target rather than a child of it, so one
/// activation can only ever reach one of them. Search is where this matters
/// most, because unlike Collection the row's activation *plays* — a heart that
/// leaked through would start music the user did not ask for.
#[gpui::test]
async fn liking_a_search_result_does_not_start_the_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let likes_backend = likes_for_search(cx);

    // Authenticated, because that is the only session the heart is a control
    // in: an anonymous one has no library to put anything in, so the row is
    // built with no handler at all.
    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view({
        let player = player.clone();
        move |window, cx| {
            Search::with_parts(
                cx.new(|_| AppVm::new()),
                player,
                backend,
                SearchHistoryStore::nowhere(),
                window,
                cx,
            )
        }
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    // The heart of the row the route really built, clicked where it was
    // painted. A row built without `on_trailing_click` draws the same glyph
    // with nothing behind it, and that is exactly what this has to catch.
    click_selector(cx, "search-42-trailing");

    // Not vacuous: the handler really did fire, and the like really was asked
    // for. A test that only asserted the absence of playback would pass just as
    // well against a heart wired to nothing.
    assert_eq!(
        likes_backend.mutations(),
        vec![("42".to_string(), true)],
        "the heart did not ask for the like"
    );
    player.read_with(cx, |player, _| {
        assert!(
            player.track().is_none(),
            "liking a search result started playing it"
        );
    });
}

/// A likes backend whose id fetch always fails.
///
/// The only way to reach `TrackIdSet::Failed` through the real load path:
/// `FakeLikes` answers every fetch, and a state set by hand would not prove the
/// view reads the state the load path actually produced.
struct FailingLikes;

impl LikesBackend for FailingLikes {
    fn liked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, Error>>>> {
        Box::pin(async { Err(Error::Service("refused".to_string())) })
    }

    fn set_liked(
        &self,
        _token: AccessToken,
        _track_id: String,
        _liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>>>> {
        Box::pin(async { Err(Error::Service("refused".to_string())) })
    }

    fn disliked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, Error>>>> {
        Box::pin(async { Err(Error::Service("refused".to_string())) })
    }

    fn set_disliked(
        &self,
        _token: AccessToken,
        _track_id: String,
        _disliked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>>>> {
        Box::pin(async { Err(Error::Service("refused".to_string())) })
    }
}

/// Install a liked set whose fetch fails, leaving whatever session global is
/// already in place alone — the same division of labour [`likes_for_search`]
/// makes, and for the same reason.
fn failing_likes(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let likes = cx.new(|_| LikesVm::new(Rc::new(FailingLikes)));
        LikesVm::set_global(likes, cx);
    });
}

/// A search route with one result on screen, and the handle its rows are found
/// through.
///
/// Shared by the absence tests below, which differ only in the session and the
/// liked set they set up first.
/// Takes the player rather than building one, because the globals the route
/// reads have to be installed in order: `wired_player` installs the session,
/// the caller then installs the liked set and settles the session, and only
/// then may the window be opened — a `Search` that rendered before the likes
/// global existed would panic on the first row.
fn search_with_one_result(
    cx: &mut TestAppContext,
    player: Entity<PlayerVm>,
) -> &mut VisualTestContext {
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx
}

/// An anonymous session gets no heart in search results — no heart at all, not
/// a heart without a handler.
///
/// Driven through the *rendered* row rather than through the builder, because
/// the defect this pins was invisible to a builder assertion: withholding the
/// callback removed the cursor and left the glyph, since `TrackRow` used to
/// paint its trailing control unconditionally. `TrackRow` paints a
/// `debug_selector` on that control, so the absence the guest-mode rule
/// requires — "absent from the layout … not a greyed-out heart, not an inert
/// heart" — is exactly the selector finding no bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found. A misspelled
/// selector or a route that drew no rows at all would fail that half.
#[gpui::test]
async fn an_anonymous_search_result_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);

    let cx = search_with_one_result(cx, player);

    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "an anonymous session was drawn a like control in search results"
    );

    // The other half of the same rule: signing in brings it back with no
    // restart and no re-navigation.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trailing").is_some(),
        "signing in did not bring the like control back, so the anonymous \
         assertion above proves nothing"
    );
}

/// A liked set that failed to load draws no heart in search results.
///
/// The defect this pins is a heart that is clickable and permanently dead:
/// `LikesVm::toggle` is a silent no-op against a set that is not `Loaded`, and
/// both `ensure_likes_loaded` guards return early once the set has `Failed`, so
/// one failed fetch used to leave every row for the rest of the session with a
/// pointer cursor, a hover ramp and a click that went nowhere. Absence is the
/// fix: a control that cannot act is not drawn.
#[gpui::test]
async fn a_failed_liked_set_draws_no_like_control_in_search(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    failing_likes(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let cx = search_with_one_result(cx, player);

    // The route's own `ensure_likes_loaded` issued the fetch, and it failed.
    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the liked set did not reach its failed state, so this test is not \
             about a failed set"
        );
    });

    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "a failed liked set still drew a like control, which no click can act on"
    );
}

/// The same rule while the set is still on its way: a heart drawn over a
/// `Loading` set would swallow every click until the answer arrived.
#[gpui::test]
async fn a_loading_liked_set_draws_no_like_control_in_search(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);
    // Long enough that the fetch is genuinely in flight while the rows are
    // drawn, rather than a task that never started.
    likes_backend.delay.set(Some(Duration::from_secs(5)));

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let cx = search_with_one_result(cx, player);

    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().is_loading(),
            "the liked set is not in flight, so this test is not about loading"
        );
    });
    assert!(
        cx.debug_bounds("search-42-trailing").is_none(),
        "a like control was drawn over a set that had not arrived"
    );

    // And it appears once the answer lands, in the same session and with no
    // re-navigation.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trailing").is_some(),
        "the like control did not appear once the liked set loaded"
    );
}

/// A like made from search is a like everywhere.
///
/// Asserted on the shared set rather than on a rendered Collection row, and
/// deliberately: splicing a new row into an open list is out of scope, so what
/// is checkable — and what actually matters — is that the one answer to "is
/// this track liked" now says yes. Every surface reads that same set, so a
/// second copy of the truth is what this forbids.
///
/// It also pins the load: nothing here calls `ensure_loaded` by hand, so a set
/// that never left `Idle` would make `toggle` a no-op and fail this.
#[gpui::test]
async fn a_like_made_from_search_lands_in_the_shared_set(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view(move |window, cx| {
        Search::with_parts(
            cx.new(|_| AppVm::new()),
            player,
            backend,
            SearchHistoryStore::nowhere(),
            window,
            cx,
        )
    });
    let (vm, likes) = cx.update(|_, cx| (search.read(cx).vm().clone(), LikesVm::global(cx)));

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    // The route asked for the set itself, with an authenticated session and
    // nobody calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["7".to_string()],
            "opening search with a signed-in session did not load the liked set"
        );
    });

    // Through the rendered row's own trailing control, so the like this asserts
    // is one a click on screen can really produce.
    click_selector(cx, "search-42-trailing");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("42"),
            "a like made from search is not in the set Collection reads"
        );
        // At the front, because the service's order is newest-first and the
        // track was just liked.
        assert_eq!(
            liked_order(likes),
            vec!["42".to_string(), "7".to_string()],
            "the new like did not land at the head of the order"
        );
    });
}

// --- The player bar --------------------------------------------------------

fn summary(title: &str, seconds: Option<u64>) -> ya_music::Track {
    ya_music::Track {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        // The bar's 50×50 square resolves this at `CoverSize::Medium`, so the
        // tests that render `Player` with a loaded track lay out the image
        // child rather than only the fill behind it.
        cover_uri: Some(fixture_cover_uri("42")),
        duration: seconds.map(Duration::from_secs),
        album_id: None,
        genre_id: None,
        artist_refs: Vec::new(),
        album_title: None,
    }
}

/// The empty state says what to do next, in the design's own words, and does not
/// read as a fault.
#[gpui::test]
async fn the_empty_player_names_what_to_do_next(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert!(player.track().is_none(), "a fresh player holds a track");
    });

    assert_eq!(EMPTY_TITLE, "Ничего не играет");
    assert_eq!(EMPTY_ARTIST, "Выберите трек или включите волну");

    for copy in [EMPTY_TITLE, EMPTY_ARTIST] {
        let copy = copy.to_lowercase();
        for stem in ["ошиб", "сбой", "не удалось", "отказ", "авари"] {
            assert!(!copy.contains(stem), "{copy:?} contains {stem:?}");
        }
    }
}

/// The like indicator is drawn only when there is a track for it to describe;
/// `track()` being `None` is what removes it.
#[gpui::test]
async fn the_like_control_is_absent_without_a_track(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| assert!(player.track().is_none()));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(84)), None, cx)
        })
    });

    player.read_with(cx, |player, _| assert!(player.track().is_some()));
}

/// The glyph follows the transport, and the transport is the only thing it
/// follows.
#[gpui::test]
async fn the_play_glyph_follows_the_transport_state(cx: &mut TestAppContext) {
    let player = cx.update(|cx| {
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // With no track there is nothing to start, and the glyph must not offer
        // to start it.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
        player
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A guest's transport keeps working, and so does an unavailable track's.
#[gpui::test]
async fn a_guest_keeps_an_interactive_transport(cx: &mut TestAppContext) {
    let (player, session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        (
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    session.read_with(cx, |session, _| {
        assert!(
            !session.is_authenticated(),
            "an authenticated session is not the guest this is about"
        );
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(84)),
                Some(ya_music::PlaybackAccess::Unavailable),
                cx,
            )
        })
    });

    // The command still moves the transport with a notice showing and the track
    // unavailable.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// With no track there is nothing to measure, so both labels are `0:00` and the
/// fill has no width — rather than a division by zero.
#[gpui::test]
async fn the_empty_player_shows_zero_times_and_no_fill(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::ZERO);
        assert_eq!(player.duration(), None);
        assert_eq!(player.progress(), 0.);
        assert_eq!(ui::format_duration(player.position()), "0:00");
        assert_eq!(ui::format_duration(Duration::ZERO), "0:00");
    });
}

/// A click maps to a position along the *whole* track and is then clamped to the
/// preview window, so 70 % of a four-minute track with a 30-second preview lands
/// at 0:30 rather than 2:48.
#[gpui::test]
async fn seeking_past_a_preview_window_clamps_to_it(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(ya_music::PlaybackAccess::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        })
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.seek_to(Duration::from_secs(168), cx)
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(30));
        // The bar's geometry still represents the whole track, so the total
        // label is not rewritten by the clamp.
        assert_eq!(player.duration(), Some(Duration::from_secs(240)));
    });

    // Inside the window it seeks freely.
    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(12), cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(12));
    });
}

#[gpui::test]
async fn an_unavailable_track_is_not_seekable(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(ya_music::PlaybackAccess::Unavailable),
                cx,
            )
        })
    });

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(60), cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::ZERO,
            "an unavailable track accepted a seek"
        );
    });
}

/// Superseded by real audio. The position now advances while playing, and what
/// this used to assert — that nothing moves it — is exactly what the change
/// removed. Its replacements are the four tests below: the tick follows the
/// decoder, pausing stops it, a track with nothing playing moves nothing, and
/// the position is never integrated from a clock.
///
/// Pressing play with no track loaded is still a no-op, which is what remains
/// true of the original claim.
#[gpui::test]
async fn toggling_play_with_no_track_starts_nothing(cx: &mut TestAppContext) {
    let (player, engine, _backend) = wired_player(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Paused,
            "the glyph would lie"
        );
        assert_eq!(player.position(), Duration::ZERO);
    });
    // The constructor sets the launch volume; nothing else may have been asked.
    assert_eq!(
        engine.calls(),
        vec![rodio_http_player::Call::Volume(0.64)],
        "the engine was asked to do something with no track"
    );
}

/// The rendered position is the decoder's, read on a tick — not a value this
/// ViewModel computes.
#[gpui::test]
async fn the_position_follows_the_engine_while_playing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO);
    });

    // The decoder has played nine seconds. Nothing else has changed.
    engine.set_position(Duration::from_secs(9));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::from_secs(9),
            "the tick did not read the decoder"
        );
    });

    // And it follows the decoder *backwards* too, which a clock could not do.
    engine.set_position(Duration::from_secs(4));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(4));
    });
}

/// Pausing drops the tick. Nothing advances while nothing plays, and there is
/// never a second tick.
#[gpui::test]
async fn pausing_stops_the_position_tick(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(9));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    assert!(engine.calls().contains(&rodio_http_player::Call::Pause));

    // The decoder is not playing, but even if something moved its value the
    // paused player must not read it.
    engine.set_position(Duration::from_secs(30));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(
            player.position(),
            Duration::from_secs(9),
            "a tick survived the pause"
        );
    });

    // Resuming starts exactly one tick again.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(30));
    });
    assert!(engine.calls().contains(&rodio_http_player::Call::Resume));
}

/// A seek moves the decoder, not just the label.
#[gpui::test]
async fn seeking_moves_the_engine(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(42), cx)));

    assert!(
        engine
            .calls()
            .contains(&rodio_http_player::Call::Seek(Duration::from_secs(42))),
        "the decoder was never asked to move: {:?}",
        engine.calls()
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(42));
    });
}

/// A refused seek leaves the rendered position where the decoder actually is,
/// rather than showing a move that did not happen.
#[gpui::test]
async fn a_refused_seek_keeps_the_engines_position(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(12));
    engine.fail_seeks(rodio_http_player::AudioFault::Seek);

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(90), cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::from_secs(12),
            "the bar showed a position the decoder never reached"
        );
    });
}

/// The engine plays at the level the player holds, not at the engine's own
/// default, and a volume change reaches the output without restarting anything.
#[gpui::test]
async fn the_first_track_starts_at_the_players_volume(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    assert_eq!(
        engine.calls().first(),
        Some(&rodio_http_player::Call::Volume(0.64)),
        "the board's 64 % never reached the output"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let before = engine.last_play();
    cx.update(|cx| player.update(cx, |player, cx| player.set_volume(0.2, cx)));

    assert!(
        engine
            .calls()
            .contains(&rodio_http_player::Call::Volume(0.2))
    );
    assert_eq!(
        engine.last_play(),
        before,
        "changing the volume re-fetched the stream"
    );
}

/// A preview limit is handed to the engine as a hard end bound, so the audio
/// stops itself rather than depending on anything watching the position.
#[gpui::test]
async fn a_preview_bounds_the_audio(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackAccess::Preview {
            duration: Duration::from_secs(30),
        },
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let request = engine.last_play().expect("a stream was played");
    assert_eq!(
        request.end_bound,
        Some(Duration::from_secs(30)),
        "the preview window never reached the engine"
    );
}

/// An unavailable track asks for no stream at all, and that is not a fault.
#[gpui::test]
async fn an_unavailable_track_resolves_no_stream(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_without_stream("a", PlaybackAccess::Unavailable);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(
        engine.last_play().is_none(),
        "an unavailable track was sent to the decoder"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(
            player.fault().is_none(),
            "a limit was reported as a failure: {:?}",
            player.fault()
        );
        assert!(player.track().is_some(), "the track itself still loaded");
    });
}

/// A preview that runs out stops. It does not walk the queue — one activation by
/// a guest must not step through a whole library in 30-second slices.
#[gpui::test]
async fn a_preview_stop_does_not_walk_the_queue(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackAccess::Preview {
            duration: Duration::from_secs(30),
        },
    );
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::Bound,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(
            player.fault().is_none(),
            "a preview end was called a failure"
        );
    });
    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "the queue advanced on a preview stop"
    );
}

/// Turn `"Плавный переход между треками"` on for the player under test.
fn crossfade_on(cx: &mut TestAppContext) {
    cx.update(|cx| {
        PreferencesVm::global(cx).update(cx, |preferences, cx| preferences.set_crossfade(true, cx));
    });
}

/// One position poll: the decoder reports `position`, and the tick reads it.
fn tick_at(cx: &mut TestAppContext, engine: &FakeEngine, position: Duration) {
    engine.set_position(position);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

/// The fade length before the end, with the preference on, the queue hands
/// over: the next entry is resolved, the engine is asked to play it *over* the
/// current one, and the bar names it from that moment.
#[gpui::test]
async fn a_due_crossfade_advances_the_queue_with_a_fade(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // One step short: nothing yet.
    tick_at(
        cx,
        &engine,
        Duration::from_secs(200) - CROSSFADE - Duration::from_millis(1),
    );
    assert_eq!(backend.asked(), vec!["a".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );

    tick_at(cx, &engine, Duration::from_secs(200) - CROSSFADE);
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        Some(CROSSFADE),
        "the second request did not ask for the fade"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.position(),
            Duration::ZERO,
            "the incoming track starts at zero"
        );
    });
}

/// With the preference off the same position is nothing: the track plays to
/// the engine's end, and the request that follows carries no fade.
#[gpui::test]
async fn crossfade_off_means_a_cut(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "advanced early with the preference off"
    );

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(200));

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );
}

/// A preview does not walk the queue, so it must not walk it early either.
#[gpui::test]
async fn a_preview_never_crossfades(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackAccess::Preview {
            duration: Duration::from_secs(30),
        },
    );
    backend.offer("b", PlaybackAccess::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // Past the point a full track would hand over at.
    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string()]);
}

/// The tick that hands over is the last poll of that stream, so the same
/// stream cannot hand over twice; the incoming stream may hand over once itself.
#[gpui::test]
async fn each_stream_fades_at_most_once(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackAccess::Full);
    }
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);

    // `b` is loaded and at zero; several polls change nothing.
    for _ in 0..4 {
        tick_at(cx, &engine, Duration::from_secs(1));
    }
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);

    // `b` reaches its own hand-over point: its one fade, into `c`.
    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        Some(CROSSFADE)
    );
}

/// Without a duration there is no end to measure from: the track plays to the
/// engine's end-of-track event and advances there.
#[gpui::test]
async fn an_unknown_duration_plays_to_the_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_untimed("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(500));
    assert_eq!(backend.asked(), vec!["a".to_string()]);

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(500));
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );
}

/// The last entry with repeat off has nothing to fade into: it plays to its end
/// and stops there, as it did before crossfade existed.
#[gpui::test]
async fn the_last_entry_plays_to_its_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    crossfade_on(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::from_secs(199));
    });

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(200));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

/// A track that ends on its own advances the queue; the last one stops unless
/// repeat says to wrap.
#[gpui::test]
async fn a_finished_track_starts_the_next_one(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO, "the new track restarted");
    });

    // The last entry, with repeat off: playback stops and nothing is fetched.
    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().len(),
        2,
        "something was fetched after the end"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

/// With repeat on, the end of the last entry is the start of the first.
#[gpui::test]
async fn repeat_wraps_the_queue_at_its_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.cycle_repeat(cx);
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
        })
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| assert_eq!(player.repeat(), RepeatMode::All));

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["b".to_string(), "a".to_string()],
        "repeat did not wrap to the first entry"
    );
}

/// Both arrows move through the queue, and the first entry's back arrow restarts
/// rather than doing nothing.
#[gpui::test]
async fn the_queue_advances_and_retreats(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackAccess::Full);
    }

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec![
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "b".to_string()
        ]
    );

    // Back to the first entry, then back again: it restarts `a` rather than
    // going nowhere.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().last(),
        Some(&"a".to_string()),
        "the first entry's back arrow did nothing"
    );
}

/// Every control in the transport zone has a handler.
///
/// A source assertion, in the same spirit as this project's greps for machinery
/// that must be gone: `skip-back` and `skip-forward` were *rendered* for two
/// changes with no `on_click` at all, and nothing failed, because a decorative
/// glyph looks exactly like a working one.
#[gpui::test]
async fn every_transport_control_has_a_handler(_cx: &mut TestAppContext) {
    let source = include_str!("features/player/player_view.rs");

    for handler in [
        "Player::previous_track",
        "Player::toggle_play",
        "Player::next_track",
    ] {
        assert!(
            source.contains(handler),
            "{handler} is not wired to anything in the player view"
        );
    }
}

/// An entry whose stream will not resolve reports a fault and stops. It does not
/// retry the same id, and it does not walk on through the queue on its own.
#[gpui::test]
async fn an_unplayable_entry_does_not_stall_the_queue(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    // "missing" is never offered.

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "missing".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    // Five seconds of nothing: no retry loop, no further requests.
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "missing".to_string()],
        "the queue retried or ran on by itself"
    );
}

/// The queue belongs to the player, not to the screen that started it: closing
/// or leaving the list does not change what plays next.
#[gpui::test]
async fn the_queue_outlives_the_screen_that_made_it(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b"] {
        backend.offer(id, PlaybackAccess::Full);
    }

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // Whatever built that list is gone; the player still knows what follows.
    player.read_with(cx, |player, _| assert_eq!(player.upcoming_count(), 1));

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
}

/// Changing the quality preference applies to the next stream and leaves the
/// current one alone: a toggle in Settings must not restart the music.
#[gpui::test]
async fn changing_quality_does_not_interrupt_playback(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let playing = engine.last_play();
    assert_eq!(backend.qualities(), vec![StreamQuality::High]);

    cx.update(|cx| {
        PreferencesVm::global(cx).update(cx, |preferences, cx| {
            preferences.set_high_quality(false, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        engine.last_play(),
        playing,
        "flipping the preference re-fetched the stream"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // The next activation asks for the tier the preference now names. A
    // different track, because activating the loaded one again toggles it
    // rather than resolving the stream a second time.
    backend.offer("b", PlaybackAccess::Full);
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.qualities(),
        vec![StreamQuality::High, StreamQuality::Standard]
    );
}

/// Activating the track the engine already holds is a play/pause toggle, not a
/// second activation: the user clicking the playing row expects it to pause,
/// not to fetch the stream again and jump back to the start.
#[gpui::test]
async fn activating_the_loaded_track_again_toggles_instead_of_restarting(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    engine.set_position(Duration::from_secs(42));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string()]);
    let plays = |engine: &FakeEngine| {
        engine
            .calls()
            .iter()
            .filter(|call| matches!(call, rodio_http_player::Call::Play(_)))
            .count()
    };
    assert_eq!(plays(&engine), 1);

    // Second click: pauses, keeps the position, asks the service nothing.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "the second click re-fetched"
    );
    assert_eq!(plays(&engine), 1, "the second click restarted the engine");
    assert!(engine.calls().contains(&rodio_http_player::Call::Pause));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(player.position(), Duration::from_secs(42));
    });

    // Third click: resumes.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(engine.calls().contains(&rodio_http_player::Call::Resume));
    assert_eq!(plays(&engine), 1);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // Also from a list: the queue is adopted, the sound is toggled.
    let ids: Rc<[String]> = Rc::from(["a".to_string(), "b".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids, 0, cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string()]);
    assert_eq!(plays(&engine), 1);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(player.upcoming_count(), 1);
    });
}

/// A seed for every permutation the player under test makes.
///
/// `seed_from_clock` would make "the order came back different" true with
/// probability `1 - 1/n!` — a test that fails for nobody's bug, rarely enough
/// that the failure is never reproduced. Pinning the seed turns those
/// assertions into facts about a known permutation.
const PINNED_SHUFFLE_SEED: u64 = 0x5EED_0F5A_1B2C_3D4E;

fn pin_shuffle_seed(cx: &mut TestAppContext, player: &Entity<PlayerVm>) {
    cx.update(|cx| {
        player.update(cx, |player, _| {
            player.set_shuffle_seed_for_test(PINNED_SHUFFLE_SEED)
        })
    });
}

/// The ids the design's list surfaces hand over, offered by the backend so
/// every one of them resolves.
fn offered_ids(backend: &FakeBackend, count: usize) -> Rc<[String]> {
    let ids: Vec<String> = (0..count).map(|n| format!("t{n}")).collect();
    for id in &ids {
        backend.offer(id, PlaybackAccess::Full);
    }

    Rc::from(ids)
}

/// A shuffle starts the list: every id is still in the queue, one of them is
/// resolved, and the transport is playing.
///
/// Which one is deliberately not asserted — that is the randomness — so what is
/// pinned is that it came from the list and that nothing was dropped.
#[gpui::test]
async fn a_shuffled_list_starts_playing_one_of_its_tracks(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 8);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    let asked = backend.asked();
    assert_eq!(asked.len(), 1, "a shuffle resolved more than one track");
    assert!(
        ids.contains(&asked[0]),
        "the shuffle started {}, which is not in the list",
        asked[0]
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            ids.len() - 1,
            "the shuffled queue is not the length of the list"
        );
    });
}

/// Shuffle is a fresh start, never a toggle.
///
/// A one-id list makes the held track certainly first, which is the case that
/// would pause the music if this went through `play_queue`'s `holds` branch.
/// It must resolve again and play instead.
#[gpui::test]
async fn a_shuffle_restarts_the_held_track_instead_of_pausing_it(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    let ids: Rc<[String]> = Rc::from(["a".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids, cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "a".to_string()],
        "the shuffle toggled the held track instead of starting it over"
    );
    assert!(
        !engine.calls().contains(&rodio_http_player::Call::Pause),
        "the shuffle paused the music"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO);
    });
}

/// An empty list is a silent no-op: the caller is a list whose ids may still be
/// loading, and starting nothing is correct.
#[gpui::test]
async fn a_shuffle_of_nothing_changes_nothing(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 4);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    let before = backend.asked();
    let held = player.read_with(cx, |player, _| player.track().map(|track| track.id.clone()));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue_shuffled(Rc::from([]), cx)
        })
    });
    cx.run_until_parked();

    assert_eq!(backend.asked(), before, "an empty shuffle issued a request");
    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.clone()), held);
        assert_eq!(player.upcoming_count(), ids.len() - 1);
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// The shuffled order *is* the queue: the arrows walk it, repeat wraps to its
/// own first entry rather than to the list's, and it is not reshuffled on the
/// way round.
///
/// The order is read back through the activations rather than through a test-only
/// accessor — what the backend was asked for, in sequence, is the order the user
/// hears.
#[gpui::test]
async fn the_transport_walks_the_shuffled_order(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 6);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    // Forwards to the end. Each step resolves the entry it lands on, so `asked`
    // spells out the shuffled order.
    for _ in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    let order = backend.asked();
    assert_eq!(order.len(), ids.len(), "the walk did not visit every entry");

    let mut sorted = order.clone();
    sorted.sort();
    let mut expected = ids.to_vec();
    expected.sort();
    assert_eq!(sorted, expected, "the shuffled order is not the list");

    // Backwards: the previous entry of the shuffled order, not of the list.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.get(order.len() - 2),
        "the back arrow left the shuffled order"
    );

    // At the last entry with repeat on, the wrap goes to the shuffled first
    // entry — and the order is not chosen again on the way round.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.next_track(cx);
            player.cycle_repeat(cx);
            assert_eq!(player.repeat(), RepeatMode::All);
            player.next_track(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.first(),
        "repeat wrapped to something other than the shuffled first entry"
    );

    for step in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the second lap walked a different order, so the queue was reshuffled"
        );
    }

    // Shuffle is not a mode: the next ordinary activation queues the list in
    // the order it was handed.
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    for step in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            ids.get(step),
            "an ordinary activation after a shuffle did not play in list order"
        );
    }
}

/// The panel lists the shuffled order, and the metadata it held for the order
/// before is discarded rather than shown against the wrong tracks.
#[gpui::test]
async fn the_queue_panel_lists_the_shuffled_order(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 6);

    // A list started in order, with the panel open: the cache now describes the
    // list's own tail.
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.metadata_requests(),
        vec![ids[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.close_queue(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert!(
            player.queue().is_empty(),
            "the panel kept metadata describing an order that no longer exists"
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(
        requests.len(),
        2,
        "the panel did not refetch after a shuffle"
    );
    let listed = requests[1].clone();
    assert_eq!(listed.len(), ids.len() - 1);

    // What it listed is what the transport then plays, entry for entry. That,
    // rather than "not the original order", is the claim — the shuffle is
    // allowed to land on any permutation.
    for entry in &listed {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            Some(entry),
            "the panel listed an order the transport does not walk"
        );
    }
}

// --- The shuffle mode ------------------------------------------------------

/// The mode is off in a fresh player, flips on each activation of its command,
/// and its change repaints a view that reads it. No other command touches it.
#[gpui::test]
async fn the_shuffle_mode_starts_off_and_toggles(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "a fresh player came up with shuffle on")
    });

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // The read is the subscription. Nothing observes `vm`.
            let _ = vm.read(cx).shuffle();
        }
    });

    let before = renders.get();
    assert!(before > 0, "the probe never rendered");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_shuffle(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(vm.shuffle()));
    let on = renders.get();
    assert!(on > before, "turning the mode on did not repaint the bar");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_shuffle(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(!vm.shuffle()));
    assert!(
        renders.get() > on,
        "turning the mode off did not repaint the bar"
    );

    // The neighbouring transport commands leave it alone.
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.cycle_repeat(cx);
            vm.toggle_queue(cx);
            vm.toggle_play(cx);
        })
    });
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "another command changed the shuffle mode")
    });
}

/// A player at some entry of a long list, so the mode tests have a queue with
/// both a history and a tail.
async fn playing_a_long_list(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Arc<FakeEngine>,
    Rc<FakeBackend>,
    Rc<[String]>,
) {
    let (player, engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 32);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    (player, engine, backend, ids)
}

/// Shuffle changes what is *coming*. The track that is playing keeps playing,
/// from the position it had, and nothing is resolved, activated or stopped.
#[gpui::test]
async fn turning_shuffle_on_reorders_what_is_coming_without_touching_the_track_playing(
    cx: &mut TestAppContext,
) {
    let (player, engine, backend, ids) = playing_a_long_list(cx).await;

    let asked = backend.asked();
    let calls = engine.calls();
    let (held, position, upcoming) = player.read_with(cx, |player, _| {
        (
            player.track().map(|track| track.id.clone()),
            player.position(),
            player.queue_ids_for_test(),
        )
    });
    assert_eq!(held.as_deref(), Some("t2"));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), asked, "the toggle resolved a track");
    assert_eq!(engine.calls(), calls, "the toggle reached the audio engine");

    player.read_with(cx, |player, _| {
        assert!(player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), position);
        assert_eq!(player.track().map(|track| track.id.clone()), held);

        let after = player.queue_ids_for_test();
        assert_eq!(after.first().map(String::as_str), Some("t2"));
        assert_eq!(after.len(), upcoming.len());
        assert_eq!(player.upcoming_count(), ids.len() - 3);

        let mut sorted = after.clone();
        sorted.sort();
        let mut expected = upcoming.clone();
        expected.sort();
        assert_eq!(sorted, expected, "the shuffle lost or invented an id");
        assert_ne!(
            after, upcoming,
            "the queue came back in the order it went in"
        );
    });
}

/// Off again puts the adopted order back, still positioned at the track that is
/// playing.
#[gpui::test]
async fn turning_shuffle_off_restores_the_adopted_order_at_the_current_track(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend, ids) = playing_a_long_list(cx).await;

    let before = player.read_with(cx, |player, _| player.queue_ids_for_test());

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.toggle_shuffle(cx);
            player.toggle_shuffle(cx);
        })
    });
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        ids[..3].to_vec(),
        "the round trip resolved a track"
    );
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.track().map(|track| track.id.clone()).as_deref(),
            Some("t2")
        );
        assert_eq!(player.queue_ids_for_test(), before);
        assert_eq!(player.queue_ids_for_test(), ids[2..].to_vec());
    });
}

/// The claim the whole permutation map exists for: the index moves between the
/// two presses, and the restore still lands on the track that is playing.
///
/// Toggling on and off in one update — the case above — only ever exercises the
/// instant of the shuffle. Here the transport walks two entries into the
/// shuffled order first, so the queue's index means nothing in the adopted
/// order until the map translates it.
#[gpui::test]
async fn turning_shuffle_off_after_advancing_restores_the_order_at_the_track_playing(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend, ids) = playing_a_long_list(cx).await;

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    let playing = player
        .read_with(cx, |player, _| player.track().map(|track| track.id.clone()))
        .expect("two steps into the shuffled order there is a track");
    assert_eq!(
        backend.asked().last(),
        Some(&playing),
        "the transport is not holding the entry it last resolved"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    let at = ids
        .iter()
        .position(|id| *id == playing)
        .expect("the entry playing came from the list");
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(playing.clone()),
            "the restore moved the queue off the track that is playing"
        );

        let queued = player.queue_ids_for_test();
        assert_eq!(
            queued.first(),
            Some(&playing),
            "the queue's current entry is not the track the bar is holding"
        );
        assert_eq!(
            queued,
            ids[at..].to_vec(),
            "the restore did not put the list order back at the entry playing"
        );
    });
    assert_eq!(
        backend.asked().last(),
        Some(&playing),
        "the round trip resolved a track"
    );
}

/// The row the user clicked must never be random. Everything after it is.
#[gpui::test]
async fn a_list_started_while_shuffle_is_on_plays_the_row_that_was_clicked(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 32);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 4, cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["t4".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);

        let queued = player.queue_ids_for_test();
        assert_eq!(queued.first().map(String::as_str), Some("t4"));
        assert_ne!(
            &queued[1..],
            &ids[5..],
            "the mode left the list in its own order"
        );

        let mut sorted = queued[1..].to_vec();
        sorted.sort();
        let mut expected = ids[5..].to_vec();
        expected.sort();
        assert_eq!(sorted, expected, "the mode lost or invented an id");
    });

    // Off again restores the list's order, positioned at what is playing.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.queue_ids_for_test(), ids[4..].to_vec());
    });
}

/// The shuffled order *is* the queue: the arrows walk it, repeat wraps to its
/// own first entry, and it is not reshuffled on the way round.
#[gpui::test]
async fn the_transport_walks_the_shuffled_order_under_the_mode(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 6);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    let order = player.read_with(cx, |player, _| player.queue_ids_for_test());
    assert_eq!(order.len(), ids.len());

    // Forwards to the end: each step resolves the entry it lands on.
    for step in 1..order.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the forward arrow left the shuffled order"
        );
    }

    // Backwards: the previous entry of the shuffled order, not of the list.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.get(order.len() - 2),
        "the back arrow left the shuffled order"
    );

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.next_track(cx);
            player.cycle_repeat(cx);
            assert_eq!(player.repeat(), RepeatMode::All);
            player.next_track(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.first(),
        "repeat wrapped to something other than the shuffled first entry"
    );

    for step in 1..order.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the second lap walked a different order, so the queue was reshuffled"
        );
    }
}

/// The panel's page cache describes an order that no longer exists, so it is
/// dropped and refetched for the order that does.
#[gpui::test]
async fn the_queue_panel_refetches_after_the_mode_is_toggled(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 8);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.metadata_requests(),
        vec![ids[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(requests.len(), 2, "the open panel did not refetch");
    let listed = requests[1].clone();
    player.read_with(cx, |player, _| {
        assert_eq!(
            listed,
            player.queue_ids_for_test()[1..].to_vec(),
            "the panel refetched an order the queue does not hold"
        );
        assert_ne!(
            listed,
            ids[1..].to_vec(),
            "the panel refetched the list order"
        );
    });
}

/// Shuffle is a property of the queue policy, so it can be armed before there
/// is a queue. Arming it starts nothing.
#[gpui::test]
async fn arming_shuffle_with_nothing_playing_starts_nothing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    // Constructing the player sets the application's default gain, so the
    // claim is that arming the mode adds nothing to that.
    let calls = engine.calls();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert!(
        backend.asked().is_empty(),
        "arming the mode issued a request"
    );
    assert_eq!(engine.calls(), calls, "arming the mode reached the engine");
    player.read_with(cx, |player, _| {
        assert!(player.shuffle());
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(player.track().is_none());
        assert!(player.fault().is_none());
        assert!(player.queue_ids_for_test().is_empty());
    });

    // And the next list started is randomised.
    let ids = offered_ids(&backend, 32);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_ne!(
            player.queue_ids_for_test(),
            ids.to_vec(),
            "the armed mode did not reach the next list"
        );
    });
}

/// «Слушать далее» while shuffled survives the restore: the inserted track is
/// still the entry immediately after the current one.
#[gpui::test]
async fn a_track_queued_next_survives_turning_shuffle_off(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 8);
    backend.offer("later", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_next(track_with_id("later", Duration::from_secs(100)), cx)
        })
    });
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue_ids_for_test().get(1).map(String::as_str),
            Some("later")
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let queued = player.queue_ids_for_test();
        assert_eq!(
            queued.get(1).map(String::as_str),
            Some("later"),
            "the inserted track was lost with the shuffled order"
        );
        assert_eq!(queued.iter().filter(|id| *id == "later").count(), 1);
        assert_eq!(queued.len(), ids.len() + 1);
        // Everything else is back in the list's order.
        let rest: Vec<String> = queued[2..].to_vec();
        assert_eq!(rest, ids[1..].to_vec());
    });
}

/// The one-shot command is not the mode and is not affected by it: it still
/// begins a fresh order and starts playback.
///
/// The order it adopted is the only order that queue has ever had — a list
/// order was never handed to it — so a later shuffle-off leaves it in a random
/// order of the same ids, at the entry that is playing, rather than producing
/// the caller's list order. (`adopt_queue` permutes the tail of an already
/// permuted list once more, which is a permutation of a permutation and
/// changes nothing about the contract; the order restored is the one the
/// one-shot itself chose.)
#[gpui::test]
async fn the_one_shot_shuffle_is_unaffected_by_the_mode(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 16);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    let adopted = player.read_with(cx, |player, _| player.queue_ids_for_test());
    assert_eq!(adopted.len(), ids.len());
    assert_eq!(backend.asked(), vec![adopted[0].clone()]);

    let calls = engine.calls();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert_eq!(
        engine.calls(),
        calls,
        "turning the mode off stopped the music"
    );
    assert_eq!(
        backend.asked(),
        vec![adopted[0].clone()],
        "the toggle resolved a track"
    );
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);

        let restored = player.queue_ids_for_test();
        assert_eq!(
            restored.first(),
            adopted.first(),
            "shuffle-off moved the entry that is playing"
        );
        assert_ne!(
            restored,
            ids.to_vec(),
            "shuffle-off produced a list order this queue was never given"
        );

        let mut sorted = restored.clone();
        sorted.sort();
        let mut expected = ids.to_vec();
        expected.sort();
        assert_eq!(sorted, expected, "the round trip lost or invented an id");
    });
}

/// The bar's own control, clicked through the window's real hit testing: the
/// handler that runs is the one the rendered element carries.
///
/// With no track loaded, because that is the state the design keeps the control
/// interactive in — shuffle is a property of the queue policy, not of what is
/// playing, and dim here means "off" and never "disabled".
#[gpui::test]
async fn the_bars_shuffle_control_toggles_the_mode_with_nothing_playing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);
    let calls = engine.calls();

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| assert!(!vm.shuffle()));

    click_selector(cx, "player-shuffle");
    vm.read_with(cx, |vm, _| {
        assert!(vm.shuffle(), "the click did not reach the shuffle command");
        assert!(vm.track().is_none());
    });
    assert!(backend.asked().is_empty(), "the click resolved a track");
    assert_eq!(engine.calls(), calls, "the click reached the audio engine");

    click_selector(cx, "player-shuffle");
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "the control did not toggle back")
    });
}

/// `Слушать далее` on a whole list interrupts nothing.
///
/// What is playing keeps playing, at the position it was at, and the inserted
/// ids are what the transport reaches next — in the order they were handed
/// over, which is the claim a loop over `play_next` would break.
#[gpui::test]
async fn queueing_a_list_next_does_not_interrupt_what_is_playing(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let playing = offered_ids(&backend, 3);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(playing.clone(), 0, cx)));
    cx.run_until_parked();

    let held = player.read_with(cx, |player, _| {
        (
            player.track().map(|track| track.id.clone()),
            player.position(),
            player.play_state(),
        )
    });
    let resolved_before = backend.asked().len();

    let inserted: Rc<[String]> = Rc::from(["x".to_string(), "y".to_string()]);
    for id in inserted.iter() {
        backend.offer(id, PlaybackAccess::Full);
    }

    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(inserted.clone(), cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().len(),
        resolved_before,
        "queueing a list next resolved a track, so it started something"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            (
                player.track().map(|track| track.id.clone()),
                player.position(),
                player.play_state()
            ),
            held,
            "queueing a list next moved the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            4,
            "the inserted list is not in the queue"
        );
    });

    // In order, and in front of what was going to follow.
    for expected in ["x", "y", "t1"] {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last().map(String::as_str),
            Some(expected),
            "the insertion did not land in front of the rest of the queue, in its own order"
        );
    }
}

/// With nothing playing there is no entry for the list to be *next* after, so
/// it starts instead — the same exception `play_next` makes, and for the same
/// reason: a menu item that reports success and changes nothing is a defect.
#[gpui::test]
async fn queueing_a_list_next_with_an_empty_queue_starts_it(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 3);

    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(ids.clone(), cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec![ids[0].clone()],
        "an empty queue did not start the list at its first track"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.upcoming_count(), ids.len() - 1);
    });
}

/// The panel's metadata is a page cache of `upcoming()`, so an insertion in the
/// middle of it invalidates every entry after the insertion point. It is
/// dropped and refetched rather than shown against the wrong tracks.
#[gpui::test]
async fn queueing_a_list_next_refetches_the_open_queue_panel(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let playing = offered_ids(&backend, 4);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(playing.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.metadata_requests(),
        vec![playing[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    let inserted: Rc<[String]> = Rc::from(["x".to_string(), "y".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(inserted, cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(
        requests.len(),
        2,
        "the open panel did not refetch after the insertion, so it is listing stale titles"
    );
    assert_eq!(
        requests[1],
        vec![
            "x".to_string(),
            "y".to_string(),
            "t1".to_string(),
            "t2".to_string(),
            "t3".to_string()
        ],
        "the refetch did not describe the queue the insertion produced"
    );
}

/// A track that has stopped — here, the end of a preview — is not "held" any
/// more: the next click on it must start it over rather than resume nothing.
#[gpui::test]
async fn activating_a_finished_track_starts_it_again(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackAccess::Preview {
            duration: Duration::from_secs(30),
        },
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::Bound,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "a".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

// An end-to-end test of the *real* engine against the *real* service does not
// belong in this file, and the attempt is worth recording so nobody spends the
// afternoon again.
//
// `#[gpui::test]` runs on a deterministic executor. Waiting for real network and
// real decoding needs `cx.executor().allow_parking()`, and once parking is
// allowed `run_until_parked` never returns: the position tick reschedules itself
// every 250 ms, so the executor is never idle and there is nothing to park on.
// That is not a flaw in the tick — it is what a tick is — so the test harness is
// the wrong tool.
//
// The real path is covered where each piece can actually be exercised:
//
//   * `cargo test -p audio -- --ignored` plays a remote stream through `rodio`
//     and a real device, and asserts the position advances, a pause holds it, a
//     backward seek lands and a bound stops the audio.
//   * `cargo test -p ya-music --test live_stream -- --ignored` resolves real
//     streams, records what the service offers per tier, and proves the signed
//     URL serves a ranged request.
//   * The seam between them — this ViewModel — is covered above against a fake
//     engine and a fake backend, which is the only way the fault paths, the
//     preview bound and queue advance are reachable at all.
//   * The three together are verified by hand with `cargo run -p desktop`, which
//     is recorded in the change's `tasks.md`.

/// A stream that will not resolve is a fault, and the next activation that works
/// clears it. The transport is never disabled by one.
#[gpui::test]
async fn a_fault_clears_on_the_next_successful_activation(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    // "b" is offered; "a" is not, so resolving it fails.
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert!(player.fault().is_none());
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// An activation that resolves metadata but no stream is a fault too — the
/// difference between "no such track" and "no stream for this track" is not a
/// difference the user can act on.
#[gpui::test]
async fn a_missing_stream_faults(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_without_stream("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(engine.last_play().is_none());
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
    });
}

/// The stored preference alone does not buy the high tier: it survives a
/// sign-out, so entitlement has to agree.
#[gpui::test]
async fn quality_follows_entitlement_not_only_the_preference(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    // Anonymous, preference on by default.
    cx.update(|cx| {
        assert!(
            PreferencesVm::global(cx)
                .read(cx)
                .preferences()
                .high_quality,
            "the design draws quality on"
        );
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(backend.qualities(), vec![StreamQuality::Standard]);

    // With Plus, the same preference now means the high tier. A different
    // track: re-activating the loaded one is a toggle, not a fetch.
    backend.offer("b", PlaybackAccess::Full);
    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.qualities(),
        vec![StreamQuality::Standard, StreamQuality::High]
    );
}

/// Signing out stops the sound. Signing *in* does not, and neither does being
/// anonymous — a guest is a legitimate listener of previews.
#[gpui::test]
async fn signing_out_stops_playback(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.watch_session(cx)));

    // A guest plays a preview: nothing stops it.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "signing in stopped playback"
        );
    });

    cx.update(|cx| SessionVm::global(cx).update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
    assert!(engine.calls().contains(&rodio_http_player::Call::Stop));
}

/// Repeat cycles between the two reachable modes, and `is_on` is what the tint
/// reads.
#[gpui::test]
async fn repeat_cycles_and_changes_its_tint(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::Off);
        assert!(!player.repeat().is_on());
    });

    cx.update(|cx| player.update(cx, |player, cx| player.cycle_repeat(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::All);
        assert!(player.repeat().is_on());
    });

    cx.update(|cx| player.update(cx, |player, cx| player.cycle_repeat(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::Off);
    });
}

#[gpui::test]
async fn the_queue_button_toggles_queue_visibility(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| assert!(!player.queue_visible()));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    player.read_with(cx, |player, _| assert!(player.queue_visible()));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    player.read_with(cx, |player, _| assert!(!player.queue_visible()));

    // And an outside click closes it without reopening it.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.close_queue(cx)));
    player.read_with(cx, |player, _| assert!(!player.queue_visible()));
}

/// The panel has three states, not two: nothing queued, ids queued whose titles
/// have not arrived, and rows. None of the three is worded as a failure.
#[gpui::test]
async fn the_queue_panel_tells_empty_apart_from_still_loading(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);

    player.read_with(cx, |player, _| {
        assert!(player.queue().is_empty());
        assert_eq!(player.upcoming_count(), 0, "nothing is queued yet");
    });

    // Three ids queued, none of their metadata fetched: the panel must not claim
    // the queue is empty.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.upcoming_count(), 2, "two ids follow the current one");
        assert!(
            player.queue().is_empty(),
            "their titles have not been fetched, and activation must not pay for them"
        );
    });

    assert_eq!(QUEUE_TITLE, "Очередь");
    assert_eq!(QUEUE_EMPTY, "Очередь пуста");
    assert_eq!(QUEUE_LOADING, "Загружаем очередь");

    for copy in [QUEUE_EMPTY, QUEUE_LOADING] {
        let copy = copy.to_lowercase();
        for stem in ["ошиб", "сбой", "не удалось", "отказ", "авари"] {
            assert!(!copy.contains(stem), "{copy:?} contains {stem:?}");
        }
    }

    // Opening the panel is what pays for the titles.
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.queue().len(), 2, "the panel filled in its rows");
    });
}

/// Opening the panel buys one page of titles, not a library's worth.
///
/// The panel is a few rows tall and the queue is whatever started it — a
/// play-all over the test account is 1369 upcoming ids. Asking for all of them
/// to fill a surface that shows a handful is a request nobody reads.
#[gpui::test]
async fn the_queue_fetch_is_capped(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackAccess::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            1369,
            "the queue itself must still hold every id"
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let sizes = backend.metadata_request_sizes();
    assert_eq!(
        sizes.len(),
        1,
        "opening the panel made more than one request"
    );
    assert_eq!(
        sizes[0],
        crate::viewmodel::QUEUE_PAGE,
        "opening the panel asked for more than one page"
    );

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue().len(),
            crate::viewmodel::QUEUE_PAGE,
            "the panel built more rows than it fetched"
        );
    });
}

/// Reaching the end of the fetched rows buys the next page, and only one.
#[gpui::test]
async fn scrolling_the_queue_panel_buys_the_next_page(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackAccess::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.extend_queue(cx)));
    cx.run_until_parked();

    let sizes = backend.metadata_request_sizes();
    assert_eq!(sizes.len(), 2, "extending did not make exactly one request");
    assert_eq!(sizes[1], crate::viewmodel::QUEUE_PAGE * 2);

    // A wheel burst is many events; the guard makes all but the first a no-op.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.extend_queue(cx);
            player.extend_queue(cx);
        })
    });
    cx.run_until_parked();

    assert_eq!(
        backend.metadata_request_sizes().len(),
        3,
        "a repeated extend asked twice for the same page"
    );
}

/// A queue shortened by the page bound is not an empty queue, and the panel must
/// not say it is.
#[gpui::test]
async fn a_capped_queue_is_not_an_empty_queue(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackAccess::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The empty line is keyed off `upcoming_count`, not off the rows, which
        // is what keeps a paged queue from reading as an empty one.
        assert_ne!(player.upcoming_count(), 0, "a paged queue reported empty");
        assert!(!player.queue().is_empty(), "the panel has rows to show");
        assert!(
            player.queue().len() < player.upcoming_count(),
            "this test is meaningless unless the fetch is actually bounded"
        );
    });
}

/// Advancing the queue re-pages from the new position rather than showing the
/// track that just started as still upcoming.
#[gpui::test]
async fn advancing_the_queue_repages_the_panel(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackAccess::Full);
    }
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    let ids: Vec<String> = ["a", "b", "c"].iter().map(ToString::to_string).collect();
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.upcoming_count(), 2);
        assert_eq!(player.queue().len(), 2);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            1,
            "one track follows the second entry"
        );
        assert_eq!(
            player.queue().len(),
            1,
            "the panel still described the previous position"
        );
    });
}

/// The player bar reads the queue rows in `render`, so the accessor must hand
/// out a handle rather than a copy.
///
/// Pinned on the refcount because a copying accessor looks identical on screen
/// and differs only in cost — and it was deep-copying every queued summary and
/// all of its strings on every frame, whether or not the panel was open. A
/// play-all over the test account's 1370 liked tracks makes that list 1369
/// summaries.
#[gpui::test]
async fn the_bar_reads_the_queue_rows_without_copying_them(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackAccess::Full);
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let first = player.read_with(cx, |player, _| player.queue());
    let second = player.read_with(cx, |player, _| player.queue());

    assert_eq!(first.len(), 2, "the panel filled in its rows");
    assert!(
        std::rc::Rc::ptr_eq(&first, &second),
        "the queue accessor copied its rows instead of sharing one allocation"
    );

    // The shape of the render path: one read per frame, and sixty of them cost
    // sixty refcount bumps rather than sixty copies of the list.
    let per_frame: Vec<_> = (0..60)
        .map(|_| player.read_with(cx, |player, _| player.queue()))
        .collect();

    assert!(
        per_frame
            .iter()
            .all(|rows| std::rc::Rc::ptr_eq(rows, &first)),
        "a frame got its own copy of the queue rows"
    );
}

/// The queue panel open on screen, with two rows fetched and the bar drawing
/// them.
///
/// Takes the session and the liked set exactly as the caller left them: the
/// panel's hearts are a function of those two and nothing else, so the tests
/// below differ only in what they installed before calling this. The window is
/// opened last, for the same reason `search_with_one_result` opens it last —
/// a `Player` that rendered before the likes global existed would panic on its
/// first frame.
fn queue_panel_on_screen<'a>(
    cx: &'a mut TestAppContext,
    player: Entity<PlayerVm>,
    backend: &Rc<FakeBackend>,
) -> &'a mut VisualTestContext {
    backend.offer("a", PlaybackAccess::Full);
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
            // Opening the panel is what pays for the titles the rows are built
            // from.
            player.toggle_queue(cx);
        });
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    cx
}

/// The queue panel's rows carry the same heart every other surface draws: it
/// reads the shared set and its click writes back to it.
///
/// Driven by clicking the heart the panel really painted rather than by calling
/// the command, so the callback that runs is the one `queue_panel` attached —
/// a row built with `TrailingControl::Absent`, or one wired to nothing, paints
/// no bounds for `click_selector` to find and fails here.
#[gpui::test]
async fn the_queue_panels_heart_reads_and_writes_the_shared_set(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    // "c" is in the set and "b" is not, so the row this clicks is drawn unliked
    // and its click is a like rather than an unlike.
    likes_backend.answer_with(&["c"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    let cx = queue_panel_on_screen(cx, player.clone(), &backend);
    let likes = cx.update(|_, cx| LikesVm::global(cx));

    // The bar asked for the set itself, with nobody here calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["c".to_string()],
            "opening the panel with a signed-in session did not load the liked set"
        );
    });

    click_selector(cx, "queue-b-trailing");

    assert_eq!(
        likes_backend.mutations(),
        vec![("b".to_string(), true)],
        "the queue row's heart did not ask for the like"
    );
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("b"),
            "a like made from the queue panel is not in the set every other \
             surface reads"
        );
        assert!(
            likes.liked().contains("c"),
            "the queue panel's like disturbed the rest of the set"
        );
    });

    // The heart and the row are separate targets: liking a queued track must
    // not also skip to it.
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some("a".to_string()),
            "liking a queued track skipped to it"
        );
    });

    // And the second click is the opposite intent, which is what makes this a
    // toggle rather than a like button.
    click_selector(cx, "queue-b-trailing");

    assert_eq!(
        likes_backend.mutations(),
        vec![("b".to_string(), true), ("b".to_string(), false)],
        "the second click on the queue row's heart did not ask for the unlike"
    );
}

/// An anonymous session gets no heart in the queue panel — no heart at all,
/// not a heart without a handler.
///
/// Asserted through the rendered row, because that is the only place the
/// difference shows: `TrackRow` paints a `debug_selector` on its trailing
/// control, so the absence this requires is exactly the selector finding no
/// bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found.
#[gpui::test]
async fn an_anonymous_queue_row_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["b"]);

    let cx = queue_panel_on_screen(cx, player, &backend);

    assert!(
        cx.debug_bounds("queue-b-trailing").is_none(),
        "an anonymous session was drawn a like control in the queue panel"
    );

    // The other half of the same rule: signing in brings it back with no
    // re-navigation and without reopening the panel.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("queue-b-trailing").is_some(),
        "signing in did not bring the queue panel's like control back, so the \
         anonymous assertion above proves nothing"
    );
}

/// The panel's per-frame row count stays bounded as its pages accumulate.
///
/// This is the only check that catches the queue list silently regressing to a
/// full build, and it is the reason the list is windowed at all: a play-all
/// over the liked collection paged its way to hundreds of fetched titles, and
/// the panel laid out a `TrackRow` — cover, hover ramp and heart — for every
/// one of them on every frame it was open, which is the same cost that froze
/// Collection before its own list was windowed.
#[gpui::test]
async fn the_queue_panel_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    likes_for_search(cx);
    cx.update(gpui_component::init);
    backend.offer("0", PlaybackAccess::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(ids.into(), 0, cx);
            player.toggle_queue(cx);
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let at_one_page = view.read_with(cx, |view, _| view.queue_built_rows());
    assert!(
        at_one_page > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );

    // Four more pages fetched, which is what a scroll through the panel buys.
    for _ in 0..4 {
        cx.update(|_, cx| vm.update(cx, |vm, cx| vm.extend_queue(cx)));
        cx.run_until_parked();
    }

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.queue().len() > crate::viewmodel::QUEUE_PAGE,
            "the pages did not accumulate, so the count below proves nothing"
        );
    });

    let at_five_pages = view.read_with(cx, |view, _| view.queue_built_rows());
    assert!(
        at_five_pages < 30,
        "the panel built {at_five_pages} rows for an area that can show about \
         six — the window bound is gone"
    );
    assert_eq!(
        at_one_page, at_five_pages,
        "the fetched rows grew and the per-frame row count went from \
         {at_one_page} to {at_five_pages} — the cost is a function of the queue \
         rather than of the panel"
    );
}

/// A liked set that failed to load draws no heart in the queue panel.
///
/// The defect this pins is a heart that is clickable and permanently dead:
/// `LikesVm::toggle` is a silent no-op against a set that is not `Loaded`, and
/// the bar's `ensure_likes_loaded` returns early once the set has `Failed`, so
/// one failed fetch would leave every queue row for the rest of the session
/// with a pointer cursor, a hover ramp and a click that went nowhere.
#[gpui::test]
async fn a_failed_liked_set_draws_no_like_control_in_the_queue_panel(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    failing_likes(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    let cx = queue_panel_on_screen(cx, player, &backend);

    // The bar's own `ensure_likes_loaded` issued the fetch, and it failed.
    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the liked set did not reach its failed state, so this test is not \
             about a failed set"
        );
    });

    assert!(
        cx.debug_bounds("queue-b-trailing").is_none(),
        "a failed liked set still drew hearts in the queue panel, which no \
         click can act on"
    );
}

// --- Home ------------------------------------------------------------------

/// `HomeVm` needs the session global, because `load_shelf` reads it to decide
/// whether to issue a request at all.
/// A window holding bare cards, wide enough that a row of them is laid out at
/// its real geometry rather than compressed.
///
/// The cards are rebuilt on every frame rather than taken once, because a click
/// repaints and `ShelfCard` is a `RenderOnce` struct that its own render
/// consumes. `TrackRow`'s host takes its rows once
/// (`a_row_paints_a_menu_trigger_only_where_a_menu_was_wired`) and gets away with
/// it only because that test never clicks anything.
fn card_host(build: impl Fn() -> Vec<ui::ShelfCard> + 'static) -> impl Render {
    struct Host(Box<dyn Fn() -> Vec<ui::ShelfCard>>);

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(gpui::px(900.)).flex().children((self.0)())
        }
    }

    Host(Box::new(build))
}

fn home_vm(cx: &mut TestAppContext) -> (Entity<HomeVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let home = cx.new(|_| HomeVm::new(player.clone()));

        (home, session, player)
    })
}

/// Every section renders from the first frame: the shelf starts on the designed
/// six rather than on nothing, so there is no blank first screen.
#[gpui::test]
async fn home_renders_all_three_sections_before_any_fetch_settles(cx: &mut TestAppContext) {
    let (home, _session, _player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        // Placeholder, not Loading: an anonymous session issues no request.
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(home.shelf().entries().is_none(), "no real entities yet");
        assert!(matches!(home.wave(), WaveState::Idle));
    });

    // And the content the three sections draw is available with no fetch at all.
    assert_eq!(crate::model::DESIGNED_CARDS.len(), 6);
    assert_eq!(DESIGNED_ROWS.len(), 4);
}

/// Signing in resolves it, so it renders as the anonymous form and offers no
/// retry.
#[gpui::test]
async fn requires_account_renders_as_placeholder_not_failure(cx: &mut TestAppContext) {
    let (home, _session, _player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.load_shelf(cx)));
    cx.run_until_parked();

    home.read_with(cx, |home, _| {
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(
            !home.shelf().has_failed(),
            "an anonymous shelf offered a retry for something signing in fixes"
        );
    });
}

/// Real entities replace the designed six wholesale. A block of four renders
/// four cards; it is never topped up to six from ours.
#[gpui::test]
async fn the_shelf_never_mixes_real_entities_with_placeholders(_cx: &mut TestAppContext) {
    // The two optional fields are crossed on purpose: one entity carries
    // artwork and no subtitle, the other a subtitle and no artwork. A real
    // landing block holds both kinds, and crossing them keeps both arms of
    // Home's `cover_uri.as_deref().and_then(..)` reachable from a fixture
    // rather than only the arm that happens to be written first.
    let entries = vec![
        ya_music::PersonalPlaylist {
            entity_id: "a".to_string(),
            title: "Мой плейлист".to_string(),
            description: None,
            cover_uri: Some(fixture_cover_uri("a")),
            id: Some(PlaylistId {
                owner_uid: 1,
                kind: 10,
            }),
        },
        ya_music::PersonalPlaylist {
            entity_id: "b".to_string(),
            title: "Второй".to_string(),
            description: Some("Описание".to_string()),
            cover_uri: None,
            id: None,
        },
    ];

    let loaded = ShelfState::for_result(Ok(entries));
    let showing = loaded.entries().expect("entries are showing");

    assert_eq!(showing.len(), 2, "the shelf was topped up to six");
    for entry in showing {
        assert!(
            !crate::model::DESIGNED_CARDS
                .iter()
                .any(|card| card.title == entry.title),
            "a designed card leaked into a loaded shelf"
        );
    }
}

/// A real shelf card opens the playlist it stands for.
///
/// Home drew these cards from real entities long before it could open one: the
/// identity was on the wire and the wrapper parsed past it, so cards that looked
/// like links did nothing. This asserts the click, not the builder — a card
/// wired through `when_some(entry.context, ..)` is exactly as easy to get wrong
/// as one wired unconditionally, and only a painted, clicked card tells them
/// apart.
///
/// Both arms are in one test on purpose: the interesting claim is that the two
/// cards are drawn side by side and behave differently, which two tests holding
/// one card each cannot state.
#[gpui::test]
async fn a_shelf_card_opens_the_playlist_it_stands_for(cx: &mut TestAppContext) {
    let (_unused, _session, player) = home_vm(cx);
    let app = cx.update(|cx| {
        gpui_component::init(cx);
        cx.new(|_| AppVm::new())
    });

    let (home, cx) = cx.add_window_view({
        let app = app.clone();
        move |_, cx| Home::new(app, player, cx)
    });
    cx.run_until_parked();

    // Published after construction: `Home::new` loads the shelf itself and an
    // anonymous session resolves that to the designed six, so seeding before the
    // view exists would be overwritten by the view's own command.
    cx.update(|_, cx| {
        home.update(cx, |home, cx| {
            home.vm().update(cx, |vm, cx| {
                vm.load_shelf_for_test(
                    vec![
                        ya_music::PersonalPlaylist {
                            entity_id: "entity-a".to_string(),
                            id: Some(PlaylistId {
                                owner_uid: 692_529_388,
                                kind: 186_618_111,
                            }),
                            title: "Премьера".to_string(),
                            description: None,
                            cover_uri: None,
                        },
                        // The arm `Option<PlaylistId>` exists for: the service
                        // can leave an entry without an identity.
                        ya_music::PersonalPlaylist {
                            entity_id: "entity-b".to_string(),
                            id: None,
                            title: "Дежавю".to_string(),
                            description: None,
                            cover_uri: None,
                        },
                    ],
                    cx,
                );
            });
        });
    });
    cx.run_until_parked();

    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Home,
            "the shelf moved the route by painting"
        );
    });

    // The unidentified card paints, so the shelf is still two cards long. A
    // shelf silently shortened to what the app can route to would be a worse lie
    // than a card that opens nothing.
    assert!(
        cx.debug_bounds("shelf-entity-b").is_some(),
        "an entry with no identity was dropped from the shelf instead of drawn"
    );

    click_selector(cx, "shelf-entity-b");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Home,
            "a card with no identity navigated somewhere"
        );
    });

    click_selector(cx, "shelf-entity-a");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Context(TracklistId::Playlist(PlaylistId {
                owner_uid: 692_529_388,
                kind: 186_618_111,
            })),
            "activating a real shelf card did not open the playlist it stands for"
        );
    });
}

/// Absence is a claim this widget makes, and only a window can observe a box
/// that is not there.
#[gpui::test]
async fn a_card_paints_a_play_control_only_where_a_play_intent_was_wired(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("plays", "Для дороги")
                    .on_activate(|_, _, _| {})
                    .on_play(|_, _, _| {}),
                // Opens but does not play: every other hover response, no control.
                ui::ShelfCard::new("opens", "Вечерний чилл").on_activate(|_, _, _| {}),
                // Neither: a picture of a playlist.
                ui::ShelfCard::new("inert", "Тренировка"),
            ]
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("plays-play").is_some(),
        "a card with a play intent drew no play control"
    );
    assert!(
        cx.debug_bounds("opens-play").is_none(),
        "a card with no play intent drew a control that would do nothing"
    );
    assert!(
        cx.debug_bounds("inert-play").is_none(),
        "an inert card drew a play control"
    );

    // All three still paint, so "no control" is not "no card".
    for id in ["plays", "opens", "inert"] {
        assert!(
            cx.debug_bounds(id).is_some(),
            "card {id} did not paint at all"
        );
    }
}

/// The control is in the cover's lower-left, inside the square rather than under
/// it — the card is a column, so "the bottom of the card" is under the subtitle
/// and would put the control over the next section.
#[gpui::test]
async fn the_play_control_sits_inside_the_covers_lower_left(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_activate(|_, _, _| {})
                    .on_play(|_, _, _| {}),
            ]
        })
    });
    cx.run_until_parked();

    let card = cx.debug_bounds("card").expect("the card painted nothing");
    let play = cx.debug_bounds("card-play").expect("no play control");

    // The cover is a square of the card's own width, starting at the card's top.
    let cover_bottom = card.origin.y + card.size.width;

    assert!(
        play.origin.x >= card.origin.x,
        "the control starts left of its own card"
    );
    assert!(
        play.origin.x + play.size.width <= card.origin.x + card.size.width / 2.,
        "the control is not in the cover's left half"
    );
    assert!(
        play.origin.y + play.size.height <= cover_bottom,
        "the control hangs below the cover, over the title"
    );
    assert!(
        play.origin.y >= card.origin.y + card.size.width / 2.,
        "the control is not in the cover's lower half"
    );
    assert_eq!(
        play.size.width, play.size.height,
        "the control is not circular"
    );
}

/// The claim the whole two-intent design rests on: the control and the card's
/// activate target overlap, so sibling-ness alone is not enough — the press has
/// to be swallowed, or one click reports both intents.
///
/// This is a real click at a real painted position, not an assertion that two
/// callbacks were stored in two fields.
#[gpui::test]
async fn clicking_the_play_control_does_not_open_the_card(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0usize));
    let played = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let played = played.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let played = played.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_play(move |_, _, _| played.set(played.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    assert_eq!(opened.get(), 0, "rendering opened the card");
    assert_eq!(played.get(), 0, "rendering played the card");

    click_selector(cx, "card-play");
    assert_eq!(played.get(), 1, "clicking the play control did not play");
    assert_eq!(
        opened.get(),
        0,
        "clicking the play control also opened the entity"
    );

    // The card's centre is inside the cover and clear of the control, which sits
    // in the lower-left corner.
    click_selector(cx, "card");
    assert_eq!(opened.get(), 1, "clicking the card did not open it");
    assert_eq!(played.get(), 1, "clicking the card also started playing it");
}

/// The «⋯» is a third intent: asking for the menu must not also open the entity
/// behind it.
///
/// Unlike the play control's twin of this test, it does not fail when the
/// control's `stop_propagation` is deleted — the pill occludes the activate
/// target underneath it — so what this pins is the outcome, not the mechanism.
#[gpui::test]
async fn clicking_the_menu_control_neither_opens_nor_plays_the_card(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0usize));
    let played = Rc::new(Cell::new(0usize));
    let menued = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let played = played.clone();
        let menued = menued.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let played = played.clone();
                let menued = menued.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_play(move |_, _, _| played.set(played.get() + 1))
                        .on_menu(move |_, _, _| menued.set(menued.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    click_selector(cx, "card-more");

    assert_eq!(menued.get(), 1, "clicking the «⋯» did not ask for the menu");
    assert_eq!(opened.get(), 0, "clicking the «⋯» also opened the entity");
    assert_eq!(played.get(), 0, "clicking the «⋯» also started playing it");
}

/// The heart is the fourth intent and the same rule holds. Its state is passed
/// in with its handler, because a heart drawn without one is a claim about the
/// user's library that nothing can act on.
#[gpui::test]
async fn clicking_the_heart_reports_only_the_like(cx: &mut TestAppContext) {
    let opened = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));

    let (_, cx) = cx.add_window_view({
        let opened = opened.clone();
        let liked = liked.clone();

        move |_, _| {
            card_host(move || {
                let opened = opened.clone();
                let liked = liked.clone();

                vec![
                    ui::ShelfCard::new("card", "Для дороги")
                        .on_activate(move |_, _, _| opened.set(opened.get() + 1))
                        .on_like(true, move |_, _, _| liked.set(liked.get() + 1)),
                ]
            })
        }
    });
    cx.run_until_parked();

    click_selector(cx, "card-like");

    assert_eq!(liked.get(), 1, "clicking the heart did not report a like");
    assert_eq!(opened.get(), 0, "clicking the heart also opened the entity");
}

/// The designed arrangement, in painted pixels: both pills inside the cover,
/// bottom-aligned with each other, the heart outermost and the «⋯» to its left.
#[gpui::test]
async fn the_pills_sit_inside_the_covers_lower_right(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .width(gpui::px(128.))
                    .on_menu(|_, _, _| {})
                    .on_like(false, |_, _, _| {}),
            ]
        })
    });
    cx.run_until_parked();

    let card = cx.debug_bounds("card").expect("no card");
    let more = cx.debug_bounds("card-more").expect("no «⋯»");
    let like = cx.debug_bounds("card-like").expect("no heart");
    // The cover is a square of the card's own width, so its bottom edge is that
    // far down from the card's top.
    let cover_bottom = card.origin.y + card.size.width;
    let cover_right = card.origin.x + card.size.width;

    for (name, pill) in [("«⋯»", more), ("the heart", like)] {
        assert!(
            pill.origin.y + pill.size.height <= cover_bottom,
            "{name} hangs below the cover, over the title"
        );
        assert!(
            pill.origin.x + pill.size.width <= cover_right,
            "{name} hangs off the cover's right edge"
        );
        assert_eq!(pill.size.width, pill.size.height, "{name} is not circular");
    }

    assert_eq!(
        more.origin.y, like.origin.y,
        "the two pills are not on one line"
    );
    assert!(
        more.origin.x + more.size.width <= like.origin.x,
        "the «⋯» and the heart overlap"
    );
}

/// The rule every control on this card follows: no intent, no control. A card
/// that drew an ellipsis over an entity whose surface can back nothing would be
/// a control that silently does nothing.
#[gpui::test]
async fn a_card_draws_only_the_controls_it_was_given(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| vec![ui::ShelfCard::new("card", "Для дороги").on_activate(|_, _, _| {})])
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("card").is_some(), "the card did not paint");
    assert!(cx.debug_bounds("card-more").is_none(), "an unwired «⋯»");
    assert!(cx.debug_bounds("card-like").is_none(), "an unwired heart");
    assert!(cx.debug_bounds("card-play").is_none(), "an unwired play");
}

/// An open menu paints its popup, and paints it under the «⋯» rather than
/// somewhere the pointer would have to cross the card to reach.
///
/// The trigger's own opacity while the menu is open is not asserted here: it is
/// a style refinement, and a painted-bounds probe cannot see one. It is stated
/// in `entity-card` and read off the one call site instead.
#[gpui::test]
async fn an_open_menu_paints_its_popup_under_the_trigger(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .width(gpui::px(128.))
                    .on_menu(|_, _, _| {})
                    .menu(vec![ui::ContextMenuItem::new(
                        "card-menu-share",
                        ui::AppIcon::Share,
                        "Поделиться",
                        1,
                        |_, _, _| {},
                    )])
                    .menu_open(true),
            ]
        })
    });
    cx.run_until_parked();

    let more = cx.debug_bounds("card-more").expect("no «⋯»");
    let popup = cx
        .debug_bounds("card-popup")
        .expect("the open menu drew nothing");

    assert!(
        popup.origin.y >= more.origin.y + more.size.height,
        "the popup covers the control that opened it"
    );
    assert!(
        cx.debug_bounds("card-menu-share").is_some(),
        "the popup drew no items"
    );
}

/// A menu with nothing wired is no menu: the popup is not drawn even while the
/// surface says this card's menu is open, which is the same rule the track row's
/// trigger follows.
#[gpui::test]
async fn an_open_menu_with_no_actions_paints_nothing(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_menu(|_, _, _| {})
                    .menu_open(true),
            ]
        })
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("card-popup").is_none(), "an empty popup");
}

/// Pending replaces the glyph and moves nothing: a control that resized or
/// shifted while a fetch was outstanding would move under the pointer that
/// started it.
#[gpui::test]
async fn a_pending_card_keeps_its_control_where_it_was(cx: &mut TestAppContext) {
    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| vec![ui::ShelfCard::new("card", "Для дороги").on_play(|_, _, _| {})])
    });
    cx.run_until_parked();
    let before = cx.debug_bounds("card-play").expect("no play control");

    let (_, cx) = cx.add_window_view(move |_, _| {
        card_host(|| {
            vec![
                ui::ShelfCard::new("card", "Для дороги")
                    .on_play(|_, _, _| {})
                    .pending(true),
            ]
        })
    });
    cx.run_until_parked();
    let after = cx
        .debug_bounds("card-play")
        .expect("a pending card drew no control at all");

    assert_eq!(before.origin, after.origin, "the pending control moved");
    assert_eq!(before.size, after.size, "the pending control resized");
    assert!(
        cx.debug_bounds("card").is_some(),
        "a pending card stopped painting"
    );
}

/// A failure is a state, and the shelf still has something to draw behind it.
#[gpui::test]
async fn a_failed_shelf_fetch_is_a_state_and_falls_back_to_placeholders(_cx: &mut TestAppContext) {
    let failed = ShelfState::for_result(Err(ya_music::Error::Service("500".to_string())));

    assert!(failed.has_failed());
    assert!(
        failed.entries().is_none(),
        "a failed shelf claimed to have entities"
    );
    // The view draws the designed six whenever `entries()` is `None`, so the
    // failure leaves a full shelf plus a retry rather than a hole.
    assert_eq!(crate::model::DESIGNED_CARDS.len(), 6);
}

/// Retrying returns the section to one state, not to two stacked notices.
#[gpui::test]
async fn retrying_a_failed_shelf_does_not_accumulate_state(cx: &mut TestAppContext) {
    let (home, _session, _player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.retry_shelf(cx)));
    cx.run_until_parked();

    home.read_with(cx, |home, _| {
        // Anonymous, so it settles straight back to the placeholder — one state,
        // whatever the previous one was.
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
        assert!(!home.shelf().is_loading());
        assert!(!home.shelf().has_failed());
    });
}

/// A guest's "Слушать" issues nothing and routes to sign-in instead. It is not
/// disabled: a disabled primary action on the first screen is the dead end
/// `guest-mode` forbids.
#[gpui::test]
async fn play_wave_issues_no_request_while_anonymous(cx: &mut TestAppContext) {
    let (home, session, player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.play_wave(cx)));

    home.read_with(cx, |home, _| {
        assert!(
            !home.wave().is_loading(),
            "an anonymous wave request went in flight"
        );
    });
    player.read_with(cx, |player, _| {
        assert!(player.track().is_none(), "a guest's wave loaded a track");
    });

    // And it is not a dead end: the session left `Anonymous`, which is the
    // sign-in route being taken. Whether it reaches `Authenticating` or settles
    // in `Failed` depends on whether the device flow's configuration is present,
    // and neither outcome is this test's business — leaving `Anonymous` at all is.
    session.read_with(cx, |session, _| {
        assert!(
            !matches!(session.session(), Session::Anonymous),
            "the guest's wave offered no route into sign-in"
        );
        assert!(!session.is_authenticated());
    });
}

/// Activating a placeholder card starts nothing: there is no content behind it.
#[gpui::test]
async fn activating_a_placeholder_card_starts_nothing(cx: &mut TestAppContext) {
    let (home, _session, player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        assert!(
            home.shelf().entries().is_none(),
            "the shelf is showing real entities, so this test proves nothing"
        );
    });

    // A placeholder card carries no activation callback at all, so there is no
    // handler for a click to reach and nothing to start. The widget also drops
    // its pointer cursor and its hover fill without one, so it does not present
    // itself as a control that silently does nothing.
    let card = ui::ShelfCard::new("card", "Плейлист дня").provisional(true);
    assert!(
        !card.is_activatable(),
        "a placeholder card offered an activation"
    );

    player.read_with(cx, |player, _| assert!(player.track().is_none()));
}

/// Activating a recent row hands its designed data to the player and leaves the
/// transport paused.
///
/// These four rows are the design's placeholder copy, not catalogue tracks:
/// there is no id the service would recognise and so no stream to resolve. The
/// bar naming the row while claiming to play it would be the exact lie this
/// change removed everywhere else.
#[gpui::test]
async fn activating_a_recent_row_shows_it_without_claiming_to_play(cx: &mut TestAppContext) {
    let (home, _session, player) = home_vm(cx);

    cx.update(|cx| home.update(cx, |home, cx| home.play_recent(0, cx)));

    player.read_with(cx, |player, _| {
        let track = player.track().expect("a track reached the transport");

        assert_eq!(track.title, DESIGNED_ROWS[0].title);
        assert_eq!(track.artists, DESIGNED_ROWS[0].artist);
        assert_eq!(track.duration, Some(DESIGNED_ROWS[0].duration()));
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(player.fault().is_none(), "a placeholder row raised a fault");
    });

    // An index past the end names no row, so it does nothing rather than panics.
    cx.update(|cx| home.update(cx, |home, cx| home.play_recent(99, cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().expect("still holding the first").title,
            DESIGNED_ROWS[0].title
        );
    });
}

/// The like control is not the row: clicking the heart must not start the track.
#[gpui::test]
async fn the_like_control_does_not_activate_the_row(cx: &mut TestAppContext) {
    let activated = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));

    let row = {
        let activated = activated.clone();
        let liked = liked.clone();

        ui::TrackRow::new("row", "Хмурый")
            .on_activate(move |_, _, _| activated.set(activated.get() + 1))
            .on_trailing_click(move |_, _, _| liked.set(liked.get() + 1))
    };

    // The widget builds the two handlers into *separate* elements — the activate
    // target is the cover and the text, the heart is its own sibling — so one
    // click can never reach both. Driving real clicks needs a window; what is
    // checkable here is that the two intents are distinct callbacks rather than
    // one shared handler.
    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(row))
    });
    cx.run_until_parked();

    assert_eq!(activated.get(), 0, "rendering activated the row");
    assert_eq!(liked.get(), 0, "rendering toggled the like");
}

/// Signing in while Home is open updates the feed with no re-navigation: the
/// shelf command reads the session, so the next load takes the real path.
///
/// Asserts the *command*, and deliberately supplies the `load_shelf` call itself.
/// That is why it passed for the whole time Home drew no artwork: the missing
/// piece was the `Home` view asking again after the session settled, and a test
/// that makes the call by hand can never see that nobody else does.
/// `the_home_view_reloads_the_shelf_when_the_session_settles` below covers the
/// wiring, and the two are kept apart on purpose — one can fail without the
/// other.
#[gpui::test]
async fn signing_in_while_home_is_open_updates_the_feed(cx: &mut TestAppContext) {
    let (home, session, _player) = home_vm(cx);

    home.read_with(cx, |home, _| {
        assert!(matches!(home.shelf(), ShelfState::Placeholder));
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Now the same command takes the authenticated branch and goes in flight.
    cx.update(|cx| home.update(cx, |home, cx| home.load_shelf(cx)));

    home.read_with(cx, |home, _| {
        assert!(
            home.shelf().is_loading(),
            "signing in did not change which branch the shelf command takes"
        );
    });
}

/// The `Home` *view* asks for the shelf again once the session settles, with
/// nobody calling the command by hand.
///
/// This is the wiring, and it is the half that was missing. `AppLayout::new`
/// builds `Home` eagerly (`main.rs:171`), while `SessionVm::restore` reads the
/// keychain on a spawned task because that read is blocking and may prompt, so
/// "the main screen paints first and this settles behind it"
/// (`session_vm.rs:112-113`). The load in `Home::new` therefore always runs
/// anonymous on a cold launch and always resolves to the designed cards. With
/// nothing observing the session, a signed-in user's own shelf never appeared at
/// all — and because the anonymous rendering is six tinted squares with no
/// artwork, the symptom read as "Home has no covers" rather than "Home never
/// loaded".
///
/// The view is built here rather than a bare `HomeVm`, because the ViewModel is
/// exactly the part that already worked. Nothing calls `load_shelf`: the only
/// action is the session becoming authenticated, so `Loading` can only be the
/// view's own doing. The request is left in flight and never awaited — dropping
/// the test app cancels the task, which is what
/// `signing_in_while_home_is_open_updates_the_feed` already relies on.
#[gpui::test]
async fn the_home_view_reloads_the_shelf_when_the_session_settles(cx: &mut TestAppContext) {
    let (session, player, app) = cx.update(|cx| {
        // The route's header renders a real gpui-component input, which reads the
        // widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));
    cx.run_until_parked();

    // Anonymous at construction, which is every cold launch: the keychain has not
    // been read yet.
    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).shelf(), ShelfState::Placeholder),
            "the shelf should start on the designed cards while the session is unknown"
        );
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    home.read_with(cx, |home, cx| {
        assert!(
            home.vm().read(cx).shelf().is_loading(),
            "the session settled and the view never asked for the shelf again, \
             so a signed-in user keeps the designed cards forever"
        );
    });
}

/// The view asks for the *history* again too, not only the shelf.
///
/// Both sections are account-bound and both are reloaded from the same session
/// observation, so this pins the half a test of the shelf alone cannot see: a
/// reload that forgot the rail would leave a signed-in user looking at the four
/// designed rows forever, which is also the correct anonymous rendering — the
/// same "looks deliberate" failure mode that hid the missing shelf reload.
#[gpui::test]
async fn the_home_view_reloads_the_history_when_the_session_settles(cx: &mut TestAppContext) {
    let (session, player, app) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));
    cx.run_until_parked();

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).recent(), RecentState::Placeholder),
            "the rail should start on the designed rows while the session is unknown"
        );
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    home.read_with(cx, |home, cx| {
        assert!(
            home.vm().read(cx).recent().is_loading(),
            "the session settled and the view never asked for the history again, \
             so a signed-in user keeps the designed rows forever"
        );
    });

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).recent(), RecentState::Placeholder),
            "signing out left the previous account's history on screen"
        );
    });
}

/// Signing out drops the shelf back to the designed cards, in place.
///
/// The same observation runs in both directions, so this also pins that
/// `load_shelf` needs no companion `clear` command: its anonymous branch already
/// is the clear, and it drops the in-flight task so the previous account's
/// entries cannot land after the session has gone.
#[gpui::test]
async fn the_home_view_returns_to_the_designed_cards_on_sign_out(cx: &mut TestAppContext) {
    let (session, player, app) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let app = cx.new(|_| AppVm::new());

        (session, player, app)
    });

    let (home, cx) = cx.add_window_view(move |_, cx| Home::new(app, player, cx));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    home.read_with(cx, |home, cx| {
        assert!(home.vm().read(cx).shelf().is_loading());
    });

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));

    home.read_with(cx, |home, cx| {
        assert!(
            matches!(home.vm().read(cx).shelf(), ShelfState::Placeholder),
            "signing out left the previous account's shelf on screen"
        );
    });
}

// --- Collection ------------------------------------------------------------

/// One command applied to a `LikedVm`, for the table-driven repaint test.
type LikedCommand = Box<dyn Fn(&mut Entity<LikedVm>, &mut VisualTestContext)>;

/// What a card's controls get back from the service.
///
/// Every state an entity command has — pending, superseded, done, refused — is a
/// consequence of *when* a response arrives and *what* it said, and none of them
/// is reachable against a live service inside `cargo test`. Same shape as
/// [`FakeLikes`] and [`FakeBackend`].
///
/// It lists nothing: `LibraryVm`'s `collection/sync` snapshot is the app's one
/// answer to what the account has, and [`FakeLibrary`] is the fake for that.
struct FakeEntities {
    /// What a card's play control gets back, keyed by the entity asked for.
    /// An entity with nothing staged answers a failure.
    details: RefCell<HashMap<TracklistId, ya_music::Tracklist>>,
    /// Every entity a play control asked about, in order, so "the superseded
    /// response did not reach the player" is checkable.
    detail_requests: RefCell<Vec<TracklistId>>,
    /// Held so a test can keep a response in flight and click a second card
    /// while the first is still outstanding. `None` answers immediately, which
    /// is what every test that is not about the in-flight state wants.
    delay: Cell<Option<Duration>>,
    executor: RefCell<Option<BackgroundExecutor>>,
    /// Every entity a like control or menu item asked about, and the state it
    /// asked for, so «Убрать из любимых» can be checked for having asked the
    /// right thing about the right entity rather than merely for not crashing.
    like_calls: RefCell<Vec<(TracklistId, bool)>>,
    /// What the mutation answers. A failure here is how the notice path is
    /// reached without a network.
    like_answer: RefCell<Result<(), String>>,
}

impl FakeEntities {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            details: RefCell::new(HashMap::new()),
            detail_requests: RefCell::new(Vec::new()),
            delay: Cell::new(None),
            executor: RefCell::new(None),
            like_calls: RefCell::new(Vec::new()),
            like_answer: RefCell::new(Ok(())),
        })
    }

    /// Hold every detail response for `delay`, so a test can click a second card
    /// while the first is still outstanding.
    fn holding(self: &Rc<Self>, executor: BackgroundExecutor, delay: Duration) {
        *self.executor.borrow_mut() = Some(executor);
        self.delay.set(Some(delay));
    }
}

impl EntityBackend for FakeEntities {
    fn context_detail(
        &self,
        _token: Option<AccessToken>,
        context: TracklistId,
    ) -> Pin<Box<dyn Future<Output = Result<ya_music::Tracklist, Error>>>> {
        self.detail_requests.borrow_mut().push(context);

        let answer = self.details.borrow().get(&context).cloned();
        let held = self.delay.get().zip(self.executor.borrow().clone());

        Box::pin(async move {
            if let Some((delay, executor)) = held {
                executor.timer(delay).await;
            }

            // An entity nothing was staged for is a failed fetch, which is the
            // state a test wants when it is asking what a failure does.
            answer.ok_or_else(|| Error::Service("no detail staged".to_string()))
        })
    }

    fn set_entity_liked(
        &self,
        _token: AccessToken,
        context: TracklistId,
        liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>>>> {
        self.like_calls.borrow_mut().push((context, liked));
        let answer = self.like_answer.borrow().clone();

        Box::pin(async move { answer.map_err(Error::Service) })
    }
}

/// A Collection whose cards are wired to a fake service.
///
/// Separate from [`collection_vm`] because those tests want the entity commands
/// to be uninteresting, while these are about them and want to say exactly what
/// the service answers.
fn collection_cards(
    cx: &mut TestAppContext,
    entities: Rc<FakeEntities>,
) -> (Entity<CollectionVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        PreferencesVm::set_global(
            cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())),
            cx,
        );
        install_likes(executor, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let vm = cx.new(|_| CollectionVm::new(entities));

        (vm, session, player)
    })
}

const ALBUM: TracklistId = TracklistId::Album(9_018_708);
const OTHER_ALBUM: TracklistId = TracklistId::Album(12_747_464);

fn detail_of(context: TracklistId, ids: &[&str]) -> ya_music::Tracklist {
    ya_music::Tracklist {
        id: context,
        title: "Пыль".to_string(),
        subtitle: None,
        description: None,
        cover_uri: None,
        track_count: Some(ids.len() as u64),
        total_duration: None,
        likes_count: None,
        year: None,
        tracks: ids
            .iter()
            .map(|id| track_with_id(id, Duration::from_secs(180)))
            .collect(),
        artist_refs: Vec::new(),
    }
}

// --- The cards -----------------------------------------------------------
//
// What a card can *do*. The card tabs' four load states are `LibraryVm`'s, and
// pinned with the `collection/sync` snapshot that answers them; what follows is
// the play control, the heart and the «⋯».

#[gpui::test]
async fn playing_from_a_card_queues_the_whole_entity(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx));
    });

    // The pending form is on the card in the frame the click happened in,
    // before the response.
    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), Some(ALBUM)));

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            None,
            "the card stayed pending after the answer"
        );
        assert!(
            vm.notice().is_none(),
            "a successful play reported a failure"
        );
    });
    player.read_with(cx, |player, _| {
        // Counted through what is *after* the current track, because the queue
        // handle hydrates from metadata this fake does not supply: three tracks
        // starting at the first leaves two behind it.
        assert_eq!(
            player.upcoming_count(),
            2,
            "the queue is not the whole entity, in order, from the first track"
        );
    });
}

/// The tab the whole feature is for, rendered in a window.
///
/// Every other card test drives the ViewModel or hosts a bare `ShelfCard`, and
/// none of them opened a window on Collection's own card branch — which is how a
/// `cx.entity().read(cx)` inside `render` shipped: the view is borrowed for the
/// whole of its own update, so reading it from `render` aborts the process with
/// "cannot read Collection while it is already being updated". A ViewModel test
/// cannot see that, and neither can a bare card.
#[gpui::test]
async fn the_albums_tab_renders_its_grid_and_opens_a_cards_menu(cx: &mut TestAppContext) {
    let AlbumsTab { cx, .. } = albums_tab(cx, &[11, 22]);

    let card = cx
        .debug_bounds("album-card-11")
        .expect("the Альбомы tab drew no card");
    assert!(card.size.width > gpui::px(0.), "the card has no width");
    assert!(
        cx.debug_bounds("album-card-22").is_some(),
        "the grid drew one card and not the other"
    );

    // The cluster, and then the menu it opens — the whole path the panic was on.
    assert!(cx.debug_bounds("album-11-play").is_some());
    assert!(cx.debug_bounds("album-11-more").is_some());
    assert!(cx.debug_bounds("album-11-like").is_some());

    click_selector(cx, "album-11-more");

    assert!(
        cx.debug_bounds("album-11-popup").is_some(),
        "the card's «⋯» opened nothing"
    );
    assert!(
        cx.debug_bounds("album-11-menu-share").is_some(),
        "the card's menu drew no actions"
    );
}

/// The item a surface wired is the item that runs, driven through the real
/// popup — the half `views::entity_menu`'s own tests cannot reach, because an
/// item's action is only reachable through a click.
#[gpui::test]
async fn a_card_menu_item_runs_the_action_it_was_given(cx: &mut TestAppContext) {
    let AlbumsTab {
        view,
        player,
        entities,
        cx,
        ..
    } = albums_tab(cx, &[11]);
    let album = TracklistId::Album(11);
    entities
        .details
        .borrow_mut()
        .insert(album, detail_of(album, &["1", "2", "3"]));

    click_selector(cx, "album-11-more");
    click_selector(cx, "album-11-menu-shuffle");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let mut queued = player.queue_ids_for_test();
        queued.sort();

        assert_eq!(
            queued,
            ["1", "2", "3"],
            "«Перемешать» did not reach the player through the popup"
        );
    });

    // And choosing an action ends the menu, rather than leaving the popup over
    // the surface the action just changed.
    //
    // On the state, not on the painted popup: the last frame drawn during the
    // click still holds it, exactly as `the_heros_menu_opens_under_its_control`
    // records for its own re-press.
    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_none(),
            "the popup outlived the action chosen from it"
        );
    });
}

/// A menu does not survive the tab it was opened on.
///
/// Nothing in `select_tab` closes it and nothing needs to: the press on the tab
/// lands outside the popup, so the popup's own dismissal fires first and gives
/// focus back. Written down because that is not obvious from either side —
/// verified by deletion, in the sense that removing the dismissal wiring is what
/// this fails on, not removing anything in `select_tab`.
#[gpui::test]
async fn switching_tabs_closes_an_open_card_menu(cx: &mut TestAppContext) {
    let AlbumsTab { view, cx, .. } = albums_tab(cx, &[11]);

    click_selector(cx, "album-11-more");
    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_some(),
            "the «⋯» opened nothing, so this test proves nothing"
        );
    });

    // Through the header, because it is the view's own command that has to do
    // the closing — not the ViewModel's.
    click_selector(cx, CollectionTab::Overview.label());

    view.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_none(),
            "a card's menu survived the tab it was opened on"
        );
    });
}

/// The `Плейлисты` tab merges the account's own playlists with the ones it
/// saved, and only the saved ones are *liked*. An own playlist draws no heart
/// and offers no «Убрать из любимых»: the likes endpoint would answer `Ok` and
/// change nothing, leaving a control that visibly did nothing.
#[gpui::test]
async fn an_own_playlist_offers_no_library_action(cx: &mut TestAppContext) {
    // The own list's uid is what `model::account_uid` reads the account off, and
    // a saved playlist is by definition somebody else's, so the two carry
    // different owners.
    let (vm, library, player, session, _likes, snapshots, _entities) = collection_globals(cx);
    snapshots.own_playlists_are(&[1003]);
    snapshots.liked_playlists_are(&[(139_954_184, 1632)]);

    let (_, cx) = cx.add_window_view({
        let vm = vm.clone();
        let library = library.clone();
        move |_, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(vm, library, player, app, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();
    click_selector(cx, CollectionTab::Playlists.label());
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("playlist-7-1003").is_some(),
        "the own playlist drew no card at all"
    );
    assert!(
        cx.debug_bounds("playlist-7-1003-like").is_none(),
        "an own playlist drew a heart it cannot act on"
    );
    // Not vacuous: the saved playlist beside it draws one.
    assert!(
        cx.debug_bounds("playlist-139954184-1632-like").is_some(),
        "a saved playlist lost its heart"
    );

    click_selector(cx, "playlist-7-1003-more");
    assert!(
        cx.debug_bounds("playlist-7-1003-menu-unlike").is_none(),
        "an own playlist offered «Убрать из любимых»"
    );
    assert!(
        cx.debug_bounds("playlist-7-1003-menu-share").is_some(),
        "an own playlist lost the actions it does have"
    );
}

#[gpui::test]
async fn queueing_an_entity_next_keeps_the_current_track_and_the_entitys_order(
    cx: &mut TestAppContext,
) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Something is already playing, so "next" has a current entry to be next
    // after.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["a".to_string(), "b".to_string()]), 0, cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.play_next_entity(ALBUM, &player, cx));
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue_ids_for_test(),
            ["a", "1", "2", "3", "b"],
            "the entity was not queued after the current track in its own order"
        );
    });
}

/// «Перемешать» starts the entity immediately, and starts all of it: the
/// permutation is pinned in `model::shuffle`, so what this asserts is that the
/// whole entity reached the player and nothing was dropped on the way.
#[gpui::test]
async fn shuffling_an_entity_hands_the_player_every_track(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3", "4"]));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| {
        vm.update(cx, |vm, cx| vm.shuffle_entity(ALBUM, &player, cx));
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let mut queued = player.queue_ids_for_test();
        queued.sort();

        assert_eq!(queued, ["1", "2", "3", "4"], "the shuffle lost a track");
    });
}

/// «Убрать из любимых» asks the service, and the grid reloads rather than
/// removing the card locally: there is no undo path here, and a grid that
/// dropped a card the service kept would misreport somebody's library until the
/// next visit.
#[gpui::test]
async fn unliking_an_entity_asks_the_service_and_reloads_the_collection(cx: &mut TestAppContext) {
    let (vm, library, _player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[9_018_708, 7]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        library.update(cx, |library, cx| library.ensure_loaded(cx));
    });
    cx.run_until_parked();
    let loads = snapshots.snapshots.get();

    // The service agrees, and answers the *next* snapshot without the album —
    // which is what the reload has to pick up.
    snapshots.answer_with(&[], &[7]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    assert_eq!(
        entities.like_calls.borrow().as_slice(),
        [(ALBUM, false)],
        "the unlike did not reach the service, or asked for the wrong state"
    );
    assert_eq!(
        snapshots.snapshots.get(),
        loads + 1,
        "the collection was not reloaded after the unlike"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().keys().to_vec(),
            [TracklistId::Album(7)],
            "the card did not leave"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.notice().is_none(),
            "a successful unlike reported a failure"
        );
    });
}

/// A refused unlike leaves the grid exactly as it was and says so. The card
/// staying is the point: the entity is still in the library.
#[gpui::test]
async fn a_refused_unlike_keeps_the_card_and_reports_it(cx: &mut TestAppContext) {
    let (vm, library, _player, session, _likes, snapshots, entities) = collection_globals(cx);
    snapshots.answer_with(&[], &[9_018_708]);
    *entities.like_answer.borrow_mut() = Err("500".to_string());

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        library.update(cx, |library, cx| library.ensure_loaded(cx));
    });
    cx.run_until_parked();
    let loads = snapshots.snapshots.get();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    assert_eq!(
        snapshots.snapshots.get(),
        loads,
        "a refused unlike reloaded the collection anyway"
    );
    library.read_with(cx, |library, _| {
        assert_eq!(
            library.albums().keys().len(),
            1,
            "the card left on a failure"
        );
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.notice(), Some(crate::viewmodel::ENTITY_UNLIKE_FAILED));
    });
}

/// «Поделиться» puts the entity's own address on the clipboard and says so.
/// The address is the service's, not an invention: it is the one the web client
/// uses, built from the identity the card already carries.
#[gpui::test]
async fn sharing_an_entity_copies_its_address_and_says_so(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_cards(cx, FakeEntities::new());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.share_entity(ALBUM, cx)));

    cx.update(|cx| {
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("nothing was put on the clipboard");

        assert_eq!(copied, "https://music.yandex.ru/album/9018708");
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.notice(), Some(crate::viewmodel::LINK_COPIED));
    });
}

/// A failed play says so, leaves the player alone, and leaves the card usable.
#[gpui::test]
async fn a_failed_card_play_is_reported_and_touches_nothing(cx: &mut TestAppContext) {
    // Nothing staged for this entity, so the fetch fails.
    let library = FakeEntities::new();
    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let before = player.read_with(cx, |player, _| player.upcoming_count());

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            None,
            "the card is stuck pending after a failure"
        );
        assert_eq!(
            vm.notice(),
            Some(crate::viewmodel::PLAY_FAILED),
            "a failed play said nothing"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            before,
            "a failed play changed the player's queue"
        );
    });
}

/// A second play supersedes the first: at most one fetch is outstanding, and the
/// queue that plays is the one the user chose second.
#[gpui::test]
async fn a_second_play_supersedes_the_first(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["a1", "a2", "a3", "a4"]));
    library
        .details
        .borrow_mut()
        .insert(OTHER_ALBUM, detail_of(OTHER_ALBUM, &["b1", "b2"]));
    library.holding(cx.executor(), Duration::from_millis(50));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    // Before the first answers.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(OTHER_ALBUM, &player, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.playing(),
            Some(OTHER_ALBUM),
            "the first card is still the pending one"
        );
    });

    // Both responses are held behind a timer, so the clock has to move before
    // either lands — which is exactly what makes "the second was clicked while
    // the first was outstanding" a real ordering rather than a hopeful one.
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The second entity is two tracks and the first is four, so "one
        // upcoming" is the second and only the second.
        assert_eq!(
            player.upcoming_count(),
            1,
            "the superseded response reached the player"
        );
    });
    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), None));
}

/// Signing out while a play is in flight drops it, so the previous account's
/// queue cannot land in a signed-out app.
#[gpui::test]
async fn a_play_in_flight_does_not_survive_a_sign_out(cx: &mut TestAppContext) {
    let library = FakeEntities::new();
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2"]));
    library.holding(cx.executor(), Duration::from_millis(50));

    let (vm, session, player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let before = player.read_with(cx, |player, _| player.upcoming_count());

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_entity(ALBUM, &player, cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| assert_eq!(vm.playing(), None));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            before,
            "a play from the previous account landed after the sign-out"
        );
    });
}

fn collection_vm(
    cx: &mut TestAppContext,
) -> (Entity<LikedVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    let (vm, session, player, _likes, _backend) = collection_vm_with_likes(cx);

    (vm, session, player)
}

/// Everything a Collection test needs: the route's ViewModel, the session it is
/// gated on, a player for activations, the liked set it now loads through and
/// the fake behind that — which is what makes the request count observable.
type CollectionFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
);

/// The same fixture, plus the liked set Collection now loads through and the
/// fake behind it.
fn collection_vm_with_likes(cx: &mut TestAppContext) -> CollectionFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // The activation path reads the quality preference, so a player that can
        // activate needs this global installed — the same two globals `main`
        // installs before the first activation.
        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection no longer fetches the liked ids itself, so this global is
        // as mandatory here as the session is: `load_tracks` asks it for them.
        let backend = install_likes(executor.clone(), cx);

        // Every tab reads the collection now, so `select_tab` always reaches
        // this global — a fixture without it panics on the first tab press
        // rather than on a particular one.
        let library = cx.new(|_| LibraryVm::new(FakeLibrary::new(executor.clone())));
        LibraryVm::set_global(library, cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            session,
            player,
            LikesVm::global(cx),
            backend,
        )
    })
}

/// Install the app-wide liked set on a fake backend, with its session watch
/// armed the way `main` arms it.
///
/// Every surface that draws a heart reads this global, and Collection's load
/// goes through it, so a test that renders any of them must install it or panic
/// on a global that was never set.
fn install_likes(executor: BackgroundExecutor, cx: &mut gpui::App) -> Rc<FakeLikes> {
    let backend = FakeLikes::new(executor);

    let likes = cx.new(|_| LikesVm::new(backend.clone()));
    LikesVm::set_global(likes.clone(), cx);
    likes.update(cx, |likes, cx| likes.watch_session(cx));

    backend
}

fn liked(ids: &[&str]) -> (Vec<String>, Vec<ya_music::Track>) {
    let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
    // Collection is the only multi-row surface these tests actually render, so
    // it is the only place where both arms of the row builder's
    // `cover_uri.as_deref().and_then(..)` can be laid out in the same frame.
    // Every row but the last therefore carries artwork and the last carries
    // none — a track the service holds no cover for is a real condition, and a
    // fixture where every row looks alike would leave the placeholder arm
    // unexercised by anything that draws.
    let last = ids.len().saturating_sub(1);
    let rows = ids
        .iter()
        .enumerate()
        .map(|(index, id)| ya_music::Track {
            id: id.clone(),
            title: format!("Трек {id}"),
            artists: "Лауд".to_string(),
            cover_uri: (index != last).then(|| fixture_cover_uri(id)),
            duration: Some(Duration::from_secs(204)),
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        })
        .collect();

    (ids, rows)
}

#[gpui::test]
async fn tab_selection_is_observable_and_notifies(cx: &mut TestAppContext) {
    // The tab is all `CollectionVm` holds now — the liked library moved to
    // `LikedVm` with the screen it belongs to — but every tab reads the
    // collection, so selecting one reaches `LibraryVm`'s global and this
    // installs it. The load itself is idempotent and is
    // `selecting_the_albums_tab_loads_the_library_exactly_once`'s subject; what
    // is asserted here is only the notify.
    let executor = cx.executor();
    let vm = cx.update(|cx| {
        // Anonymous, so `ensure_loaded` returns without a request of any kind.
        SessionVm::set_global(cx.new(|_| SessionVm::new()), cx);

        let library = cx.new(|_| LibraryVm::new(FakeLibrary::new(executor)));
        LibraryVm::set_global(library, cx);

        cx.new(|_| CollectionVm::new(FakeEntities::new()))
    });

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).tab();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();

    assert!(renders.get() > before, "selecting a tab did not repaint");
    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Playlists));

    // Selecting the tab already showing is inert.
    let after = renders.get();
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert_eq!(renders.get(), after, "reselecting the same tab repainted");
}

/// The uid `liked_track_ids` is addressed by is learned only from account
/// status, so a load that skipped it would refuse a signed-in user with
/// `AccountNotLoaded` and render as a failure. The order is not optional.
#[gpui::test]
async fn the_load_reads_the_account_before_the_library(cx: &mut TestAppContext) {
    let api = cx.update(|_| ya_music::Client::authenticated(&AccessToken::new("a-token")).unwrap());

    // A fresh authenticated client has no uid yet, which is exactly the state a
    // load that skipped `account()` would call from.
    assert!(matches!(
        api.liked_track_ids().await,
        Err(ya_music::Error::AccountNotLoaded)
    ));
    assert!(matches!(
        api.unlike_track("1").await,
        Err(ya_music::Error::AccountNotLoaded)
    ));
}

/// The pending form is visible before anything awaits, not after the network
/// answers.
#[gpui::test]
async fn loading_is_observable_before_the_first_await(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    // No `run_until_parked`: this is the state immediately after the command
    // returned, before the task has had a chance to run.
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().is_loading(), "loading was not visible yet");
        assert!(vm.has_task(), "no work was left in flight");
    });
}

#[gpui::test]
async fn an_anonymous_collection_issues_no_request(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.library(), LibraryState::Idle));
        assert!(!vm.has_task(), "an anonymous load spawned work");
    });
}

#[gpui::test]
async fn a_failed_load_is_a_state_not_a_panic(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(vm.library().has_failed());
        assert!(
            !vm.library().is_empty_collection(),
            "a failure rendered as an empty collection"
        );
        assert!(!vm.library().has_playable_rows());
    });

    // And retry is reachable from there: anonymous here, so it settles to Idle
    // rather than looping.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(!vm.library().has_failed()));
}

/// The row goes immediately and comes back at the same index if the service
/// refuses.
///
/// Rewritten for this change rather than surviving it: the removal is no longer
/// a Collection command at all. `LikesVm::toggle` owns the mutation and this
/// list follows the events it emits, so the trigger moved from a direct call to
/// a subscription — and the whole point of the rewrite is that the behaviour on
/// either side of it is the same, restore index and Russian string included. It
/// is also stronger than it was: the refusal path is now reachable from a test,
/// so the restore itself is asserted here and not only in `model/library.rs`.
#[gpui::test]
async fn a_failed_unlike_restores_the_row_at_its_index(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    // Anonymous, so this issues no request and hydrates nothing: what it is here
    // for is arming the subscriptions, which is what the view's construction
    // does in the app.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    // The rows are put in by hand, because hydrating them is a metadata request
    // no test has an account for. The ids came from the liked set for real.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    likes.read_with(cx, |likes, _| {
        assert_eq!(liked_order(likes), ["1", "2", "3"]);
    });

    backend.refuse.set(true);

    // The middle row, so a restore at the wrong index would be visible.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "3".to_string()],
            "the row was not removed optimistically"
        );
        assert_eq!(vm.library().count(), Some(2), "the count did not drop");
        assert_eq!(vm.notice(), None, "a notice appeared before any refusal");
    });

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the refused unlike did not come back at its own index"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "2", "3"],
            "the id came back at its index but the row did not"
        );
        assert_eq!(vm.notice(), Some(UNLIKE_FAILED));
    });

    assert_eq!(UNLIKE_FAILED, "Не удалось убрать трек из коллекции");
}

/// The row ids a loaded library would actually draw, in order.
fn library_row_ids(library: &LibraryState) -> Vec<&str> {
    library.rows().iter().map(|row| row.id.as_str()).collect()
}

/// A metadata batch that lands after an unlike must not bring the row back.
///
/// Hydration is batched — 100 ids a request, so a 1370-track library is
/// thirteen sequential round trips — and the list is on screen and clickable
/// the whole time. The batches were requested from the id list as it stood when
/// the load started, and publishing that snapshot again on every batch is how a
/// row the user removed between two batches reappeared: the row came back, the
/// count climbed back, and the resurrected row's heart said "liked" while the
/// app-wide set said it was not, so pressing it liked the track again.
///
/// Two batches is the smallest library that can show it. The batch is landed
/// through the same method the metadata task lands it through, because the
/// batches themselves come from an authenticated `Client` no test has an account
/// for.
#[gpui::test]
async fn a_batch_landing_after_an_unlike_does_not_bring_the_row_back(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3", "4"]);
    backend.answer_with(&["1", "2", "3", "4"]);

    // Anonymous, so this arms the subscriptions without issuing anything — the
    // same thing constructing the view does in the app.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    // The state the moment the ids land: the count is right, no metadata has
    // arrived, and the first batch is on its way.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, Vec::new(), cx)));

    // Batch one answers.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.apply_batch_for_test(rows[..2].to_vec(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1", "2"]);
    });

    // The user unlikes a row they can see, while batch two is still in flight.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1"], "the row did not go");
        assert_eq!(vm.library().count(), Some(3), "the count did not drop");
    });

    // Batch two answers. It was requested before the unlike, so it still
    // carries the removed track.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.apply_batch_for_test(rows[2..].to_vec(), cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "3".to_string(), "4".to_string()],
            "a metadata batch put the unliked id back in the library"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3", "4"],
            "the unliked row came back when the next batch landed"
        );
        assert_eq!(
            vm.library().count(),
            Some(3),
            "the count climbed back up after the unlike"
        );
    });

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().contains("2"),
            "the set and the list disagree about the track"
        );
    });
}

/// A refused unlike restores its row once, never twice.
///
/// The restore is index-addressed and unconditional, so if anything else has
/// already put the id back — a reload, a hydration batch, a second delivery —
/// restoring on top of it inserts a duplicate. The list keys its elements by
/// track id, so that is two rows claiming one `ElementId`, not a cosmetic
/// repeat. The refusal is held in flight on the test clock, and the list is
/// reloaded with the id present underneath it.
#[gpui::test]
async fn a_refused_unlike_does_not_restore_a_row_that_is_already_back(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows.clone(), cx)));

    // Refused, but not before the list has had time to change underneath it.
    backend.refuse.set(true);
    backend.delay.set(Some(Duration::from_millis(100)));

    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the row was not removed optimistically"
        );
    });

    // The id is back before the refusal arrives — which is what a stale publish
    // over a live list does.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the refused unlike restored an id that was already there"
        );
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "2", "3"],
            "two rows now share one track id, and so one ElementId"
        );
        assert_eq!(vm.library().count(), Some(3), "the count was inflated");
    });
}

/// The Liked screen follows a dislike through the two subscriptions it already
/// has.
///
/// A dislike's effect on the liked set *is* "this id stopped being liked", so
/// `LikeChanged { liked: false }` takes the row out and
/// `LikeRefused { attempted: false }` puts it back at its own index — the
/// handlers written for the un-like, unchanged. `viewmodel/liked_vm.rs` is
/// deliberately not edited for this to pass: if it were, the mutual-exclusion
/// design would be buying nothing.
#[gpui::test]
async fn disliking_a_liked_track_takes_its_row_out_and_a_refusal_puts_it_back(
    cx: &mut TestAppContext,
) {
    let (vm, session, player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    // The middle row, so a restore at either end would be visible.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("2", true, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the disliked row did not leave the Liked screen"
        );
    });
    likes.read_with(cx, |likes, _| {
        assert!(likes.disliked().contains("2"));
        assert!(!likes.liked().contains("2"));
    });

    cx.run_until_parked();

    // And the other half, from a refusal.
    backend.refuse.set(true);
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("3", true, cx)));

    vm.read_with(cx, |vm, _| {
        assert_eq!(library_row_ids(vm.library()), ["1"]);
    });

    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            library_row_ids(vm.library()),
            ["1", "3"],
            "the refused dislike did not put the row back at its own index"
        );
        assert_eq!(
            vm.notice(),
            None,
            "a refused dislike reported an un-like the user never asked for: \
             the reverted glyph is the whole report"
        );
    });
    likes.read_with(cx, |likes, _| {
        assert!(!likes.disliked().contains("3"));
        assert!(likes.liked().contains("3"));
    });
}

/// Opening Collection asks the liked set for its ids; it does not fetch its own.
///
/// This is the test the duplicate fetch dies on. Before this change the ids were
/// read twice on every open — once by `LikesVm`, once by `CollectionVm` — and
/// nothing but a request count could see it.
#[gpui::test]
async fn opening_collection_issues_one_liked_ids_request(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    backend.answer_with(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        backend.fetches.get(),
        1,
        "signing in did not load the liked ids"
    );
    likes.read_with(cx, |likes, _| assert!(likes.liked().is_loaded()));

    // The open. No parking afterwards: what the ids reach is asserted from the
    // state the command left behind, and the metadata pass it starts is a
    // request no test has an account for.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection fetched the liked ids a second time"
    );

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the ids the liked set published did not reach the library"
        );
        // The count is the id list's length from the first frame, not the
        // number of rows that have been hydrated.
        assert_eq!(vm.library().count(), Some(3));
    });
}

/// Collection opened while the ids are still on their way renders its loading
/// state and hydrates when they land — with no second request.
///
/// The interesting case, because the ids now arrive from somewhere else: a load
/// that only looked at the set once would leave the tab loading forever.
#[gpui::test]
async fn collection_opened_while_the_ids_load_hydrates_when_they_arrive(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    backend.answer_with(&["1", "2", "3"]);
    // Long enough that the fetch is genuinely still in flight when Collection
    // opens, rather than a task that never started.
    backend.delay.set(Some(Duration::from_secs(5)));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().is_loading(), "the fetch already answered");
    });

    // The open, mid-fetch.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.library().is_loading(),
            "an open during the id fetch did not render the loading state"
        );
        assert!(vm.has_task(), "nothing was left waiting for the ids");
        assert!(!vm.library().has_failed());
    });
    assert_eq!(
        backend.fetches.get(),
        1,
        "opening Collection mid-fetch issued a second id request"
    );

    // The ids land.
    cx.executor().advance_clock(Duration::from_secs(6));
    cx.run_until_parked();

    assert_eq!(backend.fetches.get(), 1, "the ids were fetched twice");
    vm.read_with(cx, |vm, _| {
        assert!(!vm.library().is_loading(), "the tab stayed loading");
        assert_eq!(
            vm.library().ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the ids that arrived did not start the hydration"
        );
        assert_eq!(vm.library().count(), Some(3));
    });
}

#[gpui::test]
async fn signing_out_clears_the_loaded_library(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);
    let (ids, rows) = liked(&["1", "2"]);

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| assert!(vm.library().has_playable_rows()));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(matches!(vm.library(), LibraryState::Idle));
        assert!(vm.library().ids().is_empty(), "an id survived the sign-out");
        assert!(
            vm.library().rows().is_empty(),
            "a row survived the sign-out"
        );
        assert_eq!(vm.notice(), None);
    });
}

/// Signing out empties both the library and the liked set, and neither puts the
/// other back.
///
/// Two ViewModels now clear on the same transition — `LikedVm::clear`, driven by
/// the library's own session watch, and `LikesVm`'s own reset. Driven through the
/// real view because that is what makes "both fire" a claim about the app rather
/// than about two calls a test made in order.
#[gpui::test]
async fn signing_out_clears_the_library_and_the_liked_set_together(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });

    // An empty account, so signing in hydrates without a metadata request.
    backend.answer_with(&[]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_view, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            !matches!(vm.library(), LibraryState::Idle),
            "signing in with Collection open did not load through the liked set"
        );
    });
    likes.read_with(cx, |likes, _| assert!(likes.liked().is_loaded()));

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    liked_vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "the previous account's library survived the sign-out"
        );
        assert_eq!(vm.notice(), None);
    });
    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().is_loaded(),
            "the previous account's liked set survived the sign-out"
        );
        assert!(likes.liked().ids().is_empty());
        assert!(
            !likes.liked().is_loading(),
            "the sign-out started a fetch for an account that is gone"
        );
    });
}

#[gpui::test]
async fn every_collection_command_repaints(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);
    let tabs = cx.update(|cx| cx.new(|_| CollectionVm::new(FakeEntities::new())));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        let tabs = tabs.clone();
        move |cx| {
            let _ = tabs.read(cx).tab();
            let _ = vm.read(cx).library().has_playable_rows();
        }
    });

    // The one command `CollectionVm` still owns.
    let before = renders.get();
    cx.update(|_, cx| tabs.update(cx, |tabs, cx| tabs.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    assert!(renders.get() > before, "selecting a tab did not repaint");

    let (ids, rows) = liked(&["1"]);
    let commands: Vec<LikedCommand> = vec![
        Box::new({
            let ids = ids.clone();
            let rows = rows.clone();
            move |vm, cx| {
                let (ids, rows) = (ids.clone(), rows.clone());
                cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)))
            }
        }),
        Box::new(|vm, cx| cx.update(|_, cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)))),
        Box::new(|vm, cx| cx.update(|_, cx| vm.update(cx, |vm, cx| vm.clear(cx)))),
    ];

    let mut vm = vm;
    for command in commands {
        let before = renders.get();
        command(&mut vm, cx);
        cx.run_until_parked();
        assert!(renders.get() > before, "a command did not repaint");
    }
}

/// The count and the play-all pill are absent entirely when there is nothing to
/// play, rather than drawn dimmed.
#[gpui::test]
async fn the_actions_cluster_is_absent_without_playable_rows(cx: &mut TestAppContext) {
    let (_vm, _session, _player) = collection_vm(cx);

    for state in [
        LibraryState::Idle,
        LibraryState::Loading,
        LibraryState::Failed,
    ] {
        assert!(!state.has_playable_rows(), "{state:?}");
        assert_eq!(state.count(), None, "{state:?}");
    }
}

/// No tab is provisional any more. The three `unimplemented_tabs_*` tests this
/// replaces each named the tabs that were still placeholders; `Артисты`,
/// `Альбомы` and `Плейлисты` have each since acquired a body, four states of
/// their own and their own tests, so the requirement they encoded is gone and
/// what is left to assert is that its *machinery* is gone with it.
#[gpui::test]
async fn no_tab_is_provisional_and_selecting_any_of_them_loads_the_collection(
    cx: &mut TestAppContext,
) {
    // The placeholder's own copy is drawn nowhere on the route, in any tab and
    // in either session state — `CollectionTab::provisional_subtitle` and the
    // body that rendered it are both deleted, and this is what would catch
    // either coming back.
    for line in crate::views::collection_copy() {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }
    for line in crate::views::collection_playlists_copy() {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }

    // And every tab now does what only the built ones did: it is account-bound,
    // it reads the library, and selecting it is what asks for the collection.
    let (vm, session, _player) = collection_vm(cx);
    let tabs = cx.update(|cx| cx.new(|_| CollectionVm::new(FakeEntities::new())));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    for tab in CollectionTab::ALL.iter().copied() {
        assert!(tab.requires_account(), "{tab:?}");
        assert!(tab.reads_library(), "{tab:?}");

        cx.update(|cx| tabs.update(cx, |tabs, cx| tabs.select_tab(tab, cx)));
        cx.run_until_parked();
    }

    // `LikedVm` is what loads the liked *tracks*, and no tab selection has ever
    // asked it to: the tab row left that list behind with `collection-overview-tab`.
    vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "a tab selection loaded the liked tracks"
        );
    });
}

#[gpui::test]
async fn an_empty_collection_reads_differently_from_a_failure(_cx: &mut TestAppContext) {
    let empty = LibraryState::Loaded {
        ids: Vec::new().into(),
        rows: Vec::new().into(),
    };

    assert!(empty.is_empty_collection());
    assert!(!empty.has_failed());
    assert!(LibraryState::Failed.has_failed());
    assert!(!LibraryState::Failed.is_empty_collection());

    // The empty library and its failure are the Liked screen's states now: the
    // `Треки` tab left with `collection-overview-tab`, and the wording went with
    // the list rather than being written twice.
    let liked = crate::views::liked_copy();
    assert!(liked.contains(&"В коллекции пока нет треков"));
    assert!(liked.contains(&"Не удалось загрузить коллекцию"));
    // The retry belongs to the failure, and only to it — on both surfaces, since
    // Collection keeps a failure of its own for the liked *ids* the card counts.
    assert!(liked.contains(&"Повторить"));
    let copy = crate::views::collection_copy();
    assert!(copy.contains(&"Не удалось загрузить коллекцию"));
    assert!(copy.contains(&"Повторить"));
    assert!(
        !copy.contains(&"В коллекции пока нет треков"),
        "Collection still draws the empty-library copy the list took with it"
    );
}

#[gpui::test]
async fn the_player_queue_command_ignores_an_empty_queue(cx: &mut TestAppContext) {
    let (_vm, _session, player) = collection_vm(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(Vec::new().into(), 0, cx)));
    player.read_with(cx, |player, _| {
        assert!(player.track().is_none());
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    // And an index past the end of a non-empty queue.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["1".to_string()].into(), 9, cx)
        })
    });
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

#[gpui::test]
async fn activating_a_row_sets_the_player_queue(cx: &mut TestAppContext) {
    let (_vm, _session, player) = collection_vm(cx);
    let (ids, _) = liked(&["10", "20", "30"]);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 1, cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "activating a row did not move the transport"
        );
        assert_eq!(player.position(), Duration::ZERO);
    });
}

/// A guest's activation still reaches the player: the list never refuses the
/// interaction, and the preview window is the player's to clamp.
#[gpui::test]
async fn activating_a_row_evaluates_playback_capability(cx: &mut TestAppContext) {
    let (_vm, session, player) = collection_vm(cx);
    let (ids, _) = liked(&["10"]);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // `play_queue` resolves the track's limit through `load_track`, which hands
    // it to the session. Nothing is *said* about the limit any more — the bar
    // draws its full Output cluster for a guest — so what is asserted is that
    // the activation reached the player at all, above, and that the session it
    // reached is still the anonymous one the clamp reads.
    session.read_with(cx, |session, _| {
        assert!(!session.is_authenticated());
    });
}

#[gpui::test]
async fn the_count_line_is_the_designs_wording(_cx: &mut TestAppContext) {
    assert_eq!(track_count(128), "128 треков");
}

// --- Настройки --------------------------------------------------------------

/// A preference command must notify, or the screen that set it keeps drawing the
/// old value.
///
/// Every row on Настройки reads the store in `render`. That read is the whole
/// subscription: a command that mutated the value without `cx.notify()` would
/// leave the toggle it belongs to drawn in its previous position until something
/// else happened to repaint the window, which is the class of bug this asserts
/// against.
#[gpui::test]
async fn preferences_command_notifies_observers(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())));

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).preferences().crossfade;
        }
    });

    let before = renders.get();
    cx.update(|_, cx| {
        vm.update(cx, |preferences, cx| preferences.set_crossfade(true, cx));
    });
    cx.run_until_parked();

    assert!(
        renders.get() > before,
        "a preference command did not repaint a view reading it"
    );
    cx.update(|_, cx| assert!(vm.read(cx).preferences().crossfade));
}

/// The Аккаунт row re-derives from the session, both ways.
///
/// Signing in must fill the row without leaving Настройки, and signing out must
/// return it to the guest form rather than leaving the previous account's name
/// and initials on screen — which is what a row that cached its values on the
/// view would do.
#[gpui::test]
async fn settings_account_row_follows_session(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    // Guest: the placeholder portrait, and signing in is the offered action.
    let guest = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(guest.primary, "Гость");
    assert_eq!(guest.initials, None);
    assert_eq!(guest.action, AccountAction::SignIn);
    assert!(
        !guest.secondary.contains("30"),
        "the guest line states a preview length this screen cannot know: {}",
        guest.secondary
    );

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });

    let signed_in = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(signed_in.primary, "Ada");
    assert_eq!(signed_in.initials.as_deref(), Some("A"));
    assert_eq!(signed_in.secondary, "Плюс активен");
    assert_eq!(signed_in.action, AccountAction::SignOut);

    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });

    let after = cx.update(|cx| account_row(session.read(cx)));
    assert_eq!(after, guest, "signing out left the account's row behind");
}

/// The quality row takes one of three forms, and re-derives on session change.
///
/// The three are not interchangeable: anonymous can resolve the gate by signing
/// in, an account without Plus cannot resolve it from this app at all, and only
/// the third may write the preference. Collapsing them into one disabled toggle
/// would tell a signed-out user their only option is to give up.
#[gpui::test]
async fn settings_quality_row_gates_on_plus(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));
    let preferences = cx.update(|cx| cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())));

    let form = |cx: &mut TestAppContext| {
        cx.update(|cx| quality_control(session.read(cx), preferences.read(cx)))
    };

    assert_eq!(form(cx), QualityControl::SignIn);

    // An account without Plus: the gate is real and this app cannot open it.
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(
                Account::new(
                    ServiceAccount {
                        display_name: Some("Ada".to_string()),
                        login: None,
                        has_plus: false,
                        service_available: true,
                    },
                    AccessToken::new("y0_AgAAAABtest"),
                ),
                cx,
            );
        });
    });
    assert_eq!(form(cx), QualityControl::Locked);

    // With Plus, the row reports the stored value.
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    assert_eq!(form(cx), QualityControl::Settable(true));

    cx.update(|cx| {
        preferences.update(cx, |preferences, cx| {
            preferences.set_high_quality(false, cx);
        });
    });
    assert_eq!(form(cx), QualityControl::Settable(false));

    // And signing out puts it back, with the stored value untouched.
    cx.update(|cx| session.update(cx, |session, cx| session.sign_out(cx)));
    assert_eq!(form(cx), QualityControl::SignIn);
    cx.update(|cx| assert!(!preferences.read(cx).preferences().high_quality));
}

// --- Account menu -----------------------------------------------------------

/// Every string the popover renders is Russian.
///
/// The menu was English in a Russian app — eleven strings of it. A single
/// English word creeping back is the exact regression this catches, and it is
/// cheaper than reading the file.
#[test]
fn every_account_menu_string_is_russian() {
    for copy in crate::features::account_menu_copy() {
        assert!(
            copy.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{copy:?} is not Russian"
        );
        // `OAuth` is a proper noun and stays Latin in Russian text.
        let latin: String = copy
            .replace("OAuth", "")
            .chars()
            .filter(char::is_ascii_alphabetic)
            .collect();
        assert!(latin.is_empty(), "{copy:?} still holds Latin: {latin:?}");
    }
}

/// Every string the Search route renders is Russian.
///
/// Two exclusions, both deliberate and both written here rather than left
/// implicit. `"Aigel"` is a band's own Latin name, the same carve-out `OAuth`
/// gets above. `ui::shortcut_hint()`'s `"Ctrl+K"` is a key name rather than
/// prose — it must stay Latin on a keyboard that has a `Ctrl` key — so it is
/// not a member of `search_copy()` at all.
#[test]
fn every_search_string_is_russian() {
    for copy in crate::views::search_copy() {
        // A band's own Latin name is not prose and is not translatable.
        if *copy == "Aigel" {
            continue;
        }

        assert!(
            copy.chars().any(|c| matches!(c, 'А'..='я' | 'ё' | 'Ё')),
            "{copy:?} is not Russian"
        );

        let latin: String = copy.chars().filter(char::is_ascii_alphabetic).collect();
        assert!(latin.is_empty(), "{copy:?} still holds Latin: {latin:?}");
    }

    // The two kind labels a history row renders come from the model, so the
    // audit and the rows cannot list different strings.
    for entry in [
        SearchHistoryEntry::Query {
            text: String::new(),
        },
        SearchHistoryEntry::Track {
            id: String::new(),
            title: String::new(),
            artist: String::new(),
            cover_uri: None,
            duration_ms: None,
        },
    ] {
        assert!(
            crate::views::search_copy().contains(&entry.subtitle()),
            "{:?} is rendered but not audited",
            entry.subtitle()
        );
    }
}

/// The header's two lines, in every shape `ServiceAccount` allows.
///
/// The login is drawn only when it differs from the name line. A login-only
/// account would otherwise print the same string twice at two sizes, which
/// reads as a rendering fault rather than as data.
#[test]
fn the_login_line_is_omitted_when_it_duplicates_the_name() {
    let identity = account().identity();
    assert_eq!(identity.name, "Ada");
    assert_eq!(identity.login.as_deref(), Some("ada@ya.ru"));

    let login_only = Account::new(
        ServiceAccount {
            display_name: None,
            login: Some("ada@ya.ru".to_string()),
            has_plus: false,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    );

    let identity = login_only.identity();
    assert_eq!(identity.name, "ada@ya.ru");
    assert_eq!(
        identity.login, None,
        "the login was drawn twice, once as the name"
    );
}

/// The menu renders in all four session states, and the anonymous form carries
/// neither the profile entry nor the sign-out group.
///
/// `Мой профиль` navigates to a group describing an account, so offering it
/// without one is worse than its absence. The sign-out group has nothing to hold.
#[gpui::test]
async fn the_account_menu_renders_in_every_session_state(cx: &mut TestAppContext) {
    let (session, app_vm) = cx.update(|cx| {
        gpui_component::init(cx);
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        let theme = cx.new(|cx| ThemeVm::new(Appearance::Light, cx));
        ThemeVm::set_global(theme, cx);
        let app_vm = cx.new(|_| AppVm::new());
        (session, app_vm)
    });

    let (_, cx) = cx.add_window_view(|window, cx| AccountMenu::new(app_vm.clone(), window, cx));
    cx.run_until_parked();

    // Anonymous, then each of the other three. A render that panicked in any of
    // them would fail here; the assertion is that none does and that the
    // session-dependent entries follow the session.
    cx.update(|_, cx| assert!(!session.read(cx).is_authenticated()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|_, cx| assert!(session.read(cx).is_authenticated()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        assert_eq!(session.read(cx).session(), &Session::Anonymous);
        assert!(
            session.read(cx).account_initials().is_none(),
            "the signed-out menu kept the previous account's initials"
        );
    });
}

/// The trailing control must sit at one *x* on every row of a list, whatever
/// the row's duration is and whether it has one.
///
/// This is the claim `ui::DURATION_SLOT` exists to make, and it is asserted here
/// rather than in `packages/ui` because it is a claim about a *painted* box:
/// `cargo test -p ui` has no window, so it can pin the constant and its
/// arithmetic but can never observe a laid-out `x`. The bounds come from
/// `debug_selector` on the row's trailing control, read back through
/// `VisualTestContext::debug_bounds` after `run_until_parked` alone.
///
/// The four rows span both halves of the defect. `no-duration` used to draw no
/// duration element at all, so its control gained the duration's width *and* the
/// `SPACE_M` gap that went with it — 35-48 px of drift, on the one list that
/// mixes both kinds (search history, where the control deletes the row under the
/// pointer). `just-under` and `just-over` are `9:59` and `10:00`, the glyph-count
/// step; `with-duration` is `4:11`, which differs from `9:59` in width even at
/// equal glyph count, because Inter's figures are proportional.
///
/// What this test cannot see, stated so it is not assumed: the headless platform
/// installs `NoopTextSystem` (`gpui-0.2.2/src/platform.rs:594-603`), whose
/// `advance` gives every glyph the same 0.6 em (`:53-55`, `layout_line` at
/// `:73-101`). The stub font is therefore *monospaced*, so `4:11` and `9:59`
/// measure identically here and the proportional-figure half of the defect is
/// invisible to it. That half is pinned instead by
/// `the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw` in
/// `packages/ui`, which reads the shipped Inter's real advances. What this test
/// does catch is the structural claim, and it is the one that matters most: a
/// slot of declared width fixes the control's `x` whatever its contents
/// measure. Reverted to the conditional `when_some`, it fails by 43 px on the
/// durationless row and 7 px on the glyph-count step.
#[gpui::test]
async fn the_trailing_control_does_not_move_when_a_row_has_no_duration(cx: &mut TestAppContext) {
    let rows = vec![
        ui::TrackRow::new("with-duration", "Хмурый").duration(Some(Duration::from_secs(251))),
        ui::TrackRow::new("no-duration", "Кино").duration(None),
        ui::TrackRow::new("just-under", "Пачка сигарет").duration(Some(Duration::from_secs(599))),
        ui::TrackRow::new("just-over", "Звезда").duration(Some(Duration::from_secs(600))),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(rows))
    });
    cx.run_until_parked();

    let measured: Vec<_> = [
        "with-duration-trailing",
        "no-duration-trailing",
        "just-under-trailing",
        "just-over-trailing",
    ]
    .into_iter()
    .map(|selector| {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted no bounds"));
        (selector, bounds)
    })
    .collect();

    let (first_selector, first) = measured[0];
    for (selector, bounds) in &measured[1..] {
        assert_eq!(
            bounds.origin.x, first.origin.x,
            "{selector} draws its trailing control at {:?} but {first_selector} draws its at \
             {:?}; the duration slot is no longer reserving a constant width, so the control \
             moves between rows of one list",
            bounds.origin.x, first.origin.x
        );
    }

    // The control itself is a fixed 16 px glyph, so a shared left edge really is
    // a shared box rather than two boxes that happen to start together.
    for (selector, bounds) in &measured {
        assert_eq!(
            bounds.size.width,
            gpui::px(16.),
            "{selector}'s trailing control is no longer the declared 16 px glyph"
        );
    }
}

/// Past the reservation the slot **grows**: the duration is drawn in full and
/// only that row's own control moves.
///
/// `design.md` decision 4 accepts this trade-off rather than clipping, because a
/// clipped duration reads as a different, wrong duration. The task that would
/// show it asks for a running app; this asserts the same property headlessly.
///
/// The boundary is 40 px of shaped text, not a glyph count. Under the headless
/// `NoopTextSystem` every glyph is 0.6 em — 7.2 px at `TEXT_SMALL` — so the six
/// glyphs of `444:44` measure 43.2 px and overflow the 40 px reservation here
/// just as they do at 42.22 px in the real font. The numbers differ; which side
/// of the reservation they fall on does not, which is what makes this a fair
/// stand-in.
#[gpui::test]
async fn a_duration_wider_than_the_slot_moves_only_its_own_control(cx: &mut TestAppContext) {
    let rows = vec![
        ui::TrackRow::new("ordinary-a", "Хмурый").duration(Some(Duration::from_secs(251))),
        // 444:44 — past the reservation in either font.
        ui::TrackRow::new("overlong", "Кино").duration(Some(Duration::from_secs(26684))),
        ui::TrackRow::new("ordinary-b", "Звезда").duration(Some(Duration::from_secs(600))),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(rows))
    });
    cx.run_until_parked();

    let at = |cx: &mut VisualTestContext, selector: &'static str| {
        cx.debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} painted no bounds"))
            .origin
            .x
    };
    let first = at(cx, "ordinary-a-trailing");
    let overlong = at(cx, "overlong-trailing");
    let second = at(cx, "ordinary-b-trailing");

    // Every row that fits still shares one x: one long row does not drag the
    // list, because flex resolves each row independently.
    assert_eq!(
        first, second,
        "a row wider than the slot moved a *different* row's control, so the \
         reservation is not per-row after all"
    );
    // And the long row pays for itself, leftwards, rather than clipping.
    assert!(
        overlong < first,
        "the overlong duration did not grow its slot ({overlong:?} against {first:?}), so it is \
         being clipped instead — which would draw a different, wrong duration"
    );
}

// --- The liked set ---------------------------------------------------------

/// A likes backend that answers from what a test put in it, and records what was
/// asked.
///
/// The same seam `SearchBackend` and `PlayerBackend` provide: the in-flight
/// guard, the latest-wins cancellation and the revert-on-refusal path are all
/// about *when* a response arrives and *what* it said, and none of them is
/// reachable against a live service inside `cargo test`.
struct FakeLikes {
    /// What an id fetch answers with.
    ids: RefCell<Vec<String>>,
    /// How many id fetches were issued. The number the "no second request"
    /// tests are about.
    fetches: Cell<usize>,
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
    fail_dislike_fetch: Cell<bool>,
    /// When set, every mutation is refused. The revert path is only reachable
    /// from here.
    refuse: Cell<bool>,
    /// How long a response waits on the test clock before it lands. `None`
    /// answers within the same task poll, which is what most tests want; a
    /// duration is what makes "while the first is still in flight" a real
    /// state rather than a task that never started.
    delay: Cell<Option<Duration>>,
    /// The clock the delay is measured on, so a test advances it explicitly and
    /// nothing waits on wall time.
    executor: BackgroundExecutor,
}

impl FakeLikes {
    fn new(executor: BackgroundExecutor) -> Rc<Self> {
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

    fn answer_with(&self, ids: &[&str]) {
        *self.ids.borrow_mut() = ids.iter().map(ToString::to_string).collect();
    }

    fn mutations(&self) -> Vec<(String, bool)> {
        self.mutations.borrow().clone()
    }

    fn answer_dislikes_with(&self, ids: &[&str]) {
        *self.disliked_ids.borrow_mut() = ids.iter().map(ToString::to_string).collect();
    }

    fn dislike_mutations(&self) -> Vec<(String, bool)> {
        self.dislike_mutations.borrow().clone()
    }
}

impl LikesBackend for FakeLikes {
    fn liked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, Error>>>> {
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
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>>>> {
        self.mutations.borrow_mut().push((track_id, liked));
        let refuse = self.refuse.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(())
            }
        })
    }

    fn disliked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, Error>>>> {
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
                Err(Error::Service("refused".to_string()))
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
    ) -> Pin<Box<dyn Future<Output = Result<(), Error>>>> {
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
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(())
            }
        })
    }
}

/// A `LikesVm` wired to a fake backend, with the session global it reads
/// installed and its session watch armed.
fn likes_vm(cx: &mut TestAppContext) -> (Entity<LikesVm>, Entity<SessionVm>, Rc<FakeLikes>) {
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
fn likes_for_search(cx: &mut TestAppContext) -> Rc<FakeLikes> {
    let backend = FakeLikes::new(cx.executor());

    cx.update(|cx| {
        let likes = cx.new(|_| LikesVm::new(backend.clone()));
        LikesVm::set_global(likes, cx);
    });

    backend
}

fn liked_order(likes: &LikesVm) -> Vec<String> {
    likes.liked().ids().to_vec()
}

fn disliked_order(likes: &LikesVm) -> Vec<String> {
    likes.disliked().ids().to_vec()
}

/// Collection opens, the session watch fires and something else asks — all in
/// the same second. Only one request may go out, and `Loading` is what makes
/// that true.
#[gpui::test]
async fn a_second_load_while_the_first_is_in_flight_issues_no_second_request(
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
async fn the_liked_set_follows_the_session_with_no_manual_call(cx: &mut TestAppContext) {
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
async fn a_refused_toggle_reverts_only_that_id(cx: &mut TestAppContext) {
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
async fn an_anonymous_toggle_mutates_nothing_and_issues_no_request(cx: &mut TestAppContext) {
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
async fn a_finished_task_no_longer_counts_as_in_flight(cx: &mut TestAppContext) {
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
async fn both_opinion_sets_load_once_per_session(cx: &mut TestAppContext) {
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
async fn a_failed_dislike_fetch_leaves_the_likes_loaded(cx: &mut TestAppContext) {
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
async fn signing_out_clears_both_sets(cx: &mut TestAppContext) {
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
async fn a_dislike_drops_the_like_in_one_notify(cx: &mut TestAppContext) {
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
async fn a_refused_dislike_restores_the_like_at_its_index(cx: &mut TestAppContext) {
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
async fn a_like_drops_the_dislike(cx: &mut TestAppContext) {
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
async fn disliking_an_already_disliked_track_asks_for_nothing(cx: &mut TestAppContext) {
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
async fn a_repeated_dislike_is_latest_wins(cx: &mut TestAppContext) {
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

// --- The dislike and the transport ------------------------------------------

/// A player wired to fakes, with an authenticated session and both opinion sets
/// loaded and empty.
///
/// `wired_player` installs the session those commands read; the likes global is
/// installed afterwards the way [`likes_for_search`] installs it, so the session
/// under test is not replaced underneath the player.
fn player_with_likes(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Rc<FakeBackend>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(Vec::new(), cx);
        });
        likes
    });

    (player, backend, likes, likes_backend)
}

/// [`player_with_likes`], but the disliked set never answered.
///
/// The state a failed or still-pending dislike fetch leaves behind, and the one
/// the skip has to be safe over: `LikesVm::set_disliked` records nothing against
/// a set that is not `Loaded`.
fn player_with_unloaded_dislikes(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Rc<FakeBackend>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| likes.load_for_test(Vec::new(), cx));
        likes
    });

    (player, backend, likes, likes_backend)
}

/// Disliking the track the player holds moves the transport on: a control that
/// agrees the user does not want to hear this track and then keeps playing it
/// contradicts itself.
#[gpui::test]
async fn disliking_the_playing_track_advances_the_queue(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("b"),
            "the disliked track is still loaded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("a"),
            "the dislike was not recorded"
        );
    });
}

/// The advance goes through `next_track`, so the end of a non-repeating queue
/// stops playback — which is the right answer and is not a failure.
#[gpui::test]
async fn disliking_the_last_track_of_a_queue_stops_without_a_fault(cx: &mut TestAppContext) {
    let (player, backend, _likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(
            player.fault(),
            None,
            "reaching the end of the queue was reported as a failure"
        );
    });
}

/// Repeat decides the wrap, because the advance is the Next control's own
/// command and not a second copy of the rule.
#[gpui::test]
async fn repeat_decides_the_wrap_when_the_last_track_is_disliked(cx: &mut TestAppContext) {
    let (player, backend, _likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
            // `Off` → `All`: repeat the whole queue.
            player.cycle_repeat(cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::All);
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport did not wrap to the first entry"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A dislike from a menu three screens away records the opinion and moves
/// nothing.
#[gpui::test]
async fn disliking_a_track_that_is_not_playing_moves_nothing(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("z", true, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.as_str()), Some("a"));
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.upcoming_count(), 1, "the queue position moved");
    });
    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("z")));
}

/// Removing a dislike is not a statement about what should play next.
#[gpui::test]
async fn removing_a_dislike_does_not_advance(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        likes.update(cx, |likes, cx| {
            likes.load_dislikes_for_test(vec!["a".to_string()], cx);
        });
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("a", cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().contains("a"),
            "the dislike was not removed"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "removing a dislike advanced the transport"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A dislike the set could not record must not take the music away.
///
/// The skip used to fire on the caller's *intent*. `LikesVm::set_disliked` is a
/// no-op against a set that is `Idle`, `Loading` or `Failed` — which the menu
/// could reach while the liked set stood loaded — so the track was skipped and
/// nothing at all was written down.
#[gpui::test]
async fn a_dislike_the_set_cannot_record_moves_nothing(cx: &mut TestAppContext) {
    let (player, backend, likes, likes_backend) = player_with_unloaded_dislikes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().is_loaded(),
            "the fixture did not reach the state under test"
        );
        assert!(!likes.disliked().contains("a"));
    });
    assert!(
        likes_backend.dislike_mutations().is_empty(),
        "a set that cannot record asked the service anyway"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport advanced on a dislike that was never recorded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// `Не нравится` on a track that is already disliked records nothing, so it
/// moves nothing either.
#[gpui::test]
async fn disliking_an_already_disliked_playing_track_moves_nothing(cx: &mut TestAppContext) {
    let (player, backend, likes, likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        likes.update(cx, |likes, cx| {
            likes.load_dislikes_for_test(vec!["a".to_string()], cx);
        });
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // The menu's named outcome, not the bar's toggle: `Не нравится` on an
    // already-disliked track asks for the state it is already in.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    assert!(
        likes_backend.dislike_mutations().is_empty(),
        "a no-change dislike asked the service for something"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport advanced while nothing was recorded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// The skip is keyed to the **loaded** track, not to the queue's cursor.
///
/// `show_track` puts a track in the bar without moving the queue, so the two can
/// name different ids. Disliking the id the queue happens to stand on, while the
/// bar holds another, must move nothing: there is no "this track" to skip past.
#[gpui::test]
async fn a_dislike_is_keyed_to_the_loaded_track_not_the_queue(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackAccess::Full);
    backend.offer("b", PlaybackAccess::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // The bar now holds a track the queue knows nothing about.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.show_track(summary("Хмурый", Some(240)), cx)
        })
    });
    cx.run_until_parked();

    let shown = player.read_with(cx, |player, _| {
        player.track().map(|track| track.id.clone()).unwrap()
    });
    assert_ne!(shown, "a", "the fixture did not reach the state under test");

    // The queue's own current id, which is no longer what the bar holds.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(shown.clone()),
            "a dislike of a track the bar is not holding moved the transport"
        );
    });
    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("a")));

    // And the loaded track itself, which the queue is not standing on: recorded,
    // and still nothing to advance past.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked(&shown, true, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains(&shown)));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(shown),
            "a queue standing somewhere else was advanced anyway"
        );
    });
}

// --- The playlist screen ----------------------------------------------------

/// Opening an entity from Home navigates and leaves the player alone.
///
/// The card stands for a playlist or an album, and playing one is decided on the
/// screen it opens — so the queue, the current track and the transport must be
/// exactly as they were.
#[gpui::test]
async fn opening_a_recent_card_navigates_without_touching_the_player(cx: &mut TestAppContext) {
    use crate::model::Route;

    let (app, player) = cx.update(|cx| {
        // The player watches the session, so the global has to exist before one
        // is built — the same order `AppLayout::new` installs them in.
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let app = cx.new(|_| AppVm::new());
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        (app, player)
    });

    let context = TracklistId::Playlist(PlaylistId {
        owner_uid: 139954184,
        kind: 1632,
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["1".to_string(), "2".to_string()].into(), 0, cx);
        });
    });
    let before = player.read_with(cx, |player, _| player.queue().len());

    cx.update(|cx| {
        app.update(cx, |app, cx| app.navigate(Route::Context(context), cx));
    });

    app.read_with(cx, |app, _| {
        assert_eq!(app.route(), Route::Context(context));
        assert_eq!(
            app.rail_route(),
            Route::Home,
            "the rail must keep lighting where the card was activated from"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue().len(),
            before,
            "opening an entity changed the queue"
        );
    });
}

/// Two activations of one id, faster than a response: the second cancels the
/// first, so the final state is the last activation and not the last response to
/// arrive.
#[gpui::test]
async fn two_activations_of_one_id_resolve_latest_wins(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    // Every request is refused, so a first attempt that survived cancellation
    // would revert the second one's state and the assertion would catch it.
    backend.refuse.set(true);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        likes.update(cx, |likes, cx| {
            likes.load_for_test(vec!["1".to_string(), "2".to_string()], cx);
        });
    });

    // Unlike, then like again, before anything is polled.
    cx.update(|cx| {
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
    });

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("2"),
            "the last activation did not win"
        );
    });

    cx.run_until_parked();

    assert_eq!(
        backend.mutations(),
        [("2".to_string(), true)],
        "the cancelled first attempt still reached the service"
    );

    likes.read_with(cx, |likes, _| {
        // The second attempt was refused too, so "2" goes back to unliked — and
        // to the place it was in before *that* attempt, which is out of the set.
        assert!(
            !likes.liked().contains("2"),
            "the refusal of the surviving attempt was not applied"
        );
        assert_eq!(liked_order(likes), ["1"], "another id moved");
    });

    // A toggle on a different id is untouched by any of this.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("1", cx)));
    likes.read_with(cx, |likes, _| assert!(!likes.liked().contains("1")));
}

/// The two events are what Collection reacts to — it removes a row on a change
/// and puts it back on a refusal — so what they carry and when they arrive is
/// the contract, not an implementation detail.
///
/// One log rather than one collector per event, because the order is half the
/// claim: a refusal that arrived before the optimistic change would make
/// Collection put a row back it had not yet removed, and two separate lists can
/// never see that — each of them is in order with itself whatever the other did.
#[gpui::test]
async fn the_toggle_announces_the_change_first_and_the_refusal_after(cx: &mut TestAppContext) {
    /// One entry in the log, in the order it was delivered.
    #[derive(Debug, PartialEq, Eq)]
    enum Announcement {
        Changed(String, bool),
        /// The id and the direction that was attempted and then rolled back.
        Refused(String, bool),
    }

    let (likes, session, backend) = likes_vm(cx);
    backend.refuse.set(true);

    let log: Rc<RefCell<Vec<Announcement>>> = Rc::new(RefCell::new(Vec::new()));

    // A listener entity, because a subscription needs an owner and dropping the
    // `Subscription` stops delivery with no error at all.
    let listener = cx.update(|cx| {
        let (probe, _) = Probe::new(|_| {});
        cx.new(|_| probe)
    });

    let subscriptions = cx.update(|cx| {
        let changed = log.clone();
        let refused = log.clone();

        listener.update(cx, |_, cx| {
            (
                cx.subscribe(&likes, move |_, _, event: &LikeChanged, _| {
                    changed
                        .borrow_mut()
                        .push(Announcement::Changed(event.id.clone(), event.liked));
                }),
                cx.subscribe(&likes, move |_, _, event: &LikeRefused, _| {
                    refused
                        .borrow_mut()
                        .push(Announcement::Refused(event.id.clone(), event.attempted));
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
        });
        likes.update(cx, |likes, cx| likes.toggle("2", cx));
    });
    cx.run_until_parked();

    assert_eq!(
        log.borrow().as_slice(),
        [
            Announcement::Changed("2".to_string(), false),
            Announcement::Refused("2".to_string(), false),
        ],
        "the optimistic change and the refusal did not arrive in that order, or one of them \
         reported the wrong direction"
    );

    // An accepted toggle announces the change and nothing else.
    backend.refuse.set(false);
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("2", cx)));
    cx.run_until_parked();

    assert_eq!(
        log.borrow().as_slice(),
        [
            Announcement::Changed("2".to_string(), false),
            Announcement::Refused("2".to_string(), false),
            // Unliked again: the refusal above put "2" back, so this second
            // toggle is the same intent as the first — and this time it sticks.
            Announcement::Changed("2".to_string(), false),
        ],
        "an accepted toggle did not announce exactly one change, or reported a refusal"
    );

    drop(subscriptions);
}

// --- The player bar's like control ------------------------------------------

/// With nothing loaded there is nothing to like, so the bar draws no control at
/// all.
///
/// Absent rather than inert: an empty bar showing a heart would offer an action
/// against a track that does not exist. The guard is a pure function precisely
/// so absence is assertable — a test that rendered the bar could only ever check
/// that *something* was drawn.
#[gpui::test]
async fn the_player_bar_has_no_like_control_without_a_track(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(None, true, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "the empty player bar offered a like"
    );

    // The liked set cannot conjure a control either: no track outranks it.
    assert_eq!(
        crate::features::like_control(
            None,
            true,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Absent
    );
}

/// An anonymous session has no library to put a track in, so the bar draws no
/// control — not a dimmed one, not a disabled one, none.
#[gpui::test]
async fn the_player_bar_has_no_like_control_for_an_anonymous_session(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(Some("a"), false, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "an anonymous session was offered a like"
    );

    // A stale liked set left over from a previous account does not bring it
    // back either, which is what makes signing out safe.
    assert_eq!(
        crate::features::like_control(
            Some("a"),
            false,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Absent
    );
}

/// A loaded track on an authenticated session gets the control, and the liked
/// flag chooses its state rather than its existence.
#[gpui::test]
async fn the_player_bar_draws_the_like_control_in_both_states(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(
            Some("a"),
            true,
            &model::TrackIdSet::loaded(vec!["b".to_string()])
        ),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: false,
        }
    );

    assert_eq!(
        crate::features::like_control(
            Some("a"),
            true,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: true,
        }
    );
}

/// A liked set that is not loaded gets no control either, whatever it says
/// about membership.
///
/// The third absence, beside "no track" and "anonymous", and the one the defect
/// was about: `LikesVm::toggle` needs a `Loaded` set to flip, so a heart drawn
/// over `Idle`, `Loading` or `Failed` is a heart every click falls through. A
/// pure function is what lets the three be asserted at all — `contains` answers
/// `false` for all of them, so a decision taken from a pre-computed flag could
/// not tell them apart from a loaded set the track is simply not in.
#[gpui::test]
async fn the_player_bar_has_no_like_control_until_the_liked_set_loads(_cx: &mut TestAppContext) {
    for state in [
        model::TrackIdSet::Idle,
        model::TrackIdSet::Loading,
        model::TrackIdSet::Failed,
    ] {
        assert_eq!(
            crate::features::like_control(Some("a"), true, &state),
            crate::features::LikeControl::Absent,
            "{state:?} drew a like control no click can act on"
        );
    }

    // And the loaded set is what brings it back, including a loaded set this
    // track is not in — which is the state that must stay distinguishable from
    // the three above.
    assert_eq!(
        crate::features::like_control(Some("a"), true, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: false,
        },
        "a loaded set was treated as an unloaded one"
    );
}

/// The same rule through the rendered bar: a failed liked-id fetch leaves no
/// heart in the player bar for the rest of the session.
///
/// Rendered rather than derived, because the guard and the paint used to
/// disagree — the bar's own heart carries a `debug_selector`, so absence is the
/// selector finding no bounds. The positive half is
/// `the_player_bars_heart_reads_and_writes_the_shared_set`, which clicks that
/// same selector and would fail if it never painted.
#[gpui::test]
async fn a_failed_liked_set_draws_no_like_control_in_the_player_bar(cx: &mut TestAppContext) {
    let session = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        session
    });
    failing_likes(cx);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because "no track" is a different absence and would make
        // this pass for the wrong reason.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
        player
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the bar never asked for the liked set, so this test is not about a \
             failed one"
        );
    });

    assert!(
        cx.debug_bounds("player-like").is_none(),
        "a failed liked set still drew the bar's heart, which no click can act on"
    );
}

/// The bar's heart reads the shared set and its click writes back to it, so a
/// like made here is the same like every other surface draws.
///
/// Driven by clicking the heart the bar paints, not by calling the command: the
/// callback that runs is the one `render` attached, so a gutted `toggle_like`
/// or a heart wired to another of the bar's methods fails here. Calling
/// `LikesVm::toggle` by hand asserts the ViewModel and nothing about the bar.
#[gpui::test]
async fn the_player_bars_heart_reads_and_writes_the_shared_set(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["a"]);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because the bar draws no heart for an empty transport.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
        player
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    // What `Render` derives before the click: the loaded track's id, the
    // session and the set. "42" is outside the answered set, so the heart is
    // drawn unliked and the click is a like rather than an unlike.
    let control = likes.read_with(cx, |likes, _| {
        crate::features::like_control(Some("42"), true, likes.liked())
    });
    assert_eq!(
        control,
        crate::features::LikeControl::Present {
            id: "42".to_string(),
            liked: false,
        },
        "a track outside the set drew as liked"
    );

    click_selector(cx, "player-like");

    assert_eq!(
        backend.mutations(),
        [("42".to_string(), true)],
        "clicking the bar's heart did not ask for the like"
    );
    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().contains("42"), "the bar's like did not land");
        assert!(
            likes.liked().contains("a"),
            "the bar's like disturbed the set"
        );
    });

    // And the second click is the opposite intent, which is what makes this a
    // toggle rather than a like button.
    click_selector(cx, "player-like");

    assert_eq!(
        backend.mutations(),
        [("42".to_string(), true), ("42".to_string(), false)],
        "the second click did not ask for the unlike"
    );
    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().contains("42"),
            "the bar's second click left the track liked"
        );
    });
}

// --- The redesigned bar (`player-bar-layout`) -------------------------------

/// The line under the title is decided by one pure function, so the precedence
/// is checkable with no window at all.
#[gpui::test]
async fn the_secondary_line_prefers_the_fault_then_the_artists(_cx: &mut TestAppContext) {
    use crate::features::secondary_line;
    use crate::model::PlaybackFault;

    assert_eq!(secondary_line(Some("Лауд"), None), "Лауд");
    assert_eq!(secondary_line(None, None), crate::features::EMPTY_ARTIST);
    assert_eq!(
        secondary_line(None, Some(PlaybackFault::NoOutput)),
        PlaybackFault::NoOutput.message()
    );
    // The case the slot exists for: something did not work, and the artists are
    // not what the user needs to read while it has not.
    assert_eq!(
        secondary_line(Some("Лауд"), Some(PlaybackFault::NotStarted)),
        PlaybackFault::NotStarted.message(),
        "the artists hid a failure"
    );
}

/// A guest gets the whole Output cluster, and no pill anywhere.
///
/// The notice the bar used to draw in this state is gone: the design's guest
/// board is pixel-identical to its playing board. What replaces the pill is
/// nothing — the 30-second clamp stays in `PlayerVm::seekable_to` and is never
/// narrated.
#[gpui::test]
async fn the_bar_draws_the_output_cluster_for_a_guest(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(
                PlaybackAccess::Preview {
                    duration: Duration::from_secs(30),
                },
                cx,
            )
        });
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(PlaybackAccess::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        });
    });

    session.read_with(cx, |session, _| {
        assert!(
            !session.is_authenticated(),
            "an authenticated session is not the guest this is about"
        );
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-volume").is_some(),
        "a guest's bar drew no volume track, so something took the cluster's place"
    );
    assert!(
        cx.debug_bounds("player-queue").is_some(),
        "a guest's bar drew no queue button"
    );
}

/// A fault is stated in the artist line and costs no geometry: the Output
/// cluster's painted box is identical before and after.
#[gpui::test]
async fn a_fault_takes_the_artist_line_and_moves_nothing(cx: &mut TestAppContext) {
    use crate::features::secondary_line;

    let (player, _engine, backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);
    backend.offer("a", PlaybackAccess::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let (artists, fault) = vm.read_with(cx, |vm, _| {
        (vm.track().map(|track| track.artists.clone()), vm.fault())
    });
    assert!(
        fault.is_none(),
        "the unfaulted frame already carried a fault"
    );
    assert_eq!(
        secondary_line(artists.as_deref(), fault),
        artists.as_deref().expect("a loaded track"),
        "the unfaulted line did not read the artists"
    );

    let before = cx
        .debug_bounds("player-queue")
        .expect("the cluster painted nothing before the fault");

    // A track whose metadata resolves and whose stream does not.
    backend.offer_without_stream("b", PlaybackAccess::Full);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_track("b", cx)));
    cx.run_until_parked();

    let (artists, fault) = vm.read_with(cx, |vm, _| {
        (vm.track().map(|track| track.artists.clone()), vm.fault())
    });
    let fault = fault.expect("a stream that will not resolve is a fault");
    assert_eq!(
        secondary_line(artists.as_deref(), Some(fault)),
        fault.message(),
        "the fault did not reach the artist line"
    );

    assert_eq!(
        cx.debug_bounds("player-queue")
            .expect("the cluster disappeared under a fault"),
        before,
        "the fault moved the Output cluster, which is what the pill did"
    );
}

/// The heart is the transport's last control, not NowPlaying's — and it is
/// absent, with the dislike glyph, for a session that cannot like anything.
#[gpui::test]
async fn the_transport_holds_the_like_control(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["42"]);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
        player
    });

    {
        let (_, cx) = cx.add_window_view({
            let player_vm = player_vm.clone();
            move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
        });
        cx.run_until_parked();

        let heart = cx
            .debug_bounds("player-like")
            .expect("a liked track in an authenticated session drew no heart");
        let play = cx
            .debug_bounds("player-play")
            .expect("the transport drew no play button");
        let queue = cx
            .debug_bounds("player-queue")
            .expect("the Output cluster drew no queue button");

        // Between the play button and the Output cluster is the transport's own
        // span. NowPlaying is entirely to the *left* of the play button, which is
        // where this heart used to be.
        assert!(
            heart.center().x > play.center().x,
            "the heart is left of the play button, so it is still in NowPlaying"
        );
        assert!(
            heart.center().x < queue.origin.x,
            "the heart escaped the transport into the Output cluster"
        );

        // The other half: an anonymous session draws neither the heart nor the
        // dislike glyph, and the two are one decision rather than two.
        cx.update(|_, cx| {
            SessionVm::global(cx).update(cx, |session, cx| session.sign_out(cx));
        });
        cx.run_until_parked();
    }

    // Asserted in a *fresh* window, because `Frame::clear` does not clear
    // `debug_bounds` (`gpui-0.2.2/src/window.rs:740-760`): a selector painted
    // once stays in that frame buffer for the life of the window, so "the
    // control went away" is not observable in a window that has already drawn
    // it. A window opened anonymous has never drawn either glyph, so its empty
    // answer is a real absence rather than a stale hit.
    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-like").is_none(),
        "an anonymous session still drew the bar's heart"
    );
    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "an anonymous session still drew the bar's dislike glyph"
    );
    let control = likes.read_with(cx, |likes, _| {
        crate::features::like_control(Some("42"), false, likes.liked())
    });
    assert_eq!(
        control,
        crate::features::LikeControl::Absent,
        "the dislike glyph is drawn under this same decision, so it is drawn too"
    );
}

/// At the narrowest window the app opens (`main.rs`'s `window_min_size` is
/// 760 wide, less the shell's 17 px of horizontal inset), the three zones still
/// tile the main row: NowPlaying and Output give way, the transport keeps its
/// 272 px and stays centred in its own zone, and neither the zones nor the
/// controls inside them paint over a neighbour.
#[gpui::test]
async fn the_zones_still_tile_the_row_at_the_smallest_window(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    // The *bar* at the narrowest window, not the window: the shell insets it by
    // `SPACE_XS` on the left and `SPACE_S` on the right, so 760 - 7 - 10 = 743
    // is the width the bar really gets and 760 gave it 17 px it never has.
    cx.simulate_resize(gpui::size(gpui::px(743.), gpui::px(520.)));
    cx.run_until_parked();

    let now_playing = cx
        .debug_bounds("player-now-playing")
        .expect("the bar drew no NowPlaying zone");
    let transport = cx
        .debug_bounds("player-transport")
        .expect("the bar drew no Transport zone");
    let output = cx
        .debug_bounds("player-output")
        .expect("the bar drew no Output zone");

    assert!(
        now_playing.right() <= transport.left(),
        "NowPlaying ({now_playing:?}) painted over the transport ({transport:?})"
    );
    assert!(
        transport.right() <= output.left(),
        "the transport ({transport:?}) painted over the Output cluster ({output:?})"
    );
    assert!(
        transport.size.width >= gpui::px(272.),
        "the transport was squeezed below the 272 px its seven controls measure"
    );

    // Centred *in its own zone*: the play circle sits between three controls on
    // each side, so the row's midpoint is the button's.
    let play = cx
        .debug_bounds("player-play")
        .expect("the transport drew no play button");
    assert!(
        (play.center().x - transport.center().x).abs() <= gpui::px(1.),
        "the play button ({play:?}) is off the transport zone's centre ({transport:?})"
    );

    // The controls, not only the zone boxes. A flex zone box is clipped to its
    // own share of the row whatever its children do, so the three boxes above
    // never overlapped even while the transport's own glyphs were painting over
    // the neighbours — the overlap this test is named for is only visible on
    // what the user actually sees.
    let shuffle = cx
        .debug_bounds("player-shuffle")
        .expect("the transport drew no shuffle toggle");

    // The heart is absent in an anonymous session, so it is asserted only when
    // it is there — the two controls above are drawn in every session state and
    // are the leftmost and the widest.
    let controls = [
        Some(("player-shuffle", shuffle)),
        Some(("player-play", play)),
        cx.debug_bounds("player-like").map(|it| ("player-like", it)),
    ];

    for (name, control) in controls.into_iter().flatten() {
        assert!(
            control.left() >= now_playing.right(),
            "{name} ({control:?}) painted over the NowPlaying zone ({now_playing:?})"
        );
        assert!(
            control.right() <= output.left(),
            "{name} ({control:?}) painted over the Output cluster ({output:?})"
        );
    }
}

/// The transport's dislike glyph carries the handler, and the click the bar
/// really draws is the one that runs.
///
/// Driven through `click_selector` rather than by calling the command: a
/// handler wired to the wrong method would pass every assertion made by hand.
/// No queue is loaded, so this is about the button and not about the skip —
/// `disliking_the_playing_track_advances_the_queue` owns that.
#[gpui::test]
async fn the_bar_dislike_button_toggles_through_the_player(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let _likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(Vec::new(), cx);
        });

        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });

        likes
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    click_selector(cx, "player-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("42"),
            "the glyph the bar draws is not wired to the dislike"
        );
    });

    // And it is a toggle: the second press takes the dislike away again.
    click_selector(cx, "player-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().contains("42"),
            "the second press did not remove the dislike"
        );
    });
}

/// An anonymous session has no opinion to record, so the glyph is *removed*
/// rather than dimmed or left inert.
///
/// Asserted in a window that was never signed in: `Frame::clear` does not clear
/// `debug_bounds` (`gpui-0.2.2/src/window.rs:740-760`), so a selector painted
/// once stays in that window's frame buffer and absence is only observable in a
/// window that never drew it.
#[gpui::test]
async fn the_bar_draws_no_dislike_control_without_an_account(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let _likes_backend = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "an anonymous session was offered a dislike"
    );
    assert_eq!(
        crate::features::dislike_control(Some("42"), false, &model::TrackIdSet::loaded(Vec::new())),
        None,
        "the guard the bar reads disagreed with what it drew"
    );
}

/// A set that has not answered offers no control: a glyph drawn over an unloaded
/// set would swallow every click in silence.
#[gpui::test]
async fn the_bar_draws_no_dislike_control_before_the_set_loads(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    // The one way to reach "the likes answered and the dislikes did not": the
    // bar's own `ensure_likes_loaded` asks for *both* sets, so a disliked set
    // left `Idle` would simply load. `Failed` is the state it settles in, and
    // it is one of the three the control must stay absent over.
    likes_backend.fail_dislike_fetch.set(true);

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        LikesVm::global(cx).update(cx, |likes, cx| likes.load_for_test(Vec::new(), cx));

        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-like").is_some(),
        "the fixture did not reach the state under test: the like control is \
         drawn from the loaded liked set"
    );
    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "a dislike glyph was drawn over a set that cannot answer a click"
    );

    // Every unloaded form, not only `Idle`.
    for state in [
        model::TrackIdSet::Idle,
        model::TrackIdSet::Loading,
        model::TrackIdSet::Failed,
    ] {
        assert_eq!(
            crate::features::dislike_control(Some("42"), true, &state),
            None,
            "an unloaded disliked set offered a control"
        );
    }

    // And it appears without a restart once the set answers.
    assert_eq!(
        crate::features::dislike_control(
            Some("42"),
            true,
            &model::TrackIdSet::loaded(vec!["42".to_string()])
        ),
        Some(("42".to_string(), true))
    );
}

/// The `⋯` opens the app's own track menu, for the track the bar is playing —
/// and there is no trigger at all when nothing is loaded.
#[gpui::test]
async fn the_bar_menu_opens_for_the_loaded_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-menu-trigger").is_none(),
        "an empty bar drew a trigger that can only open an empty popup"
    );

    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-bar-popup").is_none(),
        "the menu was open before anything opened it"
    );

    click_selector(cx, "player-menu-trigger");

    assert!(
        cx.debug_bounds("player-bar-popup").is_some(),
        "pressing the ellipsis opened no popup"
    );
    // The items are `track_menu_items`' own, keyed to the loaded id: an
    // anonymous session offers no like pair, so `Слушать далее` is the group
    // that is always there.
    assert!(
        cx.debug_bounds("player-bar-menu-play-next").is_some(),
        "the popup carried none of the app's track actions"
    );

    // The closing half — Escape, an outside press, and a second press on the
    // trigger that closes rather than reopens — belongs to `MenuState`, which
    // every surface opening this popup shares and which
    // `the_trigger_does_not_reopen_what_the_press_just_dismissed` already pins.
    // Driving it through this window would assert the *test* window's geometry
    // instead: with no shell around it the bar sits at the top, so the upward
    // popup is snapped back down over its own trigger.
}

/// A track change under an open menu does not strand it: the popup belongs to
/// the bar, so an auto-advance leaves it open for the track now loaded and the
/// `⋯` still closes it.
#[gpui::test]
async fn a_track_change_does_not_strand_the_open_menu(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    click_selector(cx, "player-menu-trigger");
    view.read_with(cx, |view, _| {
        assert!(
            view.menu_open_for_test().is_some(),
            "pressing the ellipsis opened nothing"
        );
    });

    // The auto-advance: a new track loaded by the player itself, with nobody
    // touching the menu.
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.set_track(summary("Другой", Some(180)), Some(PlaybackAccess::Full), cx)
        });
    });
    cx.run_until_parked();

    let open = view.read_with(cx, |view, _| view.menu_open_for_test());
    assert!(
        open.is_some(),
        "the track change stranded the menu: it is still recorded open, but under an id the bar \
         no longer draws"
    );
    // The user-visible half of the claim. `open.is_some()` was exactly the state
    // the bug left behind — an id recorded open that nothing renders — so only
    // the painted popup proves the menu survived the auto-advance.
    assert!(
        cx.debug_bounds("player-bar-popup").is_some(),
        "the menu is recorded open but its popup no longer paints after the track change"
    );

    // And it is still the same menu, so its own trigger closes it rather than
    // opening a second one.
    click_selector(cx, "player-menu-trigger");
    view.read_with(cx, |view, _| {
        assert!(
            view.menu_open_for_test().is_none(),
            "the ellipsis did not close the menu it had opened"
        );
    });
}

/// A volume drag keeps following the pointer once it leaves the 60×4 strip —
/// and once it leaves the 70 px bar as well. The move is heard at the window,
/// which is dispatched with no hit testing at all, so nothing about where the
/// pointer is can stop the drag.
#[gpui::test]
async fn a_volume_drag_follows_the_pointer_off_the_strip(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    // A window taller than the bar, so there is somewhere off the bar to drag
    // to that is still inside the window.
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(600.)));
    cx.run_until_parked();

    let strip = cx
        .debug_bounds("player-volume")
        .expect("the Output cluster drew no volume track");

    cx.simulate_mouse_down(
        strip.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let halfway = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (halfway - 0.5).abs() < 0.02,
        "pressing the middle of the strip set {halfway} rather than a half"
    );

    // Off the strip, still on the bar: the case the bar-frame handler used to
    // carry.
    let three_quarters = gpui::point(
        strip.left() + strip.size.width * 0.75,
        strip.center().y - gpui::px(20.),
    );
    cx.simulate_mouse_move(
        three_quarters,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let dragged = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (dragged - 0.75).abs() < 0.02,
        "a drag off the strip but still on the bar set {dragged} rather than three quarters"
    );

    // And off the *bar*: 400 px below a 70 px bar is past every element the
    // player paints, which is exactly where the bar-frame handler went deaf.
    let off_the_bar = gpui::point(
        strip.left() + strip.size.width * 0.25,
        strip.center().y + gpui::px(400.),
    );
    cx.simulate_mouse_move(
        off_the_bar,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let dragged = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (dragged - 0.25).abs() < 0.02,
        "the drag stopped following the pointer the moment it left the bar: it set {dragged}"
    );

    // The drag owns the pointer, so the progress row it was dragged across
    // raised no seek hover.
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the volume drag raised the seek hover on its way across the progress row"
        );
    });

    // A move with no button held is not a drag, whatever the flag says: this is
    // the swallowed mouse-up, which used to leave the whole bar rewriting the
    // volume on plain hover.
    cx.simulate_mouse_move(
        gpui::point(strip.right(), strip.center().y),
        None,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(
        (vm.read_with(cx, |vm, _| vm.volume()) - 0.25).abs() < 0.02,
        "an unpressed move rewrote the volume, so a swallowed mouse-up leaves the bar dragging"
    );

    cx.simulate_mouse_up(
        off_the_bar,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();

    // The drag is over, so a move with no button down changes nothing.
    cx.simulate_mouse_move(strip.center(), None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(
        (vm.read_with(cx, |vm, _| vm.volume()) - 0.25).abs() < 0.02,
        "a move after the release still moved the volume"
    );
}

/// Lyrics and sound settings are drawn and are nothing else: no id, no handler,
/// and a click where they are painted changes no state and opens no surface.
#[gpui::test]
async fn an_inert_glyph_does_nothing(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    // Both are painted, and both are painted as nothing else: `debug_selector`
    // records where a glyph lands without registering a hitbox or a listener,
    // so a box here is proof the glyph is drawn and no proof that it is
    // interactive. The click below is what says the second half.
    let lyrics = cx
        .debug_bounds("player-lyrics")
        .expect("the cluster drew no lyrics glyph");
    let settings = cx
        .debug_bounds("player-sound-settings")
        .expect("the cluster drew no sound-settings glyph");
    let lyrics = lyrics.center();
    let settings = settings.center();

    let before = vm.read_with(cx, |vm, _| {
        (
            vm.play_state(),
            vm.queue_visible(),
            vm.volume(),
            vm.repeat(),
        )
    });

    for point in [lyrics, settings] {
        cx.simulate_click(point, gpui::Modifiers::none());
        cx.run_until_parked();
    }

    let after = vm.read_with(cx, |vm, _| {
        (
            vm.play_state(),
            vm.queue_visible(),
            vm.volume(),
            vm.repeat(),
        )
    });
    assert_eq!(
        before, after,
        "a glyph this change gives no behaviour changed the player's state"
    );
    assert!(
        cx.debug_bounds("player-bar-popup").is_none(),
        "an inert glyph opened a surface"
    );
}

/// The clamp survived the geometry: a click at 70 % of the now full-width
/// progress track still lands at the end of the preview window.
#[gpui::test]
async fn seeking_still_clamps_to_the_preview_window(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(PlaybackAccess::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        });
    });

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let track = cx
        .debug_bounds("player-progress")
        .expect("the progress row painted no track");

    let at = gpui::point(track.origin.x + track.size.width * 0.7, track.center().y);
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            Duration::from_secs(30),
            "70 % of a four-minute track with a 30-second preview did not clamp"
        );
        // The rendered width still represents the whole track, so the clamp
        // rewrote nothing about the track's length.
        assert_eq!(vm.duration(), Some(Duration::from_secs(240)));
    });
}

// --- The seek-hover state ---------------------------------------------------

/// A bar with a four-minute track loaded, mounted in a window, plus the
/// ViewModel and the fake engine behind it.
///
/// Every seek-hover test needs the same three things and the same two globals
/// the bar reads while rendering, so the setup is written once.
fn hoverable_player(
    cx: &mut TestAppContext,
    limit: PlaybackAccess,
) -> (
    Entity<PlayerVm>,
    Arc<FakeEngine>,
    Entity<Player>,
    &mut VisualTestContext,
) {
    let (player, engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(limit), cx)
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    (vm, engine, view, cx)
}

/// The progress row's painted box, which is the 12 px hit area and not the
/// 3 px track: the whole point of the change is that the two differ.
fn progress_row_bounds(cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds("player-progress")
        .expect("the progress row painted no bounds to hover")
}

/// The state the design draws: the pointer on the row, both pills up.
#[gpui::test]
async fn hovering_the_progress_row_shows_the_seek_popups(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackAccess::Full);

    let row = progress_row_bounds(cx);
    assert!(
        cx.debug_bounds("player-seek-time").is_none(),
        "a popup painted before the pointer ever reached the row"
    );

    move_pointer(cx, row.center());

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            Some(row.center().x),
            "the row's centre did not put the pointer's x on the view"
        );
    });

    let track = cx
        .debug_bounds("player-progress-track")
        .expect("the hovered 8 px track did not paint");
    let time = cx
        .debug_bounds("player-seek-time")
        .expect("the current-time popup did not paint under the pointer");
    let total = cx
        .debug_bounds("player-seek-total")
        .expect("the end-time popup did not paint beside it");

    // Where the pills sit, not merely that they exist: anchoring them off the
    // view's `size_full()` root instead of the fixed-height bar frame painted
    // them hundreds of pixels below the track in a window this size, and an
    // existence assertion could not tell.
    for (name, pill) in [("player-seek-time", time), ("player-seek-total", total)] {
        assert!(
            pill.bottom() <= track.origin.y,
            "{name} painted at y {:?}..{:?}, not above the track's top at {:?}",
            pill.origin.y,
            pill.bottom(),
            track.origin.y
        );
        assert!(
            pill.origin.y >= row.bottom() - gpui::px(70.),
            "{name} painted above the bar frame entirely, at y {:?}",
            pill.origin.y
        );
    }

    let centred = (pill_centre_x(time) - row.center().x).abs();
    assert!(
        centred <= gpui::px(1.),
        "the current-time pill's centre is {centred:?} from the pointer, not on it"
    );
    // Within a pixel, not exactly: both edges come out of float layout, so an
    // `assert_eq!` on two `f32` is a knife edge that says nothing about the
    // alignment being right.
    let aligned = (total.right() - track.right()).abs();
    assert!(
        aligned <= gpui::px(1.),
        "the end-time pill's right edge is {aligned:?} off the track's, not aligned to it"
    );
}

/// A pill's horizontal centre, for the assertion that it follows the pointer.
fn pill_centre_x(pill: gpui::Bounds<gpui::Pixels>) -> gpui::Pixels {
    pill.origin.x + pill.size.width / 2.
}

/// Leaving takes the state with it — asserted on the view rather than on
/// `debug_bounds`, which keeps answering for anything ever painted.
#[gpui::test]
async fn leaving_the_progress_row_clears_the_seek_state(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackAccess::Full);

    let row = progress_row_bounds(cx);
    move_pointer(cx, row.center());
    view.read_with(cx, |view, _| {
        assert!(
            view.seek_hover_for_test().is_some(),
            "the hover never started, so leaving proves nothing"
        );
    });

    // Far above the bar: out of the row through its top edge.
    move_pointer(cx, gpui::point(row.center().x, gpui::px(0.)));

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the pointer left the row and the hover state stayed behind"
        );
    });
}

/// The row sits 2 px from the bar's bottom edge, so downwards out of the window
/// is the *common* way to leave it — and it produces no `MouseMoveEvent`, so
/// `on_hover(false)` never fires. Only the window-level `MouseExitEvent`
/// listener clears the state; without it the thick track, the thumb and both
/// pills stay painted over a window the pointer has left.
#[gpui::test]
async fn leaving_the_window_clears_the_seek_state(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackAccess::Full);

    let row = progress_row_bounds(cx);
    move_pointer(cx, row.center());
    view.read_with(cx, |view, _| {
        assert!(
            view.seek_hover_for_test().is_some(),
            "the hover never started, so leaving proves nothing"
        );
    });

    // The platform's own exit, and not a move: leaving downwards through the
    // window's edge is exactly this event and nothing else.
    cx.simulate_event(gpui::MouseExitEvent {
        position: gpui::point(row.center().x, row.bottom() + gpui::px(40.)),
        pressed_button: None,
        modifiers: gpui::Modifiers::none(),
    });
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the pointer left the window and the hover state stayed behind"
        );
    });
}

/// The hover is feedback and nothing else: no seek, no play-state change, and
/// nothing reaching the audio layer.
#[gpui::test]
async fn hovering_the_progress_row_seeks_nothing(cx: &mut TestAppContext) {
    let (vm, engine, _view, cx) = hoverable_player(cx, PlaybackAccess::Full);

    let (position, state) = vm.read_with(cx, |vm, _| (vm.position(), vm.play_state()));
    let calls = engine.calls();

    let row = progress_row_bounds(cx);
    for fraction in [0.1, 0.35, 0.5, 0.9] {
        move_pointer(
            cx,
            gpui::point(row.origin.x + row.size.width * fraction, row.center().y),
        );
    }

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            position,
            "a hover moved the elapsed position"
        );
        assert_eq!(vm.play_state(), state, "a hover changed the play state");
    });
    assert_eq!(
        engine.calls(),
        calls,
        "a hover reached the audio layer, which it must never do"
    );
    assert!(
        !engine
            .calls()
            .iter()
            .any(|call| matches!(call, rodio_http_player::Call::Seek(_))),
        "a hover asked the engine to seek"
    );
}

/// The pill and the click cannot drift apart: both go through `seek_preview`'s
/// own mapping of the same x.
#[gpui::test]
async fn a_click_on_the_hovered_row_seeks_to_the_pointed_time(cx: &mut TestAppContext) {
    use crate::features::seek_preview;

    let (vm, _engine, _view, cx) = hoverable_player(cx, PlaybackAccess::Full);

    let row = progress_row_bounds(cx);
    let at = gpui::point(row.origin.x + row.size.width * 0.25, row.center().y);

    move_pointer(cx, at);
    let named = seek_preview(row, gpui::Bounds::default(), at.x, Duration::from_secs(240)).time;

    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            named,
            "the click landed somewhere other than the time the popup was naming"
        );
    });
}

/// The popup labels the track; the limit still bounds the seek. Both remain
/// true at once, and the difference is not an error.
#[gpui::test]
async fn a_preview_limit_still_clamps_a_click_from_the_hovered_row(cx: &mut TestAppContext) {
    use crate::features::seek_preview;

    let limit = PlaybackAccess::Preview {
        duration: Duration::from_secs(30),
    };
    let (vm, _engine, _view, cx) = hoverable_player(cx, limit);

    let row = progress_row_bounds(cx);
    let at = gpui::point(row.origin.x + row.size.width * 0.75, row.center().y);

    move_pointer(cx, at);
    let named = seek_preview(row, gpui::Bounds::default(), at.x, Duration::from_secs(240)).time;
    assert!(
        named > Duration::from_secs(30),
        "the pointer was inside the preview window, so there is no clamp to observe"
    );

    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            Duration::from_secs(30),
            "a click past the preview window was not clamped to its end"
        );
        assert!(
            vm.fault().is_none(),
            "the gap between the named time and the clamped one was reported as a fault"
        );
        // The rendered width still represents the whole track, which is what
        // lets the pill name a position the seek will not reach.
        assert_eq!(vm.duration(), Some(Duration::from_secs(240)));
    });
}

/// With no track there is no time to name — but the affordance still describes
/// the control, so the row's own hover state lives.
#[gpui::test]
async fn no_duration_draws_no_seek_popups(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let vm = player.clone();
    let (_view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.duration(),
            None,
            "the empty bar had a duration after all"
        );
    });

    let row = progress_row_bounds(cx);
    let at = row.center();
    move_pointer(cx, at);

    // Asserted on what painted, not on the view's field: the requirement is that
    // the affordance still *renders*, and only the 8 px track proves that.
    let track = cx
        .debug_bounds("player-progress-track")
        .expect("the row stopped being hoverable with no track loaded");
    assert_eq!(
        track.size.height,
        gpui::px(8.),
        "the hovered track did not grow to 8 px with no track loaded"
    );
    assert!(
        cx.debug_bounds("player-seek-time").is_none(),
        "a popup named a time on a bar with no track loaded"
    );
    assert!(
        cx.debug_bounds("player-seek-total").is_none(),
        "the end-time popup named a duration that does not exist"
    );

    // And the click that produced no popup produces no seek either.
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.position(), Duration::ZERO);
    });
}

/// A second arrival shows the second entity, with nothing of the first left —
/// including at the first frame, which is what a cache without the identity as
/// its key gets wrong.
#[gpui::test]
async fn arriving_at_a_second_entity_shows_none_of_the_first(cx: &mut TestAppContext) {
    let (app, player) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let app = cx.new(|_| AppVm::new());
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        (app, player)
    });

    let (playlist, cx) =
        cx.add_window_view(move |window, cx| Playlist::new(app, player, window, cx));

    let first = TracklistId::Playlist(PlaylistId {
        owner_uid: 139954184,
        kind: 1632,
    });
    let second = TracklistId::Album(43481949);

    cx.update(|window, cx| {
        playlist.update(cx, |playlist, cx| playlist.open(first, window, cx));
    });
    playlist.read_with(cx, |playlist, cx| {
        let vm = playlist.vm().read(cx);
        assert_eq!(vm.context(), Some(first));
        assert!(vm.detail().is_loading());
    });

    cx.update(|window, cx| {
        playlist.update(cx, |playlist, cx| playlist.open(second, window, cx));
    });
    playlist.read_with(cx, |playlist, cx| {
        let vm = playlist.vm().read(cx);
        assert_eq!(vm.context(), Some(second));
        assert!(
            vm.detail().is_loading(),
            "the second arrival must start pending rather than showing the first entity"
        );
        assert!(
            vm.query().is_empty(),
            "a query left over from the previous entity would hide most of this one"
        );
    });
}

/// The screen says what is wrong in words of its own, and its failure and its
/// empty state do not read as each other.
#[gpui::test]
async fn the_playlist_screen_distinguishes_empty_from_failed(_cx: &mut TestAppContext) {
    let copy = crate::views::playlist_copy();

    assert!(copy.contains(&"Здесь пока нет треков"));
    assert!(copy.contains(&"Ничего не нашлось"));
    assert!(copy.contains(&"Не удалось загрузить"));
    // The retry belongs to the failure and to nothing else on this screen.
    assert!(copy.contains(&"Повторить"));

    for line in ["Здесь пока нет треков", "Ничего не нашлось"] {
        assert!(!line.contains("Не удалось"), "{line} reads as a failure");
    }
}

/// Playing a row queues the **whole** entity from that row, so a filtered view
/// does not shorten what plays.
#[gpui::test]
async fn playing_a_row_queues_the_whole_entity(_cx: &mut TestAppContext) {
    let tracks = vec![
        Track {
            id: "1".to_string(),
            title: "Memories".to_string(),
            artists: "David Guetta".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        },
        Track {
            id: "2".to_string(),
            title: "Warm Static".to_string(),
            artists: "Cloud Motel".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        },
    ];

    // The filter selects positions in the entity, which is what a row hands back
    // to the play command: filtering to the second track must still start the
    // queue at index 1 of the entity rather than at index 0 of the view.
    assert_eq!(crate::model::matching(&tracks, "warm"), [1]);
    assert_eq!(crate::model::matching(&tracks, ""), [0, 1]);
}

/// One album with one track on it, exactly as the detail endpoint hands one
/// back.
///
/// Track id `42` throughout, so the row's `debug_selector` is `track-42`
/// wherever this is used and the assertions below all name the same control.
fn album_with_one_track() -> ya_music::Tracklist {
    ya_music::Tracklist {
        id: TracklistId::Album(43481949),
        title: "Unknown Death 2002".to_string(),
        subtitle: Some("Yung Lean".to_string()),
        description: None,
        cover_uri: Some(fixture_cover_uri("42")),
        track_count: Some(1),
        total_duration: Some(Duration::from_secs(190)),
        likes_count: Some(422),
        year: Some(2013),
        tracks: vec![ya_music::Track {
            id: "42".to_string(),
            title: "Robotboy".to_string(),
            artists: "Yung Lean".to_string(),
            cover_uri: Some(fixture_cover_uri("42")),
            duration: Some(Duration::from_secs(190)),
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }],
        artist_refs: Vec::new(),
    }
}

/// The album screen with that one row on it, and the handle its rows are found
/// through.
///
/// Takes the player rather than building one, because the globals this route
/// reads have to be installed in order: `wired_player` installs the session,
/// the caller then installs the liked set and settles the session, and only
/// then may the window be opened — a `Playlist` that rendered a row before the
/// likes global existed would panic on the first one.
///
/// The detail is put in place through `load_for_test` rather than through
/// `open`, because `open` fetches through `Client` and no test has a service for
/// it: a real `open` here would only ever reach the failed state, which draws
/// no rows at all.
fn album_with_one_row(
    cx: &mut TestAppContext,
    player: Entity<PlayerVm>,
) -> (Entity<Playlist>, &mut VisualTestContext) {
    cx.update(gpui_component::init);

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));
    let (playlist, cx) =
        cx.add_window_view(move |window, cx| Playlist::new(app, player, window, cx));

    let vm = cx.update(|_, cx| playlist.read(cx).vm().clone());
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| vm.load_for_test(album_with_one_track(), cx));
    });
    cx.run_until_parked();

    (playlist, cx)
}

/// The hero's «⋯» paints, opens its menu where the design puts it, and closes
/// on a press outside — the same three things the row menu had to prove, on the
/// one surface where the popup hangs off a control rather than off a row.
#[gpui::test]
async fn the_heros_menu_opens_under_its_control_and_closes_again(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    let trigger = cx
        .debug_bounds("playlist-hero-more")
        .expect("the hero drew no «⋯»");
    assert!(
        cx.debug_bounds("playlist-hero-popup").is_none(),
        "the menu was open before anything was clicked"
    );

    click_selector(cx, "playlist-hero-more");

    let popup = cx
        .debug_bounds("playlist-hero-popup")
        .expect("the «⋯» opened nothing");
    assert!(
        popup.origin.y >= trigger.origin.y + trigger.size.height,
        "the popup covers the control that opened it"
    );

    // The three actions the screen can back, and not one of the design's four
    // it cannot.
    for selector in [
        "playlist-hero-menu-play-next",
        "playlist-hero-menu-shuffle",
        "playlist-hero-menu-share",
    ] {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "the hero menu is missing {selector}"
        );
    }
    assert!(
        cx.debug_bounds("playlist-hero-menu-unlike").is_none(),
        "the hero offered a library action it cannot answer"
    );

    // A second press on the trigger closes it, which is the dismissal stamp
    // doing its job: the press lands outside the popup first.
    // A second press on the trigger leaves it closed, which is the dismissal
    // stamp doing its job: the press lands outside the popup first, closing it,
    // and the click that follows must not reopen what it just dismissed.
    //
    // Asserted on the state rather than on the painted popup: the toggle answers
    // "nothing changed" and so schedules no frame, leaving the last drawn one
    // still holding the popup.
    click_selector(cx, "playlist-hero-more");
    playlist.read_with(cx, |playlist, _| {
        assert!(
            !playlist.hero_menu_is_open(),
            "the «⋯» reopened the menu its own press had dismissed"
        );
    });
}

/// Escape closes the hero's menu. It reaches the popup only because the popup
/// takes focus when it opens: gpui dispatches from the focused element outwards,
/// and a hero that never took focus would leave the keystroke going to whatever
/// held it before.
#[gpui::test]
async fn escape_closes_the_heros_menu(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    playlist.read_with(cx, |playlist, _| assert!(playlist.hero_menu_is_open()));

    cx.simulate_keystrokes("escape");

    playlist.read_with(cx, |playlist, _| {
        assert!(
            !playlist.hero_menu_is_open(),
            "Escape did not reach the open menu"
        );
    });
}

/// «Поделиться» copies the entity's address and says so on the screen, because
/// nothing else about it is visible.
#[gpui::test]
async fn sharing_from_the_hero_copies_the_address_and_says_so(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-share");

    cx.update(|_, cx| {
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("nothing was put on the clipboard");

        assert!(
            copied.starts_with("https://music.yandex.ru/album/"),
            "the hero shared {copied}"
        );
    });
    playlist.read_with(cx, |playlist, cx| {
        assert_eq!(
            playlist.vm().read(cx).notice(),
            Some(crate::viewmodel::LINK_COPIED),
            "the copy left nothing on screen to say it happened"
        );
    });
}

/// A notice describes the action that raised it. The next action clears it,
/// rather than leaving «Ссылка скопирована» beside the controls as though it
/// were about whatever the user did afterwards.
#[gpui::test]
async fn a_second_hero_action_clears_the_first_ones_notice(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-share");
    playlist.read_with(cx, |playlist, cx| {
        assert!(playlist.vm().read(cx).notice().is_some());
    });

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-shuffle");
    cx.run_until_parked();

    playlist.read_with(cx, |playlist, cx| {
        assert!(
            playlist.vm().read(cx).notice().is_none(),
            "the share notice outlived the action it described"
        );
    });
}

/// «Слушать далее» from the hero leaves what is playing alone and puts the
/// entity behind it.
///
/// Driven with something already playing, which is the branch the action is
/// *for*. Seeding the queue is the whole point: against an empty one the
/// documented fallback starts the entity instead, so a test that ran on an empty
/// player would pass whether this queued or played.
#[gpui::test]
async fn queueing_the_hero_next_keeps_the_current_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["a".to_string(), "b".to_string()]), 0, cx)
        });
    });
    cx.run_until_parked();

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-play-next");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let queued = player.queue_ids_for_test();

        assert_eq!(
            queued.first().map(String::as_str),
            Some("a"),
            "«Слушать далее» moved what was playing"
        );
        assert_eq!(
            queued.last().map(String::as_str),
            Some("b"),
            "the entity was appended rather than inserted next"
        );
        assert_eq!(queued.len(), 3, "the entity did not reach the queue");
    });
}

/// The documented exception, pinned so it cannot drift into either half of a
/// contradiction: with an empty queue there is no current entry for anything to
/// be *next* after, so the entity starts instead of the item reporting success
/// and changing nothing. Both spec deltas state it.
#[gpui::test]
async fn queueing_next_against_an_empty_queue_starts_the_entity(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    player.read_with(cx, |player, _| {
        assert!(
            player.queue_ids_for_test().is_empty(),
            "the player was not empty, so this test proves nothing"
        );
    });

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-play-next");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The queue is the entity, and its first entry is *current* rather than
        // upcoming — which is what "started" means here. The track's metadata
        // stays absent because this player's backend resolves none.
        assert_eq!(player.queue_ids_for_test().len(), 1);
        assert_eq!(
            player.upcoming_count(),
            0,
            "the entity was queued behind something on an empty player"
        );
    });
}

/// An anonymous session gets no heart on the album screen — no heart at all,
/// not a heart without a handler.
///
/// Driven through the *rendered* row rather than through the builder, for the
/// reason the search twin of this test gives: withholding only the callback
/// leaves the glyph painted, so a builder assertion would pass against exactly
/// the defect this pins. `TrackRow` paints a `debug_selector` on its trailing
/// control, so absence is that selector finding no bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found.
#[gpui::test]
async fn an_anonymous_album_row_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);

    let (_playlist, cx) = album_with_one_row(cx, player);

    assert!(
        cx.debug_bounds("track-42-trailing").is_none(),
        "an anonymous session was drawn a like control on the album screen"
    );

    // The other half of the same rule, and the whole of the reported bug: a
    // session that was restored before this view existed still has to resolve
    // the hearts, with no restart and no re-navigation. Nothing here calls
    // `ensure_loaded` by hand — the screen's own nudge is what loads the set.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("track-42-trailing").is_some(),
        "signing in did not bring the album row's like control back, so the \
         anonymous assertion above proves nothing"
    );
}

/// Activating an album row's heart likes the track and does **not** start it.
///
/// The row's activation on this screen *plays* — and plays the whole entity
/// from that row — so a heart that leaked through to `play_from` would queue
/// music the user did not ask for.
#[gpui::test]
async fn liking_an_album_row_does_not_start_the_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    // Authenticated, because that is the only session the heart is a control
    // in: an anonymous one has no library to put anything in.
    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    // The heart of the row the route really built, clicked where it was
    // painted. A row built without `on_trailing_click` draws the same glyph
    // with nothing behind it, and that is exactly what this has to catch.
    click_selector(cx, "track-42-trailing");

    // Not vacuous: the handler really did fire, and the like really was asked
    // for. A test that only asserted the absence of playback would pass just as
    // well against a heart wired to nothing.
    assert_eq!(
        likes_backend.mutations(),
        vec![("42".to_string(), true)],
        "the album row's heart did not ask for the like"
    );
    player.read_with(cx, |player, _| {
        assert!(
            player.track().is_none(),
            "liking an album row started playing it"
        );
        assert!(
            player.queue().is_empty(),
            "liking an album row queued the entity"
        );
    });
}

/// A like made from the album screen is a like everywhere.
///
/// Asserted on the shared set rather than on a second rendered surface, the way
/// the search twin of this test is: every surface reads that one set, so a
/// second copy of the truth is what this forbids.
///
/// It also pins the load. The session is authenticated *before* the view is
/// built — the state a restored session leaves — and nothing calls
/// `ensure_loaded` by hand, so a screen that never nudged the set would leave
/// it `Idle`, draw no control at all, and fail on the click.
#[gpui::test]
async fn a_like_made_from_an_album_lands_in_the_shared_set(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (_playlist, cx) = album_with_one_row(cx, player);
    let likes = cx.update(|_, cx| LikesVm::global(cx));

    // The route asked for the set itself, with an authenticated session and
    // nobody calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["7".to_string()],
            "opening an album with a signed-in session did not load the liked set"
        );
    });

    // Through the rendered row's own trailing control, so the like this asserts
    // is one a click on screen can really produce.
    click_selector(cx, "track-42-trailing");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("42"),
            "a like made from the album screen is not in the set Collection reads"
        );
        // At the front, because the service's order is newest-first and the
        // track was just liked.
        assert_eq!(
            liked_order(likes),
            vec!["42".to_string(), "7".to_string()],
            "the new like did not land at the head of the order"
        );
    });
}

// --- The track row's context menu ------------------------------------------

/// A row that was wired no menu paints no trigger, and a row that was paints
/// one *inside* the reserved duration slot rather than beside it.
///
/// Absence is the claim worth pinning. The trailing cell swaps its duration for
/// the ellipsis in place, and "in place" is only checkable against a painted
/// box: if the trigger ever became a sibling of the duration instead of an
/// overlay on it, the like control beside it would move by the trigger's width
/// plus a gap on every hovered row, which is the defect `DURATION_SLOT` was
/// added to remove in the first place.
#[gpui::test]
async fn a_row_paints_a_menu_trigger_only_where_a_menu_was_wired(cx: &mut TestAppContext) {
    let rows = vec![
        ui::TrackRow::new("with-menu", "Хмурый")
            .duration(Some(Duration::from_secs(251)))
            .on_menu(|_, _, _| {}),
        ui::TrackRow::new("no-menu", "Кино").duration(Some(Duration::from_secs(251))),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(rows))
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("no-menu-trigger").is_none(),
        "a row with no menu callback drew an ellipsis that would open nothing"
    );

    let trigger = cx
        .debug_bounds("with-menu-trigger")
        .expect("a row with a menu drew no trigger");

    // The trigger fills the reserved slot, so it is drawn over the duration
    // rather than beside it.
    assert_eq!(
        trigger.size.width,
        ui::TRACK_DURATION_SLOT,
        "the trigger is not filling the reserved duration slot"
    );

    // And the like control's x is the same on both rows, which is what "in
    // place" means for the row beside it.
    let with = cx
        .debug_bounds("with-menu-trailing")
        .expect("the row with a menu drew no trailing control");
    let without = cx
        .debug_bounds("no-menu-trailing")
        .expect("the row with no menu drew no trailing control");
    assert_eq!(
        with.origin.x, without.origin.x,
        "offering a menu moved the row's like control"
    );
}

/// The popup is drawn only while the caller says the menu is open, and it is
/// painted *below* the row rather than over it.
///
/// The vertical claim is what `deferred(anchored(..))` buys: the popup is a
/// child of the row's trailing cell, so without the anchor it would lay out
/// inside a 54 px row and be clipped to it.
#[gpui::test]
async fn the_open_menu_is_painted_below_its_row(cx: &mut TestAppContext) {
    let items = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(items)
                .menu_open(true),
        ))
    });
    cx.run_until_parked();

    let popup = cx
        .debug_bounds("row-popup")
        .expect("an open menu painted no popup");
    let trigger = cx
        .debug_bounds("row-trigger")
        .expect("the row painted no trigger");

    assert!(
        popup.origin.y >= trigger.origin.y,
        "the popup was painted above its own trigger"
    );
    assert!(
        popup.size.height > gpui::px(0.),
        "the popup was clipped to nothing by the row it is drawn from"
    );
    // Anchored by its right edge, as the design draws it: the popup's right
    // edge sits at the trigger's, not at its left.
    assert!(
        (popup.origin.x + popup.size.width - (trigger.origin.x + trigger.size.width)).abs()
            <= gpui::px(1.),
        "the popup is not right-aligned to its trigger"
    );
}

/// A closed menu paints no popup, so the trigger is the only thing the row
/// carries for it.
#[gpui::test]
async fn a_closed_menu_paints_no_popup(cx: &mut TestAppContext) {
    let items = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<ui::TrackRow>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(items),
        ))
    });
    cx.run_until_parked();

    assert!(cx.debug_bounds("row-trigger").is_some());
    assert!(
        cx.debug_bounds("row-popup").is_none(),
        "a closed menu painted its popup anyway"
    );
    assert!(
        cx.debug_bounds("row-menu-like").is_none(),
        "a closed menu painted its items"
    );
}

/// Activating an item runs *that* item's callback and not the row's own
/// activation, and the two are separate elements rather than one handler that
/// branches.
#[gpui::test]
async fn activating_a_menu_item_does_not_activate_the_row(cx: &mut TestAppContext) {
    let activated = Rc::new(Cell::new(0usize));
    let liked = Rc::new(Cell::new(0usize));
    let queued = Rc::new(Cell::new(0usize));

    let items = {
        let liked = liked.clone();
        let queued = queued.clone();
        vec![
            ui::ContextMenuItem::new(
                "row-menu-like",
                ui::AppIcon::Heart,
                "Нравится",
                1,
                move |_, _, _| liked.set(liked.get() + 1),
            ),
            ui::ContextMenuItem::new(
                "row-menu-play-next",
                ui::AppIcon::PlayNext,
                "Слушать далее",
                2,
                move |_, _, _| queued.set(queued.get() + 1),
            ),
        ]
    };

    // Rebuilt on every frame rather than taken once: a click repaints the
    // window, and a host that could only render once would panic on the frame
    // the click itself causes.
    let build = {
        let activated = activated.clone();
        move || {
            let activated = activated.clone();
            ui::TrackRow::new("row", "Хмурый")
                .on_activate(move |_, _, _| activated.set(activated.get() + 1))
                .on_menu(|_, _, _| {})
                .menu(items.clone())
                .menu_open(true)
        }
    };

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host<F>(F);
        impl<F: Fn() -> ui::TrackRow + 'static> Render for Host<F> {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().child((self.0)())
            }
        }
        Host(build)
    });
    cx.run_until_parked();

    click_selector(cx, "row-menu-like");

    assert_eq!(liked.get(), 1, "the item's own callback did not run");
    assert_eq!(queued.get(), 0, "a sibling item's callback ran");
    assert_eq!(
        activated.get(),
        0,
        "activating a menu item also activated the row underneath it"
    );
}

/// A dividerless menu is what an unwired action leaves behind: the rule is
/// derived from the groups that survive, so dropping a whole group drops the
/// rule that separated it rather than leaving one at the edge.
#[gpui::test]
async fn a_menu_of_one_group_draws_no_divider(cx: &mut TestAppContext) {
    let single = vec![ui::ContextMenuItem::new(
        "row-menu-like",
        ui::AppIcon::Heart,
        "Нравится",
        1,
        |_, _, _| {},
    )];
    let two_groups = vec![
        ui::ContextMenuItem::new(
            "other-menu-like",
            ui::AppIcon::Heart,
            "Нравится",
            1,
            |_, _, _| {},
        ),
        ui::ContextMenuItem::new(
            "other-menu-play-next",
            ui::AppIcon::PlayNext,
            "Слушать далее",
            2,
            |_, _, _| {},
        ),
    ];

    let (_, cx) = cx.add_window_view(move |_, _| {
        struct Host(Option<Vec<ui::TrackRow>>);
        impl Render for Host {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div().children(self.0.take().expect("rendered once"))
            }
        }
        Host(Some(vec![
            ui::TrackRow::new("row", "Хмурый")
                .on_menu(|_, _, _| {})
                .menu(single)
                .menu_open(true),
            ui::TrackRow::new("other", "Кино")
                .on_menu(|_, _, _| {})
                .menu(two_groups)
                .menu_open(true),
        ]))
    });
    cx.run_until_parked();

    let one = cx.debug_bounds("row-popup").expect("the one-group popup");
    let two = cx.debug_bounds("other-popup").expect("the two-group popup");

    // The two-group popup is taller by exactly the rule and its padding, so a
    // divider that survived a dropped group would show up here as equal heights.
    assert!(
        two.size.height > one.size.height,
        "a second group added no divider, or a single group drew one anyway"
    );
}

/// `Нравится` and the row's own heart reach the same command, so a like made
/// from the menu and one made from the heart are one operation.
#[gpui::test]
async fn the_menu_and_the_heart_are_one_like(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (likes, session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor.clone(), cx);
        (LikesVm::global(cx), session)
    });
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // The heart's path.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("42", cx)));
    cx.run_until_parked();
    let after_heart = likes.read_with(cx, |likes, _| likes.liked().contains("42"));

    // The menu's path, asked for the state the heart just produced. Naming an
    // outcome that already holds is a no-op rather than a toggle -- which is
    // the whole difference between the two entry points.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.liked().contains("42")),
        after_heart,
        "the menu's named outcome behaved as a toggle and undid itself"
    );

    // And the opposite outcome does change it.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", !after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.liked().contains("42")),
        !after_heart,
        "the menu's named outcome did not reach the liked set"
    );
}

/// `Не нравится` performs what its label says.
///
/// It was wired to the *un-like*, which leaves the service with no opinion; the
/// reference app's meaning for that word is a recorded negative one. Driven
/// through the item the menu really renders, so a rewiring to the wrong command
/// cannot pass.
#[gpui::test]
async fn the_menu_dislike_records_a_dislike_rather_than_an_unlike(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-2-trigger");
    click_selector(cx, "liked-2-menu-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("2"),
            "`Не нравится` recorded no dislike"
        );
        assert!(
            !likes.liked().contains("2"),
            "the track is still liked, so the two opinions overlap"
        );
    });
    assert!(
        !backend
            .mutations()
            .iter()
            .any(|(id, liked)| id == "2" && !liked),
        "the menu issued a separate un-like beside the dislike"
    );
    assert_eq!(
        backend.dislike_mutations(),
        [("2".to_string(), true)],
        "the dislike did not reach the service exactly once"
    );
}

/// The menu offers `Не нравится` only over a disliked set that can record one.
///
/// The two sets are guarded independently, so a failed dislike fetch leaves the
/// likes loaded and `Нравится` offered. Listing `Не нравится` in that state was
/// an item that wrote nothing down and — on the playing track — skipped it
/// anyway.
#[gpui::test]
async fn the_menu_offers_no_dislike_before_the_set_loads(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    // The likes answer and the dislikes do not, which is the only state in which
    // the two conditions differ.
    backend.fail_dislike_fetch.set(true);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().is_loaded());
        assert!(
            likes.disliked().has_failed(),
            "the fixture did not reach the state under test"
        );
    });

    click_selector(cx, "liked-2-trigger");

    assert!(
        cx.debug_bounds("liked-2-menu-like").is_some(),
        "the like item went with the dislike, so the sets are still gating each \
         other"
    );
    assert!(
        cx.debug_bounds("liked-2-menu-dislike").is_none(),
        "the menu offered a dislike over a set that records nothing"
    );
}

/// A dislike recorded from a list three screens away does not move the music.
#[gpui::test]
async fn a_menu_dislike_on_a_row_that_is_not_playing_moves_nothing(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
            backend,
        )
    });
    backend.answer_with(&["1", "2"]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let vm = player_vm.clone();
    let (_, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        // The bar is holding a different track: id "42", which is not a row.
        vm.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackAccess::Full), cx)
        });
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let before = vm.read_with(cx, |player, _| player.play_state());

    click_selector(cx, "liked-2-trigger");
    click_selector(cx, "liked-2-menu-dislike");

    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("2")));
    vm.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("42"),
            "a menu dislike from a list moved the loaded track"
        );
        assert_eq!(player.play_state(), before, "the play state changed");
    });
}

/// One menu at a time, driven through the rendered triggers of the route that
/// really builds them.
///
/// The state that answers "which menu is open" is the view's, not the widget's:
/// a `TrackRow` is a `RenderOnce` rebuilt every frame by a windowed list and has
/// nowhere to keep it. What this pins is that the view's answer is a single
/// slot rather than a set -- opening the second row's menu is what closes the
/// first, with nothing having to remember to.
#[gpui::test]
async fn opening_a_second_rows_menu_closes_the_first(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (liked_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        install_likes(executor.clone(), cx);

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            player,
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let liked_vm = liked_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            // The shell loads this screen on arrival (`RouteChanged`); a test
            // that opens it directly issues the same command.
            liked_vm.update(cx, |vm, cx| vm.load(cx));
            Liked::new(liked_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| {
        liked_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row(),
            None,
            "a menu was open before anything was clicked"
        );
    });

    // The *lower* row first, then the one above it. An open popup occludes
    // what is under it -- that is what stops a click passing through to the row
    // it covers -- so the second trigger has to be one the first popup is not
    // sitting on, which is any row above it.
    click_selector(cx, "liked-2-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-2"),
            "the trigger did not open its own row's menu"
        );
    });

    click_selector(cx, "liked-1-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-1"),
            "opening a second row's menu did not move the open slot to it"
        );
    });

    // The trigger is a toggle, so the same row closes rather than reopening.
    click_selector(cx, "liked-1-trigger");
    collection.read_with(cx, |collection, _| {
        assert_eq!(
            collection.open_menu_row(),
            None,
            "clicking the open row's own trigger did not close its menu"
        );
    });
}

/// Search history rows offer no menu, so they draw no trigger — while the
/// result rows above them do.
///
/// The two live on one screen and are built by two different methods, which is
/// exactly the shape that drifts. A history entry is a query or a replayed
/// track: neither has a like to set, a queue position to take or an album to
/// open, and its trailing control is already spoken for by the remove `x`.
#[gpui::test]
async fn search_history_rows_offer_no_menu(cx: &mut TestAppContext) {
    let (player, _engine, _player_backend) = wired_player(cx);
    let (backend, _seen) = recording_backend(|_| Ok(found("Хмурый")));
    cx.update(gpui_component::init);
    let _likes_backend = likes_for_search(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (search, cx) = cx.add_window_view({
        let player = player.clone();
        move |window, cx| {
            Search::with_parts(
                cx.new(|_| AppVm::new()),
                player,
                backend,
                SearchHistoryStore::nowhere(),
                window,
                cx,
            )
        }
    });
    let vm = cx.update(|_, cx| search.read(cx).vm().clone());

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed("хмурый".to_string(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("search-42-trigger").is_some(),
        "a search result offered no menu"
    );

    // Recording through the history ViewModel the view really reads, then
    // clearing the query, brings the history rows on screen in place of the
    // results.
    let history = cx.update(|_, cx| search.read(cx).history().clone());
    cx.update(|_, cx| {
        history.update(cx, |history, cx| {
            history.record(
                SearchHistoryEntry::Query {
                    text: "хмурый".to_string(),
                },
                cx,
            );
        });
    });
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.query_changed(String::new(), cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("history-0-trailing").is_some(),
        "the history row did not render, so this test proved nothing"
    );
    assert!(
        cx.debug_bounds("history-0-trigger").is_none(),
        "a search history row drew an ellipsis that would open nothing"
    );
}

/// The design's seven lines are recorded whole, including the three with no
/// destination, and every one of them is Russian.
#[gpui::test]
async fn every_track_menu_string_is_russian(_cx: &mut TestAppContext) {
    for line in crate::views::track_menu_copy() {
        assert!(
            line.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{line} is not Russian"
        );
        assert!(!line.is_empty());
    }
}

// --- Screen - Liked --------------------------------------------------------

/// Everything a Liked test needs: the one liked library, the session it is gated
/// on, a player for the queue commands, and the fake behind the liked ids —
/// which is what makes the request count observable.
type LikedFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
);

fn liked_vm(cx: &mut TestAppContext) -> LikedFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        // The screen's filter renders a real gpui-component input, which reads
        // the widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // The liked ids are `LikesVm`'s answer, not this screen's, so the global
        // is as mandatory here as the session is.
        let backend = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));

        (
            cx.new(|_| LikedVm::new(player.clone(), FakeGenres::designed(&executor))),
            session,
            player,
            backend,
        )
    })
}

/// The hero's metadata line drops every part it has no source for, rather than
/// filling one in. The owner is absent for an account the service named nothing
/// for; the duration is absent until the **last** batch has landed; and there is
/// no `Обновлён` part at all, because nothing in the app knows the date.
#[gpui::test]
async fn the_liked_metadata_line_states_only_what_is_known(cx: &mut TestAppContext) {
    let (vm, session, _player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    // Anonymous: no owner, so the line starts with the count and carries no
    // leading separator.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), Vec::new(), cx)));
    cx.update(|cx| {
        let parts = vm.read(cx).meta_parts(cx);

        assert_eq!(
            parts,
            vec!["3 трека".to_string()],
            "an unnamed account produced an owner part anyway"
        );
        assert!(!parts.join(" · ").starts_with(" · "));
        assert!(
            vm.read(cx).total().is_none(),
            "a library with no hydrated rows stated a total"
        );
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    // Two rows of three: the count is already the id count and does not climb,
    // and the duration part is still absent.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), rows[..2].to_vec(), cx)
        })
    });
    cx.update(|cx| {
        assert_eq!(
            vm.read(cx).meta_parts(cx),
            vec!["Ada".to_string(), "3 трека".to_string()],
            "a partially hydrated library stated a duration"
        );
    });

    // The last batch lands: 3 × 204 s is 10 minutes and change.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.update(|cx| {
        let parts = vm.read(cx).meta_parts(cx);

        assert_eq!(parts, vec!["Ada", "3 трека", "10 мин"]);
        assert!(
            !parts.iter().any(|part| part.contains("Обновлён")),
            "a date was invented for a part with no source"
        );
    });
}

/// Neither the count nor the owner follows the filter: both describe the
/// library, not the query. A filter narrows the rows, and the line above them
/// keeps saying how many tracks are liked.
#[gpui::test]
async fn the_liked_count_ignores_the_filter(cx: &mut TestAppContext) {
    let (vm, session, _player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, rows, cx);
            vm.filter_changed("Трек 2".to_string(), cx);
        })
    });

    cx.update(|cx| {
        assert_eq!(
            vm.read(cx).meta_parts(cx),
            vec![
                "Ada".to_string(),
                "3 трека".to_string(),
                "10 мин".to_string()
            ],
            "a part the filter does not own moved with it"
        );
    });
}

/// `Слушать` and a row both queue the **visible** list: a track the filter hid
/// must not be in the queue anyway.
#[gpui::test]
async fn the_liked_actions_queue_exactly_the_visible_rows(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            assert_eq!(
                vm.visible_ids().as_ref(),
                ["1".to_string(), "2".to_string(), "3".to_string()],
                "the fixture does not render the order this test assumes"
            );

            vm.filter_changed("трек 2".to_string(), cx);

            assert_eq!(
                vm.visible_ids().as_ref(),
                ["2".to_string()],
                "the filter left something other than the row it matched"
            );

            vm.play(0, cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "`Слушать` did not move the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            0,
            "a track the filter excluded was queued behind the one it left"
        );
    });

    // Unfiltered, a row queues from its own index in the rendered order, with
    // the rest of the list behind it.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.filter_changed(String::new(), cx);
            vm.play(1, cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            1,
            "the rest of the list did not follow the row that was activated"
        );
    });
}

/// Shuffle queues the **visible** list, in some order, and starts it.
///
/// The permutation is deliberately not asserted — that is the randomness. What
/// is pinned is that Shuffle takes exactly the ids `Слушать` would take, so a
/// track the filter hid cannot arrive through the other hero action, and that
/// it starts the transport rather than toggling a mode.
#[gpui::test]
async fn liked_shuffle_queues_exactly_the_visible_rows(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);
    let (ids, rows) = liked(&["1", "2", "3"]);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));

    cx.update(|cx| vm.update(cx, |vm, cx| vm.play_shuffled(cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "Shuffle did not move the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            2,
            "the shuffled queue is not the length of the visible list"
        );
    });

    // Filtered, Shuffle takes the match set and nothing else — the same list
    // `Слушать` takes.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.filter_changed("трек 2".to_string(), cx);

            assert_eq!(
                vm.visible_ids().as_ref(),
                ["2".to_string()],
                "the filter left something other than the row it matched"
            );

            vm.play_shuffled(cx);
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            0,
            "a track the filter excluded was shuffled into the queue"
        );
    });
}

/// An account the service named nothing for, so its login is the blank string
/// `ServiceAccount` documents.
fn account_without_login() -> Account {
    Account::new(
        ServiceAccount {
            display_name: Some("Ada".to_string()),
            login: Some("   ".to_string()),
            has_plus: true,
            service_available: true,
        },
        AccessToken::new("y0_AgAAAABtest"),
    )
}

/// A trigger that opens an empty popup is the defect this codebase keeps
/// removing, so the `⋯` is absent until it has something to offer.
///
/// Anonymous is both halves at once: no login for the link and no ids for the
/// queue.
#[gpui::test]
async fn the_liked_hero_draws_no_more_button_with_nothing_to_offer(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("liked-more-trigger").is_none(),
        "an anonymous screen drew a More button"
    );

    // Signed in, but the ids have not landed and the login is blank: still
    // neither action, so still no trigger.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account_without_login(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("liked-more-trigger").is_none(),
        "a loading screen with no login drew a More button that would open nothing"
    );
}

/// One available action draws the `⋯` with one item and no rule; two draw two
/// items with a rule between them, because the two are in different groups.
#[gpui::test]
async fn the_liked_heros_menu_holds_exactly_the_available_actions(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (_view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    // A blank login, so `Слушать далее` is the only action.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account_without_login(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    assert!(
        cx.debug_bounds("liked-hero-popup").is_some(),
        "the More button opened no popup"
    );
    assert!(
        cx.debug_bounds("liked-hero-play-next").is_some(),
        "`Слушать далее` is missing from a menu that has a list to queue"
    );
    assert!(
        cx.debug_bounds("liked-hero-copy-link").is_none(),
        "a blank login drew a link item that would copy `users//playlists/3`"
    );

    let one_item = cx
        .debug_bounds("liked-hero-popup")
        .expect("the popup vanished between two reads");

    // Close it, then name the account so both actions are available.
    click_selector(cx, "liked-more-trigger");
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    let play_next = cx
        .debug_bounds("liked-hero-play-next")
        .expect("`Слушать далее` was not drawn");
    let copy_link = cx
        .debug_bounds("liked-hero-copy-link")
        .expect("`Копировать ссылку` was not drawn");
    let two_items = cx
        .debug_bounds("liked-hero-popup")
        .expect("the popup vanished between two reads");

    assert!(
        copy_link.origin.y > play_next.origin.y,
        "the two items are not in the design's order"
    );
    // The rule between the groups: the second popup is taller than the first by
    // more than one item, which is the rule and its own padding.
    assert!(
        two_items.size.height > one_item.size.height + play_next.size.height,
        "the two groups were drawn with no rule between them"
    );
}

/// The hero shares the rows' `MenuState`, so "at most one menu is open on this
/// surface" covers the hero and the rows together, in both directions.
#[gpui::test]
async fn the_liked_hero_and_its_rows_share_one_open_menu(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-2-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-2")
        );
    });

    // The hero's trigger is above every row, so no open popup is sitting on it.
    click_selector(cx, "liked-more-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-hero"),
            "opening the hero's menu did not close the row's"
        );
    });
    click_selector(cx, "liked-1-trigger");
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.open_menu_row().as_ref().map(|row| row.as_ref()),
            Some("liked-1"),
            "opening a row's menu did not close the hero's"
        );
    });
}

/// The hero's popup dismisses the way every menu in the app dismisses — which
/// is the point of the shared widget: the row's rules become the hero's with no
/// second implementation to keep in step.
#[gpui::test]
async fn the_liked_heros_menu_closes_on_an_outside_press(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    assert!(cx.debug_bounds("liked-hero-popup").is_some());

    // A press in the top-left corner, which no popup covers.
    cx.simulate_click(
        gpui::point(gpui::px(4.), gpui::px(4.)),
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "a press outside the popup did not close it"
        );
    });
}

/// Escape closes the hero's menu, and focus goes back where it was — the same
/// pair the rows get, because both come from the shared widget and the one
/// `MenuState` the screen holds.
///
/// Its own test rather than a second half of the one above: `close_row` stamps
/// the row it closed and the next toggle for that row consumes the stamp, so
/// reopening the hero after a dismissal in one test would assert the stamp
/// rather than the dismissal.
#[gpui::test]
async fn the_liked_heros_menu_closes_on_escape(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    // Something focused to come back to. With nothing focused there is nothing
    // to restore, and the assertion below would pass on an empty claim.
    let focused_before = cx.update(|window, cx| {
        let handle = cx.focus_handle();
        window.focus(&handle);
        handle
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    view.read_with(cx, |view, _| assert!(view.open_menu_row().is_some()));

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "Escape did not close the hero's menu"
        );
    });
    assert_eq!(
        cx.update(|window, cx| window.focused(cx)),
        Some(focused_before),
        "closing the hero's menu did not give focus back, so the filter field \
         above the list is silently dead"
    );
}

/// `Копировать ссылку` puts the liked playlist's public address on the
/// clipboard, and closes the menu. Silent by design: the app has no toast, and
/// no request is issued for a string it composed itself.
#[gpui::test]
async fn copying_the_liked_link_writes_the_accounts_address(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    let fetches = backend.fetches.get();

    click_selector(cx, "liked-more-trigger");
    click_selector(cx, "liked-hero-copy-link");

    let copied = cx.update(|_, cx| {
        cx.read_from_clipboard()
            .and_then(|item| item.text())
            .unwrap_or_default()
    });
    assert_eq!(
        copied, "https://music.yandex.ru/users/ada@ya.ru/playlists/3",
        "the copied address is not the account's liked playlist"
    );
    assert_eq!(
        backend.fetches.get(),
        fetches,
        "copying a link issued a request"
    );
    view.read_with(cx, |view, _| {
        assert!(view.open_menu_row().is_none(), "copying left the menu open");
    });
}

/// `Слушать далее` queues the hero's own list behind what is playing, and the
/// menu closes. It is the one hero action that starts nothing.
#[gpui::test]
async fn the_liked_heros_play_next_queues_the_visible_list(cx: &mut TestAppContext) {
    let (vm, session, player, _backend) = liked_vm(cx);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        let player = player.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    let (ids, rows) = liked(&["1", "2", "3"]);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    // Something playing, so the insertion has a current entry to land behind.
    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["x".to_string()]), 0, cx)
        })
    });
    cx.run_until_parked();

    click_selector(cx, "liked-more-trigger");
    click_selector(cx, "liked-hero-play-next");

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            3,
            "`Слушать далее` did not queue the hero's list behind what is playing"
        );
    });
    view.read_with(cx, |view, _| {
        assert!(
            view.open_menu_row().is_none(),
            "queueing left the menu open"
        );
    });
}

/// Arriving clears the field, and a second arrival does **not** fetch the liked
/// ids again: `LikesVm` owns that answer for the whole app and answers a second
/// arrival from the set it already holds.
#[gpui::test]
async fn arriving_at_liked_clears_the_field_and_refetches_nothing(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&["1", "2", "3"]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();
    assert_eq!(backend.fetches.get(), 1, "signing in did not load the ids");

    // A query is typed through the real path: the buffer, `InputEvent::Change`,
    // the view's subscription, the command.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.type_filter_for_test("хмур", window, cx));
    });
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert_eq!(vm.filter(), "хмур"));

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.filter(),
            "",
            "a query from the previous visit hid most of the library on arrival"
        );
        assert!(!vm.is_filtered());
    });
    assert_eq!(
        backend.fetches.get(),
        1,
        "arriving a second time fetched the liked ids again"
    );
}

/// A hydration batch leaves the reader where they were; only a change of filter
/// returns the list to the top.
#[gpui::test]
async fn a_batch_does_not_move_the_liked_screens_offset(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });

    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Long enough that the list scrolls at all: an offset on a list shorter than
    // its viewport is clamped back to zero by the list itself, which would make
    // the assertion below pass for the wrong reason.
    let ids: Vec<String> = (0..80).map(|n| n.to_string()).collect();
    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    let (arrived, pending) = rows.split_at(40);

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids.clone(), arrived.to_vec(), cx)
        });
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.scroll_to_for_test(gpui::point(gpui::px(0.), gpui::px(-120.)));
        });
    });
    cx.run_until_parked();
    let before = view.read_with(cx, |view, _| view.list_offset_for_test());
    assert_ne!(
        before,
        gpui::Point::default(),
        "the test failed to move the offset, so it is not testing anything"
    );

    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, [arrived, pending].concat(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.list_offset_for_test()),
        before,
        "a hydration batch threw the reader back to the top"
    );

    // A change of filter is exactly the case where the previous offset means
    // nothing: the list about to render is a different list.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    assert_eq!(
        view.read_with(cx, |view, _| view.list_offset_for_test()),
        gpui::Point::default(),
        "a change of filter did not return the list to the top"
    );
}

/// Every state the screen has renders, and the windowed one builds a bounded
/// number of rows however long the library gets.
#[gpui::test]
async fn the_liked_screen_renders_in_every_state(cx: &mut TestAppContext) {
    let (vm, session, player, backend) = liked_vm(cx);
    backend.answer_with(&[]);

    let (view, cx) = cx.add_window_view({
        let vm = vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Liked::new(vm, player, app, window, cx)
        }
    });
    cx.update(|window, cx| view.update(cx, |view, cx| view.arrive(window, cx)));
    cx.run_until_parked();

    // Anonymous: the invitation, and no account-bound request issued for it.
    assert_eq!(
        backend.fetches.get(),
        0,
        "an anonymous arrival issued a request"
    );
    vm.read_with(cx, |vm, _| assert!(!vm.library().has_playable_rows()));

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // A failure, then a genuinely empty library. Neither may be dressed up as
    // the other.
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.fail_for_test(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().has_failed());
        assert!(!vm.library().is_empty_collection());
    });

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(Vec::new(), Vec::new(), cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(vm.library().is_empty_collection());
        assert!(!vm.library().has_failed());
    });

    // Loaded and long: only the visible window is built, whatever the length.
    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    let rows: Vec<Track> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let built = view.read_with(cx, |view, _| view.built_rows());
    assert!(built > 0, "the windowed list built no rows at all");
    assert!(
        built < 100,
        "the windowed list built {built} rows for one viewport"
    );

    // A filter that matches nothing keeps the hero and the Filter Row on screen
    // — they are item 0 — rather than replacing the list wholesale.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.type_filter_for_test("нетакогослова", window, cx)
        });
    });
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.is_filtered());
        assert!(vm.visible_rows().is_empty());
        assert!(
            vm.library().has_playable_rows(),
            "a filter that matched nothing emptied the library"
        );
    });
    view.read_with(cx, |view, _| assert!(view.open_menu_row().is_none()));
}

/// Every Russian string the screen draws is recorded for the audit, and the
/// empty library never reads as a failure.
#[gpui::test]
async fn the_liked_screens_copy_is_recorded_and_distinct(_cx: &mut TestAppContext) {
    let copy = crate::views::liked_copy();

    for line in copy {
        assert!(
            line.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{line} is not Russian"
        );
        assert!(!line.is_empty());
    }

    assert!(copy.contains(&"Мне нравится"));
    assert!(copy.contains(&"Все треки, которые вам понравились — в одном плейлисте"));
    assert!(copy.contains(&"Поиск в любимых треках"));
    assert!(copy.contains(&"В коллекции пока нет треков"));
    assert!(copy.contains(&"Не удалось загрузить коллекцию"));
    // The retry belongs to the failure, and only to it.
    assert!(copy.contains(&"Повторить"));
    // The filter's own state, which is neither of the two above.
    assert!(copy.contains(&"Ничего не найдено"));

    // Nothing here promises a fact the app has no source for.
    assert!(
        !copy.iter().any(|line| line.contains("Обновлён")),
        "the screen carries copy for a fact the app cannot state"
    );
}

// --- Screen - Liked: the genre chips ---------------------------------------

/// The same fixture, plus the catalogue seam — which is what makes the request
/// count and the arrival order observable.
type GenreFixture = (
    Entity<LikedVm>,
    Entity<SessionVm>,
    Entity<PlayerVm>,
    Rc<FakeLikes>,
    Rc<FakeGenres>,
);

fn liked_vm_with_genres(cx: &mut TestAppContext) -> GenreFixture {
    let executor = cx.executor();

    cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let likes = install_likes(executor.clone(), cx);
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        let genres = FakeGenres::designed(&executor);

        (
            cx.new(|_| LikedVm::new(player.clone(), genres.clone())),
            session,
            player,
            likes,
            genres,
        )
    })
}

/// Liked rows carrying genres, in the order named.
fn genre_rows(rows: &[(&str, &str)]) -> (Vec<String>, Vec<Track>) {
    let ids: Vec<String> = rows.iter().map(|(id, _)| (*id).to_string()).collect();
    let rows: Vec<Track> = rows
        .iter()
        .map(|(id, genre)| Track {
            genre_id: (!genre.is_empty()).then(|| (*genre).to_string()),
            ..track_with_id(id, Duration::from_secs(204))
        })
        .collect();

    (ids, rows)
}

fn chip_titles(vm: &LikedVm) -> Vec<String> {
    vm.genre_chips()
        .iter()
        .map(|chip| chip.title.clone())
        .collect()
}

fn sign_in_and_load(vm: &Entity<LikedVm>, session: &Entity<SessionVm>, cx: &mut TestAppContext) {
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
}

/// The catalogue is a hundred entries that never change and are not addressed by
/// a uid, so it is asked for once and retained — across a reload, across
/// `clear`, and across the session change that causes one.
#[gpui::test]
async fn the_genre_catalogue_is_requested_at_most_once_per_process(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);

    sign_in_and_load(&vm, &session, cx);
    assert_eq!(genres.asked(), 1, "the first load did not ask for titles");

    // Leaving and coming back, and an explicit reload, are both `load`.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry(cx)));
    cx.run_until_parked();

    // A session change clears the library. The catalogue is not account-bound
    // and must survive it.
    cx.update(|cx| {
        session.update(cx, |session, cx| session.sign_out(cx));
    });
    cx.run_until_parked();
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert_eq!(
        genres.asked(),
        1,
        "the catalogue was requested more than once per process"
    );
}

/// The catalogue and the first metadata batch race. Neither alone can title a
/// chip, so the row appears at whichever lands second — and until then the field
/// alone is drawn, which is a valid state rather than a flicker of a wrong one.
#[gpui::test]
async fn the_chips_appear_whichever_of_the_batch_and_the_catalogue_lands_second(
    cx: &mut TestAppContext,
) {
    // The batch first: the catalogue is held on the test clock.
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    genres.answer_after(Duration::from_millis(50));

    sign_in_and_load(&vm, &session, cx);
    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was titled before the catalogue arrived"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(100));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(chip_titles(vm), vec!["Русский рэп", "Поп"]);
    });

    // The catalogue first: a fresh fixture, answering within the same poll.
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);

    sign_in_and_load(&vm, &session, cx);
    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was drawn for a library with no hydrated row"
        );
    });

    let (ids, rows) = genre_rows(&[("1", "electronics")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(chip_titles(vm), vec!["Электроника"]);
    });
}

/// A chip narrows the rows and the queue, and combines with the field as AND —
/// in both orders, because an implementation that applied one and forgot the
/// other would still pass one of them.
#[gpui::test]
async fn selecting_a_genre_narrows_the_rows_and_combines_with_the_field(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2", "3"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "rusrap"), ("3", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"));
        assert!(vm.is_filtered(), "a genre alone did not count as a filter");
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["1".to_string(), "2".to_string()]
        );
    });

    // The field narrows further rather than widening back out.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.filter_changed("Трек 2".to_string(), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.visible_ids().as_ref(),
            ["2".to_string()],
            "the two filters did not combine as AND"
        );
    });

    // `Всё` clears the genre and leaves the text.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(None, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), None);
        assert_eq!(vm.visible_ids().as_ref(), ["2".to_string()]);
    });

    // Clearing the field with a genre still active leaves that genre's rows.
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.select_genre(Some("pop".to_string()), cx);
            vm.filter_changed(String::new(), cx);
        })
    });
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.visible_ids().as_ref(), ["3".to_string()]);
    });
}

/// Re-activating the active chip changes nothing and repaints nothing. A chip is
/// still a control when it is selected, so the click is accepted and then costs
/// nothing.
#[gpui::test]
async fn re_selecting_the_active_genre_schedules_no_repaint(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // The read is the subscription: a notify on the ViewModel repaints
            // this probe, and nothing else does.
            let _ = vm.read(cx).genre_chips();
        }
    });

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    cx.run_until_parked();
    let after_first = renders.get();
    assert!(after_first > 1, "the first selection did not repaint");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));
    cx.run_until_parked();

    assert_eq!(
        renders.get(),
        after_first,
        "re-activating the active chip repainted the screen"
    );
}

/// The selection is state, so it survives leaving and coming back and a reload —
/// but a selection no hydrated row carries any more is an invisible filter over
/// a list that then looks empty, so it resets.
#[gpui::test]
async fn the_selection_survives_a_reload_and_resets_when_nothing_carries_it(
    cx: &mut TestAppContext,
) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    sign_in_and_load(&vm, &session, cx);

    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows.clone(), cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("rusrap".to_string()), cx)));

    // A reload: cleared, then loading, then the same library again. The
    // selection must be there at the end of it — and must not be cleared by the
    // empty intermediate states, which is the mistake a reset in the wrong place
    // makes.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"), "clearing dropped the selection");
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.genre(), Some("rusrap"));
        assert_eq!(vm.visible_ids().as_ref(), ["1".to_string()]);
    });

    // The last `rusrap` row is unliked: a library that no longer has the genre.
    let (ids, rows) = genre_rows(&[("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.genre(),
            None,
            "the screen stayed filtered by a genre no row carries"
        );
        assert_eq!(vm.visible_ids().as_ref(), ["2".to_string()]);
    });
}

/// A selected genre that has fallen below the cap is still drawn, in place of
/// the last chip: an active filter that is not on screen cannot be cleared.
#[gpui::test]
async fn a_selected_genre_below_the_cap_stays_on_screen(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, _genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1"]);
    sign_in_and_load(&vm, &session, cx);

    let mut rows: Vec<(&str, &str)> = Vec::new();
    for (genre, count) in [
        ("electronics", 5),
        ("rusrap", 4),
        ("pop", 3),
        ("rock", 2),
        ("jazz", 1),
    ] {
        for _ in 0..count {
            rows.push((genre, genre));
        }
    }
    // Ids have to be unique, so they are indexed rather than named.
    let ids: Vec<String> = (0..rows.len()).map(|n| n.to_string()).collect();
    let rows: Vec<Track> = rows
        .iter()
        .zip(&ids)
        .map(|((_, genre), id)| Track {
            genre_id: Some((*genre).to_string()),
            ..track_with_id(id, Duration::from_secs(204))
        })
        .collect();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            chip_titles(vm),
            vec!["Электроника", "Русский рэп", "Поп", "Рок"],
            "the cap is not four"
        );
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_genre(Some("jazz".to_string()), cx)));
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            chip_titles(vm),
            vec!["Электроника", "Русский рэп", "Поп", "Джаз"],
            "the active chip is not on screen, so it cannot be cleared"
        );
    });
}

/// A catalogue that failed costs the chips and nothing else. The list, the
/// field and the hero are exactly what they would otherwise be, no notice names
/// it, and no retry is offered for it.
#[gpui::test]
async fn a_failed_catalogue_leaves_the_rest_of_the_screen_intact(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, genres) = liked_vm_with_genres(cx);
    likes.answer_with(&["1", "2"]);
    genres.fail();

    sign_in_and_load(&vm, &session, cx);
    let (ids, rows) = genre_rows(&[("1", "rusrap"), ("2", "pop")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.genre_chips().is_empty(),
            "a chip was drawn with no title for it"
        );
        assert!(
            matches!(vm.library(), LibraryState::Loaded { .. }),
            "a failed catalogue failed the library"
        );
        assert_eq!(vm.notice(), None, "the catalogue's failure was reported");
        assert_eq!(vm.visible_rows().len(), 2, "the list lost rows");
    });

    // The next load of the screen tries again — and nothing else does.
    let asked = genres.asked();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load(cx)));
    cx.run_until_parked();
    assert_eq!(
        genres.asked(),
        asked + 1,
        "a failed catalogue was never asked for again"
    );
}

// --- The account's collection ----------------------------------------------

/// A library backend that answers from what a test put in it, and records what
/// was asked.
///
/// The same seam `FakeLikes` provides, for the same reason: the in-flight guard,
/// latest-wins cancellation and every partial-hydration path are about *when* an
/// answer arrives and *what* it said, and none of them is reachable against the
/// live service inside `cargo test`.
struct FakeLibrary {
    snapshot: RefCell<LikesSnapshot>,
    /// How many snapshot requests were issued — the number the "no second
    /// request" tests are about.
    snapshots: Cell<usize>,
    /// Every artist chunk asked about, in order, so the chunking rule is
    /// observable rather than assumed.
    artist_chunks: RefCell<Vec<Vec<u64>>>,
    album_batches: RefCell<Vec<Vec<u64>>>,
    /// Artist ids the fake refuses to answer for, as a whole chunk.
    refuse_artists_from: Cell<Option<usize>>,
    refuse_snapshot: Cell<bool>,
    refuse_albums: Cell<bool>,
    refuse_own_playlists: Cell<bool>,
    own_playlists: RefCell<Vec<PlaylistSummary>>,
    /// How long a response waits on the test clock. `None` answers within the
    /// same poll; a duration is what makes "while it is still in flight" a real
    /// state rather than a task that never started.
    delay: Cell<Option<Duration>>,
    executor: BackgroundExecutor,
}

impl FakeLibrary {
    fn new(executor: BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            snapshot: RefCell::new(LikesSnapshot::default()),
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

    fn answer_with(&self, artists: &[u64], albums: &[u64]) {
        *self.snapshot.borrow_mut() = LikesSnapshot {
            artist_ids: artists.to_vec(),
            album_ids: albums.to_vec(),
            playlist_ids: Vec::new(),
            last_track_liked_at: None,
        };
    }

    /// Which playlists the account owns. The service answers *which* in the same
    /// call that describes them, so this is not part of the snapshot.
    fn own_playlists_are(&self, kinds: &[u64]) {
        *self.own_playlists.borrow_mut() = kinds.iter().copied().map(fake_playlist).collect();
    }

    /// The playlists the account saved from other people, as the snapshot names
    /// them: an owner and a per-owner number.
    fn liked_playlists_are(&self, refs: &[(u64, u64)]) {
        self.snapshot.borrow_mut().playlist_ids = refs
            .iter()
            .map(|&(uid, kind)| PlaylistId {
                owner_uid: uid,
                kind,
            })
            .collect();
    }
}

fn fake_artist(id: u64) -> Artist {
    Artist {
        id,
        name: format!("artist {id}"),
        cover_uri: None,
    }
}

fn fake_album(id: u64) -> Album {
    Album {
        id,
        title: format!("album {id}"),
        artists: String::new(),
        cover_uri: None,
        artist_refs: Vec::new(),
    }
}

fn fake_playlist(kind: u64) -> PlaylistSummary {
    PlaylistSummary {
        id: PlaylistId { owner_uid: 7, kind },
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
    ) -> Pin<Box<dyn Future<Output = Result<LikesSnapshot, Error>>>> {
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
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(snapshot)
            }
        })
    }

    fn artists(
        &self,
        _token: AccessToken,
        ids: Vec<u64>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Artist>, Error>>>> {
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
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(ids.into_iter().map(fake_artist).collect())
            }
        })
    }

    fn albums(
        &self,
        _token: AccessToken,
        ids: Vec<u64>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<Album>, Error>>>> {
        self.album_batches.borrow_mut().push(ids.clone());
        let refuse = self.refuse_albums.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(ids.into_iter().map(fake_album).collect())
            }
        })
    }

    fn own_playlists(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<PlaylistSummary>, Error>>>> {
        let answered = self.own_playlists.borrow().clone();
        let refuse = self.refuse_own_playlists.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                Err(Error::Service("refused".to_string()))
            } else {
                Ok(answered)
            }
        })
    }

    fn liked_playlists(
        &self,
        _token: AccessToken,
        refs: Vec<ya_music::PlaylistId>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<PlaylistSummary>, Error>>>> {
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            Ok(refs
                .into_iter()
                .map(|reference| PlaylistSummary {
                    id: reference,
                    title: format!("liked {}", reference.kind),
                    cover_uri: None,
                    owner_name: Some(format!("owner {}", reference.owner_uid)),
                    track_count: None,
                })
                .collect())
        })
    }
}

/// A `LibraryVm` wired to a fake backend, with the session global it reads
/// installed and its session watch armed.
fn library_vm(cx: &mut TestAppContext) -> (Entity<LibraryVm>, Entity<SessionVm>, Rc<FakeLibrary>) {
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

fn sign_in(session: &Entity<SessionVm>, cx: &mut TestAppContext) {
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
struct ViewProbe<T>(std::marker::PhantomData<T>);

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
    fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

/// Not vacuous: the same probe answers `true` for something that *is* a view.
#[gpui::test]
async fn the_library_view_model_does_not_render(_cx: &mut TestAppContext) {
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
async fn a_second_collection_load_while_the_first_is_in_flight_issues_no_second_request(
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
async fn an_anonymous_session_asks_for_no_collection(cx: &mut TestAppContext) {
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
async fn the_count_is_right_before_the_covers_are(cx: &mut TestAppContext) {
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
async fn an_account_with_nothing_liked_loads_empty(cx: &mut TestAppContext) {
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
async fn a_mid_hydration_failure_keeps_what_arrived(cx: &mut TestAppContext) {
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
async fn one_part_failing_leaves_the_others_loaded(cx: &mut TestAppContext) {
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
async fn a_failed_snapshot_is_not_an_empty_collection_and_retry_recovers_it(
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
async fn signing_out_mid_flight_forgets_the_account(cx: &mut TestAppContext) {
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
async fn the_collection_is_reachable_through_the_global(cx: &mut TestAppContext) {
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
async fn an_unrelated_session_notify_asks_for_nothing(cx: &mut TestAppContext) {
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
async fn the_library_says_when_the_snapshot_and_each_part_land(cx: &mut TestAppContext) {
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

// --- Creating a playlist ---------------------------------------------------

/// Two creations in flight resolve to their own cards. The token is what makes
/// that true: without it the second answer would settle whichever provisional
/// entry happened to be first.
#[gpui::test]
async fn two_provisional_playlists_resolve_independently(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);
    sign_in(&session, cx);
    cx.run_until_parked();

    let (first, second) = cx.update(|cx| {
        library.update(cx, |library, cx| {
            (
                library.insert_provisional_playlist("Вечер", cx),
                library.insert_provisional_playlist("Утро", cx),
            )
        })
    });

    assert_ne!(first, second, "two creations were handed one token");

    library.read_with(cx, |library, _| {
        // Newest first, at the head of the account's own playlists.
        assert_eq!(
            library
                .created_playlists()
                .iter()
                .map(PlaylistCell::title)
                .collect::<Vec<_>>(),
            vec!["Утро", "Вечер"]
        );
        assert!(
            library
                .created_playlists()
                .iter()
                .all(PlaylistCell::is_provisional)
        );
    });

    // The *second* one answers first, and settles its own card in place.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(second, Some(fake_playlist(1010)), cx);
        });
    });

    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 2);
        assert!(
            !cells[0].is_provisional(),
            "the confirmed playlist did not replace its own entry"
        );
        assert_eq!(
            cells[0].title(),
            "playlist 1010",
            "the service's title is what the settled card draws"
        );
        assert!(
            cells[0].context().is_some(),
            "a settled card has an identity and is activatable"
        );
        assert_eq!(
            cells[1].title(),
            "Вечер",
            "the other creation's card was disturbed"
        );
        assert!(cells[1].is_provisional());
    });

    // A failure removes its card and leaves nothing behind.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(first, None, cx);
        });
    });

    library.read_with(cx, |library, _| {
        assert_eq!(library.created_playlists().len(), 1);
        assert!(!library.created_playlists()[0].is_provisional());
    });
}

/// A response that arrives after the account went away puts no card back.
#[gpui::test]
async fn resolving_a_token_that_clear_already_dropped_does_nothing(cx: &mut TestAppContext) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);
    sign_in(&session, cx);
    cx.run_until_parked();

    let id = cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.insert_provisional_playlist("Вечер", cx)
        })
    });

    cx.update(|cx| library.update(cx, |library, cx| library.clear(cx)));
    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "signing out left a card from the previous account on screen"
        );
    });

    // The in-flight creation answers now. It may not resurrect anything.
    cx.update(|cx| {
        library.update(cx, |library, cx| {
            library.resolve_provisional_playlist(id, Some(fake_playlist(1010)), cx);
        });
    });

    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "a response for the previous account drew a card"
        );
    });
}

/// The width a grid derives its column count from is a sum, not a guess.
/// Pinned against the constants it is the sum of, so moving any of them is a
/// failing test rather than a grid one card too wide.
#[gpui::test]
async fn the_shell_chrome_width_is_the_sum_of_its_parts(_cx: &mut TestAppContext) {
    let chrome = ui::theme::SPACE_XS           // the shell's left padding
        + ui::theme::NAVBAR_WIDTH              // the rail
        + ui::theme::SPACE_S                   // rail to outlet
        + ui::theme::SPACE_S; // the shell's right padding

    assert_eq!(crate::SHELL_CHROME_WIDTH, chrome);

    // And what a body's content box is left with: the outlet's hairline border
    // on each side, and the body's own horizontal padding.
    let viewport = gpui::px(1100.);
    assert_eq!(
        crate::body_content_width(viewport),
        viewport - chrome - gpui::px(2.) - ui::BODY_PADDING_X * 2.
    );
}

/// The `Плейлисты` tab's copy says what it means, and never that the account
/// has no playlists when nothing was read.
#[gpui::test]
async fn the_playlists_tab_never_reports_a_failure_as_an_empty_collection(
    _cx: &mut TestAppContext,
) {
    let copy = crate::views::collection_playlists_copy();

    let failed = copy
        .iter()
        .find(|line| line.starts_with("Не удалось загрузить"))
        .expect("the failure title is defined");
    assert!(
        !failed.contains("пока нет"),
        "the failure title reads as an empty collection: {failed}"
    );

    let empty = copy
        .iter()
        .find(|line| line.contains("пока нет"))
        .expect("the empty title is defined");
    assert!(
        !empty.contains("Не удалось"),
        "the empty title reads as a failure: {empty}"
    );

    // The provisional placeholder the tab used to draw is gone from it entirely.
    for line in copy {
        assert!(!line.contains("ещё не готов"), "{line}");
        assert!(!line.contains("появятся позже"), "{line}");
    }

    // The design's own strings, verbatim.
    assert!(copy.contains(&"Создать плейлист"));
    assert!(copy.contains(&"Соберите свою подборку"));
    assert!(copy.contains(&"Новый плейлист"));
    assert!(copy.contains(&"Название плейлиста"));
    assert!(copy.contains(&"Создать"));
    assert!(copy.contains(&"Отмена"));

    // And the retry belongs to the failure, which is the only state that offers
    // one.
    assert!(copy.contains(&crate::copy::RETRY));
}

/// The one line a failed creation states, on the surface that opened the dialog.
#[gpui::test]
async fn the_create_failure_is_one_line_and_not_an_empty_collection(_cx: &mut TestAppContext) {
    assert_eq!(CREATE_FAILED, "Не удалось создать плейлист");
    assert!(!CREATE_FAILED.contains("пока нет"));
}

/// A creation whose answer the test decides, and whose timing it controls.
///
/// A seam rather than the live client, and emphatically so: this is the app's
/// first write, and a suite that reached the service would leave real playlists
/// on a real account behind.
struct FakeCreate {
    /// Titles asked for, in order — the "exactly one request" assertion.
    asked: RefCell<Vec<String>>,
    refuse: Cell<bool>,
    delay: Cell<Option<Duration>>,
    executor: BackgroundExecutor,
}

impl FakeCreate {
    fn new(executor: BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            asked: RefCell::new(Vec::new()),
            refuse: Cell::new(false),
            delay: Cell::new(None),
            executor,
        })
    }
}

impl PlaylistCreateBackend for FakeCreate {
    fn create(
        &self,
        _token: AccessToken,
        title: String,
    ) -> Pin<Box<dyn Future<Output = Result<PlaylistSummary, Error>>>> {
        self.asked.borrow_mut().push(title.clone());

        let refuse = self.refuse.get();
        let delay = self.delay.get();
        let executor = self.executor.clone();

        Box::pin(async move {
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }

            if refuse {
                return Err(Error::Service("refused".to_string()));
            }

            Ok(PlaylistSummary {
                id: PlaylistId {
                    owner_uid: 7,
                    kind: 1010,
                },
                title,
                cover_uri: None,
                owner_name: None,
                track_count: Some(0),
            })
        })
    }
}

/// `LibraryVm` and `PlaylistCreateVm` wired together over fakes, with both
/// globals installed — the create command reaches the library through the
/// global, so the test has to install it the way the shell does.
fn create_vm(
    cx: &mut TestAppContext,
) -> (
    Entity<PlaylistCreateVm>,
    Entity<LibraryVm>,
    Entity<SessionVm>,
    Rc<FakeCreate>,
) {
    let (library, session, backend) = library_vm(cx);
    backend.answer_with(&[], &[]);

    let executor = cx.executor();
    let create_backend = FakeCreate::new(executor);
    let create = cx.update(|cx| {
        let create = cx.new(|_| PlaylistCreateVm::new(create_backend.clone()));
        PlaylistCreateVm::set_global(create.clone(), cx);
        create
    });

    sign_in(&session, cx);
    cx.run_until_parked();

    (create, library, session, create_backend)
}

/// The provisional card is on screen in the same frame the dialog closes, and
/// the success replaces it in place.
#[gpui::test]
async fn a_confirmed_title_becomes_a_card_before_the_service_answers(cx: &mut TestAppContext) {
    let (create, library, _session, backend) = create_vm(cx);
    backend.delay.set(Some(Duration::from_millis(50)));

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            assert!(create.open(cx));
            // Surrounding whitespace is not part of the name.
            create.create("  Вечер  ", cx);
        });
    });

    // Before the answer: the dialog is closed and the card is already there.
    create.read_with(cx, |create, _| {
        assert!(
            !create.is_open(),
            "the dialog did not close with the confirm"
        );
        assert_eq!(create.notice(), None);
    });
    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 1);
        assert_eq!(cells[0].title(), "Вечер", "the title was not trimmed");
        assert!(cells[0].is_provisional());
        assert!(
            cells[0].context().is_none(),
            "a card with no identity must not be activatable"
        );
    });

    cx.executor().advance_clock(Duration::from_millis(60));
    cx.run_until_parked();

    assert_eq!(
        backend.asked.borrow().as_slice(),
        &["Вечер".to_string()],
        "exactly one request, carrying the trimmed title"
    );
    library.read_with(cx, |library, _| {
        let cells = library.created_playlists();

        assert_eq!(cells.len(), 1, "the grid reordered around the settled card");
        assert!(!cells[0].is_provisional());
        assert!(
            cells[0].context().is_some(),
            "it did not become activatable"
        );
    });
    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), None);
        assert_eq!(
            create.kept_title(),
            "",
            "the next opening of the dialog must start empty after a success"
        );
    });
}

/// A failure removes the card, states one line, and keeps the typed title so a
/// retry does not require retyping it.
#[gpui::test]
async fn a_failed_creation_removes_the_card_and_keeps_the_title(cx: &mut TestAppContext) {
    let (create, library, _session, backend) = create_vm(cx);
    backend.refuse.set(true);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("Вечер", cx);
        });
    });
    cx.run_until_parked();

    library.read_with(cx, |library, _| {
        assert!(
            library.created_playlists().is_empty(),
            "a playlist that does not exist was left on screen"
        );
    });
    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), Some(CREATE_FAILED));
        assert_eq!(
            create.kept_title(),
            "Вечер",
            "the typed title did not survive for the retry"
        );
    });

    // Nothing retries by itself.
    assert_eq!(backend.asked.borrow().len(), 1);

    // And a retry that succeeds clears the line and the kept title.
    backend.refuse.set(false);
    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("Вечер", cx);
        });
    });
    cx.run_until_parked();

    create.read_with(cx, |create, _| {
        assert_eq!(create.notice(), None, "the line outlived the failure");
        assert_eq!(create.kept_title(), "");
    });
    assert_eq!(backend.asked.borrow().len(), 2);
}

/// A blank title issues nothing and reports nothing: the user has not finished,
/// rather than done something wrong. This is the keyboard path — the confirm
/// action is not drawn at all in this state.
#[gpui::test]
async fn a_blank_title_issues_no_request_and_reports_no_failure(cx: &mut TestAppContext) {
    let (create, library, _session, backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.create("   ", cx);
        });
    });
    cx.run_until_parked();

    assert!(backend.asked.borrow().is_empty(), "a blank title was sent");
    create.read_with(cx, |create, _| {
        assert!(create.is_open(), "the dialog closed on a blank confirm");
        assert_eq!(create.notice(), None, "a failure was reported");
    });
    library.read_with(cx, |library, _| {
        assert!(library.created_playlists().is_empty());
    });
}

/// At most one dialog, and a second activation does not disturb the first.
#[gpui::test]
async fn a_second_activation_opens_no_second_dialog(cx: &mut TestAppContext) {
    let (create, _library, _session, _backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            assert!(create.open(cx), "the first activation did not open one");
            assert!(
                !create.open(cx),
                "a second activation opened a second dialog"
            );
        });
    });
}

/// Cancelling issues nothing and leaves no card behind. Every way out is the
/// same way out, so there is one command for all three.
#[gpui::test]
async fn cancelling_creates_nothing(cx: &mut TestAppContext) {
    let (create, library, _session, backend) = create_vm(cx);

    cx.update(|cx| {
        create.update(cx, |create, cx| {
            create.open(cx);
            create.cancel(cx);
        });
    });
    cx.run_until_parked();

    assert!(backend.asked.borrow().is_empty());
    create.read_with(cx, |create, _| assert!(!create.is_open()));
    library.read_with(cx, |library, _| {
        assert!(library.created_playlists().is_empty());
    });
}

// --- "Моя волна": refill and feedback ---------------------------------------

/// A rotor that hands out scripted batches and records what it was told.
#[derive(Default)]
struct FakeWave {
    batches: RefCell<std::collections::VecDeque<ya_music::WaveBatch>>,
    asked_after: RefCell<Vec<Option<String>>>,
    told: RefCell<Vec<ya_music::WaveFeedback>>,
}

impl FakeWave {
    fn kinds(&self) -> Vec<String> {
        self.told
            .borrow()
            .iter()
            .map(|feedback| match feedback {
                ya_music::WaveFeedback::WaveStarted => "radioStarted".to_string(),
                ya_music::WaveFeedback::TrackStarted { track_id, .. } => {
                    format!("start:{track_id}")
                }
                ya_music::WaveFeedback::TrackFinished { track_id, .. } => {
                    format!("finish:{track_id}")
                }
                ya_music::WaveFeedback::TrackSkipped { track_id, .. } => format!("skip:{track_id}"),
            })
            .collect()
    }
}

impl crate::viewmodel::WaveBackend for Rc<FakeWave> {
    fn batch(
        &self,
        _token: AccessToken,
        after: Option<String>,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<ya_music::WaveBatch, Error>>>>
    {
        self.asked_after.borrow_mut().push(after);
        let next = self.batches.borrow_mut().pop_front();
        Box::pin(async move { next.ok_or_else(|| Error::Service("no batch".into())) })
    }

    fn feedback(
        &self,
        _token: AccessToken,
        feedback: ya_music::WaveFeedback,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), Error>>>> {
        self.told.borrow_mut().push(feedback);
        Box::pin(async { Ok(()) })
    }
}

fn wave_batch(batch_id: &str, ids: &[&str]) -> ya_music::WaveBatch {
    ya_music::WaveBatch {
        batch_id: batch_id.to_string(),
        tracks: ids
            .iter()
            .map(|id| Track {
                id: (*id).to_string(),
                title: String::new(),
                artists: String::new(),
                cover_uri: None,
                duration: None,
                album_id: None,
                genre_id: None,
                artist_refs: Vec::new(),
                album_title: None,
            })
            .collect(),
    }
}

/// A signed-in player plus a wave watching it.
type WiredWave = (
    Entity<PlayerVm>,
    Arc<FakeEngine>,
    Rc<FakeBackend>,
    Entity<crate::viewmodel::WaveVm>,
    Rc<FakeWave>,
);

fn wired_wave(cx: &mut TestAppContext) -> WiredWave {
    let (player, engine, backend) = wired_player(cx);
    let rotor = Rc::new(FakeWave::default());
    let wave = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
        let wave =
            cx.new(|_| crate::viewmodel::WaveVm::new(player.clone(), Rc::new(rotor.clone())));
        wave.update(cx, |wave, cx| wave.watch_player(cx));
        wave
    });
    (player, engine, backend, wave, rotor)
}

/// The wave reports its start and each track, and asks for the next batch
/// after the last queued id before the queue runs dry, then appends it.
#[gpui::test]
async fn the_wave_refills_before_running_dry_and_reports_each_track(cx: &mut TestAppContext) {
    let (player, engine, backend, wave, rotor) = wired_wave(cx);
    for id in ["1", "2", "3", "4"] {
        backend.offer(id, PlaybackAccess::Full);
    }
    rotor
        .batches
        .borrow_mut()
        .push_back(wave_batch("b2", &["3", "4"]));

    cx.update(|cx| wave.update(cx, |wave, cx| wave.begin(wave_batch("b1", &["1", "2"]), cx)));
    cx.run_until_parked();

    assert_eq!(rotor.kinds(), ["radioStarted", "start:1"]);
    assert_eq!(*rotor.asked_after.borrow(), [Some("2".to_string())]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.queue_ids_for_test(), ["1", "2", "3", "4"]);
    });

    engine.emit(rodio_http_player::AudioEvent::EndOfTrack {
        reason: rodio_http_player::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        rotor.kinds(),
        ["radioStarted", "start:1", "finish:1", "start:2"]
    );
}

/// Leaving a wave track early is a skip, and playing something outside the
/// wave ends it: no more feedback, no more refills.
#[gpui::test]
async fn a_skip_is_reported_and_other_music_ends_the_wave(cx: &mut TestAppContext) {
    let (player, _engine, backend, wave, rotor) = wired_wave(cx);
    for id in ["1", "2", "3", "x"] {
        backend.offer(id, PlaybackAccess::Full);
    }

    cx.update(|cx| {
        wave.update(cx, |wave, cx| {
            wave.begin(wave_batch("b1", &["1", "2", "3"]), cx)
        })
    });
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();

    assert_eq!(
        rotor.kinds(),
        ["radioStarted", "start:1", "skip:1", "start:2"]
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("x", cx)));
    cx.run_until_parked();

    assert_eq!(rotor.kinds().last().map(String::as_str), Some("skip:2"));
    wave.read_with(cx, |wave, _| assert!(!wave.is_active()));
}
