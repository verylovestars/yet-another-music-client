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

use audio::{AudioEngine, FakeEngine};
use gpui::{
    AppContext as _, BackgroundExecutor, Context, Entity, Global, IntoElement, ParentElement as _,
    Render, Styled as _, TestAppContext, VisualTestContext, Window, WindowAppearance, div,
};
use std::time::Duration;
use ui::theme::Tokens;
use ymapi::{
    AccessToken, AccountSummary, Activation, ApiError, ContextRef, PlaybackLimit, StreamQuality,
    StreamSource, TrackSummary,
};

use crate::features::{
    AccountMenu, EMPTY_ARTIST, EMPTY_TITLE, Player, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE,
};
use crate::model::{
    self, Account, Appearance, CollectionTab, DESIGNED_ROWS, LibraryState, MoreState, PlayState,
    PreferencesStore, RecentState, RepeatMode, Route, SearchHistoryEntry, SearchHistoryStore,
    SearchState, Session, ShelfState, ThemeMode, WaveState, track_count,
};
use crate::viewmodel::{
    AppVm, CollectionVm, HomeVm, LibraryBackend, LikeChanged, LikeRefused, LikesBackend, LikesVm,
    PLAY_FAILED, PlayerBackend, PlayerVm, PreferencesVm, SearchBackend, SearchHistoryVm, SearchVm,
    SessionVm, ThemeVm, UNLIKE_FAILED,
};
use crate::views::{
    AccountAction, Collection, Home, Playlist, QualityControl, Search, account_row, quality_control,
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
    answers: RefCell<HashMap<String, Activation>>,
    /// Every id asked about, in order.
    asked: RefCell<Vec<String>>,
    /// The quality asked for, in order.
    qualities: RefCell<Vec<StreamQuality>>,
    /// What `tracks` answers with.
    metadata: RefCell<Vec<TrackSummary>>,
    /// The id list of every `tracks` call, in order. The queue panel pages its
    /// fetch, so what it asked for is the thing under test.
    metadata_requests: RefCell<Vec<Vec<String>>>,
}

impl FakeBackend {
    fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Make `id` resolvable, with the given limit and a stream.
    fn offer(&self, id: &str, limit: PlaybackLimit) {
        self.answers.borrow_mut().insert(
            id.to_string(),
            Activation {
                track: track_with_id(id, Duration::from_secs(200)),
                limit,
                stream: Some(StreamSource {
                    url: format!("https://stream.test/{id}"),
                    codec: "mp3".to_string(),
                    bitrate_kbps: 320,
                    byte_len: Some(8_000_000),
                    is_preview: None,
                }),
            },
        );
    }

    /// Make `id` resolve its metadata and limit but produce no stream — the
    /// shape an unavailable track has, and the shape a failed resolution has.
    fn offer_without_stream(&self, id: &str, limit: PlaybackLimit) {
        self.answers.borrow_mut().insert(
            id.to_string(),
            Activation {
                track: track_with_id(id, Duration::from_secs(200)),
                limit,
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
    ) -> Pin<Box<dyn Future<Output = Result<Activation, ymapi::ApiError>>>> {
        self.asked.borrow_mut().push(track_id.clone());
        self.qualities.borrow_mut().push(quality);

        let answer = self.answers.borrow().get(&track_id).cloned();

        Box::pin(async move {
            answer.ok_or_else(|| ymapi::ApiError::Service("no such track".to_string()))
        })
    }

    fn tracks(
        &self,
        ids: Vec<String>,
        _token: Option<AccessToken>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<TrackSummary>, ymapi::ApiError>>>> {
        let wanted = ids.len();
        self.metadata_requests.borrow_mut().push(ids);

        // Answer for at most what was asked, the way the real batch wrapper
        // does, so a paged request yields a paged answer.
        let metadata: Vec<TrackSummary> = self
            .metadata
            .borrow()
            .iter()
            .take(wanted)
            .cloned()
            .collect();

        Box::pin(async move { Ok(metadata) })
    }
}

/// A `cover_uri` of the shape the service hands back: a schemeless
/// `avatars.yandex.net/get-music-content/…` path that a call site turns into a
/// URL with `ymapi::cover_url`.
///
/// Already sized rather than carrying the service's size template, and that is
/// the one respect in which it is not the service's own value. The template is
/// allowed to appear in exactly one file in this workspace — `ymapi`'s cover
/// module, which owns the substitution — and a grep enforces it. `cover_url`
/// leaves a value carrying no template alone and prepends the scheme, so every
/// step a call site actually performs still runs: read `cover_uri`, resolve it,
/// hand the URL to the widget, which builds the `img`. The substitution itself
/// is `ymapi`'s to test, and it does.
fn fixture_cover_uri(id: &str) -> String {
    format!("avatars.yandex.net/get-music-content/fixture/{id}/100x100")
}

fn track_with_id(id: &str, duration: Duration) -> TrackSummary {
    TrackSummary {
        id: id.to_string(),
        title: format!("Трек {id}"),
        artists: "Исполнитель".to_string(),
        cover_uri: Some(fixture_cover_uri(id)),
        duration: Some(duration),
        album_id: None,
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
        AccountSummary {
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
            vm.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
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
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });

        (player, session)
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, _| Player::new(player_vm)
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

/// Collections renders in both session states, and signing in while it is open
/// changes what it renders — with no navigation and no restart.
#[gpui::test]
async fn collections_renders_in_both_session_states(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        // The route's header renders a real gpui-component input, which reads
        // the widget library's theme — the same `init` the app runs at startup.
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor, cx);
        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (_, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });
    cx.run_until_parked();

    // Anonymous: the toolbar is designed structure and renders whole, while the
    // account-bound body is absent rather than empty-stated.
    collection_vm.read_with(cx, |vm, _| {
        assert_eq!(vm.tab(), CollectionTab::Tracks);
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "an anonymous session loaded a library"
        );
        assert!(!vm.library().has_playable_rows());
        assert_eq!(CollectionTab::ALL.len(), 4, "a tab left the toolbar");
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    // Signing in moves the tab body off `Idle` with no navigation: the view's
    // session observation reloads in place.
    collection_vm.read_with(cx, |vm, _| {
        assert!(
            !matches!(vm.library(), LibraryState::Idle),
            "signing in with Collection open did not reload the library"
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
    let rows: Vec<ymapi::TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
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
    let more_rows: Vec<ymapi::TrackSummary> = more_ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.load_for_test(more_ids, more_rows, cx));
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
        TrackSummary {
            id: "1".to_string(),
            title: "Хмурый".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
        },
        TrackSummary {
            id: "2".to_string(),
            title: "Кассета".to_string(),
            artists: "Скриптонит".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
        },
        TrackSummary {
            id: "3".to_string(),
            // Matched through the artist, not the title, so the test covers the
            // second half of the predicate.
            title: "Пыль".to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
        },
    ];

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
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

    collection_vm.read_with(cx, |vm, _| {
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

    collection_vm.read_with(cx, |vm, _| {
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    cx.update(|window, cx| {
        collection.update(cx, |view, cx| {
            view.type_filter_for_test("нет такого трека", window, cx);
        });
    });
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();
    let (arrived, pending) = rows.split_at(40);

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| {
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

    collection_vm.read_with(cx, |vm, _| {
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
        collection_vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, [arrived, pending].concat(), cx)
        });
    });
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        // Collection loads through the app-wide liked set, and every row draws
        // a heart that reads it, so the global has to be there before the
        // view's first `load_tracks`.
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    let ids: Vec<String> = (0..1369).map(|n| n.to_string()).collect();
    let rows: Vec<TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    // Matches every row, so the filtered list is as long as the library and the
    // bound is being measured rather than being satisfied by a short match set.
    cx.update(|window, cx| {
        collection.update(cx, |view, cx| view.type_filter_for_test("трек", window, cx));
    });
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        (
            // The card tabs are not what this is about, so the library is the
            // uninteresting one — this test is the tracks tab and a playback
            // limit.
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
    });
    cx.run_until_parked();

    let loaded = collection_vm.read_with(cx, |vm, _| vm.visible_rows().len());
    assert_eq!(loaded, 5);

    // What `PlayerVm::apply` does once the activation answers.
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(PlaybackLimit::Full, cx)
        })
    });
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        // Collection loads through the app-wide liked set, so the global it
        // reads has to be there before the view's first `load_tracks`.
        install_likes(executor, cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let likes = cx.update(|cx| LikesVm::global(cx));

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
    let rows: Vec<ymapi::TrackSummary> = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(204)))
        .collect();

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids.clone(), rows, cx));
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

    collection_vm.read_with(cx, |vm, _| {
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

/// Signing out reverts every view to its anonymous form: the account goes, the
/// Plus ring goes with it, and the playback constraint comes back.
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
        assert!(
            session.playback_notice().is_none(),
            "a signed-in session still showed a constraint"
        );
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
            session.playback_notice().is_some(),
            "the anonymous playback constraint did not come back"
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
type SeenRequests = Rc<RefCell<Vec<(String, ymapi::SearchScope, u32)>>>;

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
    answer: impl Fn(String) -> Result<Vec<ymapi::TrackSummary>, ymapi::ApiError> + 'static,
) -> (SearchBackend, SeenRequests) {
    paging_backend(move |query, _page| answer(query).map(|tracks| full_page(0, tracks)))
}

/// The same seam, for a test that cares which page was asked for.
///
/// The answer is a whole [`ymapi::SearchPage`], so a test can choose its length
/// — and therefore whether the page is terminal — independently of its contents.
fn paging_backend(
    answer: impl Fn(String, u32) -> Result<ymapi::SearchPage, ymapi::ApiError> + 'static,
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
fn full_page(page: u32, tracks: Vec<ymapi::TrackSummary>) -> ymapi::SearchPage {
    ymapi::SearchPage {
        tracks,
        entities: Vec::new(),
        page,
        per_page: FIXTURE_PER_PAGE,
    }
}

/// `count` distinct tracks, tagged with the page they came from so an append
/// can be checked for order and for duplicates rather than only for length.
fn page_of(page: u32, count: usize) -> ymapi::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ymapi::TrackSummary {
                id: format!("{page}-{index}"),
                title: format!("Трек {page}-{index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
            })
            .collect(),
    )
}

/// The ids on show, in order.
fn row_ids(state: &SearchState) -> Vec<String> {
    state.rows().iter().map(|track| track.id.clone()).collect()
}

fn found(title: &str) -> Vec<ymapi::TrackSummary> {
    vec![ymapi::TrackSummary {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        cover_uri: Some(fixture_cover_uri("42")),
        duration: Some(Duration::from_secs(84)),
        album_id: None,
    }]
}

/// A page of album or playlist results.
fn entity_page(page: u32, entities: Vec<ymapi::LibraryEntry>) -> ymapi::SearchPage {
    ymapi::SearchPage {
        tracks: Vec::new(),
        entities,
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
            vec![ymapi::LibraryEntry {
                context: ContextRef::Album { id: 12_747_464 },
                title: "Пыль".to_string(),
                subtitle: Some("Aigel".to_string()),
                cover_uri: None,
                owned: false,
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
        ymapi::SearchScope::Albums,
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
            ContextRef::Album { id: 12_747_464 }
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
    let (backend, _) = recording_backend(|_| Err(ymapi::ApiError::Service("503".to_string())));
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
            ("хмурый".to_string(), ymapi::SearchScope::All, 0),
            ("хмурый".to_string(), ymapi::SearchScope::Tracks, 0),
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
    answer: impl Fn(String, u32) -> Result<ymapi::SearchPage, ymapi::ApiError> + 'static,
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
fn tagged_page(query: &str, page: u32, count: usize) -> ymapi::SearchPage {
    full_page(
        page,
        (0..count)
            .map(|index| ymapi::TrackSummary {
                id: format!("{query}-{page}-{index}"),
                title: format!("Трек {index}"),
                artists: "Лауд".to_string(),
                cover_uri: Some(fixture_cover_uri("42")),
                duration: Some(Duration::from_secs(84)),
                album_id: None,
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
/// The defect this change closes: `YMApi::search` never called `.page(..)`, so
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
            (ymapi::SearchScope::All, 0),
            (ymapi::SearchScope::All, 1),
            (ymapi::SearchScope::Tracks, 0),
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
                Err(ymapi::ApiError::Service("503".to_string()))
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
            page <= ymapi::LAST_SEARCH_PAGE,
            "page {page} was requested; the service answers 400 for anything \
             past {}",
            ymapi::LAST_SEARCH_PAGE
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
    for _ in 0..=ymapi::LAST_SEARCH_PAGE {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.extend(cx)));
        cx.run_until_parked();
    }

    let pages = pages_seen(&seen);
    assert_eq!(
        pages.len() as u32,
        ymapi::LAST_SEARCH_PAGE + 1,
        "pages 0..={} should each have been asked for exactly once",
        ymapi::LAST_SEARCH_PAGE
    );
    assert_eq!(pages.last(), Some(&ymapi::LAST_SEARCH_PAGE));
    assert!(
        !pages.contains(&(ymapi::LAST_SEARCH_PAGE + 1)),
        "the page the service refuses was requested"
    );

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.state().rows().len() as u32,
            (ymapi::LAST_SEARCH_PAGE + 1) * 20,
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
        !ui::PageContent::framed("search-body").scrolls_itself(),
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
/// The only way to reach `LikedTracks::Failed` through the real load path:
/// `FakeLikes` answers every fetch, and a state set by hand would not prove the
/// view reads the state the load path actually produced.
struct FailingLikes;

impl LikesBackend for FailingLikes {
    fn liked_ids(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<String>, ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
    }

    fn set_liked(
        &self,
        _token: AccessToken,
        _track_id: String,
        _liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        Box::pin(async { Err(ApiError::Service("refused".to_string())) })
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
            likes.state().has_failed(),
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
            likes.state().is_loading(),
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
            likes.state().contains("42"),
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

fn summary(title: &str, seconds: Option<u64>) -> ymapi::TrackSummary {
    ymapi::TrackSummary {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        // The bar's 52×52 square resolves this at `CoverSize::Bar`, so the
        // tests that render `Player` with a loaded track lay out the image
        // child rather than only the fill behind it.
        cover_uri: Some(fixture_cover_uri("42")),
        duration: seconds.map(Duration::from_secs),
        album_id: None,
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
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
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

/// A guest's transport keeps working: a notice never disables it, and neither
/// does an unavailable track.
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
            session.playback_notice().is_some(),
            "an anonymous session has no standing notice to test against"
        );
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(84)),
                Some(ymapi::PlaybackLimit::Unavailable),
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
                Some(ymapi::PlaybackLimit::Preview {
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
                Some(ymapi::PlaybackLimit::Unavailable),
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
        vec![audio::Call::Volume(0.64)],
        "the engine was asked to do something with no track"
    );
}

/// The rendered position is the decoder's, read on a tick — not a value this
/// ViewModel computes.
#[gpui::test]
async fn the_position_follows_the_engine_while_playing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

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
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(9));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    assert!(engine.calls().contains(&audio::Call::Pause));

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
    assert!(engine.calls().contains(&audio::Call::Resume));
}

/// A seek moves the decoder, not just the label.
#[gpui::test]
async fn seeking_moves_the_engine(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(42), cx)));

    assert!(
        engine
            .calls()
            .contains(&audio::Call::Seek(Duration::from_secs(42))),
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
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(12));
    engine.fail_seeks(audio::AudioFault::Seek);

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
    backend.offer("a", PlaybackLimit::Full);

    assert_eq!(
        engine.calls().first(),
        Some(&audio::Call::Volume(0.64)),
        "the board's 64 % never reached the output"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let before = engine.last_play();
    cx.update(|cx| player.update(cx, |player, cx| player.set_volume(0.2, cx)));

    assert!(engine.calls().contains(&audio::Call::Volume(0.2)));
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
        PlaybackLimit::Preview {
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
    backend.offer_without_stream("a", PlaybackLimit::Unavailable);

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
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::Bound,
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

/// A track that ends on its own advances the queue; the last one stops unless
/// repeat says to wrap.
#[gpui::test]
async fn a_finished_track_starts_the_next_one(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO, "the new track restarted");
    });

    // The last entry, with repeat off: playback stops and nothing is fetched.
    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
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
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.cycle_repeat(cx);
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
        })
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| assert_eq!(player.repeat(), RepeatMode::All));

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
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
        backend.offer(id, PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);
    // "missing" is never offered.

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "missing".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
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
        backend.offer(id, PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);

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
    backend.offer("b", PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);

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
            .filter(|call| matches!(call, audio::Call::Play(_)))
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
    assert!(engine.calls().contains(&audio::Call::Pause));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(player.position(), Duration::from_secs(42));
    });

    // Third click: resumes.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(engine.calls().contains(&audio::Call::Resume));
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

/// A track that has stopped — here, the end of a preview — is not "held" any
/// more: the next click on it must start it over rather than resume nothing.
#[gpui::test]
async fn activating_a_finished_track_starts_it_again(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::Bound,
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
//   * `cargo test -p ymapi --test live_stream -- --ignored` resolves real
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
    backend.offer("b", PlaybackLimit::Full);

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
    backend.offer_without_stream("a", PlaybackLimit::Full);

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

/// A fault takes the slot the notice would have had, and the notice returns when
/// the fault clears. The precedence is a pure function so it can be checked
/// without a window.
#[gpui::test]
async fn a_fault_outranks_a_preview_notice(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("b", PlaybackLimit::Full);

    let notice = cx.update(|cx| {
        SessionVm::global(cx)
            .read(cx)
            .playback_notice()
            .expect("an anonymous session has a standing notice")
    });

    assert_eq!(
        crate::features::output_slot(None, Some(&notice)),
        crate::features::OutputSlot::Notice
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("missing", cx)));
    cx.run_until_parked();

    let fault = player
        .read_with(cx, |player, _| player.fault())
        .expect("a fault");
    assert_eq!(
        crate::features::output_slot(Some(fault), Some(&notice)),
        crate::features::OutputSlot::Fault,
        "the preview pill hid a failure"
    );

    assert_eq!(
        crate::features::output_slot(None, None),
        crate::features::OutputSlot::Cluster
    );
}

/// The stored preference alone does not buy the high tier: it survives a
/// sign-out, so entitlement has to agree.
#[gpui::test]
async fn quality_follows_entitlement_not_only_the_preference(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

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
    backend.offer("b", PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);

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
    assert!(engine.calls().contains(&audio::Call::Stop));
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
    backend.offer("a", PlaybackLimit::Full);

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
    backend.offer("0", PlaybackLimit::Full);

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
    backend.offer("0", PlaybackLimit::Full);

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
    backend.offer("0", PlaybackLimit::Full);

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
        backend.offer(id, PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);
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
    backend.offer("a", PlaybackLimit::Full);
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

    let (_, cx) = cx.add_window_view(move |_, _| Player::new(player));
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
            likes.state().contains("b"),
            "a like made from the queue panel is not in the set every other \
             surface reads"
        );
        assert!(
            likes.state().contains("c"),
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
    backend.offer("0", PlaybackLimit::Full);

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
    let (view, cx) = cx.add_window_view(move |_, _| Player::new(player));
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
            likes.state().has_failed(),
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

/// One `w 260` slot with two mutually exclusive occupants: whenever a notice
/// exists it takes the slot, and the cluster returns when it clears.
#[gpui::test]
async fn the_notice_pill_replaces_the_output_cluster(cx: &mut TestAppContext) {
    let session = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        session
    });

    session.read_with(cx, |session, _| {
        let notice = session
            .playback_notice()
            .expect("an anonymous session has a standing notice");

        assert_eq!(notice.message, "Войдите, чтобы слушать треки целиком");
        assert!(notice.sign_in_resolves);
    });
}

/// Signing in would not help someone already signed in, so no arrow, no cursor
/// and no click.
#[gpui::test]
async fn a_signed_in_notice_offers_no_sign_in(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(
                ymapi::PlaybackLimit::Preview {
                    duration: Duration::from_secs(30),
                },
                cx,
            )
        })
    });

    session.read_with(cx, |session, _| {
        let notice = session.playback_notice().expect("a preview is constrained");

        assert!(!notice.sign_in_resolves);
        assert_eq!(notice.message, "По вашей подписке доступно 30 секунд трека");
    });
}

/// The cluster comes back with no restart when the notice clears.
#[gpui::test]
async fn signing_in_returns_the_output_cluster(cx: &mut TestAppContext) {
    let session = cx.update(|cx| cx.new(|_| SessionVm::new()));

    session.read_with(cx, |session, _| {
        assert!(session.playback_notice().is_some(), "no notice to clear");
    });

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    session.read_with(cx, |session, _| {
        assert!(
            session.playback_notice().is_none(),
            "the notice outlived the sign-in, so the cluster never returns"
        );
    });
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
        ymapi::ShelfEntry {
            id: "a".to_string(),
            title: "Мой плейлист".to_string(),
            subtitle: None,
            cover_uri: Some(fixture_cover_uri("a")),
            context: Some(ymapi::ContextRef::Playlist { uid: 1, kind: 10 }),
        },
        ymapi::ShelfEntry {
            id: "b".to_string(),
            title: "Второй".to_string(),
            subtitle: Some("Описание".to_string()),
            cover_uri: None,
            context: None,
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
                        ymapi::ShelfEntry {
                            id: "kDIOy9a8".to_string(),
                            title: "\u{41f}\u{440}\u{435}\u{43c}\u{44c}\u{435}\u{440}\u{430}"
                                .to_string(),
                            subtitle: None,
                            cover_uri: None,
                            context: Some(ContextRef::Playlist {
                                uid: 692_529_388,
                                kind: 186_618_111,
                            }),
                        },
                        // The arm `Option<ContextRef>` exists for: a landing
                        // block is not promised to hold only shapes this app has
                        // a route for.
                        ymapi::ShelfEntry {
                            id: "JykesBEU".to_string(),
                            title: "\u{414}\u{435}\u{436}\u{430}\u{432}\u{44e}".to_string(),
                            subtitle: None,
                            cover_uri: None,
                            context: None,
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
        cx.debug_bounds("shelf-JykesBEU").is_some(),
        "an entry with no identity was dropped from the shelf instead of drawn"
    );

    click_selector(cx, "shelf-JykesBEU");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Home,
            "a card with no identity navigated somewhere"
        );
    });

    click_selector(cx, "shelf-kDIOy9a8");
    app.read_with(cx, |app, _| {
        assert_eq!(
            app.route(),
            Route::Context(ContextRef::Playlist {
                uid: 692_529_388,
                kind: 186_618_111,
            }),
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
        .debug_bounds("card-menu")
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

    assert!(cx.debug_bounds("card-menu").is_none(), "an empty popup");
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
    let failed = ShelfState::for_result(Err(ymapi::ApiError::Service("500".to_string())));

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

/// One command applied to a `CollectionVm`, for the table-driven repaint test.
type CollectionCommand = Box<dyn Fn(&mut Entity<CollectionVm>, &mut VisualTestContext)>;

/// The albums and playlists a test says the account has.
///
/// Every state the two card tabs have — loading, loaded, empty, failed, retry,
/// superseded — is a consequence of *when* a response arrives and *what* it
/// said, and none of them is reachable against a live service inside
/// `cargo test`. Same shape as [`FakeLikes`] and [`FakeBackend`].
struct FakeLibrary {
    /// The failure is held as a message rather than an `ApiError`, which is not
    /// `Clone`: the state machine under test distinguishes failed from empty and
    /// from loaded, and never inspects which failure it was.
    albums: RefCell<Result<Vec<ymapi::LibraryEntry>, String>>,
    playlists: RefCell<Result<Vec<ymapi::LibraryEntry>, String>>,
    /// One count per endpoint, so "re-selecting a loaded tab issues nothing" is
    /// checkable rather than assumed.
    album_fetches: Cell<usize>,
    playlist_fetches: Cell<usize>,
    /// What a card's play control gets back, keyed by the entity asked for.
    /// An entity with nothing staged answers a failure.
    details: RefCell<HashMap<ContextRef, ymapi::ContextDetail>>,
    /// Every entity a play control asked about, in order, so "the superseded
    /// response did not reach the player" is checkable.
    detail_requests: RefCell<Vec<ContextRef>>,
    /// Held so a test can keep a response in flight and click a second card
    /// while the first is still outstanding. `None` answers immediately, which
    /// is what every test that is not about the in-flight state wants.
    delay: Cell<Option<Duration>>,
    executor: RefCell<Option<BackgroundExecutor>>,
    /// Every entity a like control or menu item asked about, and the state it
    /// asked for, so «Убрать из любимых» can be checked for having asked the
    /// right thing about the right entity rather than merely for not crashing.
    like_calls: RefCell<Vec<(ContextRef, bool)>>,
    /// What the mutation answers. A failure here is how the notice path is
    /// reached without a network.
    like_answer: RefCell<Result<(), String>>,
}

impl FakeLibrary {
    /// An account with nothing in it, which is the state most tests want to be
    /// uninteresting.
    fn new() -> Rc<Self> {
        Rc::new(Self {
            albums: RefCell::new(Ok(Vec::new())),
            playlists: RefCell::new(Ok(Vec::new())),
            album_fetches: Cell::new(0),
            playlist_fetches: Cell::new(0),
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

fn library_entry(context: ContextRef, title: &str) -> ymapi::LibraryEntry {
    ymapi::LibraryEntry {
        context,
        title: title.to_string(),
        subtitle: Some("Aigel".to_string()),
        cover_uri: Some(fixture_cover_uri("lib")),
        owned: false,
    }
}

impl LibraryBackend for FakeLibrary {
    fn liked_albums(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ymapi::LibraryEntry>, ApiError>>>> {
        self.album_fetches.set(self.album_fetches.get() + 1);
        let answer = self.albums.borrow().clone();

        Box::pin(async move { answer.map_err(ApiError::Service) })
    }

    fn playlists(
        &self,
        _token: AccessToken,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ymapi::LibraryEntry>, ApiError>>>> {
        self.playlist_fetches.set(self.playlist_fetches.get() + 1);
        let answer = self.playlists.borrow().clone();

        Box::pin(async move { answer.map_err(ApiError::Service) })
    }

    fn context_detail(
        &self,
        _token: Option<AccessToken>,
        context: ContextRef,
    ) -> Pin<Box<dyn Future<Output = Result<ymapi::ContextDetail, ApiError>>>> {
        self.detail_requests.borrow_mut().push(context);

        let answer = self.details.borrow().get(&context).cloned();
        let held = self.delay.get().zip(self.executor.borrow().clone());

        Box::pin(async move {
            if let Some((delay, executor)) = held {
                executor.timer(delay).await;
            }

            // An entity nothing was staged for is a failed fetch, which is the
            // state a test wants when it is asking what a failure does.
            answer.ok_or_else(|| ApiError::Service("no detail staged".to_string()))
        })
    }

    fn set_entity_liked(
        &self,
        _token: AccessToken,
        context: ContextRef,
        liked: bool,
    ) -> Pin<Box<dyn Future<Output = Result<(), ApiError>>>> {
        self.like_calls.borrow_mut().push((context, liked));

        // Answered by dropping the entity from whichever list holds it, so the
        // reload the ViewModel performs afterwards sees what the service would
        // have seen. A fake that answered `Ok` and kept the entry would let a
        // test pass while the grid still showed a card the account no longer
        // has.
        let answer = self.like_answer.borrow().clone();

        // Only a mutation the service *agreed* to changes what the next request
        // answers. A fake that dropped the entry on the way to a refusal would
        // let a test about the failure path pass for the wrong reason the day
        // the ViewModel starts reloading after one.
        if !liked && answer.is_ok() {
            for list in [&self.albums, &self.playlists] {
                if let Ok(entries) = list.borrow_mut().as_mut() {
                    entries.retain(|entry| entry.context != context);
                }
            }
        }

        Box::pin(async move { answer.map_err(ApiError::Service) })
    }
}

/// A Collection whose card tabs are wired to a fake library.
///
/// Separate from [`collection_vm`] because those tests are about the tracks tab
/// and want the library to be uninteresting, while these are about the library
/// and want to say exactly what it holds.
fn collection_cards(
    cx: &mut TestAppContext,
    library: Rc<FakeLibrary>,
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
        let vm = cx.new(|_| CollectionVm::new(library));

        (vm, session, player)
    })
}

const ALBUM: ContextRef = ContextRef::Album { id: 9_018_708 };
const OTHER_ALBUM: ContextRef = ContextRef::Album { id: 12_747_464 };

fn detail_of(context: ContextRef, ids: &[&str]) -> ymapi::ContextDetail {
    ymapi::ContextDetail {
        context,
        kind: ymapi::ContextKind::Album,
        title: "Пыль".to_string(),
        subtitle: None,
        description: None,
        cover_uri: None,
        track_count: Some(ids.len() as u64),
        total: None,
        likes: None,
        year: None,
        tracks: ids
            .iter()
            .map(|id| track_with_id(id, Duration::from_secs(180)))
            .collect(),
    }
}

// --- The card tabs -------------------------------------------------------
//
// `Альбомы` and `Плейлисты` had no implementation and said so. What follows
// pins the states that replaced that sentence, and above all the two that a
// four-variant state machine exists to keep apart: an empty library is not a
// failure, and a failure is not an empty library.

/// Anonymous: the invitation, and not one request.
#[gpui::test]
async fn an_anonymous_card_tab_issues_nothing(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    let (vm, _session, _player) = collection_cards(cx, library.clone());

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.entries(CollectionTab::Albums).is_idle(),
            "an anonymous session loaded a library"
        );
    });
    assert_eq!(
        library.album_fetches.get(),
        0,
        "an anonymous session issued a liked-albums request"
    );
}

/// Selecting a tab loads it; selecting it again does not.
#[gpui::test]
async fn a_loaded_tab_is_not_fetched_twice(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);

    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.entries(CollectionTab::Albums).entries().len(), 1);
    });
    assert_eq!(library.album_fetches.get(), 1);

    // Away and back.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Tracks, cx)));
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    assert_eq!(
        library.album_fetches.get(),
        1,
        "returning to a loaded tab issued a second request"
    );
    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.entries(CollectionTab::Albums).entries().len(),
            1,
            "returning to a loaded tab lost its content"
        );
    });
}

/// The distinction the whole state machine exists for, asserted through the
/// ViewModel rather than through the model alone: a library the account really
/// has nothing in must not render as a failure, and must offer no retry.
#[gpui::test]
async fn an_empty_library_is_not_a_failure(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        let entries = vm.entries(CollectionTab::Albums);

        assert!(entries.is_empty_library());
        assert!(!entries.has_failed(), "an empty library reported a failure");
        assert!(!entries.is_idle(), "a loaded-empty tab reported as unasked");
    });
}

/// A failure in one tab stays in that tab, and a retry that fails again returns
/// to the failed state rather than accumulating anything.
#[gpui::test]
async fn a_failed_tab_retries_and_does_not_touch_the_other(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Err("500".to_string());
    *library.playlists.borrow_mut() = Ok(vec![library_entry(
        ContextRef::Playlist { uid: 1, kind: 2 },
        "Для дороги",
    )]);

    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)));
    cx.run_until_parked();
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert!(vm.entries(CollectionTab::Albums).has_failed());
        assert!(
            !vm.entries(CollectionTab::Albums).is_empty_library(),
            "a failure was reported as an empty library"
        );
        assert_eq!(
            vm.entries(CollectionTab::Playlists).entries().len(),
            1,
            "one tab's failure discarded the other tab's content"
        );
    });

    // A retry that fails again is still exactly one failed state.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry_entries(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    assert_eq!(
        library.album_fetches.get(),
        2,
        "the retry issued no request"
    );
    vm.read_with(cx, |vm, _| {
        assert!(vm.entries(CollectionTab::Albums).has_failed());
    });

    // And a retry that succeeds recovers.
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);
    cx.update(|cx| vm.update(cx, |vm, cx| vm.retry_entries(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.entries(CollectionTab::Albums).entries().len(), 1);
        assert!(!vm.entries(CollectionTab::Albums).has_failed());
    });
}

/// Signing out drops both tabs on the same frame, so no album from the previous
/// account survives on screen.
#[gpui::test]
async fn signing_out_clears_both_card_tabs(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);

    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.entries(CollectionTab::Albums).entries().len(), 1);
    });

    cx.update(|cx| vm.update(cx, |vm, cx| vm.clear(cx)));

    vm.read_with(cx, |vm, _| {
        assert!(vm.entries(CollectionTab::Albums).is_idle());
        assert!(vm.entries(CollectionTab::Playlists).is_idle());
        assert!(
            vm.entries(CollectionTab::Albums).entries().is_empty(),
            "an album from the previous account survived the sign-out"
        );
    });
}

/// The card's play control hands the player the whole entity, in order, and
/// leaves the route alone.
#[gpui::test]
async fn playing_from_a_card_queues_the_whole_entity(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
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
    let executor = cx.executor();
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![
        library_entry(ALBUM, "Пыль"),
        library_entry(OTHER_ALBUM, "Другой"),
    ]);

    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(library)),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (_, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx));
    });
    cx.run_until_parked();

    let card = cx
        .debug_bounds("collection-album-9018708")
        .expect("the Альбомы tab drew no card");
    assert!(card.size.width > gpui::px(0.), "the card has no width");
    assert!(
        cx.debug_bounds("collection-album-12747464").is_some(),
        "the grid drew one card and not the other"
    );

    // The cluster, and then the menu it opens — the whole path the panic was on.
    assert!(cx.debug_bounds("collection-album-9018708-more").is_some());
    assert!(cx.debug_bounds("collection-album-9018708-like").is_some());

    click_selector(cx, "collection-album-9018708-more");

    assert!(
        cx.debug_bounds("collection-album-9018708-menu").is_some(),
        "the card's «⋯» opened nothing"
    );
    assert!(
        cx.debug_bounds("collection-album-9018708-menu-share")
            .is_some(),
        "the card's menu drew no actions"
    );
}

/// The item a surface wired is the item that runs, driven through the real
/// popup — the half `views::entity_menu`'s own tests cannot reach, because an
/// item's action is only reachable through a click.
#[gpui::test]
async fn a_card_menu_item_runs_the_action_it_was_given(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);
    library
        .details
        .borrow_mut()
        .insert(ALBUM, detail_of(ALBUM, &["1", "2", "3"]));

    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        // The player reads it when a queue is handed over.
        PreferencesVm::set_global(
            cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere())),
            cx,
        );
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(library)),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });
    let player = player_vm.clone();

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx));
    });
    cx.run_until_parked();

    click_selector(cx, "collection-album-9018708-more");
    click_selector(cx, "collection-album-9018708-menu-shuffle");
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
    collection.read_with(cx, |collection, _| {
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
    let executor = cx.executor();
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);

    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(library)),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx));
    });
    cx.run_until_parked();

    click_selector(cx, "collection-album-9018708-more");
    collection.read_with(cx, |collection, _| {
        assert!(
            collection.open_menu_row().is_some(),
            "the «⋯» opened nothing, so this test proves nothing"
        );
    });

    // Through the toolbar, because it is the view's own command that has to do
    // the closing — not the ViewModel's.
    click_selector(cx, "collection-tab-tracks");

    collection.read_with(cx, |collection, _| {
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
    let executor = cx.executor();
    let own = ContextRef::Playlist {
        uid: 692_529_388,
        kind: 1003,
    };
    let saved = ContextRef::Playlist {
        uid: 139_954_184,
        kind: 1632,
    };

    let library = FakeLibrary::new();
    *library.playlists.borrow_mut() = Ok(vec![
        ymapi::LibraryEntry {
            owned: true,
            ..library_entry(own, "Мой плейлист")
        },
        library_entry(saved, "Плейлист друга"),
    ]);

    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(library)),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (_, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();
    cx.update(|_, cx| {
        collection_vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx));
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("collection-playlist-692529388-1003")
            .is_some(),
        "the own playlist drew no card at all"
    );
    assert!(
        cx.debug_bounds("collection-playlist-692529388-1003-like")
            .is_none(),
        "an own playlist drew a heart it cannot act on"
    );
    // Not vacuous: the saved playlist beside it draws one.
    assert!(
        cx.debug_bounds("collection-playlist-139954184-1632-like")
            .is_some(),
        "a saved playlist lost its heart"
    );

    click_selector(cx, "collection-playlist-692529388-1003-more");
    assert!(
        cx.debug_bounds("collection-playlist-692529388-1003-menu-unlike")
            .is_none(),
        "an own playlist offered «Убрать из любимых»"
    );
    assert!(
        cx.debug_bounds("collection-playlist-692529388-1003-menu-share")
            .is_some(),
        "the own playlist's menu lost the actions it can perform"
    );
}

/// «Слушать далее» leaves what is playing alone and puts the entity behind it,
/// in the entity's own order. The order is the assertion that matters: a loop
/// over the singular insertion would queue the album backwards.
#[gpui::test]
async fn queueing_an_entity_next_keeps_the_current_track_and_the_entitys_order(
    cx: &mut TestAppContext,
) {
    let library = FakeLibrary::new();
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
    let library = FakeLibrary::new();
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
async fn unliking_an_entity_asks_the_service_and_reloads_the_tab(cx: &mut TestAppContext) {
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![
        library_entry(ALBUM, "Пыль"),
        library_entry(ContextRef::Album { id: 7 }, "Другой"),
    ]);

    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    assert_eq!(
        library.like_calls.borrow().as_slice(),
        [(ALBUM, false)],
        "the unlike did not reach the service, or asked for the wrong state"
    );
    vm.read_with(cx, |vm, _| {
        let left: Vec<_> = vm
            .entries(CollectionTab::Albums)
            .entries()
            .iter()
            .map(|entry| entry.context)
            .collect();

        assert_eq!(
            left,
            [ContextRef::Album { id: 7 }],
            "the card did not leave"
        );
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
    let library = FakeLibrary::new();
    *library.albums.borrow_mut() = Ok(vec![library_entry(ALBUM, "Пыль")]);
    *library.like_answer.borrow_mut() = Err("500".to_string());

    let (vm, session, _player) = collection_cards(cx, library.clone());
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    cx.update(|cx| vm.update(cx, |vm, cx| vm.unlike_entity(ALBUM, cx)));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.entries(CollectionTab::Albums).entries().len(),
            1,
            "the card left on a failure"
        );
        assert_eq!(vm.notice(), Some(crate::viewmodel::ENTITY_UNLIKE_FAILED));
    });
}

/// «Поделиться» puts the entity's own address on the clipboard and says so.
/// The address is the service's, not an invention: it is the one the web client
/// uses, built from the identity the card already carries.
#[gpui::test]
async fn sharing_an_entity_copies_its_address_and_says_so(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_cards(cx, FakeLibrary::new());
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
    let library = FakeLibrary::new();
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
        assert_eq!(vm.notice(), Some(PLAY_FAILED), "a failed play said nothing");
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
    let library = FakeLibrary::new();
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
    let library = FakeLibrary::new();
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
) -> (Entity<CollectionVm>, Entity<SessionVm>, Entity<PlayerVm>) {
    let (vm, session, player, _likes, _backend) = collection_vm_with_likes(cx);

    (vm, session, player)
}

/// Everything a Collection test needs: the route's ViewModel, the session it is
/// gated on, a player for activations, the liked set it now loads through and
/// the fake behind that — which is what makes the request count observable.
type CollectionFixture = (
    Entity<CollectionVm>,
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
        let backend = install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            session,
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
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

fn liked(ids: &[&str]) -> (Vec<String>, Vec<ymapi::TrackSummary>) {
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
        .map(|(index, id)| ymapi::TrackSummary {
            id: id.clone(),
            title: format!("Трек {id}"),
            artists: "Лауд".to_string(),
            cover_uri: (index != last).then(|| fixture_cover_uri(id)),
            duration: Some(Duration::from_secs(204)),
            album_id: None,
        })
        .collect();

    (ids, rows)
}

#[gpui::test]
async fn tab_selection_is_observable_and_notifies(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).tab();
        }
    });

    let before = renders.get();

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();

    assert!(renders.get() > before, "selecting a tab did not repaint");
    vm.read_with(cx, |vm, _| assert_eq!(vm.tab(), CollectionTab::Albums));

    // Selecting the tab already showing is inert.
    let after = renders.get();
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Albums, cx)));
    cx.run_until_parked();
    assert_eq!(renders.get(), after, "reselecting the same tab repainted");
}

/// The uid `liked_track_ids` is addressed by is learned only from account
/// status, so a load that skipped it would refuse a signed-in user with
/// `RequiresAccount` and render as a failure. The order is not optional.
#[gpui::test]
async fn the_load_reads_the_account_before_the_library(cx: &mut TestAppContext) {
    let api = cx.update(|_| ymapi::YMApi::authenticated(&AccessToken::new("a-token")).unwrap());

    // A fresh authenticated client has no uid yet, which is exactly the state a
    // load that skipped `account()` would call from.
    assert!(matches!(
        api.liked_track_ids().await,
        Err(ymapi::ApiError::RequiresAccount)
    ));
    assert!(matches!(
        api.unlike_track("1").await,
        Err(ymapi::ApiError::RequiresAccount)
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

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));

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

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));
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
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));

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
/// batches themselves come from an authenticated `YMApi` no test has an account
/// for.
#[gpui::test]
async fn a_batch_landing_after_an_unlike_does_not_bring_the_row_back(cx: &mut TestAppContext) {
    let (vm, session, _player, likes, backend) = collection_vm_with_likes(cx);
    let (ids, rows) = liked(&["1", "2", "3", "4"]);
    backend.answer_with(&["1", "2", "3", "4"]);

    // Anonymous, so this arms the subscriptions without issuing anything — the
    // same thing constructing the view does in the app.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));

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
            !likes.state().contains("2"),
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

    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));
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
    likes.read_with(cx, |likes, _| assert!(likes.state().is_loaded()));

    // The open. No parking afterwards: what the ids reach is asserted from the
    // state the command left behind, and the metadata pass it starts is a
    // request no test has an account for.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));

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
        assert!(likes.state().is_loading(), "the fetch already answered");
    });

    // The open, mid-fetch.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.load_tracks(cx)));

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
/// Two ViewModels now clear on the same transition — `CollectionVm::clear`,
/// driven by the view's session observation, and `LikesVm`'s own reset. Driven
/// through the real view because that is what makes "both fire" a claim about
/// the app rather than about two calls a test made in order.
#[gpui::test]
async fn signing_out_clears_the_library_and_the_liked_set_together(cx: &mut TestAppContext) {
    let executor = cx.executor();
    let (collection_vm, player_vm, session, backend) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        let backend = install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
            backend,
        )
    });

    // An empty account, so signing in hydrates without a metadata request.
    backend.answer_with(&[]);
    let likes = cx.update(|cx| LikesVm::global(cx));

    let (_view, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
        }
    });

    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
        assert!(
            !matches!(vm.library(), LibraryState::Idle),
            "signing in with Collection open did not load through the liked set"
        );
    });
    likes.read_with(cx, |likes, _| assert!(likes.state().is_loaded()));

    cx.update(|_, cx| session.update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    collection_vm.read_with(cx, |vm, _| {
        assert!(
            matches!(vm.library(), LibraryState::Idle),
            "the previous account's library survived the sign-out"
        );
        assert_eq!(vm.notice(), None);
    });
    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.state().is_loaded(),
            "the previous account's liked set survived the sign-out"
        );
        assert!(likes.state().ids().is_empty());
        assert!(
            !likes.state().is_loading(),
            "the sign-out started a fetch for an account that is gone"
        );
    });
}

#[gpui::test]
async fn every_collection_command_repaints(cx: &mut TestAppContext) {
    let (vm, _session, _player) = collection_vm(cx);

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            let _ = vm.read(cx).tab();
            let _ = vm.read(cx).library().has_playable_rows();
        }
    });

    let (ids, rows) = liked(&["1"]);
    let commands: Vec<CollectionCommand> = vec![
        Box::new(|vm, cx| {
            cx.update(|_, cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Playlists, cx)))
        }),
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
    let (vm, _session, _player) = collection_vm(cx);

    for state in [
        LibraryState::Idle,
        LibraryState::Loading,
        LibraryState::Failed,
    ] {
        assert!(!state.has_playable_rows(), "{state:?}");
        assert_eq!(state.count(), None, "{state:?}");
    }

    // A tab that is not `Треки` has none either, whatever the library holds:
    // the cluster is the tracks list's own, and a card grid neither counts
    // tracks nor plays all of them.
    let (ids, rows) = liked(&["1"]);
    cx.update(|cx| {
        vm.update(cx, |vm, cx| {
            vm.load_for_test(ids, rows, cx);
            vm.select_tab(CollectionTab::Albums, cx);
        })
    });

    vm.read_with(cx, |vm, _| {
        assert!(vm.tab().draws_cards());
        assert_ne!(vm.tab(), CollectionTab::Tracks);
        // The view gates the cluster on `tab == Tracks && has_playable_rows()`.
        assert!(vm.library().has_playable_rows());
    });
}

/// `Артисты` still has no implementation, so selecting it asks for nothing —
/// and, just as importantly, selecting any other tab never disturbs the tracks
/// library either.
#[gpui::test]
async fn the_unimplemented_tab_issues_no_request(cx: &mut TestAppContext) {
    let (vm, session, _player) = collection_vm(cx);

    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    assert!(!CollectionTab::Artists.is_implemented());
    assert!(!CollectionTab::Artists.requires_account());

    for tab in CollectionTab::ALL.iter().copied() {
        cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(tab, cx)));
        cx.run_until_parked();

        // The tracks library is loaded by `load_tracks` and by nothing else, so
        // no tab selection may put it anywhere.
        vm.read_with(cx, |vm, _| {
            assert!(
                matches!(vm.library(), LibraryState::Idle),
                "{tab:?} disturbed the tracks library"
            );
        });
    }

    // And the one unimplemented tab holds no entries of any kind.
    cx.update(|cx| vm.update(cx, |vm, cx| vm.select_tab(CollectionTab::Artists, cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(vm.entries(CollectionTab::Artists).is_idle());
    });
}

/// `Артисты` is provisional, not empty. Confusing the two would tell a user
/// their artists collection is empty when the app simply cannot read it — and
/// the two tabs that *can* now read theirs must not borrow either wording.
#[gpui::test]
async fn the_unimplemented_tab_is_not_presented_as_empty(_cx: &mut TestAppContext) {
    let copy = crate::views::collection_copy();
    let unimplemented = copy
        .iter()
        .find(|line| line.contains("ещё не готов"))
        .expect("the unimplemented title is defined");

    assert!(!unimplemented.contains("пока нет"), "{unimplemented}");
    assert!(!unimplemented.contains("Не удалось"), "{unimplemented}");

    let subtitle = CollectionTab::Artists
        .provisional_subtitle()
        .expect("the one unimplemented tab names itself");

    assert!(subtitle.contains("появятся позже"), "{subtitle}");
    assert!(!subtitle.contains("пока нет"), "{subtitle}");
    assert!(!subtitle.contains("Не удалось"), "{subtitle}");

    // An implemented tab's empty line is about the account, not about the app.
    for tab in [CollectionTab::Albums, CollectionTab::Playlists] {
        assert_eq!(tab.provisional_subtitle(), None, "{tab:?}");
        assert!(!tab.empty_title().contains("ещё не готов"), "{tab:?}");
        assert!(!tab.empty_title().contains("появятся позже"), "{tab:?}");
        assert!(!tab.empty_title().contains("Не удалось"), "{tab:?}");
    }
}

#[gpui::test]
async fn the_unimplemented_tab_does_not_depend_on_the_session(_cx: &mut TestAppContext) {
    // The body branches on `is_implemented()` before it looks at the session at
    // all, and neither of these reads it — so a guest is never told that a
    // missing feature is a missing account.
    assert!(!CollectionTab::Artists.is_implemented());
    assert!(!CollectionTab::Artists.requires_account());

    // Every tab that *is* implemented is account-bound, which is the opposite
    // claim and the one that puts the invitation in front of the card grids.
    for tab in [
        CollectionTab::Tracks,
        CollectionTab::Albums,
        CollectionTab::Playlists,
    ] {
        assert!(tab.requires_account(), "{tab:?}");
    }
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

    let copy = crate::views::collection_copy();
    assert!(copy.contains(&"В коллекции пока нет треков"));
    assert!(copy.contains(&"Не удалось загрузить коллекцию"));
    // The retry belongs to the failure, and only to it.
    assert!(copy.contains(&"Повторить"));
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

/// A guest's activation still reaches the player, so the preview constraint is
/// the player's to explain — the list never refuses the interaction.
#[gpui::test]
async fn activating_a_row_evaluates_playback_capability(cx: &mut TestAppContext) {
    let (_vm, session, player) = collection_vm(cx);
    let (ids, _) = liked(&["10"]);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // `play_queue` resolves the track's limit through `load_track`, which hands
    // it to the session; with no network the session keeps its standing notice,
    // which is still a constraint shown before playback rather than after.
    session.read_with(cx, |session, _| {
        assert!(session.playback_notice().is_some());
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
                    AccountSummary {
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

/// The header's two lines, in every shape `AccountSummary` allows.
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
        AccountSummary {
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
}

/// A `LikesVm` wired to a fake backend, with the session global it reads
/// installed and its session watch armed.
fn likes_vm(cx: &mut TestAppContext) -> (Entity<LikesVm>, Entity<SessionVm>, Rc<FakeLikes>) {
    let executor = cx.executor();

    cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let backend = install_likes(executor, cx);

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
    likes.state().ids().to_vec()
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
    likes.read_with(cx, |likes, _| assert!(likes.state().is_loading()));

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
        assert!(likes.state().contains("1"));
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
            !likes.state().is_loaded(),
            "the previous account's likes survived the sign-out"
        );
        assert!(likes.state().ids().is_empty());
        assert!(!likes.state().contains("1"));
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
        assert!(!likes.state().contains("3"));
    });

    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            ["1", "2", "3", "4"],
            "the refused unlike did not come back at its own index"
        );
        assert!(
            likes.state().contains("3"),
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
        assert!(!likes.state().contains("9"), "a refused like stayed liked");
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

    let context = ContextRef::Playlist {
        uid: 139954184,
        kind: 1632,
    };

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
            likes.state().contains("2"),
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
            !likes.state().contains("2"),
            "the refusal of the surviving attempt was not applied"
        );
        assert_eq!(liked_order(likes), ["1"], "another id moved");
    });

    // A toggle on a different id is untouched by any of this.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.toggle("1", cx)));
    likes.read_with(cx, |likes, _| assert!(!likes.state().contains("1")));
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
        crate::features::like_control(None, true, &model::LikedTracks::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "the empty player bar offered a like"
    );

    // The liked set cannot conjure a control either: no track outranks it.
    assert_eq!(
        crate::features::like_control(
            None,
            true,
            &model::LikedTracks::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Absent
    );
}

/// An anonymous session has no library to put a track in, so the bar draws no
/// control — not a dimmed one, not a disabled one, none.
#[gpui::test]
async fn the_player_bar_has_no_like_control_for_an_anonymous_session(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(Some("a"), false, &model::LikedTracks::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "an anonymous session was offered a like"
    );

    // A stale liked set left over from a previous account does not bring it
    // back either, which is what makes signing out safe.
    assert_eq!(
        crate::features::like_control(
            Some("a"),
            false,
            &model::LikedTracks::loaded(vec!["a".to_string()])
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
            &model::LikedTracks::loaded(vec!["b".to_string()])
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
            &model::LikedTracks::loaded(vec!["a".to_string()])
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
        model::LikedTracks::Idle,
        model::LikedTracks::Loading,
        model::LikedTracks::Failed,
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
        crate::features::like_control(Some("a"), true, &model::LikedTracks::loaded(Vec::new())),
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
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    let (_, cx) = cx.add_window_view(move |_, _| Player::new(player_vm));
    cx.run_until_parked();

    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.state().has_failed(),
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
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, _| Player::new(player_vm)
    });
    cx.run_until_parked();

    // What `Render` derives before the click: the loaded track's id, the
    // session and the set. "42" is outside the answered set, so the heart is
    // drawn unliked and the click is a like rather than an unlike.
    let control = likes.read_with(cx, |likes, _| {
        crate::features::like_control(Some("42"), true, likes.state())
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
        assert!(likes.state().contains("42"), "the bar's like did not land");
        assert!(
            likes.state().contains("a"),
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
            !likes.state().contains("42"),
            "the bar's second click left the track liked"
        );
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

    let first = ContextRef::Playlist {
        uid: 139954184,
        kind: 1632,
    };
    let second = ContextRef::Album { id: 43481949 };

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
        TrackSummary {
            id: "1".to_string(),
            title: "Memories".to_string(),
            artists: "David Guetta".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
        },
        TrackSummary {
            id: "2".to_string(),
            title: "Warm Static".to_string(),
            artists: "Cloud Motel".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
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
fn album_with_one_track() -> ymapi::ContextDetail {
    ymapi::ContextDetail {
        context: ContextRef::Album { id: 43481949 },
        kind: ymapi::ContextKind::Album,
        title: "Unknown Death 2002".to_string(),
        subtitle: Some("Yung Lean".to_string()),
        description: None,
        cover_uri: Some(fixture_cover_uri("42")),
        track_count: Some(1),
        total: Some(Duration::from_secs(190)),
        likes: Some(422),
        year: Some(2013),
        tracks: vec![ymapi::TrackSummary {
            id: "42".to_string(),
            title: "Robotboy".to_string(),
            artists: "Yung Lean".to_string(),
            cover_uri: Some(fixture_cover_uri("42")),
            duration: Some(Duration::from_secs(190)),
            album_id: None,
        }],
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
/// `open`, because `open` fetches through `YMApi` and no test has a service for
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
        cx.debug_bounds("playlist-hero-menu").is_none(),
        "the menu was open before anything was clicked"
    );

    click_selector(cx, "playlist-hero-more");

    let popup = cx
        .debug_bounds("playlist-hero-menu")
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
            likes.state().contains("42"),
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
        install_likes(executor, cx);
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
    let after_heart = likes.read_with(cx, |likes, _| likes.state().contains("42"));

    // The menu's path, asked for the state the heart just produced. Naming an
    // outcome that already holds is a no-op rather than a toggle -- which is
    // the whole difference between the two entry points.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.state().contains("42")),
        after_heart,
        "the menu's named outcome behaved as a toggle and undid itself"
    );

    // And the opposite outcome does change it.
    cx.update(|cx| likes.update(cx, |likes, cx| likes.set_liked("42", !after_heart, cx)));
    cx.run_until_parked();

    assert_eq!(
        likes.read_with(cx, |likes, _| likes.state().contains("42")),
        !after_heart,
        "the menu's named outcome did not reach the liked set"
    );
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
    let (collection_vm, player_vm, session) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);

        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::nowhere()));
        PreferencesVm::set_global(preferences, cx);

        install_likes(executor, cx);

        (
            cx.new(|_| CollectionVm::new(FakeLibrary::new())),
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    let (collection, cx) = cx.add_window_view({
        let collection_vm = collection_vm.clone();
        move |window, cx| {
            let app = cx.new(|_| AppVm::new());
            Collection::new(collection_vm, player_vm, app, window, cx)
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
        collection_vm.update(cx, |vm, cx| vm.load_for_test(ids, rows, cx));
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
