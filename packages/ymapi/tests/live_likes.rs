//! Like/unlike round trip against the real Yandex Music account.
//!
//! `#[ignore]`d: it mutates the signed-in account's library, needs the
//! network and a token in the OS keychain, which is there only after signing
//! in through the app. Run deliberately with
//! `cargo test -p ymapi --test live_likes -- --ignored --nocapture`.
//!
//! Safety: the test picks a track id that is not already in the account's
//! liked ids (skipping rather than touching something the user actually
//! likes), and unlikes it again on every exit path — success, assertion
//! failure, or an error partway through — so a run cannot leave the
//! library changed. See `packages/ymapi/tests/live_stream.rs` for the
//! precedent this follows.

use ymapi::{TokenStore, YMApi};

/// "Ветер" — the same stable catalogue id `live_stream.rs` uses. Any
/// well-known id works; what matters is that it is not already liked.
const TRACK: &str = "20599729";

async fn authenticated() -> Option<YMApi> {
    let token = TokenStore::load().ok().flatten()?;
    let mut api = YMApi::authenticated(&token).ok()?;
    // `like_track`/`unlike_track`/`liked_track_ids` need the account's uid,
    // which is only known after a status read.
    api.account().await.ok()?;
    Some(api)
}

#[tokio::test]
#[ignore = "mutates the real account's library — run deliberately"]
async fn liking_then_unliking_a_track_restores_the_library() {
    let Some(api) = authenticated().await else {
        println!("skipped: no token in the keychain — sign in through the app first");
        return;
    };

    let before = match api.liked_track_ids().await {
        Ok(ids) => ids,
        Err(error) => {
            println!("skipped: could not read liked ids: {error}");
            return;
        }
    };

    if before.iter().any(|id| id == TRACK) {
        println!(
            "skipped: {TRACK} is already liked on this account — picking a track \
             the user actually likes to unlike would corrupt their library"
        );
        return;
    }

    api.like_track(TRACK).await.expect("like_track succeeds");

    // From here on, every exit path must attempt to undo the like before
    // returning, so a panic on assertion does not leave the account changed.
    let result: Result<(), String> = async {
        let after_like = api
            .liked_track_ids()
            .await
            .map_err(|error| format!("liked_track_ids after like failed: {error}"))?;

        if !after_like.iter().any(|id| id == TRACK) {
            return Err(format!(
                "{TRACK} was liked but does not appear in liked_track_ids"
            ));
        }

        Ok(())
    }
    .await;

    // Unlike unconditionally, regardless of what the assertions above found.
    let unlike_result = api.unlike_track(TRACK).await;

    let after_unlike = api.liked_track_ids().await;

    println!("liked before: {} track(s)", before.len());
    println!("like result checked: {result:?}");
    println!("unlike_track result: {unlike_result:?}");

    unlike_result.expect("unlike_track succeeds");
    let after_unlike = after_unlike.expect("liked_track_ids after unlike succeeds");

    assert!(
        !after_unlike.iter().any(|id| id == TRACK),
        "{TRACK} is still present in liked_track_ids after unlike_track"
    );

    // Now that the library is confirmed restored, fail the test if the
    // like-side assertion earlier did not hold.
    result.expect("the track appeared in liked_track_ids while liked");

    println!("round trip confirmed: {TRACK} liked, seen, unliked, and gone");
}
