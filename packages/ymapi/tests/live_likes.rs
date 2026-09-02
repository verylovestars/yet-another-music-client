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

/// "Пыль" — a stable catalogue album. As with the track, what matters is only
/// that the account does not already like it.
const ALBUM: u64 = 9_018_708;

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

/// The album like/unlike round trip, and the only check there is that
/// `add-multiple` and `remove-multiple` are the addresses the service actually
/// answers on.
///
/// The unit tests pin the paths this crate *builds*; nothing offline can say
/// whether the service agrees, and these two paths were chosen over the singular
/// forms the vendored crate models because those type the album id as `u32` and
/// would truncate a real id. That reasoning is only as good as this probe, which
/// is why the probe is kept in the tree rather than run once and deleted.
///
/// Same safety discipline as the track round trip: it skips rather than touch an
/// album the user already likes, and it unlikes on every exit path.
#[tokio::test]
#[ignore = "mutates the real account's library — run deliberately"]
async fn liking_then_unliking_an_album_restores_the_library() {
    let Some(mut api) = authenticated().await else {
        println!("skipped: no token in the keychain — sign in through the app first");
        return;
    };

    // Read back through `collection/sync`, which is the app's one answer to
    // "what does this account like" — so the round trip is confirmed against the
    // listing the Collection screen actually renders, rather than against a
    // second endpoint nothing else calls.
    let before = match api.collection_snapshot().await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            println!("skipped: could not read the collection: {error}");
            return;
        }
    };

    let is_present =
        |snapshot: &ymapi::CollectionSnapshot| snapshot.liked_album_ids.contains(&ALBUM);

    if is_present(&before) {
        println!(
            "skipped: album {ALBUM} is already liked on this account — unliking one \
             the user actually likes would corrupt their library"
        );
        return;
    }

    api.set_album_liked(ALBUM, true)
        .await
        .expect("set_album_liked(true) succeeds");

    let seen = api.collection_snapshot().await;

    // Unconditionally, whatever the read above found.
    let unlike = api.set_album_liked(ALBUM, false).await;
    let after = api.collection_snapshot().await;

    println!("liked albums before: {}", before.liked_album_ids.len());
    println!("unlike result: {unlike:?}");

    unlike.expect("set_album_liked(false) succeeds");
    let after = after.expect("the collection after unlike succeeds");
    assert!(!is_present(&after), "album {ALBUM} survived the unlike");

    let seen = seen.expect("the collection while liked succeeds");
    assert!(
        is_present(&seen),
        "album {ALBUM} did not appear while liked"
    );

    println!("round trip confirmed: album {ALBUM} liked, seen, unliked, and gone");
}
