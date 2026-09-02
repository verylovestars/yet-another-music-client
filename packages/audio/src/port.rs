use std::time::Duration;

/// Everything the engine needs to play one thing.
///
/// A URL, not a track: this crate has no idea what Yandex Music is, which is
/// what makes it testable against any static file and replaceable without
/// touching the service client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayRequest {
    pub url: String,
    /// The stream's length in bytes, when a response reported one.
    ///
    /// Not an optimisation. `rodio`'s Symphonia decoder refuses a backward seek
    /// with `RandomAccessNotSupported` unless it knows the length, and it cannot
    /// compute an MP3's duration without it. Losing this value loses seeking.
    pub byte_len: Option<u64>,
    /// A container hint — `"mp3"`, `"mp4"` — for probing, when the response
    /// named a codec. Probing works without it; it is faster with it.
    pub mime_hint: Option<String>,
    /// A hard stop. The played source is truncated here, so the bound holds
    /// whether or not anything is watching the position.
    pub end_bound: Option<Duration>,
    /// Start this request *over* what is already playing, fading the new
    /// source in and the old one out across this length. `None` is a cut: the
    /// old source is dropped before the new one starts.
    ///
    /// An attribute of the request rather than a second method, so a test
    /// double that records requests records this with no extra machinery.
    pub crossfade: Option<Duration>,
}

/// Why a track stopped.
///
/// A preview that ran out and a file that ended are not the same event: one may
/// advance a queue and the other may not, and the caller cannot tell them apart
/// from a position alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    /// The stream ran out.
    FileEnd,
    /// [`PlayRequest::end_bound`] was reached.
    Bound,
}

/// Something the engine has to report that a caller polling the position would
/// not otherwise see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioEvent {
    EndOfTrack { reason: EndReason },
    Fault(AudioFault),
}

/// A failure of the audio pipeline.
///
/// Carries **no payload on purpose.** These values reach the user, and a stream
/// URL is a signed, account-bearing secret: a variant that could hold a URL, a
/// host or a decoder's error string is a variant that will eventually be
/// rendered or logged. Keeping them empty makes the leak impossible rather than
/// forbidden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum AudioFault {
    /// No output device could be opened.
    #[error("no audio output device is available")]
    Output,
    /// The stream could not be reached or died mid-flight.
    #[error("the audio stream could not be read")]
    Stream,
    /// The bytes arrived and were not decodable.
    #[error("the audio stream could not be decoded")]
    Decode,
    /// The decoder refused to move to the requested position.
    #[error("the requested position could not be reached")]
    Seek,
}

/// The port the application drives.
///
/// Deliberately not async and deliberately `&self`: every method returns
/// immediately, so a ViewModel command can call one without spawning. `play` is
/// the only method that does real work, and it does it on the engine's own
/// thread rather than the caller's.
pub trait AudioEngine: Send + Sync + 'static {
    /// Start loading and playing `request`, replacing whatever was playing.
    ///
    /// Returns `Err` only for a failure that is already known — an output device
    /// that will not open. A stream that turns out to be unreadable is reported
    /// later, through [`AudioEngine::poll_event`], because it is not known yet.
    fn play(&self, request: PlayRequest) -> Result<(), AudioFault>;

    fn pause(&self);
    fn resume(&self);

    /// Stop and forget the current track. Idempotent.
    fn stop(&self);

    fn seek(&self, position: Duration) -> Result<(), AudioFault>;

    /// Linear gain in `0.0..=1.0`. Applies to audio already playing.
    fn set_volume(&self, level: f32);

    /// Where the decoder is. Zero while nothing is loaded and while a load is
    /// still in flight, so a caller never renders the previous track's position
    /// against the next track's title.
    fn position(&self) -> Duration;

    /// Take the next pending event, or `None`.
    ///
    /// Polled rather than pushed: the caller already wakes on a timer to read
    /// the position, and a second wake-up mechanism would buy nothing. Events
    /// are queued in order and never dropped.
    fn poll_event(&self) -> Option<AudioEvent>;
}
