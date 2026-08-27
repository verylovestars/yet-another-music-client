use std::sync::LazyLock;

use stream_download::storage::temp::TempStorageProvider;
use stream_download::{Settings, StreamDownload};
use tokio::runtime::{Builder, Runtime};

use crate::port::AudioFault;

/// The reader the decoder reads through: an HTTP body that implements `Read`
/// and `Seek` by downloading ahead into temporary storage.
pub(crate) type StreamReader = StreamDownload<TempStorageProvider>;

/// The runtime the download runs on.
///
/// `stream-download` spawns its download onto the *ambient* tokio runtime, and
/// there is no ambient runtime here: GPUI's executor is not tokio, and `ymapi`'s
/// runtime belongs to the API client, which has no business hosting an audio
/// download. So this crate owns one, exactly as `ymapi` does, and for the same
/// reason.
///
/// One worker is enough. This runtime carries a single sequential download for
/// a single desktop session; the decode work happens on the audio thread, not
/// here.
static RUNTIME: LazyLock<Option<Runtime>> = LazyLock::new(|| {
    Builder::new_multi_thread()
        .worker_threads(1)
        .thread_name("audio-net")
        .enable_all()
        .build()
        .ok()
});

/// The runtime, or [`AudioFault::Stream`] if it could not be built.
///
/// A runtime that will not start is reported as a stream failure rather than a
/// panic: it is the same outcome for the user — this track will not play — and
/// the app stays alive to say so.
fn runtime() -> Result<&'static Runtime, AudioFault> {
    RUNTIME.as_ref().ok_or(AudioFault::Stream)
}

/// The prefix every temporary download file carries.
///
/// Named rather than anonymous so the files can be found and their lifecycle
/// checked: they are supposed to disappear when the reader is dropped, and a
/// claim like that is worth being able to verify.
const TEMP_PREFIX: &str = "ym-audio-";

/// Open `url` for reading.
///
/// Blocking, and called from the loader thread rather than from a command: the
/// call returns once enough has been prefetched to start decoding, which is a
/// network round trip and then some.
pub(crate) fn open(url: &str) -> Result<StreamReader, AudioFault> {
    let url = url.parse().map_err(|_| AudioFault::Stream)?;

    runtime()?
        .block_on(StreamDownload::new_http(
            url,
            TempStorageProvider::with_prefix(TEMP_PREFIX),
            Settings::default(),
        ))
        .map_err(|_| AudioFault::Stream)
}
