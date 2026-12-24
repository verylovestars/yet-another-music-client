use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use audio::{AudioEngine, AudioEvent, EndReason, PlayRequest};
use gpui::{Context, EventEmitter, Task};
use ymapi::{AccessToken, Activation, ApiError, PlaybackLimit, StreamQuality, TrackSummary, YMApi};

use crate::model::{
    CROSSFADE, PlayState, PlaybackFault, Queue, RepeatMode, crossfade_due, seed_from_clock,
    shuffled,
};
use crate::viewmodel::{LikesVm, PreferencesVm, SessionVm};

/// The volume a fresh launch starts at, reproducing the design board's 64 % fill.
const DEFAULT_VOLUME: f32 = 0.64;

/// How often the decoder's position is read while audio is running.
///
/// The bar renders `m:ss`, so a quarter second is finer than the smallest thing
/// on screen can show and no second is ever skipped. Polling per frame would
/// repaint the window tree sixty times a second to move a label four times.
const TICK: Duration = Duration::from_millis(250);

/// How many upcoming titles one queue-panel fetch asks for.
///
/// The panel is a few rows tall; the queue is whatever started it, which after
/// a play-all over a liked library is well over a thousand ids. One page fills
/// the panel and a little beyond it, and scrolling buys the next.
pub(crate) const QUEUE_PAGE: usize = 50;

type ActivationFuture = Pin<Box<dyn Future<Output = Result<Activation, ApiError>>>>;
type TracksFuture = Pin<Box<dyn Future<Output = Result<Vec<TrackSummary>, ApiError>>>>;

/// What the player tells its listeners about the track it holds.
///
/// Emitted, not observed: a listener that only saw notifies would have to diff
/// the whole player on every quarter-second tick to learn that a track began or
/// ended. The wave is the reader — the rotor learns from exactly these moments.
#[derive(Debug, Clone, PartialEq)]
pub enum PlaybackEvent {
    /// Audio for `track_id` started.
    Started { track_id: String },
    /// The track that started is over. `finished` is true when it ran to its
    /// end (or crossfaded out at it) and false when the listener left it.
    Ended {
        track_id: String,
        played: Duration,
        finished: bool,
    },
}

impl EventEmitter<PlaybackEvent> for PlayerVm {}

/// Where the player's data comes from.
///
/// A seam, for the same reason `SearchBackend` is one: queue advance, the
/// preview bound and the fault paths are all consequences of what a response
/// said, and none of them is testable against a live service. Production is
/// [`LiveBackend`]; the headless suite supplies its own.
///
/// The token is a parameter rather than state because the session can change
/// under a long-lived player, and a client built once would keep using the token
/// the app started with.
pub trait PlayerBackend: 'static {
    /// Metadata, limit and stream for one track, in one pass.
    fn activation(
        &self,
        track_id: String,
        quality: StreamQuality,
        token: Option<AccessToken>,
    ) -> ActivationFuture;

    /// Metadata for the queued ids, for the queue panel.
    fn tracks(&self, ids: Vec<String>, token: Option<AccessToken>) -> TracksFuture;
}

/// The real service.
pub struct LiveBackend;

impl LiveBackend {
    /// A client for this call.
    ///
    /// An anonymous client is not a harmless default: a signed-in user's library
    /// holds tracks the service will not describe to a token-less caller, so
    /// building one unconditionally made activating them do nothing at all.
    fn client(token: Option<AccessToken>) -> Result<YMApi, ApiError> {
        match token {
            Some(token) => YMApi::authenticated(&token),
            None => YMApi::anonymous(),
        }
    }
}

impl PlayerBackend for LiveBackend {
    fn activation(
        &self,
        track_id: String,
        quality: StreamQuality,
        token: Option<AccessToken>,
    ) -> ActivationFuture {
        Box::pin(async move { Self::client(token)?.activation(&track_id, quality).await })
    }

    fn tracks(&self, ids: Vec<String>, token: Option<AccessToken>) -> TracksFuture {
        Box::pin(async move { Self::client(token)?.tracks(&ids).await })
    }
}

/// Transport state for the player bar, and the thing that makes sound.
///
/// Position is **read from the decoder**, never integrated from a clock: the two
/// would drift under an underrun, a device change or a resample, and a progress
/// bar that disagrees with the sound is the same lie this file used to refuse to
/// tell, only with audio attached.
///
/// The engine arrives by injection. Production gets the `rodio` one; the headless
/// suite gets a fake, because a test that needs an output device fails for
/// reasons unrelated to what it is testing.
pub struct PlayerVm {
    engine: Arc<dyn AudioEngine>,
    backend: Rc<dyn PlayerBackend>,
    play_state: PlayState,
    /// The track the transport is holding, straight from the API model.
    track: Option<TrackSummary>,
    /// What this session may do with that track, read from response fields.
    /// Bounds seeking *and* the audio; `None` until a response has said.
    limit: Option<PlaybackLimit>,
    position: Duration,
    volume: f32,
    repeat: RepeatMode,
    /// Whether the upcoming entries of every queue are randomised.
    ///
    /// A mode, not an action: it is read by the bar, applied by
    /// [`Self::adopt_queue`] to every queue the player takes on, and reversed
    /// exactly by [`Self::toggle_shuffle`]. Deliberately not persisted — a
    /// queue does not survive a restart for a remembered mode to apply to, and
    /// `repeat` does not persist either.
    shuffle: bool,
    /// A pinned seed for the permutation, or the clock when there is none.
    ///
    /// `None` in every production path — [`Self::set_shuffle_seed_for_test`] is
    /// the only writer and it is test-only. It exists because a shuffle
    /// asserted against `seed_from_clock` is a coin toss: "the order came back
    /// different" is true with probability `1 - 1/n!`, which is a test that
    /// fails for nobody's bug once a year. Pinning the seed makes those
    /// assertions facts.
    shuffle_seed: Option<u64>,
    /// What plays next: ids and an index, so a list activated before its
    /// metadata arrives still has a queue.
    queue: Queue,
    /// Metadata for the upcoming ids, fetched only when the panel is opened —
    /// an activation must not pay for a surface nobody has looked at.
    queue_tracks: Rc<[TrackSummary]>,
    /// How many upcoming ids the panel has asked the service about.
    ///
    /// Tracked separately from `queue_tracks.len()` because the service may
    /// answer for fewer ids than were requested, and a page that came back
    /// short must not be re-requested forever.
    queue_requested: usize,
    queue_visible: bool,
    /// The last failure, cleared by the next activation that works.
    fault: Option<PlaybackFault>,
    /// Whether the engine holds a playable source for `track`.
    ///
    /// True from a successful `apply` until something ends that source: a new
    /// activation, a stop, a fault, or the source running out. This is what
    /// lets a second click on the loaded track pause it instead of resolving
    /// the stream again and starting over.
    stream_loaded: bool,
    /// How the activation in flight enters the engine: `Some(fade)` overlaps
    /// the track that is playing, `None` cuts it.
    ///
    /// Stashed by [`Self::activate`] and taken by [`Self::apply`], because the
    /// stream is resolved between the two and the request is built only then.
    /// A click in between calls `activate` again with `None`, which is a cut —
    /// what a click means.
    transition: Option<Duration>,
    /// Whether the loaded stream has already handed over to the next entry.
    ///
    /// One fade per stream: the tick keeps polling while the incoming stream
    /// resolves, and without this it would ask for a second transition on the
    /// next quarter second.
    crossfade_started: bool,
    /// Held so the activation fetch is not cancelled by being dropped.
    /// Reassigning it cancels the previous one: latest wins.
    task: Option<Task<()>>,
    /// The position poll. Exists only while audio is running — dropping it *is*
    /// how pausing stops the tick, so there is no flag to forget to clear.
    tick: Option<Task<()>>,
    /// Metadata fetch for the queue panel.
    queue_task: Option<Task<()>>,
    /// Watches the session so signing out stops the sound.
    session_watch: Option<gpui::Subscription>,
    /// The track whose [`PlaybackEvent::Started`] went out and whose
    /// [`PlaybackEvent::Ended`] has not. One end per start, whichever path
    /// ends it first.
    started: Option<String>,
}

impl PlayerVm {
    pub fn new(engine: Arc<dyn AudioEngine>, backend: Rc<dyn PlayerBackend>) -> Self {
        // The engine's own default is unity gain; the application's is the
        // design board's 64 %, and it has to be in force before the first track
        // rather than after the first volume drag.
        engine.set_volume(DEFAULT_VOLUME);

        Self {
            engine,
            backend,
            play_state: PlayState::default(),
            track: None,
            limit: None,
            position: Duration::ZERO,
            volume: DEFAULT_VOLUME,
            repeat: RepeatMode::default(),
            shuffle: false,
            shuffle_seed: None,
            queue: Queue::default(),
            queue_tracks: Rc::from([]),
            queue_requested: 0,
            queue_visible: false,
            fault: None,
            stream_loaded: false,
            transition: None,
            crossfade_started: false,
            task: None,
            tick: None,
            queue_task: None,
            session_watch: None,
            started: None,
        }
    }

    pub fn play_state(&self) -> PlayState {
        self.play_state
    }

    pub fn track(&self) -> Option<&TrackSummary> {
        self.track.as_ref()
    }

    /// The elapsed position, in seconds of the track.
    ///
    /// Read by the tests, and by nothing the binary draws: the bar renders the
    /// *fraction* through [`PlayerVm::progress`] and the design disables the
    /// inline `m:ss` labels in every state. It stays a public read because the
    /// position is the state the whole progress row is about — the seek
    /// commands, the tick and the clamp are all assertions about this value —
    /// and `player-seek-hover` draws it directly.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn position(&self) -> Duration {
        self.position
    }

    /// The whole track's length, which is what the progress track's width and the
    /// total label represent — not the seekable window.
    pub fn duration(&self) -> Option<Duration> {
        self.track.as_ref().and_then(|track| track.duration)
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    /// The seed the next permutation runs on: the pinned one if a test set it,
    /// the clock otherwise. The one line of this feature the clock enters.
    fn shuffle_seed(&self) -> u64 {
        self.shuffle_seed.unwrap_or_else(seed_from_clock)
    }

    /// Test-only. Pins every permutation this player makes — the mode's, and
    /// the one-shot's — so an order can be asserted rather than sampled.
    #[cfg(test)]
    pub fn set_shuffle_seed_for_test(&mut self, seed: u64) {
        self.shuffle_seed = Some(seed);
    }

    /// The tracks queued after the current one, as far as their metadata is
    /// known.
    ///
    /// Shared, not copied. The bar reads this in `render`, and the queue is as
    /// long as whatever started it — a play-all over a large library makes it
    /// thousands of summaries. Returning a slice forced the caller to own one
    /// before the borrow on the context ended, which meant deep-copying every
    /// summary and all of its strings on every frame, whether or not the panel
    /// was even open. An `Rc` clone ends the borrow just as well and costs a
    /// refcount.
    pub fn queue(&self) -> Rc<[TrackSummary]> {
        Rc::clone(&self.queue_tracks)
    }

    /// The queue's ids, current one first — what is playing followed by what is
    /// coming.
    ///
    /// Test-only, and named so. The app draws `queue()`, which is metadata
    /// fetched in pages; the ids are what an insertion actually rearranged, and
    /// asserting on order is the only way to catch a queue that came out
    /// backwards.
    #[cfg(test)]
    pub fn queue_ids_for_test(&self) -> Vec<String> {
        self.queue
            .current_id()
            .into_iter()
            .map(str::to_string)
            .chain(self.queue.upcoming().iter().cloned())
            .collect()
    }

    /// How many ids are queued after the current one, known metadata or not.
    pub fn upcoming_count(&self) -> usize {
        self.queue.upcoming().len()
    }

    pub fn queue_visible(&self) -> bool {
        self.queue_visible
    }

    pub fn fault(&self) -> Option<PlaybackFault> {
        self.fault
    }

    /// How far along the whole track the position sits, in `0.0..=1.0`.
    pub fn progress(&self) -> f32 {
        match self.duration() {
            Some(total) if !total.is_zero() => {
                (self.position.as_secs_f32() / total.as_secs_f32()).clamp(0., 1.)
            }
            _ => 0.,
        }
    }

    /// The furthest position this session may seek to, or `None` when the track
    /// cannot be played at all.
    fn seekable_to(&self) -> Option<Duration> {
        let total = self.duration().unwrap_or(Duration::ZERO);

        match self.limit {
            Some(PlaybackLimit::Unavailable) => None,
            Some(PlaybackLimit::Preview { duration }) => Some(duration.min(total)),
            // `Full`, and "nothing has said yet": the whole track.
            Some(PlaybackLimit::Full) | None => Some(total),
        }
    }

    /// Whether `track_id` is the track the engine is already holding.
    ///
    /// Activating it again would resolve the stream a second time and restart
    /// from zero, which turns every repeated click into a round trip and a
    /// jump back to the beginning. The loaded track is toggled instead.
    fn holds(&self, track_id: &str) -> bool {
        self.stream_loaded
            && self
                .track
                .as_ref()
                .is_some_and(|track| track.id == track_id)
    }

    /// The tier to ask the service for.
    ///
    /// The stored preference alone is not enough: it survives a sign-out, so a
    /// session with no entitlement would otherwise ask for a tier it cannot
    /// have. Entitlement and preference both have to say yes.
    fn quality(cx: &Context<Self>) -> StreamQuality {
        let entitled = SessionVm::global(cx).read(cx).has_plus();
        let preferred = PreferencesVm::global(cx)
            .read(cx)
            .preferences()
            .high_quality;

        if entitled && preferred {
            StreamQuality::High
        } else {
            StreamQuality::Standard
        }
    }

    // --- Commands ---------------------------------------------------------

    /// Command: watch the session, so signing out stops the sound.
    ///
    /// Called once from the app's construction site, after the session global is
    /// installed. Only the authenticated → anonymous *transition* stops
    /// playback: an anonymous session is a perfectly good listener of previews,
    /// so reacting to the state rather than the transition would make a guest
    /// unable to play anything at all.
    pub fn watch_session(&mut self, cx: &mut Context<Self>) {
        let session = SessionVm::global(cx);
        let mut was_authenticated = session.read(cx).is_authenticated();

        self.session_watch = Some(cx.observe(&session, move |this, session, cx| {
            let is_authenticated = session.read(cx).is_authenticated();

            if was_authenticated && !is_authenticated {
                this.stop_playback(cx);
            }

            was_authenticated = is_authenticated;
        }));
    }

    /// Command: flip play/pause.
    ///
    /// A no-op with no track loaded: there is nothing to start, and flipping the
    /// glyph would claim otherwise.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.track.is_none() {
            return;
        }

        match self.play_state {
            PlayState::Playing => {
                self.engine.pause();
                self.play_state = PlayState::Paused;
                // Dropping the tick stops it. The position stays where the
                // decoder left it.
                self.tick = None;
            }
            PlayState::Paused => {
                self.engine.resume();
                self.play_state = PlayState::Playing;
                self.start_tick(cx);
            }
        }

        cx.notify();
    }

    /// Command: play one track, replacing the queue with just that track.
    ///
    /// What a surface calls when it hands over a single track and has no list to
    /// go with it — a search result, a Home row. When it finishes, playback
    /// stops rather than choosing something the user never selected.
    pub fn load_track(&mut self, track_id: &str, cx: &mut Context<Self>) {
        self.queue = Queue::single(track_id.to_string());
        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;

        if self.holds(track_id) {
            self.toggle_play(cx);
            return;
        }

        self.activate(track_id, None, cx);
    }

    /// Command: play a track whose metadata the caller already has.
    ///
    /// The metadata goes up immediately and the stream is resolved behind it, so
    /// activating a search result names the track on the next frame instead of a
    /// round trip later. The id is still re-resolved: the caller's summary says
    /// nothing about what this session may play or where the audio is.
    pub fn play_track(&mut self, track: TrackSummary, cx: &mut Context<Self>) {
        let id = track.id.clone();

        if !self.holds(&id) {
            self.track = Some(track);
            self.limit = None;
        }

        self.load_track(&id, cx);
    }

    /// Command: put a track in the bar without playing it.
    ///
    /// For a surface holding content that has no stream behind it — Home's
    /// designed "Недавно прослушанное" rows, which are placeholder copy and not
    /// catalogue tracks. It shows what was activated and leaves the transport
    /// paused, because claiming to play a track that does not exist is exactly
    /// the lie this change was written to remove. No request is issued and no
    /// fault is raised: nothing failed.
    pub fn show_track(&mut self, track: TrackSummary, cx: &mut Context<Self>) {
        self.end_started(false, cx);
        self.engine.stop();
        self.track = Some(track);
        self.limit = None;
        self.position = Duration::ZERO;
        self.play_state = PlayState::Paused;
        self.fault = None;
        self.stream_loaded = false;
        self.tick = None;
        self.task = None;
        cx.notify();
    }

    /// Command: take an ordered queue of track ids and start one of them.
    ///
    /// A no-op for an empty queue or an out-of-range index rather than a panic:
    /// the caller is a list that may have changed under it.
    pub fn play_queue(&mut self, ids: Rc<[String]>, start: usize, cx: &mut Context<Self>) {
        let Some(queue) = Queue::new(ids, start) else {
            return;
        };

        let Some(id) = queue.current_id().map(str::to_string) else {
            return;
        };

        // Same track, clicked again from a list: the new queue is adopted so
        // what follows is what the user is looking at, but the sound is
        // toggled rather than fetched and restarted.
        if self.holds(&id) {
            self.adopt_queue(queue);
            self.toggle_play(cx);
            return;
        }

        self.start_queue(queue, cx);
    }

    /// Command: take an ordered list of track ids, put them in a random order
    /// and start the first of them.
    ///
    /// The Shuffle button beside `Слушать`. A fresh start every time, never a
    /// toggle: with `n` ids the held track lands first with probability `1/n`,
    /// so routing this through [`Self::play_queue`]'s `holds` branch would
    /// *pause* the music one press in `n` — a control that does something
    /// different at random. Re-resolving the held track costs one round trip
    /// and a restart from zero, which is exactly what "start over, at random"
    /// means.
    ///
    /// This command is not the shuffle *mode* ([`Self::toggle_shuffle`]) and is
    /// not affected by it: it always begins a fresh order and always starts
    /// playback. With the mode on, the fully permuted list it hands over is the
    /// only order that queue has ever had — [`Self::adopt_queue`] remembers
    /// *that* order, not the caller's — so turning the mode off afterwards
    /// leaves the order in place rather than producing a list order the queue
    /// was never given. There is no list order to restore.
    ///
    /// The permutation is the model's ([`crate::model::shuffled`]) and stays a
    /// pure, seedable function; the clock enters only here, at the call site.
    ///
    /// An empty list is a silent no-op for the same reason `play_queue`'s is:
    /// the caller is a list that may still be loading its ids, and starting
    /// nothing is correct.
    pub fn play_queue_shuffled(&mut self, ids: Rc<[String]>, cx: &mut Context<Self>) {
        let Some(queue) = Queue::new(shuffled(&ids, self.shuffle_seed()).into(), 0) else {
            return;
        };

        self.start_queue(queue, cx);
    }

    /// Adopt `queue` and drop the panel's metadata cache.
    ///
    /// The cache is a page of `upcoming()` for the order that was; a new queue
    /// makes every entry of it describe tracks that are no longer coming, so it
    /// is dropped rather than patched — the same reason [`Self::play_next`]
    /// gives for dropping it after an insertion.
    fn adopt_queue(&mut self, queue: Queue) {
        self.queue = queue;
        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;

        // The single funnel every queue passes through, which is why the mode
        // is applied here and at no second call site. The entry the caller
        // asked to start does not move — `shuffle_upcoming` keeps the prefix —
        // so `play_queue(ids, 4)` still plays the row the user clicked.
        if self.shuffle {
            self.queue.shuffle_upcoming(self.shuffle_seed());
        }
    }

    /// Adopt `queue` and start playing its current entry.
    ///
    /// The tail both queue commands share. `activate` notifies before it
    /// awaits, so the transport shows the new track immediately.
    fn start_queue(&mut self, queue: Queue, cx: &mut Context<Self>) {
        let Some(id) = queue.current_id().map(str::to_string) else {
            return;
        };

        self.adopt_queue(queue);
        self.activate(&id, None, cx);
    }

    /// Command: queue a track immediately after the one playing.
    ///
    /// The track menu's `Слушать далее`. What is playing keeps playing and the
    /// insertion lands in front of whatever was going to follow it, so this is
    /// the one queue command that starts nothing.
    ///
    /// An empty queue is the exception: nothing is playing, so there is no
    /// current entry for this one to be *next* after. It starts the track
    /// instead of quietly doing nothing, because a menu item that reports
    /// success and changes nothing is the defect this codebase keeps removing.
    ///
    /// The queue panel's metadata is dropped rather than patched. It is a cache
    /// of `upcoming()` fetched in pages, and inserting an id in the middle
    /// invalidates every entry after it; refetching is what `play_queue`
    /// already does for the same reason.
    pub fn play_next(&mut self, track: TrackSummary, cx: &mut Context<Self>) {
        if !self.queue.insert_next(track.id.clone()) {
            self.play_track(track, cx);
            return;
        }

        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;
        cx.notify();
    }

    /// Command: queue a whole list immediately after the one playing.
    ///
    /// The Liked hero's «Слушать далее», and an entity card's. The list arrives
    /// as ids rather than as summaries because a hero has ids — metadata is
    /// hydrated in pages and may not have landed for every track — and because
    /// the queue is ids anyway; a caller holding whole tracks maps them down.
    ///
    /// Not a loop over [`Self::play_next`]: each singular insertion lands
    /// directly after the current entry, so a loop would queue an album
    /// backwards. `Queue::insert_next_all` says the same from the other side.
    ///
    /// The same exception [`Self::play_next`] makes, for the same reason: with
    /// an empty queue there is no current entry for the list to be next after,
    /// so it *starts* the list instead of reporting a success that changed
    /// nothing.
    ///
    /// The queue panel's metadata is dropped rather than patched, exactly as
    /// [`Self::play_next`] drops it: it is a page cache of `upcoming()`, and an
    /// insertion makes every entry after it describe a track that is no longer
    /// coming.
    pub fn play_next_all(&mut self, ids: Rc<[String]>, cx: &mut Context<Self>) {
        if !self.queue.insert_next_all(ids.iter().cloned()) {
            self.play_queue(ids, 0, cx);
            return;
        }

        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;
        cx.notify();

        // Only refill if someone is looking, the way [`Self::go_to`] does:
        // `fetch_queue_metadata` is unreachable for a closed panel, so an open
        // one would sit on the emptied cache until it was scrolled.
        if self.queue_visible {
            self.load_queue_metadata(cx);
        }
    }

    /// Command: move to the next queue entry.
    ///
    /// Stops at the end unless repeat says to wrap. Stopping is not a failure
    /// and is not reported as one.
    pub fn next_track(&mut self, cx: &mut Context<Self>) {
        match self.queue.next_index(self.repeat) {
            Some(index) => self.go_to(index, None, cx),
            None => self.stop_playback(cx),
        }
    }

    /// Command: record a dislike for a track, or take one away.
    ///
    /// The one place that decides whether a dislike moves the music, so the
    /// transport's control and the track menu's `Не нравится` cannot disagree
    /// about it. `LikesVm` cannot make the decision — it has no queue — and a
    /// view making it would put a copy of the rule on every surface that offers
    /// the control.
    ///
    /// Disliking the track the player currently holds advances the transport,
    /// because a control that agrees the user does not want to hear this track
    /// and then keeps playing it contradicts itself. The advance goes through
    /// [`PlayerVm::next_track`], so repeat's wrap and the end-of-queue stop are
    /// decided in one place; reaching the end of a non-repeating queue stops
    /// playback, which is the right answer and is not a failure.
    ///
    /// Disliking any other id moves nothing, and removing a dislike moves
    /// nothing.
    ///
    /// The advance is keyed to what [`LikesVm::set_disliked`] actually *did*,
    /// not to what this call asked for. That command is a no-op against a set
    /// that never loaded and against an id already in the asked-for state, and
    /// skipping a track on the strength of a dislike that was never recorded
    /// would take the music away and leave nothing behind to show for it.
    ///
    /// It is also keyed to the **loaded** track rather than to the queue's
    /// cursor. `show_track` puts a track in the bar without moving the queue,
    /// so the two can name different ids; the track the user is looking at when
    /// they press the control is the one this command is about. The queue is
    /// then asked separately, because a queue standing somewhere else has
    /// nothing to advance past.
    ///
    /// `LikesVm` is a *different* entity, so it is updated through the inner
    /// closure context and never read back through the outer one in this same
    /// command.
    pub fn set_track_disliked(&mut self, track_id: &str, disliked: bool, cx: &mut Context<Self>) {
        let applied =
            LikesVm::global(cx).update(cx, |likes, cx| likes.set_disliked(track_id, disliked, cx));

        let is_loaded_track = self
            .track
            .as_ref()
            .is_some_and(|track| track.id == track_id);

        if applied && disliked && is_loaded_track && self.queue.current_id() == Some(track_id) {
            self.next_track(cx);
        }
    }

    /// Command: dislike the track if it is not disliked, un-dislike it if it is.
    ///
    /// The transport's control, which is one glyph with two states. The menu's
    /// named item goes through [`PlayerVm::set_track_disliked`] instead, because
    /// `Не нравится` is an outcome the user picked off a list rather than a
    /// toggle activated twice.
    pub fn toggle_track_disliked(&mut self, track_id: &str, cx: &mut Context<Self>) {
        let disliked = !LikesVm::global(cx).read(cx).disliked().contains(track_id);
        self.set_track_disliked(track_id, disliked, cx);
    }

    /// Command: move to the previous queue entry, or restart the current track
    /// when there is none.
    pub fn previous_track(&mut self, cx: &mut Context<Self>) {
        let index = self
            .queue
            .previous_index()
            .unwrap_or_else(|| self.queue.index());

        self.go_to(index, None, cx);
    }

    /// Command: move the position.
    ///
    /// Clamped to what the limit permits *before* the decoder is asked, so the
    /// decoder is never sent outside the permitted window. The bar's geometry
    /// still represents the whole track, so a click at 70 % of a four-minute
    /// track with a 30-second preview lands at 0:30 — rescaling the bar instead
    /// would make the total label state something false about the track.
    ///
    /// A refused seek leaves the rendered position where the decoder actually
    /// is, rather than showing a move that did not happen.
    pub fn seek_to(&mut self, position: Duration, cx: &mut Context<Self>) {
        let Some(furthest) = self.seekable_to() else {
            // Unavailable: nothing to seek within.
            return;
        };

        let clamped = position.min(furthest);

        match self.engine.seek(clamped) {
            Ok(()) => self.position = clamped,
            Err(_) => self.position = self.engine.position(),
        }

        cx.notify();
    }

    /// Command: set the volume, clamped to `0.0..=1.0`, and apply it to the
    /// output.
    pub fn set_volume(&mut self, level: f32, cx: &mut Context<Self>) {
        let clamped = level.clamp(0., 1.);
        if (self.volume - clamped).abs() < f32::EPSILON {
            return;
        }

        self.volume = clamped;
        self.engine.set_volume(clamped);
        cx.notify();
    }

    /// Command: advance the repeat mode.
    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat = self.repeat.next();
        cx.notify();
    }

    /// Command: turn the shuffle mode on or off.
    ///
    /// Turning it on reorders what is already queued rather than waiting for
    /// the next activation: a user who presses Shuffle mid-album expects the
    /// *next* track to be random, not the one after the next list they open.
    /// Turning it off puts back the order the live queue was adopted in.
    ///
    /// Nothing is resolved, activated, sought or stopped — the track that is
    /// playing keeps playing, from the position it had, because
    /// [`Queue::shuffle_upcoming`] leaves the current entry and its history
    /// where they are, and [`Queue::restore_order`] puts the queue back at
    /// whatever is playing then however far the index has moved. With an empty
    /// queue this is the flag and nothing else: no order to permute, no cache
    /// to drop, and no page of an empty `upcoming()` to fetch.
    ///
    /// The panel's page cache is dropped and refetched-if-open for the reason
    /// [`Self::play_next_all`] drops it: it is a page of `upcoming()` for an
    /// order that no longer exists.
    pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
        self.shuffle = !self.shuffle;

        if self.queue.is_empty() {
            cx.notify();
            return;
        }

        if self.shuffle {
            self.queue.shuffle_upcoming(self.shuffle_seed());
        } else {
            self.queue.restore_order();
        }

        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;
        cx.notify();

        if self.queue_visible {
            self.load_queue_metadata(cx);
        }
    }

    /// Command: show or hide the queue panel.
    ///
    /// Opening it is what pays for the upcoming tracks' metadata. Activation does
    /// not, because most activations are never followed by a look at the queue.
    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_visible = !self.queue_visible;
        cx.notify();

        if self.queue_visible {
            self.load_queue_metadata(cx);
        }
    }

    /// Command: ask for the next page of upcoming titles.
    ///
    /// Called when the panel is scrolled near the end of what it has. The panel
    /// is a few rows tall and the queue can be a whole library, so opening it
    /// buys one page and scrolling buys the rest.
    pub fn extend_queue(&mut self, cx: &mut Context<Self>) {
        if !self.queue_visible {
            return;
        }

        self.fetch_queue_metadata(self.queue_requested.saturating_add(QUEUE_PAGE), cx);
    }

    /// Command: add ids to the end of the queue without touching what plays.
    ///
    /// How an endless source — the wave — keeps going: the next batch lands
    /// behind the current one, so the transport walks into it as if it had
    /// always been there.
    pub fn append_to_queue(&mut self, ids: Rc<[String]>, cx: &mut Context<Self>) {
        if !self.queue.append(ids.iter().cloned()) {
            return;
        }

        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;
        cx.notify();

        if self.queue_visible {
            self.load_queue_metadata(cx);
        }
    }

    /// Command: hide the queue panel. Separate from the toggle so an outside
    /// click or Escape cannot accidentally reopen it.
    pub fn close_queue(&mut self, cx: &mut Context<Self>) {
        if !self.queue_visible {
            return;
        }

        self.queue_visible = false;
        cx.notify();
    }

    /// Command: stop the sound and hold what was playing.
    ///
    /// The track stays on screen: the user can still see what they had, and the
    /// transport shows its paused state rather than claiming to play.
    pub fn stop_playback(&mut self, cx: &mut Context<Self>) {
        self.end_started(false, cx);
        self.engine.stop();
        self.play_state = PlayState::Paused;
        self.stream_loaded = false;
        self.transition = None;
        self.tick = None;
        self.task = None;
        cx.notify();
    }

    /// Take metadata and a limit without touching the audio engine.
    ///
    /// Test-only. Every production path arrives through [`PlayerVm::activate`],
    /// which resolves a stream in the same pass — a setter that changed the
    /// visible track without changing what is playing would be a way to put the
    /// bar and the sound out of step.
    #[cfg(test)]
    pub(crate) fn set_track(
        &mut self,
        track: TrackSummary,
        limit: Option<PlaybackLimit>,
        cx: &mut Context<Self>,
    ) {
        self.track = Some(track);
        self.limit = limit;
        self.position = Duration::ZERO;
        self.play_state = PlayState::Playing;
        cx.notify();
    }

    // --- Internals --------------------------------------------------------

    /// Move the queue to `index` and start what is there.
    ///
    /// `transition` is how the entry enters the engine: `Some(fade)` over the
    /// track that is playing, `None` after cutting it.
    fn go_to(&mut self, index: usize, transition: Option<Duration>, cx: &mut Context<Self>) {
        let Some(id) = self.queue.go_to(index).map(str::to_string) else {
            return;
        };

        // Advancing changes what "upcoming" means, so the panel's rows and the
        // count of ids it has asked about both describe the previous position.
        // Dropping them re-pages from the new one; keeping them would show the
        // track that just started as still upcoming.
        self.queue_tracks = Rc::from([]);
        self.queue_requested = 0;

        self.activate(&id, transition, cx);

        // Only refill if someone is looking. `fetch_queue_metadata` is a no-op
        // for a closed panel because `extend_queue` guards on visibility, so the
        // refill is explicit here.
        if self.queue_visible {
            self.load_queue_metadata(cx);
        }
    }

    /// Resolve a track and start playing it.
    ///
    /// One request pass answers all three questions — metadata, limit, stream —
    /// so an activation costs what it cost before audio existed.
    fn activate(&mut self, track_id: &str, transition: Option<Duration>, cx: &mut Context<Self>) {
        let track_id = track_id.to_string();
        let token = SessionVm::global(cx).read(cx).account_token();
        let quality = Self::quality(cx);
        let backend = self.backend.clone();

        // Whatever was playing is being left. If it already ended on its own,
        // this is a no-op.
        self.end_started(false, cx);

        // Cleared here rather than on success: the bar must not keep showing a
        // failure from the track before this one while this one is loading.
        self.fault = None;
        self.stream_loaded = false;
        self.transition = transition;
        self.crossfade_started = false;
        self.position = Duration::ZERO;
        self.play_state = PlayState::Playing;
        cx.notify();

        self.task = Some(cx.spawn(async move |this, cx| {
            let resolved = backend.activation(track_id, quality, token).await;

            let Ok(activation) = resolved else {
                this.update(cx, |this, cx| this.fail(PlaybackFault::NotStarted, cx))
                    .ok();
                return;
            };

            this.update(cx, |this, cx| this.apply(activation, cx)).ok();
        }));
    }

    /// Take a resolved activation and start the audio.
    fn apply(&mut self, activation: Activation, cx: &mut Context<Self>) {
        let limit = activation.limit;

        self.track = Some(activation.track);
        self.limit = Some(limit);
        self.position = Duration::ZERO;

        // The session owns the notice, and one activation must not call the same
        // endpoint twice, so whichever command fetched the limit hands it over.
        SessionVm::global(cx).update(cx, |session, cx| session.record_playback_limit(limit, cx));

        if matches!(limit, PlaybackLimit::Unavailable) {
            // Nothing was requested and nothing will play. The existing notice
            // explains why; this is not a fault.
            self.play_state = PlayState::Paused;
            self.tick = None;
            cx.notify();
            return;
        }

        let Some(stream) = activation.stream else {
            self.fail(PlaybackFault::NotStarted, cx);
            return;
        };

        let mime_hint = stream.container_hint().map(str::to_string);
        let request = PlayRequest {
            url: stream.url,
            byte_len: stream.byte_len,
            mime_hint,
            // The bound is handed to the engine, which truncates the source, so
            // a preview stops the sound itself rather than relying on anything
            // watching the position.
            end_bound: limit.preview_duration(),
            crossfade: self.transition.take(),
        };

        match self.engine.play(request) {
            Ok(()) => {
                self.stream_loaded = true;
                self.play_state = PlayState::Playing;
                self.start_tick(cx);
                if let Some(track) = &self.track {
                    let track_id = track.id.clone();
                    self.started = Some(track_id.clone());
                    cx.emit(PlaybackEvent::Started { track_id });
                }
                cx.notify();
            }
            Err(fault) => self.fail(PlaybackFault::from_audio(fault), cx),
        }
    }

    /// Emit the end of the started track, once.
    fn end_started(&mut self, finished: bool, cx: &mut Context<Self>) {
        if let Some(track_id) = self.started.take() {
            cx.emit(PlaybackEvent::Ended {
                track_id,
                played: self.position,
                finished,
            });
        }
    }

    /// Record a failure and stop claiming to play.
    fn fail(&mut self, fault: PlaybackFault, cx: &mut Context<Self>) {
        self.fault = Some(fault);
        self.stream_loaded = false;
        self.play_state = PlayState::Paused;
        self.tick = None;
        cx.notify();
    }

    /// Start the position poll, replacing any existing one.
    ///
    /// Latest-wins by assignment: there is never a second tick, and pausing
    /// stops the only one by dropping the field.
    fn start_tick(&mut self, cx: &mut Context<Self>) {
        self.tick = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;

                let carry_on = this.update(cx, |this, cx| this.poll_engine(cx));

                match carry_on {
                    // The entity is gone: so is the reason to keep polling.
                    Err(_) => return,
                    Ok(false) => return,
                    Ok(true) => {}
                }
            }
        }));
    }

    /// Read the decoder's position and drain its events.
    ///
    /// Returns whether the tick should continue. Called only from the tick task,
    /// never from `render`: a redraw requested during the draw phase is
    /// discarded.
    fn poll_engine(&mut self, cx: &mut Context<Self>) -> bool {
        // Drained, not read one per tick: every event here ends the current
        // track, so anything behind the first is about a track that is already
        // over and must not be acted on a quarter second later. The first one
        // wins and the rest are discarded with it.
        let mut first = None;
        while let Some(event) = self.engine.poll_event() {
            first = first.or(Some(event));
        }

        match first {
            Some(AudioEvent::EndOfTrack {
                reason: EndReason::FileEnd,
            }) => {
                self.end_started(true, cx);
                self.next_track(cx);
                // Whatever happens next started its own tick or stopped
                // playback; this one is done either way.
                false
            }

            Some(AudioEvent::EndOfTrack {
                reason: EndReason::Bound,
            }) => {
                // A preview ran out. Expected, not a failure, and explicitly not
                // a reason to walk the queue: one activation by a guest must not
                // step through their whole library in 30-second slices.
                self.position = self.seekable_to().unwrap_or(self.position);
                self.play_state = PlayState::Paused;
                // The bounded source is consumed; the next click starts over.
                self.stream_loaded = false;
                cx.notify();
                false
            }

            Some(AudioEvent::Fault(fault)) => {
                self.fail(PlaybackFault::from_audio(fault), cx);
                false
            }

            None => {
                let position = self.engine.position();
                if position != self.position {
                    self.position = position;
                    cx.notify();
                }

                // The hand-over, when it is due. `go_to` starts a resolution
                // that ends in its own tick, so this one is done: polling on
                // would read the outgoing track's position under the incoming
                // track's title.
                if self.crossfade_is_due(cx)
                    && let Some(index) = self.queue.next_index(self.repeat)
                {
                    self.crossfade_started = true;
                    self.end_started(true, cx);
                    self.go_to(index, Some(CROSSFADE), cx);
                    return false;
                }

                true
            }
        }
    }

    /// Whether the loaded stream should hand over to the next entry now.
    ///
    /// Every guard is a reason a fade would be wrong rather than merely early:
    /// nothing loaded or nothing playing means there is nothing to fade from; a
    /// preview does not walk the queue, so it must not walk it early either; the
    /// preference is the user's; and one stream fades at most once.
    fn crossfade_is_due(&self, cx: &Context<Self>) -> bool {
        if self.crossfade_started
            || !self.stream_loaded
            || self.play_state != PlayState::Playing
            || !matches!(self.limit, Some(PlaybackLimit::Full))
        {
            return false;
        }

        if !PreferencesVm::global(cx).read(cx).preferences().crossfade {
            return false;
        }

        crossfade_due(self.position, self.duration())
    }

    /// Fetch the first page of upcoming titles.
    ///
    /// One batch request, in request order, dropping ids the service did not
    /// answer for — `YMApi::tracks` already guarantees both.
    fn load_queue_metadata(&mut self, cx: &mut Context<Self>) {
        self.fetch_queue_metadata(QUEUE_PAGE, cx);
    }

    /// Ask the service about the first `want` upcoming ids.
    ///
    /// Bounded rather than whole-queue: a play-all over a large library makes
    /// `upcoming` thousands of ids, and the panel can show a handful. Asking for
    /// all of them to fill a surface that clips at eight rows is a request
    /// nobody reads.
    fn fetch_queue_metadata(&mut self, want: usize, cx: &mut Context<Self>) {
        let total = self.queue.upcoming().len();
        let want = want.min(total);

        // Nothing queued, or this page is already asked for. `>=` rather than
        // `==` because a short answer must not re-request forever.
        if want == 0 || self.queue_requested >= want {
            return;
        }

        let upcoming: Vec<String> = self.queue.upcoming()[..want].to_vec();
        self.queue_requested = want;

        let token = SessionVm::global(cx).read(cx).account_token();
        let backend = self.backend.clone();

        self.queue_task = Some(cx.spawn(async move |this, cx| {
            let Ok(tracks) = backend.tracks(upcoming, token).await else {
                // The panel keeps saying the queue is loading rather than
                // reporting a failure the user cannot act on. The request count
                // is rolled back so scrolling can try the page again.
                this.update(cx, |this, _| this.queue_requested = this.queue_tracks.len())
                    .ok();
                return;
            };

            this.update(cx, |this, cx| {
                this.queue_tracks = tracks.into();
                cx.notify();
            })
            .ok();
        }));
    }
}

impl std::fmt::Debug for PlayerVm {
    /// Hand-written because `dyn AudioEngine` is not `Debug`, and requiring it
    /// would put a formatting concern in the audio port.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlayerVm")
            .field("play_state", &self.play_state)
            .field("track", &self.track.as_ref().map(|track| &track.id))
            .field("limit", &self.limit)
            .field("position", &self.position)
            .field("volume", &self.volume)
            .field("repeat", &self.repeat)
            .field("shuffle", &self.shuffle)
            .field("queue", &self.queue)
            .field("fault", &self.fault)
            .finish_non_exhaustive()
    }
}
