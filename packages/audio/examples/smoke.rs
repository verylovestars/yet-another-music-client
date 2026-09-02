//! Manual verification that this crate produces sound.
//!
//! `cargo run -p audio --example smoke -- [url] [bound-seconds|crossfade]`
//!
//! Plays a remote MP3, prints the decoder's position every 250 ms — the same
//! interval the application polls at — pauses, resumes, seeks, and reports every
//! event. An advancing position is proof that the stream was opened, the
//! container probed, the decoder built and the device fed; the sound in the room
//! is proof of the last step.
//!
//! The second argument caps playback at that many seconds, which is how the
//! preview bound and `EndOfTrack { reason: Bound }` are verified. The literal
//! `crossfade` instead starts the same file over itself at 3 s with a 3 s fade:
//! both are audible for three seconds, then only the second, from its start.
//!
//! Not a test: it needs the network and an output device, and neither belongs in
//! `cargo test`.

use std::time::Duration;

use audio::{AudioEngine, PlayRequest, RodioEngine};

const DEFAULT_URL: &str = "https://www.soundhelix.com/examples/mp3/SoundHelix-Song-1.mp3";
const TICK: Duration = Duration::from_millis(250);

fn main() {
    let url = std::env::args().nth(1).unwrap_or(DEFAULT_URL.to_string());
    let mode = std::env::args().nth(2);
    let crossfade = mode.as_deref() == Some("crossfade");
    let bound = mode
        .as_deref()
        .and_then(|seconds| seconds.parse().ok())
        .map(Duration::from_secs);

    let engine = RodioEngine::new();
    engine.set_volume(0.4);

    println!("opening {url}");
    if let Err(fault) = engine.play(PlayRequest {
        url: url.clone(),
        byte_len: None,
        mime_hint: Some("mp3".to_string()),
        end_bound: bound,
        crossfade: None,
    }) {
        println!("fault: {fault}");
        return;
    }

    // 0–3 s: playing. 3–5 s: paused, and the position must not move. 5–8 s:
    // playing again from where it stopped. At 8 s: a backward seek, which is the
    // one that fails when the byte length was not plumbed through.
    for step in 0..40 {
        std::thread::sleep(TICK);

        if crossfade && step == 12 {
            println!("-- crossfade into the same file over 3 s");
            if let Err(fault) = engine.play(PlayRequest {
                url: url.clone(),
                byte_len: None,
                mime_hint: Some("mp3".to_string()),
                end_bound: None,
                crossfade: Some(Duration::from_secs(3)),
            }) {
                println!("fault: {fault}");
            }
        } else if bound.is_none() && !crossfade {
            match step {
                12 => {
                    println!("-- pause");
                    engine.pause();
                }
                20 => {
                    println!("-- resume");
                    engine.resume();
                }
                32 => {
                    println!("-- seek back to 0:02");
                    match engine.seek(Duration::from_secs(2)) {
                        Ok(()) => println!("   seek ok"),
                        Err(fault) => println!("   seek fault: {fault}"),
                    }
                }
                _ => {}
            }
        }

        while let Some(event) = engine.poll_event() {
            println!("event: {event:?}");
        }

        println!("{:>5.2}s", engine.position().as_secs_f32());
    }

    engine.stop();
    println!("stopped");
}
