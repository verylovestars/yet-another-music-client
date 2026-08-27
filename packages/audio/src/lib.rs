//! Audio output.
//!
//! One job: given an HTTP URL, produce sound, report where the decoder is, and
//! say when it stopped. Nothing here knows what a track is, what Yandex Music
//! is, or that a user interface exists — the crate imports neither `gpui` nor
//! `ymapi`, and that boundary is what makes it testable against any static file.
//!
//! The application drives [`AudioEngine`]. Production gets [`RodioEngine`];
//! tests get [`FakeEngine`] behind the `test-support` feature, so the headless
//! suite never opens an output device.
//!
//! Threads owned here: one tokio worker for the download (`net.rs`), one
//! short-lived loader thread per track, and `cpal`'s own callback thread. None
//! of them touches application state; results cross back by being polled.

mod net;
mod port;
mod rodio_engine;

pub use port::{AudioEngine, AudioEvent, AudioFault, EndReason, PlayRequest};
pub use rodio_engine::RodioEngine;

#[cfg(feature = "test-support")]
mod fake;
#[cfg(feature = "test-support")]
pub use fake::{Call, FakeEngine};
