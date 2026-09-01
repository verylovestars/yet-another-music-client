use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rodio::source::Source;
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};

use crate::net;
use crate::port::{AudioEngine, AudioEvent, AudioFault, EndReason, PlayRequest};

/// The output device and the queue attached to it.
///
/// The two are one value because the order matters: dropping `MixerDeviceSink`
/// closes the device, and a `Player` outliving its device is a `Player` whose
/// samples go nowhere. `cpal::Stream` is `Send` but not `Sync`, which is why
/// this lives behind a mutex rather than being shared directly.
struct Output {
    _sink: MixerDeviceSink,
    /// Shared with the loader thread, which appends to it and then waits on it
    /// without holding the mutex.
    player: Arc<Player>,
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
    /// The level the next append is given. `rodio`'s own default is 1.0, and the
    /// application's is not.
    volume: Mutex<f32>,
    /// The target of a seek the audio thread has not confirmed yet.
    seeking: Arc<Mutex<Option<Duration>>>,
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
            volume: Mutex::new(1.),
            seeking: Arc::new(Mutex::new(None)),
        }
    }

    /// The player, opening the device if this is the first call.
    fn player(&self) -> Result<Arc<Player>, AudioFault> {
        let mut output = self.output.lock().expect("the audio output lock is held");

        if let Some(output) = output.as_ref() {
            return Ok(output.player.clone());
        }

        let mut sink = DeviceSinkBuilder::open_default_sink().map_err(|_| AudioFault::Output)?;
        // The default logs a line to stderr from `Drop`, which for a desktop app
        // is noise at exit and nothing else.
        sink.log_on_drop(false);

        let player = Arc::new(Player::connect_new(sink.mixer()));
        let handle = player.clone();
        *output = Some(Output {
            _sink: sink,
            player,
        });

        Ok(handle)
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
        let player = self.player()?;

        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.loading.store(true, Ordering::SeqCst);
        *self.seeking.lock().expect("the seek lock is held") = None;

        // Discards the previous track. A skip also resets the reported
        // position, which is what makes a new track start the bar at zero.
        Self::discard(&player);
        player.set_volume(*self.volume.lock().expect("the volume lock is held"));
        player.play();

        let events = self.events.clone();
        let generations = self.generation.clone();
        let loading = self.loading.clone();

        // A thread rather than a task: opening the stream blocks on a network
        // round trip, and building the decoder probes the container. Neither
        // belongs on a caller's thread, and neither is cancellable once begun —
        // which is why the generation check exists instead.
        std::thread::Builder::new()
            .name("audio-load".to_string())
            .spawn(move || {
                let current = || generations.load(Ordering::SeqCst) == generation;

                let reader = match net::open(&request.url) {
                    Ok(reader) => reader,
                    Err(fault) => {
                        if current() {
                            loading.store(false, Ordering::SeqCst);
                            Self::push(&events, AudioEvent::Fault(fault));
                        }
                        return;
                    }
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
                    Err(_) => {
                        if current() {
                            loading.store(false, Ordering::SeqCst);
                            Self::push(&events, AudioEvent::Fault(AudioFault::Decode));
                        }
                        return;
                    }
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
        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            output.player.pause();
        }
    }

    fn resume(&self) {
        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            output.player.play();
        }
    }

    fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.loading.store(false, Ordering::SeqCst);
        *self.seeking.lock().expect("the seek lock is held") = None;

        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            Self::discard(&output.player);
            output.player.pause();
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
            output.player.clone()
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

        if let Some(output) = self
            .output
            .lock()
            .expect("the audio output lock is held")
            .as_ref()
        {
            output.player.set_volume(level);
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
            .map(|output| output.player.get_pos())
            .unwrap_or(Duration::ZERO)
    }

    fn poll_event(&self) -> Option<AudioEvent> {
        self.events
            .lock()
            .expect("the audio event lock is held")
            .pop_front()
    }
}
