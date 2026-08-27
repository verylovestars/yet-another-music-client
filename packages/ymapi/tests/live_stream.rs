//! Stream resolution against the real service.
//!
//! `#[ignore]`d: it needs the network and a token in the OS keychain, which is
//! there only after signing in through the app. Run deliberately with
//! `cargo test -p ymapi --test live_stream -- --ignored --nocapture`.
//!
//! These tests answer questions the crate source cannot: whether the newer
//! file-info endpoint answers for this account, whether an anonymous client gets
//! a stream at all, and whether the signed URL honours a ranged request — which
//! decides whether seeking backwards past the cached window works.

use ymapi::{StreamQuality, TokenStore, YMApi};

/// "Ветер" — any well-known catalogue id works; this one is stable.
const TRACK: &str = "20599729";

fn authenticated() -> Option<YMApi> {
    let token = TokenStore::load().ok().flatten()?;
    YMApi::authenticated(&token).ok()
}

#[tokio::test]
#[ignore = "needs the network and a token in the keychain"]
async fn an_authenticated_session_resolves_a_playable_stream() {
    let Some(api) = authenticated() else {
        println!("skipped: no token in the keychain — sign in through the app first");
        return;
    };

    for quality in [StreamQuality::Standard, StreamQuality::High] {
        let stream = api
            .stream_source(TRACK, quality)
            .await
            .expect("a stream resolves");

        println!(
            "{quality:?}: codec={} bitrate={} byte_len={:?} preview={:?}",
            stream.codec, stream.bitrate_kbps, stream.byte_len, stream.is_preview
        );

        assert!(stream.url.starts_with("https://"));
        assert!(
            stream.container_hint().is_some(),
            "the service offered {}, which this build has no demuxer for",
            stream.codec
        );
    }
}

/// One pass has to answer all three questions, or the request count per click
/// goes up.
#[tokio::test]
#[ignore = "needs the network and a token in the keychain"]
async fn one_activation_answers_metadata_limit_and_stream() {
    let Some(api) = authenticated() else {
        println!("skipped: no token in the keychain — sign in through the app first");
        return;
    };

    let activation = api
        .activation(TRACK, StreamQuality::High)
        .await
        .expect("an activation resolves");

    println!(
        "{} — {} | limit={:?} | stream={:?}",
        activation.track.title,
        activation.track.artists,
        activation.limit,
        activation.stream.as_ref().map(|s| &s.codec)
    );

    assert!(!activation.track.title.is_empty());
    assert!(activation.stream.is_some(), "no stream came back");
}

/// The open question from the change's design notes: does the signed URL serve a
/// `Range`? If it does not, a backward seek past the cached window has to fall
/// back to coarse, forward-only seeking.
#[tokio::test]
#[ignore = "needs the network and a token in the keychain"]
async fn the_signed_url_honours_a_ranged_request() {
    let Some(api) = authenticated() else {
        println!("skipped: no token in the keychain — sign in through the app first");
        return;
    };

    let stream = api
        .stream_source(TRACK, StreamQuality::High)
        .await
        .expect("a stream resolves");

    let response = reqwest::Client::new()
        .get(&stream.url)
        .header("Range", "bytes=0-1023")
        .send()
        .await
        .expect("the signed URL is reachable");

    println!(
        "status={} accept-ranges={:?} content-range={:?}",
        response.status(),
        response.headers().get("accept-ranges"),
        response.headers().get("content-range"),
    );

    assert_eq!(
        response.status().as_u16(),
        206,
        "the signed URL answered {} rather than 206, so ranged seeking is unavailable",
        response.status()
    );
}

/// Whether a token-less client can play anything is server behaviour, not
/// something the client source states. This records the answer rather than
/// asserting one.
#[tokio::test]
#[ignore = "needs the network"]
async fn an_anonymous_session_is_probed_rather_than_assumed() {
    let api = YMApi::anonymous().expect("an anonymous client is always constructible");

    match api.activation(TRACK, StreamQuality::Standard).await {
        Ok(activation) => println!(
            "anonymous: limit={:?} stream={}",
            activation.limit,
            activation
                .stream
                .map(|s| format!("{} @ {}", s.codec, s.bitrate_kbps))
                .unwrap_or_else(|| "none".to_string())
        ),
        Err(error) => println!("anonymous: {error}"),
    }
}
