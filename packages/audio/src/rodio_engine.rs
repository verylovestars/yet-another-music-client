use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rodio::source::Source;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::net;
use crate::port::{AudioEngine, AudioEvent, AudioFault, EndReason, PlayRequest};

/// How often a crossfade writes the two volumes.
///
/// `Player::set_volume` is a shared cell the audio thread reads through
/// `periodic_access` every few milliseconds, so a step this size is heard as a
/// continuous ramp and costs nothing on the audio thread itself.
const FADE_STEP: Duration = Duration::from_millis(20);

/// The output device and the two queues attached to it.
///
/// Two `Player`s on one mixer rather than one: a crossfade needs two sources
/// sounding at once with independent gain, and a `Player` is exactly one queue
/// with one volume. Outside a fade only the active one holds anything.
///
/// The three are one value because the order matters: dropping
/// `MixerDeviceSink` closes the device, and a `Player` outliving its device is
/// a `Player` whose samples go nowhere. `cpal::Stream` is `Send` but not
/// `Sync`, which is why this lives behind a mutex rather than being shared
/// directly.
struct Output {
    _sink: MixerDeviceSink,
    players: [Arc<Player>; 2],
    /// Index of the player holding the current track.
    active: usize,
}

impl Output {
    fn active(&self) -> Arc<Player> {
        self.players[self.active].clone()
    }

    fn inactive(&self) -> Arc<Player> {
        self.players[1 - self.active].clone()
    }
}

/// Real audio: `rodio` over `cpal`, reading an HTTP stream that is still
/// downloading.
///
/// The device is opened on the first [`AudioEngine::play`] and then kept for the
/// process. Opening it in the constructor would make a machine with no working
/// output device fail to start the application, which is a worse outcome than
/// failing to play a track.
pub struct RodioEngine {
    output: Mutex<Option<Output>>,
    events: Arc<Mutex<VecDeque<AudioEvent>>>,
    /// Incremented by every `play` and every `stop`.
    ///
    /// A loader thread carries the generation it started with and drops its work
    /// silently if the value has moved on. This is what stops a slow stream from
    /// starting after the user has already chosen something else, and what stops
    /// the end of an abandoned track from being reported as an end of the
    /// current one.
    generation: Arc<AtomicU64>,
    /// True from `play` until the decoder is appended.
    ///
    /// While it is true the position reads zero, so the bar never shows the
    /// previous track's position beside the next track's title.
    loading: Arc<AtomicBool>,
    /// The level the caller asked for. `rodio`'s own default is 1.0, and the
    /// application's is not. Shared with a ramp in flight, which re-reads it on
    /// every step so a volume drag during a fade lands.
    volume: Arc<Mutex<f32>>,
    /// The target of a seek the audio thread has not confirmed yet.
    seeking: Arc<Mutex<Option<Duration>>>,
    /// Incremented by every `play`, `pause` and `stop`.
    ///
    /// A ramp carries the value it started with and stops writing volumes the
    /// moment it moves: whoever bumped it owns both players' levels from then
    /// on.
    fade: Arc<AtomicU64>,
    /// True while a ramp is writing volumes. `set_volume` then only stores the
    /// level, because the ramp will apply it on its next step.
    fading: Arc<AtomicBool>,
}

impl Default for RodioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RodioEngine {
    pub fn new() -> Self {
        Self {
            output: Mutex::new(None),
            events: Arc::new(Mutex::new(VecDeque::new())),
            generation: Arc::new(AtomicU64::new(0)),
            loading: Arc::new(AtomicBool::new(false)),
            volume: Arc::new(Mutex::new(1.)),
            seeking: Arc::new(Mutex::new(None)),
            fade: Arc::new(AtomicU64::new(0)),
            fading: Arc::new(AtomicBool::new(false)),
        }
    }

    fn level(&self) -> f32 {
        *self.volume.lock().expect("the volume lock is held")
    }

    /// End any ramp in flight. The caller owns both players' levels after this.
    fn end_fade(&self) {
        self.fade.fetch_add(1, Ordering::SeqCst);
        self.fading.store(false, Ordering::SeqCst);
    }

    /// The player the next source goes into, and the one it fades over, if any.
    ///
    /// Opens the device if this is the first call. A cut empties both players
    /// and loads into the active one. A crossfade empties the inactive one —
    /// the previous fade's outgoing, at most — swaps the roles, starts the new
    /// active player silent and hands back the old one to fade out. A crossfade
    /// over nothing (the active player is empty, or still loading) is a cut.
    fn take_for(&self, crossfade: bool) -> Result<(Arc<Player>, Option<Arc<Player>>), AudioFault> {
        let mut output = self.output.lock().expect("the audio output lock is held");

        let output = match output.as_mut() {
            Some(output) => output,
            None => {
                let mut sink =
                    DeviceSinkBuilder::open_default_sink().map_err(|_| AudioFault::Output)?;
                // The default logs a line to stderr from `Drop`, which for a
                // desktop app is noise at exit and nothing else.
                sink.log_on_drop(false);

                let players = [
                    Arc::new(Player::connect_new(sink.mixer())),
                    Arc::new(Player::connect_new(sink.mixer())),
                ];
                output.insert(Output {
                    _sink: sink,
                    players,
                    active: 0,
                })
            }
        };

        self.end_fade();
        let level = self.level();

        let outgoing = output.active();
        let can_fade = crossfade && outgoing.len() > 0 && !self.loading.load(Ordering::SeqCst);

        if can_fade {
            let stale = output.inactive();
            Self::discard(&stale);
            stale.pause();

            output.active = 1 - output.active;
            let incoming = output.active();
            incoming.set_volume(0.);
            incoming.play();
            // A fade cut short left this one part-way up; it is the outgoing
            // now and starts its way down from the full level.
            outgoing.set_volume(level);
            outgoing.play();

            Ok((incoming, Some(outgoing)))
        } else {
            for player in &output.players {
                // Discards the previous track. A skip also resets the reported
                // position, which is what makes a new track start the bar at
                // zero.
                Self::discard(player);
            }
            output.inactive().pause();

            let player = output.active();
            player.set_volume(level);
            player.play();

            Ok((player, None))
        }
    }

    /// Drop every queued source without waiting for the audio thread.
    ///
    /// Not `Player::clear`: that one calls `sleep_until_end` and blocks the
    /// caller until the audio thread has consumed the skip, which it does from
    /// inside the source's `periodic_access`. A source that is blocked in a
    /// `Read` on a stream still downloading never gets there, so `clear` from a
    /// command froze the UI for as long as the network took to answer. `skip_one`
    /// only raises the skip count; the audio thread honours it at its next pull,
    /// and the loader thread waiting in `sleep_until_end` is released then.
    fn discard(player: &Player) {
        for _ in 0..player.len() {
            player.skip_one();
        }
    }

    /// Walk both volumes across `fade`: the incoming up from silence, the
    /// outgoing down to it.
    ///
    /// The level is re-read on every step so a volume change during the fade
    /// lands. Returns early, without touching either player again, if the fade
    /// generation moved — the caller that moved it owns the levels now.
    fn ramp(
        fade: Duration,
        incoming: &Player,
        outgoing: &Player,
        volume: &Mutex<f32>,
        fades: &AtomicU64,
        generation: u64,
    ) {
        let start = Instant::now();

        loop {
            if fades.load(Ordering::SeqCst) != generation {
                return;
            }

            let t = (start.elapsed().as_secs_f32() / fade.as_secs_f32()).min(1.);
            let level = *volume.lock().expect("the volume lock is held");
            incoming.set_volume(level * t);
            outgoing.set_volume(level * (1. - t));

            if t >= 1. {
                return;
            }

            std::thread::sleep(FADE_STEP);
        }
    }

    fn push(events: &Mutex<VecDeque<AudioEvent>>, event: AudioEvent) {
        events
            .lock()
            .expect("the audio event lock is held")
            .push_back(event);
    }
}

impl AudioEngine for RodioEngine {
    fn play(&self, request: PlayRequest) -> Result<(), AudioFault> {
        // Before anything else, so a device failure is reported synchronously
        // and the caller can render it without waiting for a poll.
        let (player, outgoing) = self.take_for(request.crossfade.is_some())?;
        let crossfade = request.crossfade.zip(outgoing);

        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let fade_generation = self.fade.load(Ordering::SeqCst);
        self.loading.store(true, Ordering::SeqCst);
        *self.seeking.lock().expect("the seek lock is held") = None;

        let events = self.events.clone();
        let generations = self.generation.clone();
        let loading = self.loading.clone();
        let volume = self.volume.clone();
        let fades = self.fade.clone();
        let fading = self.fading.clone();

        // A thread rather than a task: opening the stream blocks on a network
        // round trip, and building the decoder probes the container. Neither
        // belongs on a caller's thread, and neither is cancellable once begun —
        // which is why the generation check exists instead.
        std::thread::Builder::new()
            .name("audio-load".to_string())
            .spawn(move || {
                let current = || generations.load(Ordering::SeqCst) == generation;

                // A failed incoming stream must not leave the outgoing playing
                // under a fault that says nothing started.
                let fail = |fault: AudioFault| {
                    if !current() {
                        return;
                    }
                    if let Some((_, outgoing)) = &crossfade {
                        Self::discard(outgoing);
                        outgoing.pause();
                    }
                    loading.store(false, Ordering::SeqCst);
                    Self::push(&events, AudioEvent::Fault(fault));
                };

                let reader = match net::open(&request.url) {
                    Ok(reader) => reader,
                    Err(fault) => return fail(fault),
                };

                if !current() {
                    // Abandoned while the stream was opening. Dropping the
                    // reader cancels the download.
                    return;
                }

                // Without a byte length the Symphonia decoder reports
                // `RandomAccessNotSupported` for any backward seek and cannot
                // compute an MP3's duration, so the response's own value is
                // preferred and the reader's is the fallback.
                let byte_len = request.byte_len.or_else(|| reader.content_length());

                let mut builder = Decoder::builder().with_data(reader).with_seekable(true);
                if let Some(byte_len) = byte_len {
                    builder = builder.with_byte_len(byte_len);
                }
                if let Some(hint) = request.mime_hint.as_deref() {
                    builder = builder.with_hint(hint);
                }

                let decoder = match builder.build() {
                    Ok(decoder) => decoder,
                    Err(_) => return fail(AudioFault::Decode),
                };

                if !current() {
                    return;
                }

                // The bound is applied to the source, so it holds even if
                // nothing ever reads the position again.
                match request.end_bound {
                    Some(bound) => player.append(decoder.take_duration(bound)),
                    None => player.append(decoder),
                }
                loading.store(false, Ordering::SeqCst);

                // The fade starts here and not in `play`, because this is the
                // first moment the incoming source exists to fade in.
                if let Some((fade, outgoing)) = &crossfade
                    && fades.load(Ordering::SeqCst) == fade_generation
                {
                    fading.store(true, Ordering::SeqCst);
                    Self::ramp(*fade, &player, outgoing, &volume, &fades, fade_generation);

                    if fades.load(Ordering::SeqCst) == fade_generation {
                        Self::discard(outgoing);
                        outgoing.pause();
                        player.set_volume(*volume.lock().expect("the volume lock is held"));
                        fading.store(false, Ordering::SeqCst);
                    }
                }

                // Re-armed by every `append`, so this waits for *this* source.
                // A skip from `play` or `stop` ends the source early and fires
                // the same signal; the generation check discards it then.
                player.sleep_until_end();

                if !current() {
                    return;
                }

                let reason = match request.end_bound {
                    Some(_) => EndReason::Bound,
                    None => EndReason::FileEnd,
                };
                Self::push(&events, AudioEvent::EndOfTrack { reason });
            })
            .map_err(|_| AudioFault::Stream)?;

        Ok(())
    }

    fn pause(&self) {
        self.end_fade();

        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            // A fade cut short: the outgoing goes now rather than at the end
            // of a ramp nobody is running, and the incoming resumes at the
            // level the user set, not part-way up.
            let outgoing = output.inactive();
            Self::discard(&outgoing);
            outgoing.pause();

            let player = output.active();
            player.set_volume(self.level());
            player.pause();
        }
    }

    fn resume(&self) {
        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            output.active().play();
        }
    }

    fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.loading.store(false, Ordering::SeqCst);
        *self.seeking.lock().expect("the seek lock is held") = None;
        self.end_fade();

        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            for player in &output.players {
                Self::discard(player);
                player.pause();
            }
        }
    }

    fn seek(&self, position: Duration) -> Result<(), AudioFault> {
        let player = {
            let output = self.output.lock().expect("the audio output lock is held");
            let Some(output) = output.as_ref() else {
                // Nothing loaded: there is no position to move, and that is
                // not a failure of the seek.
                return Ok(());
            };
            output.active()
        };

        // `Player::try_seek` waits for the audio thread to report back, and on
        // a stream still downloading the decoder cannot answer until the bytes
        // at the target have arrived. That wait belongs off the caller's
        // thread; a failure comes back as an event, like the loader's do.
        let generation = self.generation.load(Ordering::SeqCst);
        let generations = self.generation.clone();
        let events = self.events.clone();
        let seeking = self.seeking.clone();

        *seeking.lock().expect("the seek lock is held") = Some(position);

        std::thread::Builder::new()
            .name("audio-seek".to_string())
            .spawn(move || {
                let result = player.try_seek(position);

                let mut pending = seeking.lock().expect("the seek lock is held");
                if *pending == Some(position) {
                    *pending = None;
                }
                drop(pending);

                if result.is_err() && generations.load(Ordering::SeqCst) == generation {
                    Self::push(&events, AudioEvent::Fault(AudioFault::Seek));
                }
            })
            .map_err(|_| {
                // No thread, no seek: the bar must not keep showing a target
                // nothing is moving towards.
                *self.seeking.lock().expect("the seek lock is held") = None;
                AudioFault::Seek
            })?;

        Ok(())
    }

    fn set_volume(&self, level: f32) {
        let level = level.clamp(0., 1.);
        *self.volume.lock().expect("the volume lock is held") = level;

        // A ramp in flight re-reads the level on its next step and applies it
        // to both players scaled by where the fade is; writing the active
        // player here would jump the incoming to full for one step.
        if self.fading.load(Ordering::SeqCst) {
            return;
        }

        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            output.active().set_volume(level);
        }
    }

    fn position(&self) -> Duration {
        if self.loading.load(Ordering::SeqCst) {
            return Duration::ZERO;
        }

        if let Some(target) = *self.seeking.lock().expect("the seek lock is held") {
            // The decoder still reports where it was; the bar shows where it
            // was told to go, so a seek does not visibly snap back and forth.
            return target;
        }

        self.output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
            .map(|output| output.active().get_pos())
            .unwrap_or(Duration::ZERO)
    }

    fn poll_event(&self) -> Option<AudioEvent> {
        self.events
            .lock()
            .expect("the audio event lock is held")
            .pop_front()
    }
}
