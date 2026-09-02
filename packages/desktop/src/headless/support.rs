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
    AppContext as _, BackgroundExecutor, Context, Entity, IntoElement, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div,
};
use std::time::Duration;
use ymapi::{
    AccessToken, AccountSummary, Activation, ApiError, PlaybackLimit, StreamQuality, StreamSource,
    TrackSummary,
};

use crate::model::{Account, PreferencesStore};
use crate::viewmodel::{GenresBackend, PlayerBackend, PlayerVm, PreferencesVm, SessionVm};

/// What a [`Probe`] reads during `render`.
pub(super) type ProbeRead = Box<dyn Fn(&mut Context<Probe>)>;

/// Counts how often it renders, and reads whatever `read` tells it to.
///
/// The counter is the measurement: GPUI gives no other way to observe that a
/// repaint happened.
pub(super) struct Probe {
    pub(super) renders: Rc<Cell<usize>>,
    pub(super) read: ProbeRead,
}

impl Probe {
    pub(super) fn new(read: impl Fn(&mut Context<Probe>) + 'static) -> (Self, Rc<Cell<usize>>) {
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
pub(super) fn silent_engine() -> Arc<dyn AudioEngine> {
    Arc::new(FakeEngine::new())
}

/// A backend that answers from what a test put in it, and records what was
/// asked.
///
/// The same seam `SearchBackend` provides for search: queue advance, the preview
/// bound and every fault path are consequences of what a response said, and none
/// of them is reachable against a live service inside `cargo test`.
#[derive(Default)]
pub(super) struct FakeBackend {
    /// Keyed by track id. A missing id is a resolution failure, which is how the
    /// fault paths are reached.
    pub(super) answers: RefCell<HashMap<String, Activation>>,
    /// Every id asked about, in order.
    pub(super) asked: RefCell<Vec<String>>,
    /// The quality asked for, in order.
    pub(super) qualities: RefCell<Vec<StreamQuality>>,
    /// What `tracks` answers with.
    pub(super) metadata: RefCell<Vec<TrackSummary>>,
    /// The id list of every `tracks` call, in order. The queue panel pages its
    /// fetch, so what it asked for is the thing under test.
    pub(super) metadata_requests: RefCell<Vec<Vec<String>>>,
}

impl FakeBackend {
    pub(super) fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// Make `id` resolvable, with the given limit and a stream.
    pub(super) fn offer(&self, id: &str, limit: PlaybackLimit) {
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

    /// Make `id` resolvable like [`Self::offer`], but with no known duration —
    /// the shape a track the service did not time has.
    pub(super) fn offer_untimed(&self, id: &str, limit: PlaybackLimit) {
        let mut track = track_with_id(id, Duration::ZERO);
        track.duration = None;
        self.answers.borrow_mut().insert(
            id.to_string(),
            Activation {
                track,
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
    pub(super) fn offer_without_stream(&self, id: &str, limit: PlaybackLimit) {
        self.answers.borrow_mut().insert(
            id.to_string(),
            Activation {
                track: track_with_id(id, Duration::from_secs(200)),
                limit,
                stream: None,
            },
        );
    }

    pub(super) fn asked(&self) -> Vec<String> {
        self.asked.borrow().clone()
    }

    pub(super) fn qualities(&self) -> Vec<StreamQuality> {
        self.qualities.borrow().clone()
    }

    /// The ids of every `tracks` call, in order. Which ids the panel asked for
    /// is what a shuffled queue's panel has to be judged on.
    pub(super) fn metadata_requests(&self) -> Vec<Vec<String>> {
        self.metadata_requests.borrow().clone()
    }

    /// How many ids each `tracks` call carried.
    pub(super) fn metadata_request_sizes(&self) -> Vec<usize> {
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

/// The genre catalogue seam, answering from what a test put in it and counting
/// what was asked.
///
/// The count is the point: "at most one request per process" is a claim about
/// how many times the network was reached across an open, a leave, a reopen and
/// a reload, and nothing else can observe that.
pub(super) struct FakeGenres {
    /// `id -> title`, in the order they are answered.
    pub(super) titles: RefCell<Vec<(String, String)>>,
    /// `true` answers every request with a failure instead.
    pub(super) fails: Cell<bool>,
    /// How many requests were issued. The number the "at most once per process"
    /// test is about, and the only thing that can observe it.
    pub(super) asked: Cell<usize>,
    /// How long the answer waits on the test clock, as `FakeLikes::delay` does
    /// and for the same reason: it is what makes "the catalogue landed *after*
    /// the first batch" a real ordering rather than a task that never started.
    pub(super) delay: Cell<Option<Duration>>,
    pub(super) executor: BackgroundExecutor,
}

impl FakeGenres {
    pub(super) fn new(executor: &BackgroundExecutor) -> Rc<Self> {
        Rc::new(Self {
            titles: RefCell::new(Vec::new()),
            fails: Cell::new(false),
            asked: Cell::new(0),
            delay: Cell::new(None),
            executor: executor.clone(),
        })
    }

    /// The catalogue the design's row is drawn from.
    pub(super) fn designed(executor: &BackgroundExecutor) -> Rc<Self> {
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

    pub(super) fn offer(&self, titles: &[(&str, &str)]) {
        *self.titles.borrow_mut() = titles
            .iter()
            .map(|(id, title)| ((*id).to_string(), (*title).to_string()))
            .collect();
    }

    pub(super) fn fail(&self) {
        self.fails.set(true);
    }

    pub(super) fn answer_after(&self, delay: Duration) {
        self.delay.set(Some(delay));
    }

    pub(super) fn asked(&self) -> usize {
        self.asked.get()
    }
}

impl GenresBackend for FakeGenres {
    fn genres(
        &self,
        _token: Option<AccessToken>,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ymapi::GenreTitle>, ApiError>>>> {
        self.asked.set(self.asked.get() + 1);

        let fails = self.fails.get();
        let answered: Vec<ymapi::GenreTitle> = self
            .titles
            .borrow()
            .iter()
            .map(|(id, title)| ymapi::GenreTitle {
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
                return Err(ApiError::Service("no catalogue".to_string()));
            }

            Ok(answered)
        })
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
pub(super) fn fixture_cover_uri(id: &str) -> String {
    format!("avatars.yandex.net/get-music-content/fixture/{id}/100x100")
}

pub(super) fn track_with_id(id: &str, duration: Duration) -> TrackSummary {
    TrackSummary {
        id: id.to_string(),
        title: format!("Трек {id}"),
        artists: "Исполнитель".to_string(),
        cover_uri: Some(fixture_cover_uri(id)),
        duration: Some(duration),
        album_id: None,
        genre: None,
    }
}

/// A player wired to a fake engine and a fake backend, with both globals the
/// activation path reads installed.
///
/// Returns all three so a test can drive the player and then assert what reached
/// the audio layer.
pub(super) fn wired_player(
    cx: &mut TestAppContext,
) -> (Entity<PlayerVm>, Arc<FakeEngine>, Rc<FakeBackend>) {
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

pub(super) fn account() -> Account {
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
pub(super) fn probe_window(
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
pub(super) fn move_pointer(cx: &mut VisualTestContext, at: gpui::Point<gpui::Pixels>) {
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.run_until_parked();
}

pub(super) fn click_selector(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} painted no bounds to click"));

    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    cx.run_until_parked();
}
