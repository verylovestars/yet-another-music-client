use std::rc::Rc;
use std::sync::Arc;

use audio::FakeEngine;
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use std::time::Duration;
use ymapi::{ContextRef, PlaybackLimit, StreamQuality, TrackSummary};

use crate::features::{EMPTY_ARTIST, EMPTY_TITLE, Player, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE};
use crate::model::{self, CROSSFADE, PlayState, RepeatMode};
use crate::viewmodel::{AppVm, LikesVm, PlayerVm, PreferencesVm, SessionVm};
use crate::views::Playlist;

use super::support::{
    FakeBackend, account, click_selector, fixture_cover_uri, move_pointer, probe_window,
    silent_engine, track_with_id, wired_player,
};

// --- The player bar --------------------------------------------------------

use super::likes::{FakeLikes, liked_order, likes_for_search, likes_vm};
use super::search::failing_likes;

pub(super) fn summary(title: &str, seconds: Option<u64>) -> ymapi::TrackSummary {
    ymapi::TrackSummary {
        id: "42".to_string(),
        title: title.to_string(),
        artists: "Лауд".to_string(),
        // The bar's 50×50 square resolves this at `CoverSize::Bar`, so the
        // tests that render `Player` with a loaded track lay out the image
        // child rather than only the fill behind it.
        cover_uri: Some(fixture_cover_uri("42")),
        duration: seconds.map(Duration::from_secs),
        album_id: None,
        genre: None,
    }
}

/// The empty state says what to do next, in the design's own words, and does not
/// read as a fault.
#[gpui::test]
pub(super) async fn the_empty_player_names_what_to_do_next(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert!(player.track().is_none(), "a fresh player holds a track");
    });

    assert_eq!(EMPTY_TITLE, "Ничего не играет");
    assert_eq!(EMPTY_ARTIST, "Выберите трек или включите волну");

    for copy in [EMPTY_TITLE, EMPTY_ARTIST] {
        let copy = copy.to_lowercase();
        for stem in ["ошиб", "сбой", "не удалось", "отказ", "авари"] {
            assert!(!copy.contains(stem), "{copy:?} contains {stem:?}");
        }
    }
}

/// The like indicator is drawn only when there is a track for it to describe;
/// `track()` being `None` is what removes it.
#[gpui::test]
pub(super) async fn the_like_control_is_absent_without_a_track(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| assert!(player.track().is_none()));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(84)), None, cx)
        })
    });

    player.read_with(cx, |player, _| assert!(player.track().is_some()));
}

/// The glyph follows the transport, and the transport is the only thing it
/// follows.
#[gpui::test]
pub(super) async fn the_play_glyph_follows_the_transport_state(cx: &mut TestAppContext) {
    let player = cx.update(|cx| {
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // With no track there is nothing to start, and the glyph must not offer
        // to start it.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A guest's transport keeps working, and so does an unavailable track's.
#[gpui::test]
pub(super) async fn a_guest_keeps_an_interactive_transport(cx: &mut TestAppContext) {
    let (player, session) = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        (
            cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())),
            session,
        )
    });

    session.read_with(cx, |session, _| {
        assert!(
            !session.is_authenticated(),
            "an authenticated session is not the guest this is about"
        );
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(84)),
                Some(ymapi::PlaybackLimit::Unavailable),
                cx,
            )
        })
    });

    // The command still moves the transport with a notice showing and the track
    // unavailable.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// With no track there is nothing to measure, so both labels are `0:00` and the
/// fill has no width — rather than a division by zero.
#[gpui::test]
pub(super) async fn the_empty_player_shows_zero_times_and_no_fill(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::ZERO);
        assert_eq!(player.duration(), None);
        assert_eq!(player.progress(), 0.);
        assert_eq!(ui::format_duration(player.position()), "0:00");
        assert_eq!(ui::format_duration(Duration::ZERO), "0:00");
    });
}

/// A click maps to a position along the *whole* track and is then clamped to the
/// preview window, so 70 % of a four-minute track with a 30-second preview lands
/// at 0:30 rather than 2:48.
#[gpui::test]
pub(super) async fn seeking_past_a_preview_window_clamps_to_it(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(ymapi::PlaybackLimit::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        })
    });

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.seek_to(Duration::from_secs(168), cx)
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(30));
        // The bar's geometry still represents the whole track, so the total
        // label is not rewritten by the clamp.
        assert_eq!(player.duration(), Some(Duration::from_secs(240)));
    });

    // Inside the window it seeks freely.
    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(12), cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(12));
    });
}

#[gpui::test]
pub(super) async fn an_unavailable_track_is_not_seekable(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(ymapi::PlaybackLimit::Unavailable),
                cx,
            )
        })
    });

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(60), cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::ZERO,
            "an unavailable track accepted a seek"
        );
    });
}

/// Superseded by real audio. The position now advances while playing, and what
/// this used to assert — that nothing moves it — is exactly what the change
/// removed. Its replacements are the four tests below: the tick follows the
/// decoder, pausing stops it, a track with nothing playing moves nothing, and
/// the position is never integrated from a clock.
///
/// Pressing play with no track loaded is still a no-op, which is what remains
/// true of the original claim.
#[gpui::test]
pub(super) async fn toggling_play_with_no_track_starts_nothing(cx: &mut TestAppContext) {
    let (player, engine, _backend) = wired_player(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Paused,
            "the glyph would lie"
        );
        assert_eq!(player.position(), Duration::ZERO);
    });
    // The constructor sets the launch volume; nothing else may have been asked.
    assert_eq!(
        engine.calls(),
        vec![audio::Call::Volume(0.64)],
        "the engine was asked to do something with no track"
    );
}

/// The rendered position is the decoder's, read on a tick — not a value this
/// ViewModel computes.
#[gpui::test]
pub(super) async fn the_position_follows_the_engine_while_playing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO);
    });

    // The decoder has played nine seconds. Nothing else has changed.
    engine.set_position(Duration::from_secs(9));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::from_secs(9),
            "the tick did not read the decoder"
        );
    });

    // And it follows the decoder *backwards* too, which a clock could not do.
    engine.set_position(Duration::from_secs(4));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(4));
    });
}

/// Pausing drops the tick. Nothing advances while nothing plays, and there is
/// never a second tick.
#[gpui::test]
pub(super) async fn pausing_stops_the_position_tick(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(9));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    assert!(engine.calls().contains(&audio::Call::Pause));

    // The decoder is not playing, but even if something moved its value the
    // paused player must not read it.
    engine.set_position(Duration::from_secs(30));
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(
            player.position(),
            Duration::from_secs(9),
            "a tick survived the pause"
        );
    });

    // Resuming starts exactly one tick again.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_play(cx)));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(30));
    });
    assert!(engine.calls().contains(&audio::Call::Resume));
}

/// A seek moves the decoder, not just the label.
#[gpui::test]
pub(super) async fn seeking_moves_the_engine(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(42), cx)));

    assert!(
        engine
            .calls()
            .contains(&audio::Call::Seek(Duration::from_secs(42))),
        "the decoder was never asked to move: {:?}",
        engine.calls()
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.position(), Duration::from_secs(42));
    });
}

/// A refused seek leaves the rendered position where the decoder actually is,
/// rather than showing a move that did not happen.
#[gpui::test]
pub(super) async fn a_refused_seek_keeps_the_engines_position(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.set_position(Duration::from_secs(12));
    engine.fail_seeks(audio::AudioFault::Seek);

    cx.update(|cx| player.update(cx, |player, cx| player.seek_to(Duration::from_secs(90), cx)));

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.position(),
            Duration::from_secs(12),
            "the bar showed a position the decoder never reached"
        );
    });
}

/// The engine plays at the level the player holds, not at the engine's own
/// default, and a volume change reaches the output without restarting anything.
#[gpui::test]
pub(super) async fn the_first_track_starts_at_the_players_volume(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    assert_eq!(
        engine.calls().first(),
        Some(&audio::Call::Volume(0.64)),
        "the board's 64 % never reached the output"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let before = engine.last_play();
    cx.update(|cx| player.update(cx, |player, cx| player.set_volume(0.2, cx)));

    assert!(engine.calls().contains(&audio::Call::Volume(0.2)));
    assert_eq!(
        engine.last_play(),
        before,
        "changing the volume re-fetched the stream"
    );
}

/// A preview limit is handed to the engine as a hard end bound, so the audio
/// stops itself rather than depending on anything watching the position.
#[gpui::test]
pub(super) async fn a_preview_bounds_the_audio(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let request = engine.last_play().expect("a stream was played");
    assert_eq!(
        request.end_bound,
        Some(Duration::from_secs(30)),
        "the preview window never reached the engine"
    );
}

/// An unavailable track asks for no stream at all, and that is not a fault.
#[gpui::test]
pub(super) async fn an_unavailable_track_resolves_no_stream(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_without_stream("a", PlaybackLimit::Unavailable);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(
        engine.last_play().is_none(),
        "an unavailable track was sent to the decoder"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(
            player.fault().is_none(),
            "a limit was reported as a failure: {:?}",
            player.fault()
        );
        assert!(player.track().is_some(), "the track itself still loaded");
    });
}

/// A preview that runs out stops. It does not walk the queue — one activation by
/// a guest must not step through a whole library in 30-second slices.
#[gpui::test]
pub(super) async fn a_preview_stop_does_not_walk_the_queue(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::Bound,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(
            player.fault().is_none(),
            "a preview end was called a failure"
        );
    });
    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "the queue advanced on a preview stop"
    );
}

/// Turn `"Плавный переход между треками"` on for the player under test.
pub(super) fn crossfade_on(cx: &mut TestAppContext) {
    cx.update(|cx| {
        PreferencesVm::global(cx).update(cx, |preferences, cx| preferences.set_crossfade(true, cx));
    });
}

/// One position poll: the decoder reports `position`, and the tick reads it.
pub(super) fn tick_at(cx: &mut TestAppContext, engine: &FakeEngine, position: Duration) {
    engine.set_position(position);
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
}

/// The fade length before the end, with the preference on, the queue hands
/// over: the next entry is resolved, the engine is asked to play it *over* the
/// current one, and the bar names it from that moment.
#[gpui::test]
pub(super) async fn a_due_crossfade_advances_the_queue_with_a_fade(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // One step short: nothing yet.
    tick_at(
        cx,
        &engine,
        Duration::from_secs(200) - CROSSFADE - Duration::from_millis(1),
    );
    assert_eq!(backend.asked(), vec!["a".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );

    tick_at(cx, &engine, Duration::from_secs(200) - CROSSFADE);
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        Some(CROSSFADE),
        "the second request did not ask for the fade"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.as_str()), Some("b"));
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.position(),
            Duration::ZERO,
            "the incoming track starts at zero"
        );
    });
}

/// With the preference off the same position is nothing: the track plays to
/// the engine's end, and the request that follows carries no fade.
#[gpui::test]
pub(super) async fn crossfade_off_means_a_cut(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "advanced early with the preference off"
    );

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(200));

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );
}

/// A preview does not walk the queue, so it must not walk it early either.
#[gpui::test]
pub(super) async fn a_preview_never_crossfades(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );
    backend.offer("b", PlaybackLimit::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // Past the point a full track would hand over at.
    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string()]);
}

/// The tick that hands over is the last poll of that stream, so the same
/// stream cannot hand over twice; the incoming stream may hand over once itself.
#[gpui::test]
pub(super) async fn each_stream_fades_at_most_once(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackLimit::Full);
    }
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);

    // `b` is loaded and at zero; several polls change nothing.
    for _ in 0..4 {
        tick_at(cx, &engine, Duration::from_secs(1));
    }
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);

    // `b` reaches its own hand-over point: its one fade, into `c`.
    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "b".to_string(), "c".to_string()]
    );
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        Some(CROSSFADE)
    );
}

/// Without a duration there is no end to measure from: the track plays to the
/// engine's end-of-track event and advances there.
#[gpui::test]
pub(super) async fn an_unknown_duration_plays_to_the_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_untimed("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);
    crossfade_on(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(500));
    assert_eq!(backend.asked(), vec!["a".to_string()]);

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(500));
    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    assert_eq!(
        engine.last_play().and_then(|request| request.crossfade),
        None
    );
}

/// The last entry with repeat off has nothing to fade into: it plays to its end
/// and stops there, as it did before crossfade existed.
#[gpui::test]
pub(super) async fn the_last_entry_plays_to_its_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    crossfade_on(cx);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    tick_at(cx, &engine, Duration::from_secs(199));
    assert_eq!(backend.asked(), vec!["a".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::from_secs(199));
    });

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    tick_at(cx, &engine, Duration::from_secs(200));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

/// A track that ends on its own advances the queue; the last one stops unless
/// repeat says to wrap.
#[gpui::test]
pub(super) async fn a_finished_track_starts_the_next_one(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO, "the new track restarted");
    });

    // The last entry, with repeat off: playback stops and nothing is fetched.
    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().len(),
        2,
        "something was fetched after the end"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
}

/// With repeat on, the end of the last entry is the start of the first.
#[gpui::test]
pub(super) async fn repeat_wraps_the_queue_at_its_end(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.cycle_repeat(cx);
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
        })
    });
    cx.run_until_parked();

    player.read_with(cx, |player, _| assert_eq!(player.repeat(), RepeatMode::All));

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["b".to_string(), "a".to_string()],
        "repeat did not wrap to the first entry"
    );
}

/// Both arrows move through the queue, and the first entry's back arrow restarts
/// rather than doing nothing.
#[gpui::test]
pub(super) async fn the_queue_advances_and_retreats(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackLimit::Full);
    }

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec![
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "b".to_string()
        ]
    );

    // Back to the first entry, then back again: it restarts `a` rather than
    // going nowhere.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().last(),
        Some(&"a".to_string()),
        "the first entry's back arrow did nothing"
    );
}

/// Every control in the transport zone has a handler.
///
/// A source assertion, in the same spirit as this project's greps for machinery
/// that must be gone: `skip-back` and `skip-forward` were *rendered* for two
/// changes with no `on_click` at all, and nothing failed, because a decorative
/// glyph looks exactly like a working one.
#[gpui::test]
pub(super) async fn every_transport_control_has_a_handler(_cx: &mut TestAppContext) {
    let source = include_str!("../features/player/player_view.rs");

    for handler in [
        "Player::previous_track",
        "Player::toggle_play",
        "Player::next_track",
    ] {
        assert!(
            source.contains(handler),
            "{handler} is not wired to anything in the player view"
        );
    }
}

/// An entry whose stream will not resolve reports a fault and stops. It does not
/// retry the same id, and it does not walk on through the queue on its own.
#[gpui::test]
pub(super) async fn an_unplayable_entry_does_not_stall_the_queue(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    // "missing" is never offered.

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "missing".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::FileEnd,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    // Five seconds of nothing: no retry loop, no further requests.
    cx.executor().advance_clock(Duration::from_secs(5));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "missing".to_string()],
        "the queue retried or ran on by itself"
    );
}

/// The queue belongs to the player, not to the screen that started it: closing
/// or leaving the list does not change what plays next.
#[gpui::test]
pub(super) async fn the_queue_outlives_the_screen_that_made_it(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b"] {
        backend.offer(id, PlaybackLimit::Full);
    }

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // Whatever built that list is gone; the player still knows what follows.
    player.read_with(cx, |player, _| assert_eq!(player.upcoming_count(), 1));

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "b".to_string()]);
}

/// Changing the quality preference applies to the next stream and leaves the
/// current one alone: a toggle in Settings must not restart the music.
#[gpui::test]
pub(super) async fn changing_quality_does_not_interrupt_playback(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    let playing = engine.last_play();
    assert_eq!(backend.qualities(), vec![StreamQuality::High]);

    cx.update(|cx| {
        PreferencesVm::global(cx).update(cx, |preferences, cx| {
            preferences.set_high_quality(false, cx);
        });
    });
    cx.run_until_parked();

    assert_eq!(
        engine.last_play(),
        playing,
        "flipping the preference re-fetched the stream"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // The next activation asks for the tier the preference now names. A
    // different track, because activating the loaded one again toggles it
    // rather than resolving the stream a second time.
    backend.offer("b", PlaybackLimit::Full);
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.qualities(),
        vec![StreamQuality::High, StreamQuality::Standard]
    );
}

/// Activating the track the engine already holds is a play/pause toggle, not a
/// second activation: the user clicking the playing row expects it to pause,
/// not to fetch the stream again and jump back to the start.
#[gpui::test]
pub(super) async fn activating_the_loaded_track_again_toggles_instead_of_restarting(
    cx: &mut TestAppContext,
) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    engine.set_position(Duration::from_secs(42));
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string()]);
    let plays = |engine: &FakeEngine| {
        engine
            .calls()
            .iter()
            .filter(|call| matches!(call, audio::Call::Play(_)))
            .count()
    };
    assert_eq!(plays(&engine), 1);

    // Second click: pauses, keeps the position, asks the service nothing.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string()],
        "the second click re-fetched"
    );
    assert_eq!(plays(&engine), 1, "the second click restarted the engine");
    assert!(engine.calls().contains(&audio::Call::Pause));
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(player.position(), Duration::from_secs(42));
    });

    // Third click: resumes.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(engine.calls().contains(&audio::Call::Resume));
    assert_eq!(plays(&engine), 1);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    // Also from a list: the queue is adopted, the sound is toggled.
    let ids: Rc<[String]> = Rc::from(["a".to_string(), "b".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids, 0, cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string()]);
    assert_eq!(plays(&engine), 1);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(player.upcoming_count(), 1);
    });
}

/// A seed for every permutation the player under test makes.
///
/// `seed_from_clock` would make "the order came back different" true with
/// probability `1 - 1/n!` — a test that fails for nobody's bug, rarely enough
/// that the failure is never reproduced. Pinning the seed turns those
/// assertions into facts about a known permutation.
const PINNED_SHUFFLE_SEED: u64 = 0x5EED_0F5A_1B2C_3D4E;

pub(super) fn pin_shuffle_seed(cx: &mut TestAppContext, player: &Entity<PlayerVm>) {
    cx.update(|cx| {
        player.update(cx, |player, _| {
            player.set_shuffle_seed_for_test(PINNED_SHUFFLE_SEED)
        })
    });
}

/// The ids the design's list surfaces hand over, offered by the backend so
/// every one of them resolves.
pub(super) fn offered_ids(backend: &FakeBackend, count: usize) -> Rc<[String]> {
    let ids: Vec<String> = (0..count).map(|n| format!("t{n}")).collect();
    for id in &ids {
        backend.offer(id, PlaybackLimit::Full);
    }

    Rc::from(ids)
}

/// A shuffle starts the list: every id is still in the queue, one of them is
/// resolved, and the transport is playing.
///
/// Which one is deliberately not asserted — that is the randomness — so what is
/// pinned is that it came from the list and that nothing was dropped.
#[gpui::test]
pub(super) async fn a_shuffled_list_starts_playing_one_of_its_tracks(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 8);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    let asked = backend.asked();
    assert_eq!(asked.len(), 1, "a shuffle resolved more than one track");
    assert!(
        ids.contains(&asked[0]),
        "the shuffle started {}, which is not in the list",
        asked[0]
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.upcoming_count(),
            ids.len() - 1,
            "the shuffled queue is not the length of the list"
        );
    });
}

/// Shuffle is a fresh start, never a toggle.
///
/// A one-id list makes the held track certainly first, which is the case that
/// would pause the music if this went through `play_queue`'s `holds` branch.
/// It must resolve again and play instead.
#[gpui::test]
pub(super) async fn a_shuffle_restarts_the_held_track_instead_of_pausing_it(
    cx: &mut TestAppContext,
) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    let ids: Rc<[String]> = Rc::from(["a".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids, cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec!["a".to_string(), "a".to_string()],
        "the shuffle toggled the held track instead of starting it over"
    );
    assert!(
        !engine.calls().contains(&audio::Call::Pause),
        "the shuffle paused the music"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), Duration::ZERO);
    });
}

/// An empty list is a silent no-op: the caller is a list whose ids may still be
/// loading, and starting nothing is correct.
#[gpui::test]
pub(super) async fn a_shuffle_of_nothing_changes_nothing(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 4);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    let before = backend.asked();
    let held = player.read_with(cx, |player, _| player.track().map(|track| track.id.clone()));

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue_shuffled(Rc::from([]), cx)
        })
    });
    cx.run_until_parked();

    assert_eq!(backend.asked(), before, "an empty shuffle issued a request");
    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.clone()), held);
        assert_eq!(player.upcoming_count(), ids.len() - 1);
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// The shuffled order *is* the queue: the arrows walk it, repeat wraps to its
/// own first entry rather than to the list's, and it is not reshuffled on the
/// way round.
///
/// The order is read back through the activations rather than through a test-only
/// accessor — what the backend was asked for, in sequence, is the order the user
/// hears.
#[gpui::test]
pub(super) async fn the_transport_walks_the_shuffled_order(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 6);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    // Forwards to the end. Each step resolves the entry it lands on, so `asked`
    // spells out the shuffled order.
    for _ in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    let order = backend.asked();
    assert_eq!(order.len(), ids.len(), "the walk did not visit every entry");

    let mut sorted = order.clone();
    sorted.sort();
    let mut expected = ids.to_vec();
    expected.sort();
    assert_eq!(sorted, expected, "the shuffled order is not the list");

    // Backwards: the previous entry of the shuffled order, not of the list.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.get(order.len() - 2),
        "the back arrow left the shuffled order"
    );

    // At the last entry with repeat on, the wrap goes to the shuffled first
    // entry — and the order is not chosen again on the way round.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.next_track(cx);
            player.cycle_repeat(cx);
            assert_eq!(player.repeat(), RepeatMode::All);
            player.next_track(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.first(),
        "repeat wrapped to something other than the shuffled first entry"
    );

    for step in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the second lap walked a different order, so the queue was reshuffled"
        );
    }

    // Shuffle is not a mode: the next ordinary activation queues the list in
    // the order it was handed.
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    for step in 1..ids.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            ids.get(step),
            "an ordinary activation after a shuffle did not play in list order"
        );
    }
}

/// The panel lists the shuffled order, and the metadata it held for the order
/// before is discarded rather than shown against the wrong tracks.
#[gpui::test]
pub(super) async fn the_queue_panel_lists_the_shuffled_order(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 6);

    // A list started in order, with the panel open: the cache now describes the
    // list's own tail.
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.metadata_requests(),
        vec![ids[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.close_queue(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert!(
            player.queue().is_empty(),
            "the panel kept metadata describing an order that no longer exists"
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(
        requests.len(),
        2,
        "the panel did not refetch after a shuffle"
    );
    let listed = requests[1].clone();
    assert_eq!(listed.len(), ids.len() - 1);

    // What it listed is what the transport then plays, entry for entry. That,
    // rather than "not the original order", is the claim — the shuffle is
    // allowed to land on any permutation.
    for entry in &listed {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            Some(entry),
            "the panel listed an order the transport does not walk"
        );
    }
}

// --- The shuffle mode ------------------------------------------------------

/// The mode is off in a fresh player, flips on each activation of its command,
/// and its change repaints a view that reads it. No other command touches it.
#[gpui::test]
pub(super) async fn the_shuffle_mode_starts_off_and_toggles(cx: &mut TestAppContext) {
    let vm = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "a fresh player came up with shuffle on")
    });

    let (renders, cx) = probe_window(cx, {
        let vm = vm.clone();
        move |cx| {
            // The read is the subscription. Nothing observes `vm`.
            let _ = vm.read(cx).shuffle();
        }
    });

    let before = renders.get();
    assert!(before > 0, "the probe never rendered");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_shuffle(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(vm.shuffle()));
    let on = renders.get();
    assert!(on > before, "turning the mode on did not repaint the bar");

    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.toggle_shuffle(cx)));
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| assert!(!vm.shuffle()));
    assert!(
        renders.get() > on,
        "turning the mode off did not repaint the bar"
    );

    // The neighbouring transport commands leave it alone.
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.cycle_repeat(cx);
            vm.toggle_queue(cx);
            vm.toggle_play(cx);
        })
    });
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "another command changed the shuffle mode")
    });
}

/// A player at some entry of a long list, so the mode tests have a queue with
/// both a history and a tail.
pub(super) async fn playing_a_long_list(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Arc<FakeEngine>,
    Rc<FakeBackend>,
    Rc<[String]>,
) {
    let (player, engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 32);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    (player, engine, backend, ids)
}

/// Shuffle changes what is *coming*. The track that is playing keeps playing,
/// from the position it had, and nothing is resolved, activated or stopped.
#[gpui::test]
pub(super) async fn turning_shuffle_on_reorders_what_is_coming_without_touching_the_track_playing(
    cx: &mut TestAppContext,
) {
    let (player, engine, backend, ids) = playing_a_long_list(cx).await;

    let asked = backend.asked();
    let calls = engine.calls();
    let (held, position, upcoming) = player.read_with(cx, |player, _| {
        (
            player.track().map(|track| track.id.clone()),
            player.position(),
            player.queue_ids_for_test(),
        )
    });
    assert_eq!(held.as_deref(), Some("t2"));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), asked, "the toggle resolved a track");
    assert_eq!(engine.calls(), calls, "the toggle reached the audio engine");

    player.read_with(cx, |player, _| {
        assert!(player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.position(), position);
        assert_eq!(player.track().map(|track| track.id.clone()), held);

        let after = player.queue_ids_for_test();
        assert_eq!(after.first().map(String::as_str), Some("t2"));
        assert_eq!(after.len(), upcoming.len());
        assert_eq!(player.upcoming_count(), ids.len() - 3);

        let mut sorted = after.clone();
        sorted.sort();
        let mut expected = upcoming.clone();
        expected.sort();
        assert_eq!(sorted, expected, "the shuffle lost or invented an id");
        assert_ne!(
            after, upcoming,
            "the queue came back in the order it went in"
        );
    });
}

/// Off again puts the adopted order back, still positioned at the track that is
/// playing.
#[gpui::test]
pub(super) async fn turning_shuffle_off_restores_the_adopted_order_at_the_current_track(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend, ids) = playing_a_long_list(cx).await;

    let before = player.read_with(cx, |player, _| player.queue_ids_for_test());

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.toggle_shuffle(cx);
            player.toggle_shuffle(cx);
        })
    });
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        ids[..3].to_vec(),
        "the round trip resolved a track"
    );
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.track().map(|track| track.id.clone()).as_deref(),
            Some("t2")
        );
        assert_eq!(player.queue_ids_for_test(), before);
        assert_eq!(player.queue_ids_for_test(), ids[2..].to_vec());
    });
}

/// The claim the whole permutation map exists for: the index moves between the
/// two presses, and the restore still lands on the track that is playing.
///
/// Toggling on and off in one update — the case above — only ever exercises the
/// instant of the shuffle. Here the transport walks two entries into the
/// shuffled order first, so the queue's index means nothing in the adopted
/// order until the map translates it.
#[gpui::test]
pub(super) async fn turning_shuffle_off_after_advancing_restores_the_order_at_the_track_playing(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend, ids) = playing_a_long_list(cx).await;

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();
    for _ in 0..2 {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
    }

    let playing = player
        .read_with(cx, |player, _| player.track().map(|track| track.id.clone()))
        .expect("two steps into the shuffled order there is a track");
    assert_eq!(
        backend.asked().last(),
        Some(&playing),
        "the transport is not holding the entry it last resolved"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    let at = ids
        .iter()
        .position(|id| *id == playing)
        .expect("the entry playing came from the list");
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(playing.clone()),
            "the restore moved the queue off the track that is playing"
        );

        let queued = player.queue_ids_for_test();
        assert_eq!(
            queued.first(),
            Some(&playing),
            "the queue's current entry is not the track the bar is holding"
        );
        assert_eq!(
            queued,
            ids[at..].to_vec(),
            "the restore did not put the list order back at the entry playing"
        );
    });
    assert_eq!(
        backend.asked().last(),
        Some(&playing),
        "the round trip resolved a track"
    );
}

/// The row the user clicked must never be random. Everything after it is.
#[gpui::test]
pub(super) async fn a_list_started_while_shuffle_is_on_plays_the_row_that_was_clicked(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 32);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 4, cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["t4".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);

        let queued = player.queue_ids_for_test();
        assert_eq!(queued.first().map(String::as_str), Some("t4"));
        assert_ne!(
            &queued[1..],
            &ids[5..],
            "the mode left the list in its own order"
        );

        let mut sorted = queued[1..].to_vec();
        sorted.sort();
        let mut expected = ids[5..].to_vec();
        expected.sort();
        assert_eq!(sorted, expected, "the mode lost or invented an id");
    });

    // Off again restores the list's order, positioned at what is playing.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.queue_ids_for_test(), ids[4..].to_vec());
    });
}

/// The shuffled order *is* the queue: the arrows walk it, repeat wraps to its
/// own first entry, and it is not reshuffled on the way round.
#[gpui::test]
pub(super) async fn the_transport_walks_the_shuffled_order_under_the_mode(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 6);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    let order = player.read_with(cx, |player, _| player.queue_ids_for_test());
    assert_eq!(order.len(), ids.len());

    // Forwards to the end: each step resolves the entry it lands on.
    for step in 1..order.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the forward arrow left the shuffled order"
        );
    }

    // Backwards: the previous entry of the shuffled order, not of the list.
    cx.update(|cx| player.update(cx, |player, cx| player.previous_track(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.get(order.len() - 2),
        "the back arrow left the shuffled order"
    );

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.next_track(cx);
            player.cycle_repeat(cx);
            assert_eq!(player.repeat(), RepeatMode::All);
            player.next_track(cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(
        backend.asked().last(),
        order.first(),
        "repeat wrapped to something other than the shuffled first entry"
    );

    for step in 1..order.len() {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last(),
            order.get(step),
            "the second lap walked a different order, so the queue was reshuffled"
        );
    }
}

/// The panel's page cache describes an order that no longer exists, so it is
/// dropped and refetched for the order that does.
#[gpui::test]
pub(super) async fn the_queue_panel_refetches_after_the_mode_is_toggled(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 8);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();
    assert_eq!(
        backend.metadata_requests(),
        vec![ids[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(requests.len(), 2, "the open panel did not refetch");
    let listed = requests[1].clone();
    player.read_with(cx, |player, _| {
        assert_eq!(
            listed,
            player.queue_ids_for_test()[1..].to_vec(),
            "the panel refetched an order the queue does not hold"
        );
        assert_ne!(
            listed,
            ids[1..].to_vec(),
            "the panel refetched the list order"
        );
    });
}

/// Shuffle is a property of the queue policy, so it can be armed before there
/// is a queue. Arming it starts nothing.
#[gpui::test]
pub(super) async fn arming_shuffle_with_nothing_playing_starts_nothing(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    // Constructing the player sets the application's default gain, so the
    // claim is that arming the mode adds nothing to that.
    let calls = engine.calls();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert!(
        backend.asked().is_empty(),
        "arming the mode issued a request"
    );
    assert_eq!(engine.calls(), calls, "arming the mode reached the engine");
    player.read_with(cx, |player, _| {
        assert!(player.shuffle());
        assert_eq!(player.play_state(), PlayState::Paused);
        assert!(player.track().is_none());
        assert!(player.fault().is_none());
        assert!(player.queue_ids_for_test().is_empty());
    });

    // And the next list started is randomised.
    let ids = offered_ids(&backend, 32);
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_ne!(
            player.queue_ids_for_test(),
            ids.to_vec(),
            "the armed mode did not reach the next list"
        );
    });
}

/// «Слушать далее» while shuffled survives the restore: the inserted track is
/// still the entry immediately after the current one.
#[gpui::test]
pub(super) async fn a_track_queued_next_survives_turning_shuffle_off(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 8);
    backend.offer("later", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.clone(), 0, cx)));
    cx.run_until_parked();

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_next(track_with_id("later", Duration::from_secs(100)), cx)
        })
    });
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue_ids_for_test().get(1).map(String::as_str),
            Some("later")
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let queued = player.queue_ids_for_test();
        assert_eq!(
            queued.get(1).map(String::as_str),
            Some("later"),
            "the inserted track was lost with the shuffled order"
        );
        assert_eq!(queued.iter().filter(|id| *id == "later").count(), 1);
        assert_eq!(queued.len(), ids.len() + 1);
        // Everything else is back in the list's order.
        let rest: Vec<String> = queued[2..].to_vec();
        assert_eq!(rest, ids[1..].to_vec());
    });
}

/// The one-shot command is not the mode and is not affected by it: it still
/// begins a fresh order and starts playback.
///
/// The order it adopted is the only order that queue has ever had — a list
/// order was never handed to it — so a later shuffle-off leaves it in a random
/// order of the same ids, at the entry that is playing, rather than producing
/// the caller's list order. (`adopt_queue` permutes the tail of an already
/// permuted list once more, which is a permutation of a permutation and
/// changes nothing about the contract; the order restored is the one the
/// one-shot itself chose.)
#[gpui::test]
pub(super) async fn the_one_shot_shuffle_is_unaffected_by_the_mode(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    pin_shuffle_seed(cx, &player);
    let ids = offered_ids(&backend, 16);

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue_shuffled(ids.clone(), cx)));
    cx.run_until_parked();

    let adopted = player.read_with(cx, |player, _| player.queue_ids_for_test());
    assert_eq!(adopted.len(), ids.len());
    assert_eq!(backend.asked(), vec![adopted[0].clone()]);

    let calls = engine.calls();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_shuffle(cx)));
    cx.run_until_parked();

    assert_eq!(
        engine.calls(),
        calls,
        "turning the mode off stopped the music"
    );
    assert_eq!(
        backend.asked(),
        vec![adopted[0].clone()],
        "the toggle resolved a track"
    );
    player.read_with(cx, |player, _| {
        assert!(!player.shuffle());
        assert_eq!(player.play_state(), PlayState::Playing);

        let restored = player.queue_ids_for_test();
        assert_eq!(
            restored.first(),
            adopted.first(),
            "shuffle-off moved the entry that is playing"
        );
        assert_ne!(
            restored,
            ids.to_vec(),
            "shuffle-off produced a list order this queue was never given"
        );

        let mut sorted = restored.clone();
        sorted.sort();
        let mut expected = ids.to_vec();
        expected.sort();
        assert_eq!(sorted, expected, "the round trip lost or invented an id");
    });
}

/// The bar's own control, clicked through the window's real hit testing: the
/// handler that runs is the one the rendered element carries.
///
/// With no track loaded, because that is the state the design keeps the control
/// interactive in — shuffle is a property of the queue policy, not of what is
/// playing, and dim here means "off" and never "disabled".
#[gpui::test]
pub(super) async fn the_bars_shuffle_control_toggles_the_mode_with_nothing_playing(
    cx: &mut TestAppContext,
) {
    let (player, engine, backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);
    let calls = engine.calls();

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| assert!(!vm.shuffle()));

    click_selector(cx, "player-shuffle");
    vm.read_with(cx, |vm, _| {
        assert!(vm.shuffle(), "the click did not reach the shuffle command");
        assert!(vm.track().is_none());
    });
    assert!(backend.asked().is_empty(), "the click resolved a track");
    assert_eq!(engine.calls(), calls, "the click reached the audio engine");

    click_selector(cx, "player-shuffle");
    vm.read_with(cx, |vm, _| {
        assert!(!vm.shuffle(), "the control did not toggle back")
    });
}

/// `Слушать далее` on a whole list interrupts nothing.
///
/// What is playing keeps playing, at the position it was at, and the inserted
/// ids are what the transport reaches next — in the order they were handed
/// over, which is the claim a loop over `play_next` would break.
#[gpui::test]
pub(super) async fn queueing_a_list_next_does_not_interrupt_what_is_playing(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend) = wired_player(cx);
    let playing = offered_ids(&backend, 3);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(playing.clone(), 0, cx)));
    cx.run_until_parked();

    let held = player.read_with(cx, |player, _| {
        (
            player.track().map(|track| track.id.clone()),
            player.position(),
            player.play_state(),
        )
    });
    let resolved_before = backend.asked().len();

    let inserted: Rc<[String]> = Rc::from(["x".to_string(), "y".to_string()]);
    for id in inserted.iter() {
        backend.offer(id, PlaybackLimit::Full);
    }

    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(inserted.clone(), cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked().len(),
        resolved_before,
        "queueing a list next resolved a track, so it started something"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            (
                player.track().map(|track| track.id.clone()),
                player.position(),
                player.play_state()
            ),
            held,
            "queueing a list next moved the transport"
        );
        assert_eq!(
            player.upcoming_count(),
            4,
            "the inserted list is not in the queue"
        );
    });

    // In order, and in front of what was going to follow.
    for expected in ["x", "y", "t1"] {
        cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
        cx.run_until_parked();
        assert_eq!(
            backend.asked().last().map(String::as_str),
            Some(expected),
            "the insertion did not land in front of the rest of the queue, in its own order"
        );
    }
}

/// With nothing playing there is no entry for the list to be *next* after, so
/// it starts instead — the same exception `play_next` makes, and for the same
/// reason: a menu item that reports success and changes nothing is a defect.
#[gpui::test]
pub(super) async fn queueing_a_list_next_with_an_empty_queue_starts_it(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let ids = offered_ids(&backend, 3);

    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(ids.clone(), cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.asked(),
        vec![ids[0].clone()],
        "an empty queue did not start the list at its first track"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.upcoming_count(), ids.len() - 1);
    });
}

/// The panel's metadata is a page cache of `upcoming()`, so an insertion in the
/// middle of it invalidates every entry after the insertion point. It is
/// dropped and refetched rather than shown against the wrong tracks.
#[gpui::test]
pub(super) async fn queueing_a_list_next_refetches_the_open_queue_panel(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let playing = offered_ids(&backend, 4);

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(playing.clone(), 0, cx)));
    cx.run_until_parked();
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.metadata_requests(),
        vec![playing[1..].to_vec()],
        "the panel did not fetch the list's tail to begin with"
    );

    let inserted: Rc<[String]> = Rc::from(["x".to_string(), "y".to_string()]);
    cx.update(|cx| player.update(cx, |player, cx| player.play_next_all(inserted, cx)));
    cx.run_until_parked();

    let requests = backend.metadata_requests();
    assert_eq!(
        requests.len(),
        2,
        "the open panel did not refetch after the insertion, so it is listing stale titles"
    );
    assert_eq!(
        requests[1],
        vec![
            "x".to_string(),
            "y".to_string(),
            "t1".to_string(),
            "t2".to_string(),
            "t3".to_string()
        ],
        "the refetch did not describe the queue the insertion produced"
    );
}

/// A track that has stopped — here, the end of a preview — is not "held" any
/// more: the next click on it must start it over rather than resume nothing.
#[gpui::test]
pub(super) async fn activating_a_finished_track_starts_it_again(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer(
        "a",
        PlaybackLimit::Preview {
            duration: Duration::from_secs(30),
        },
    );

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    engine.emit(audio::AudioEvent::EndOfTrack {
        reason: audio::EndReason::Bound,
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(backend.asked(), vec!["a".to_string(), "a".to_string()]);
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

// An end-to-end test of the *real* engine against the *real* service does not
// belong in this file, and the attempt is worth recording so nobody spends the
// afternoon again.
//
// `#[gpui::test]` runs on a deterministic executor. Waiting for real network and
// real decoding needs `cx.executor().allow_parking()`, and once parking is
// allowed `run_until_parked` never returns: the position tick reschedules itself
// every 250 ms, so the executor is never idle and there is nothing to park on.
// That is not a flaw in the tick — it is what a tick is — so the test harness is
// the wrong tool.
//
// The real path is covered where each piece can actually be exercised:
//
//   * `cargo test -p audio -- --ignored` plays a remote stream through `rodio`
//     and a real device, and asserts the position advances, a pause holds it, a
//     backward seek lands and a bound stops the audio.
//   * `cargo test -p ymapi --test live_stream -- --ignored` resolves real
//     streams, records what the service offers per tier, and proves the signed
//     URL serves a ranged request.
//   * The seam between them — this ViewModel — is covered above against a fake
//     engine and a fake backend, which is the only way the fault paths, the
//     preview bound and queue advance are reachable at all.
//   * The three together are verified by hand with `cargo run -p desktop`, which
//     is recorded in the change's `tasks.md`.

/// A stream that will not resolve is a fault, and the next activation that works
/// clears it. The transport is never disabled by one.
#[gpui::test]
pub(super) async fn a_fault_clears_on_the_next_successful_activation(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    // "b" is offered; "a" is not, so resolving it fails.
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
        assert_eq!(player.play_state(), PlayState::Paused);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert!(player.fault().is_none());
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// An activation that resolves metadata but no stream is a fault too — the
/// difference between "no such track" and "no stream for this track" is not a
/// difference the user can act on.
#[gpui::test]
pub(super) async fn a_missing_stream_faults(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer_without_stream("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert!(engine.last_play().is_none());
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.fault(),
            Some(crate::model::PlaybackFault::NotStarted)
        );
    });
}

/// The stored preference alone does not buy the high tier: it survives a
/// sign-out, so entitlement has to agree.
#[gpui::test]
pub(super) async fn quality_follows_entitlement_not_only_the_preference(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    // Anonymous, preference on by default.
    cx.update(|cx| {
        assert!(
            PreferencesVm::global(cx)
                .read(cx)
                .preferences()
                .high_quality,
            "the design draws quality on"
        );
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();

    assert_eq!(backend.qualities(), vec![StreamQuality::Standard]);

    // With Plus, the same preference now means the high tier. A different
    // track: re-activating the loaded one is a toggle, not a fetch.
    backend.offer("b", PlaybackLimit::Full);
    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("b", cx)));
    cx.run_until_parked();

    assert_eq!(
        backend.qualities(),
        vec![StreamQuality::Standard, StreamQuality::High]
    );
}

/// Signing out stops the sound. Signing *in* does not, and neither does being
/// anonymous — a guest is a legitimate listener of previews.
#[gpui::test]
pub(super) async fn signing_out_stops_playback(cx: &mut TestAppContext) {
    let (player, engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.watch_session(cx)));

    // A guest plays a preview: nothing stops it.
    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Playing);
    });

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx);
        });
    });
    cx.run_until_parked();
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.play_state(),
            PlayState::Playing,
            "signing in stopped playback"
        );
    });

    cx.update(|cx| SessionVm::global(cx).update(cx, |session, cx| session.sign_out(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
    });
    assert!(engine.calls().contains(&audio::Call::Stop));
}

/// Repeat cycles between the two reachable modes, and `is_on` is what the tint
/// reads.
#[gpui::test]
pub(super) async fn repeat_cycles_and_changes_its_tint(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::Off);
        assert!(!player.repeat().is_on());
    });

    cx.update(|cx| player.update(cx, |player, cx| player.cycle_repeat(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::All);
        assert!(player.repeat().is_on());
    });

    cx.update(|cx| player.update(cx, |player, cx| player.cycle_repeat(cx)));
    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::Off);
    });
}

#[gpui::test]
pub(super) async fn the_queue_button_toggles_queue_visibility(cx: &mut TestAppContext) {
    let player = cx.update(|cx| cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new())));

    player.read_with(cx, |player, _| assert!(!player.queue_visible()));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    player.read_with(cx, |player, _| assert!(player.queue_visible()));

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    player.read_with(cx, |player, _| assert!(!player.queue_visible()));

    // And an outside click closes it without reopening it.
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.close_queue(cx)));
    player.read_with(cx, |player, _| assert!(!player.queue_visible()));
}

/// The panel has three states, not two: nothing queued, ids queued whose titles
/// have not arrived, and rows. None of the three is worded as a failure.
#[gpui::test]
pub(super) async fn the_queue_panel_tells_empty_apart_from_still_loading(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);

    player.read_with(cx, |player, _| {
        assert!(player.queue().is_empty());
        assert_eq!(player.upcoming_count(), 0, "nothing is queued yet");
    });

    // Three ids queued, none of their metadata fetched: the panel must not claim
    // the queue is empty.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });

    player.read_with(cx, |player, _| {
        assert_eq!(player.upcoming_count(), 2, "two ids follow the current one");
        assert!(
            player.queue().is_empty(),
            "their titles have not been fetched, and activation must not pay for them"
        );
    });

    assert_eq!(QUEUE_TITLE, "Очередь");
    assert_eq!(QUEUE_EMPTY, "Очередь пуста");
    assert_eq!(QUEUE_LOADING, "Загружаем очередь");

    for copy in [QUEUE_EMPTY, QUEUE_LOADING] {
        let copy = copy.to_lowercase();
        for stem in ["ошиб", "сбой", "не удалось", "отказ", "авари"] {
            assert!(!copy.contains(stem), "{copy:?} contains {stem:?}");
        }
    }

    // Opening the panel is what pays for the titles.
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.queue().len(), 2, "the panel filled in its rows");
    });
}

/// Opening the panel buys one page of titles, not a library's worth.
///
/// The panel is a few rows tall and the queue is whatever started it — a
/// play-all over the test account is 1369 upcoming ids. Asking for all of them
/// to fill a surface that shows a handful is a request nobody reads.
#[gpui::test]
pub(super) async fn the_queue_fetch_is_capped(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackLimit::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            1369,
            "the queue itself must still hold every id"
        );
    });

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let sizes = backend.metadata_request_sizes();
    assert_eq!(
        sizes.len(),
        1,
        "opening the panel made more than one request"
    );
    assert_eq!(
        sizes[0],
        crate::viewmodel::QUEUE_PAGE,
        "opening the panel asked for more than one page"
    );

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.queue().len(),
            crate::viewmodel::QUEUE_PAGE,
            "the panel built more rows than it fetched"
        );
    });
}

/// Reaching the end of the fetched rows buys the next page, and only one.
#[gpui::test]
pub(super) async fn scrolling_the_queue_panel_buys_the_next_page(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackLimit::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.extend_queue(cx)));
    cx.run_until_parked();

    let sizes = backend.metadata_request_sizes();
    assert_eq!(sizes.len(), 2, "extending did not make exactly one request");
    assert_eq!(sizes[1], crate::viewmodel::QUEUE_PAGE * 2);

    // A wheel burst is many events; the guard makes all but the first a no-op.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.extend_queue(cx);
            player.extend_queue(cx);
        })
    });
    cx.run_until_parked();

    assert_eq!(
        backend.metadata_request_sizes().len(),
        3,
        "a repeated extend asked twice for the same page"
    );
}

/// A queue shortened by the page bound is not an empty queue, and the panel must
/// not say it is.
#[gpui::test]
pub(super) async fn a_capped_queue_is_not_an_empty_queue(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("0", PlaybackLimit::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The empty line is keyed off `upcoming_count`, not off the rows, which
        // is what keeps a paged queue from reading as an empty one.
        assert_ne!(player.upcoming_count(), 0, "a paged queue reported empty");
        assert!(!player.queue().is_empty(), "the panel has rows to show");
        assert!(
            player.queue().len() < player.upcoming_count(),
            "this test is meaningless unless the fetch is actually bounded"
        );
    });
}

/// Advancing the queue re-pages from the new position rather than showing the
/// track that just started as still upcoming.
#[gpui::test]
pub(super) async fn advancing_the_queue_repages_the_panel(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    for id in ["a", "b", "c"] {
        backend.offer(id, PlaybackLimit::Full);
    }
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    let ids: Vec<String> = ["a", "b", "c"].iter().map(ToString::to_string).collect();
    cx.update(|cx| player.update(cx, |player, cx| player.play_queue(ids.into(), 0, cx)));
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.upcoming_count(), 2);
        assert_eq!(player.queue().len(), 2);
    });

    cx.update(|cx| player.update(cx, |player, cx| player.next_track(cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.upcoming_count(),
            1,
            "one track follows the second entry"
        );
        assert_eq!(
            player.queue().len(),
            1,
            "the panel still described the previous position"
        );
    });
}

/// The player bar reads the queue rows in `render`, so the accessor must hand
/// out a handle rather than a copy.
///
/// Pinned on the refcount because a copying accessor looks identical on screen
/// and differs only in cost — and it was deep-copying every queued summary and
/// all of its strings on every frame, whether or not the panel was open. A
/// play-all over the test account's 1370 liked tracks makes that list 1369
/// summaries.
#[gpui::test]
pub(super) async fn the_bar_reads_the_queue_rows_without_copying_them(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    backend.offer("a", PlaybackLimit::Full);
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
        })
    });
    cx.update(|cx| player.update(cx, |player, cx| player.toggle_queue(cx)));
    cx.run_until_parked();

    let first = player.read_with(cx, |player, _| player.queue());
    let second = player.read_with(cx, |player, _| player.queue());

    assert_eq!(first.len(), 2, "the panel filled in its rows");
    assert!(
        std::rc::Rc::ptr_eq(&first, &second),
        "the queue accessor copied its rows instead of sharing one allocation"
    );

    // The shape of the render path: one read per frame, and sixty of them cost
    // sixty refcount bumps rather than sixty copies of the list.
    let per_frame: Vec<_> = (0..60)
        .map(|_| player.read_with(cx, |player, _| player.queue()))
        .collect();

    assert!(
        per_frame
            .iter()
            .all(|rows| std::rc::Rc::ptr_eq(rows, &first)),
        "a frame got its own copy of the queue rows"
    );
}

/// The queue panel open on screen, with two rows fetched and the bar drawing
/// them.
///
/// Takes the session and the liked set exactly as the caller left them: the
/// panel's hearts are a function of those two and nothing else, so the tests
/// below differ only in what they installed before calling this. The window is
/// opened last, for the same reason `search_with_one_result` opens it last —
/// a `Player` that rendered before the likes global existed would panic on its
/// first frame.
pub(super) fn queue_panel_on_screen<'a>(
    cx: &'a mut TestAppContext,
    player: Entity<PlayerVm>,
    backend: &Rc<FakeBackend>,
) -> &'a mut VisualTestContext {
    backend.offer("a", PlaybackLimit::Full);
    *backend.metadata.borrow_mut() = vec![
        track_with_id("b", Duration::from_secs(180)),
        track_with_id("c", Duration::from_secs(200)),
    ];

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(
                vec!["a".to_string(), "b".to_string(), "c".to_string()].into(),
                0,
                cx,
            );
            // Opening the panel is what pays for the titles the rows are built
            // from.
            player.toggle_queue(cx);
        });
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    cx
}

/// The queue panel's rows carry the same heart every other surface draws: it
/// reads the shared set and its click writes back to it.
///
/// Driven by clicking the heart the panel really painted rather than by calling
/// the command, so the callback that runs is the one `queue_panel` attached —
/// a row built with `TrailingControl::Absent`, or one wired to nothing, paints
/// no bounds for `click_selector` to find and fails here.
#[gpui::test]
pub(super) async fn the_queue_panels_heart_reads_and_writes_the_shared_set(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    // "c" is in the set and "b" is not, so the row this clicks is drawn unliked
    // and its click is a like rather than an unlike.
    likes_backend.answer_with(&["c"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    let cx = queue_panel_on_screen(cx, player.clone(), &backend);
    let likes = cx.update(|_, cx| LikesVm::global(cx));

    // The bar asked for the set itself, with nobody here calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["c".to_string()],
            "opening the panel with a signed-in session did not load the liked set"
        );
    });

    click_selector(cx, "queue-b-trailing");

    assert_eq!(
        likes_backend.mutations(),
        vec![("b".to_string(), true)],
        "the queue row's heart did not ask for the like"
    );
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("b"),
            "a like made from the queue panel is not in the set every other \
             surface reads"
        );
        assert!(
            likes.liked().contains("c"),
            "the queue panel's like disturbed the rest of the set"
        );
    });

    // The heart and the row are separate targets: liking a queued track must
    // not also skip to it.
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some("a".to_string()),
            "liking a queued track skipped to it"
        );
    });

    // And the second click is the opposite intent, which is what makes this a
    // toggle rather than a like button.
    click_selector(cx, "queue-b-trailing");

    assert_eq!(
        likes_backend.mutations(),
        vec![("b".to_string(), true), ("b".to_string(), false)],
        "the second click on the queue row's heart did not ask for the unlike"
    );
}

/// An anonymous session gets no heart in the queue panel — no heart at all,
/// not a heart without a handler.
///
/// Asserted through the rendered row, because that is the only place the
/// difference shows: `TrackRow` paints a `debug_selector` on its trailing
/// control, so the absence this requires is exactly the selector finding no
/// bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found.
#[gpui::test]
pub(super) async fn an_anonymous_queue_row_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["b"]);

    let cx = queue_panel_on_screen(cx, player, &backend);

    assert!(
        cx.debug_bounds("queue-b-trailing").is_none(),
        "an anonymous session was drawn a like control in the queue panel"
    );

    // The other half of the same rule: signing in brings it back with no
    // re-navigation and without reopening the panel.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("queue-b-trailing").is_some(),
        "signing in did not bring the queue panel's like control back, so the \
         anonymous assertion above proves nothing"
    );
}

/// The panel's per-frame row count stays bounded as its pages accumulate.
///
/// This is the only check that catches the queue list silently regressing to a
/// full build, and it is the reason the list is windowed at all: a play-all
/// over the liked collection paged its way to hundreds of fetched titles, and
/// the panel laid out a `TrackRow` — cover, hover ramp and heart — for every
/// one of them on every frame it was open, which is the same cost that froze
/// Collection before its own list was windowed.
#[gpui::test]
pub(super) async fn the_queue_panel_builds_a_bounded_number_of_rows(cx: &mut TestAppContext) {
    let (player, _engine, backend) = wired_player(cx);
    likes_for_search(cx);
    cx.update(gpui_component::init);
    backend.offer("0", PlaybackLimit::Full);

    let ids: Vec<String> = (0..1370).map(|n| n.to_string()).collect();
    *backend.metadata.borrow_mut() = ids
        .iter()
        .map(|id| track_with_id(id, Duration::from_secs(200)))
        .collect();

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(ids.into(), 0, cx);
            player.toggle_queue(cx);
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let at_one_page = view.read_with(cx, |view, _| view.queue_built_rows());
    assert!(
        at_one_page > 0,
        "the builder was never asked for a row, so this test is measuring nothing"
    );

    // Four more pages fetched, which is what a scroll through the panel buys.
    for _ in 0..4 {
        cx.update(|_, cx| vm.update(cx, |vm, cx| vm.extend_queue(cx)));
        cx.run_until_parked();
    }

    vm.read_with(cx, |vm, _| {
        assert!(
            vm.queue().len() > crate::viewmodel::QUEUE_PAGE,
            "the pages did not accumulate, so the count below proves nothing"
        );
    });

    let at_five_pages = view.read_with(cx, |view, _| view.queue_built_rows());
    assert!(
        at_five_pages < 30,
        "the panel built {at_five_pages} rows for an area that can show about \
         six — the window bound is gone"
    );
    assert_eq!(
        at_one_page, at_five_pages,
        "the fetched rows grew and the per-frame row count went from \
         {at_one_page} to {at_five_pages} — the cost is a function of the queue \
         rather than of the panel"
    );
}

/// A liked set that failed to load draws no heart in the queue panel.
///
/// The defect this pins is a heart that is clickable and permanently dead:
/// `LikesVm::toggle` is a silent no-op against a set that is not `Loaded`, and
/// the bar's `ensure_likes_loaded` returns early once the set has `Failed`, so
/// one failed fetch would leave every queue row for the rest of the session
/// with a pointer cursor, a hover ramp and a click that went nowhere.
#[gpui::test]
pub(super) async fn a_failed_liked_set_draws_no_like_control_in_the_queue_panel(
    cx: &mut TestAppContext,
) {
    let (player, _engine, backend) = wired_player(cx);
    failing_likes(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });
    });

    let cx = queue_panel_on_screen(cx, player, &backend);

    // The bar's own `ensure_likes_loaded` issued the fetch, and it failed.
    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the liked set did not reach its failed state, so this test is not \
             about a failed set"
        );
    });

    assert!(
        cx.debug_bounds("queue-b-trailing").is_none(),
        "a failed liked set still drew hearts in the queue panel, which no \
         click can act on"
    );
}

// --- The dislike and the transport ------------------------------------------

/// A player wired to fakes, with an authenticated session and both opinion sets
/// loaded and empty.
///
/// `wired_player` installs the session those commands read; the likes global is
/// installed afterwards the way [`likes_for_search`] installs it, so the session
/// under test is not replaced underneath the player.
pub(super) fn player_with_likes(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Rc<FakeBackend>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(Vec::new(), cx);
        });
        likes
    });

    (player, backend, likes, likes_backend)
}

/// [`player_with_likes`], but the disliked set never answered.
///
/// The state a failed or still-pending dislike fetch leaves behind, and the one
/// the skip has to be safe over: `LikesVm::set_disliked` records nothing against
/// a set that is not `Loaded`.
pub(super) fn player_with_unloaded_dislikes(
    cx: &mut TestAppContext,
) -> (
    Entity<PlayerVm>,
    Rc<FakeBackend>,
    Entity<LikesVm>,
    Rc<FakeLikes>,
) {
    let (player, _engine, backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| likes.load_for_test(Vec::new(), cx));
        likes
    });

    (player, backend, likes, likes_backend)
}

/// Disliking the track the player holds moves the transport on: a control that
/// agrees the user does not want to hear this track and then keeps playing it
/// contradicts itself.
#[gpui::test]
pub(super) async fn disliking_the_playing_track_advances_the_queue(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("a", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("b"),
            "the disliked track is still loaded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("a"),
            "the dislike was not recorded"
        );
    });
}

/// The advance goes through `next_track`, so the end of a non-repeating queue
/// stops playback — which is the right answer and is not a failure.
#[gpui::test]
pub(super) async fn disliking_the_last_track_of_a_queue_stops_without_a_fault(
    cx: &mut TestAppContext,
) {
    let (player, backend, _likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.play_state(), PlayState::Paused);
        assert_eq!(
            player.fault(),
            None,
            "reaching the end of the queue was reported as a failure"
        );
    });
}

/// Repeat decides the wrap, because the advance is the Next control's own
/// command and not a second copy of the rule.
#[gpui::test]
pub(super) async fn repeat_decides_the_wrap_when_the_last_track_is_disliked(
    cx: &mut TestAppContext,
) {
    let (player, backend, _likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 1, cx);
            // `Off` → `All`: repeat the whole queue.
            player.cycle_repeat(cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("b", cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.repeat(), RepeatMode::All);
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport did not wrap to the first entry"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A dislike from a menu three screens away records the opinion and moves
/// nothing.
#[gpui::test]
pub(super) async fn disliking_a_track_that_is_not_playing_moves_nothing(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("z", true, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(player.track().map(|track| track.id.as_str()), Some("a"));
        assert_eq!(player.play_state(), PlayState::Playing);
        assert_eq!(player.upcoming_count(), 1, "the queue position moved");
    });
    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("z")));
}

/// Removing a dislike is not a statement about what should play next.
#[gpui::test]
pub(super) async fn removing_a_dislike_does_not_advance(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        likes.update(cx, |likes, cx| {
            likes.load_dislikes_for_test(vec!["a".to_string()], cx);
        });
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.toggle_track_disliked("a", cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().contains("a"),
            "the dislike was not removed"
        );
    });
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "removing a dislike advanced the transport"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// A dislike the set could not record must not take the music away.
///
/// The skip used to fire on the caller's *intent*. `LikesVm::set_disliked` is a
/// no-op against a set that is `Idle`, `Loading` or `Failed` — which the menu
/// could reach while the liked set stood loaded — so the track was skipped and
/// nothing at all was written down.
#[gpui::test]
pub(super) async fn a_dislike_the_set_cannot_record_moves_nothing(cx: &mut TestAppContext) {
    let (player, backend, likes, likes_backend) = player_with_unloaded_dislikes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().is_loaded(),
            "the fixture did not reach the state under test"
        );
        assert!(!likes.disliked().contains("a"));
    });
    assert!(
        likes_backend.dislike_mutations().is_empty(),
        "a set that cannot record asked the service anyway"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport advanced on a dislike that was never recorded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// `Не нравится` on a track that is already disliked records nothing, so it
/// moves nothing either.
#[gpui::test]
pub(super) async fn disliking_an_already_disliked_playing_track_moves_nothing(
    cx: &mut TestAppContext,
) {
    let (player, backend, likes, likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        likes.update(cx, |likes, cx| {
            likes.load_dislikes_for_test(vec!["a".to_string()], cx);
        });
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // The menu's named outcome, not the bar's toggle: `Не нравится` on an
    // already-disliked track asks for the state it is already in.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    assert!(
        likes_backend.dislike_mutations().is_empty(),
        "a no-change dislike asked the service for something"
    );
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.as_str()),
            Some("a"),
            "the transport advanced while nothing was recorded"
        );
        assert_eq!(player.play_state(), PlayState::Playing);
    });
}

/// The skip is keyed to the **loaded** track, not to the queue's cursor.
///
/// `show_track` puts a track in the bar without moving the queue, so the two can
/// name different ids. Disliking the id the queue happens to stand on, while the
/// bar holds another, must move nothing: there is no "this track" to skip past.
#[gpui::test]
pub(super) async fn a_dislike_is_keyed_to_the_loaded_track_not_the_queue(cx: &mut TestAppContext) {
    let (player, backend, likes, _likes_backend) = player_with_likes(cx);
    backend.offer("a", PlaybackLimit::Full);
    backend.offer("b", PlaybackLimit::Full);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.play_queue(vec!["a".to_string(), "b".to_string()].into(), 0, cx);
        })
    });
    cx.run_until_parked();

    // The bar now holds a track the queue knows nothing about.
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.show_track(summary("Хмурый", Some(240)), cx)
        })
    });
    cx.run_until_parked();

    let shown = player.read_with(cx, |player, _| {
        player.track().map(|track| track.id.clone()).unwrap()
    });
    assert_ne!(shown, "a", "the fixture did not reach the state under test");

    // The queue's own current id, which is no longer what the bar holds.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked("a", true, cx)));
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(shown.clone()),
            "a dislike of a track the bar is not holding moved the transport"
        );
    });
    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains("a")));

    // And the loaded track itself, which the queue is not standing on: recorded,
    // and still nothing to advance past.
    cx.update(|cx| player.update(cx, |player, cx| player.set_track_disliked(&shown, true, cx)));
    cx.run_until_parked();

    likes.read_with(cx, |likes, _| assert!(likes.disliked().contains(&shown)));
    player.read_with(cx, |player, _| {
        assert_eq!(
            player.track().map(|track| track.id.clone()),
            Some(shown),
            "a queue standing somewhere else was advanced anyway"
        );
    });
}

// --- The player bar's like control ------------------------------------------

/// With nothing loaded there is nothing to like, so the bar draws no control at
/// all.
///
/// Absent rather than inert: an empty bar showing a heart would offer an action
/// against a track that does not exist. The guard is a pure function precisely
/// so absence is assertable — a test that rendered the bar could only ever check
/// that *something* was drawn.
#[gpui::test]
pub(super) async fn the_player_bar_has_no_like_control_without_a_track(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(None, true, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "the empty player bar offered a like"
    );

    // The liked set cannot conjure a control either: no track outranks it.
    assert_eq!(
        crate::features::like_control(
            None,
            true,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Absent
    );
}

/// An anonymous session has no library to put a track in, so the bar draws no
/// control — not a dimmed one, not a disabled one, none.
#[gpui::test]
pub(super) async fn the_player_bar_has_no_like_control_for_an_anonymous_session(
    _cx: &mut TestAppContext,
) {
    assert_eq!(
        crate::features::like_control(Some("a"), false, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Absent,
        "an anonymous session was offered a like"
    );

    // A stale liked set left over from a previous account does not bring it
    // back either, which is what makes signing out safe.
    assert_eq!(
        crate::features::like_control(
            Some("a"),
            false,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Absent
    );
}

/// A loaded track on an authenticated session gets the control, and the liked
/// flag chooses its state rather than its existence.
#[gpui::test]
pub(super) async fn the_player_bar_draws_the_like_control_in_both_states(_cx: &mut TestAppContext) {
    assert_eq!(
        crate::features::like_control(
            Some("a"),
            true,
            &model::TrackIdSet::loaded(vec!["b".to_string()])
        ),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: false,
        }
    );

    assert_eq!(
        crate::features::like_control(
            Some("a"),
            true,
            &model::TrackIdSet::loaded(vec!["a".to_string()])
        ),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: true,
        }
    );
}

/// A liked set that is not loaded gets no control either, whatever it says
/// about membership.
///
/// The third absence, beside "no track" and "anonymous", and the one the defect
/// was about: `LikesVm::toggle` needs a `Loaded` set to flip, so a heart drawn
/// over `Idle`, `Loading` or `Failed` is a heart every click falls through. A
/// pure function is what lets the three be asserted at all — `contains` answers
/// `false` for all of them, so a decision taken from a pre-computed flag could
/// not tell them apart from a loaded set the track is simply not in.
#[gpui::test]
pub(super) async fn the_player_bar_has_no_like_control_until_the_liked_set_loads(
    _cx: &mut TestAppContext,
) {
    for state in [
        model::TrackIdSet::Idle,
        model::TrackIdSet::Loading,
        model::TrackIdSet::Failed,
    ] {
        assert_eq!(
            crate::features::like_control(Some("a"), true, &state),
            crate::features::LikeControl::Absent,
            "{state:?} drew a like control no click can act on"
        );
    }

    // And the loaded set is what brings it back, including a loaded set this
    // track is not in — which is the state that must stay distinguishable from
    // the three above.
    assert_eq!(
        crate::features::like_control(Some("a"), true, &model::TrackIdSet::loaded(Vec::new())),
        crate::features::LikeControl::Present {
            id: "a".to_string(),
            liked: false,
        },
        "a loaded set was treated as an unloaded one"
    );
}

/// The same rule through the rendered bar: a failed liked-id fetch leaves no
/// heart in the player bar for the rest of the session.
///
/// Rendered rather than derived, because the guard and the paint used to
/// disagree — the bar's own heart carries a `debug_selector`, so absence is the
/// selector finding no bounds. The positive half is
/// `the_player_bars_heart_reads_and_writes_the_shared_set`, which clicks that
/// same selector and would fail if it never painted.
#[gpui::test]
pub(super) async fn a_failed_liked_set_draws_no_like_control_in_the_player_bar(
    cx: &mut TestAppContext,
) {
    let session = cx.update(|cx| {
        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session.clone(), cx);
        session
    });
    failing_likes(cx);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because "no track" is a different absence and would make
        // this pass for the wrong reason.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let likes = cx.update(|_, cx| LikesVm::global(cx));
    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().has_failed(),
            "the bar never asked for the liked set, so this test is not about a \
             failed one"
        );
    });

    assert!(
        cx.debug_bounds("player-like").is_none(),
        "a failed liked set still drew the bar's heart, which no click can act on"
    );
}

/// The bar's heart reads the shared set and its click writes back to it, so a
/// like made here is the same like every other surface draws.
///
/// Driven by clicking the heart the bar paints, not by calling the command: the
/// callback that runs is the one `render` attached, so a gutted `toggle_like`
/// or a heart wired to another of the bar's methods fails here. Calling
/// `LikesVm::toggle` by hand asserts the ViewModel and nothing about the bar.
#[gpui::test]
pub(super) async fn the_player_bars_heart_reads_and_writes_the_shared_set(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["a"]);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        // A track, because the bar draws no heart for an empty transport.
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    // What `Render` derives before the click: the loaded track's id, the
    // session and the set. "42" is outside the answered set, so the heart is
    // drawn unliked and the click is a like rather than an unlike.
    let control = likes.read_with(cx, |likes, _| {
        crate::features::like_control(Some("42"), true, likes.liked())
    });
    assert_eq!(
        control,
        crate::features::LikeControl::Present {
            id: "42".to_string(),
            liked: false,
        },
        "a track outside the set drew as liked"
    );

    click_selector(cx, "player-like");

    assert_eq!(
        backend.mutations(),
        [("42".to_string(), true)],
        "clicking the bar's heart did not ask for the like"
    );
    likes.read_with(cx, |likes, _| {
        assert!(likes.liked().contains("42"), "the bar's like did not land");
        assert!(
            likes.liked().contains("a"),
            "the bar's like disturbed the set"
        );
    });

    // And the second click is the opposite intent, which is what makes this a
    // toggle rather than a like button.
    click_selector(cx, "player-like");

    assert_eq!(
        backend.mutations(),
        [("42".to_string(), true), ("42".to_string(), false)],
        "the second click did not ask for the unlike"
    );
    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.liked().contains("42"),
            "the bar's second click left the track liked"
        );
    });
}

// --- The redesigned bar (`player-bar-layout`) -------------------------------

/// The line under the title is decided by one pure function, so the precedence
/// is checkable with no window at all.
#[gpui::test]
pub(super) async fn the_secondary_line_prefers_the_fault_then_the_artists(
    _cx: &mut TestAppContext,
) {
    use crate::features::secondary_line;
    use crate::model::PlaybackFault;

    assert_eq!(secondary_line(Some("Лауд"), None), "Лауд");
    assert_eq!(secondary_line(None, None), crate::features::EMPTY_ARTIST);
    assert_eq!(
        secondary_line(None, Some(PlaybackFault::NoOutput)),
        PlaybackFault::NoOutput.message()
    );
    // The case the slot exists for: something did not work, and the artists are
    // not what the user needs to read while it has not.
    assert_eq!(
        secondary_line(Some("Лауд"), Some(PlaybackFault::NotStarted)),
        PlaybackFault::NotStarted.message(),
        "the artists hid a failure"
    );
}

/// A guest gets the whole Output cluster, and no pill anywhere.
///
/// The notice the bar used to draw in this state is gone: the design's guest
/// board is pixel-identical to its playing board. What replaces the pill is
/// nothing — the 30-second clamp stays in `PlayerVm::seekable_to` and is never
/// narrated.
#[gpui::test]
pub(super) async fn the_bar_draws_the_output_cluster_for_a_guest(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.record_playback_limit(
                PlaybackLimit::Preview {
                    duration: Duration::from_secs(30),
                },
                cx,
            )
        });
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(PlaybackLimit::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        });
    });

    session.read_with(cx, |session, _| {
        assert!(
            !session.is_authenticated(),
            "an authenticated session is not the guest this is about"
        );
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-volume").is_some(),
        "a guest's bar drew no volume track, so something took the cluster's place"
    );
    assert!(
        cx.debug_bounds("player-queue").is_some(),
        "a guest's bar drew no queue button"
    );
}

/// A fault is stated in the artist line and costs no geometry: the Output
/// cluster's painted box is identical before and after.
#[gpui::test]
pub(super) async fn a_fault_takes_the_artist_line_and_moves_nothing(cx: &mut TestAppContext) {
    use crate::features::secondary_line;

    let (player, _engine, backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);
    backend.offer("a", PlaybackLimit::Full);

    cx.update(|cx| player.update(cx, |player, cx| player.load_track("a", cx)));

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let (artists, fault) = vm.read_with(cx, |vm, _| {
        (vm.track().map(|track| track.artists.clone()), vm.fault())
    });
    assert!(
        fault.is_none(),
        "the unfaulted frame already carried a fault"
    );
    assert_eq!(
        secondary_line(artists.as_deref(), fault),
        artists.as_deref().expect("a loaded track"),
        "the unfaulted line did not read the artists"
    );

    let before = cx
        .debug_bounds("player-queue")
        .expect("the cluster painted nothing before the fault");

    // A track whose metadata resolves and whose stream does not.
    backend.offer_without_stream("b", PlaybackLimit::Full);
    cx.update(|_, cx| vm.update(cx, |vm, cx| vm.load_track("b", cx)));
    cx.run_until_parked();

    let (artists, fault) = vm.read_with(cx, |vm, _| {
        (vm.track().map(|track| track.artists.clone()), vm.fault())
    });
    let fault = fault.expect("a stream that will not resolve is a fault");
    assert_eq!(
        secondary_line(artists.as_deref(), Some(fault)),
        fault.message(),
        "the fault did not reach the artist line"
    );

    assert_eq!(
        cx.debug_bounds("player-queue")
            .expect("the cluster disappeared under a fault"),
        before,
        "the fault moved the Output cluster, which is what the pill did"
    );
}

/// The heart is the transport's last control, not NowPlaying's — and it is
/// absent, with the dislike glyph, for a session that cannot like anything.
#[gpui::test]
pub(super) async fn the_transport_holds_the_like_control(cx: &mut TestAppContext) {
    let (likes, session, backend) = likes_vm(cx);
    backend.answer_with(&["42"]);

    let player_vm = cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
        player
    });

    {
        let (_, cx) = cx.add_window_view({
            let player_vm = player_vm.clone();
            move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
        });
        cx.run_until_parked();

        let heart = cx
            .debug_bounds("player-like")
            .expect("a liked track in an authenticated session drew no heart");
        let play = cx
            .debug_bounds("player-play")
            .expect("the transport drew no play button");
        let queue = cx
            .debug_bounds("player-queue")
            .expect("the Output cluster drew no queue button");

        // Between the play button and the Output cluster is the transport's own
        // span. NowPlaying is entirely to the *left* of the play button, which is
        // where this heart used to be.
        assert!(
            heart.center().x > play.center().x,
            "the heart is left of the play button, so it is still in NowPlaying"
        );
        assert!(
            heart.center().x < queue.origin.x,
            "the heart escaped the transport into the Output cluster"
        );

        // The other half: an anonymous session draws neither the heart nor the
        // dislike glyph, and the two are one decision rather than two.
        cx.update(|_, cx| {
            SessionVm::global(cx).update(cx, |session, cx| session.sign_out(cx));
        });
        cx.run_until_parked();
    }

    // Asserted in a *fresh* window, because `Frame::clear` does not clear
    // `debug_bounds` (`gpui-0.2.2/src/window.rs:740-760`): a selector painted
    // once stays in that frame buffer for the life of the window, so "the
    // control went away" is not observable in a window that has already drawn
    // it. A window opened anonymous has never drawn either glyph, so its empty
    // answer is a real absence rather than a stale hit.
    let (_, cx) = cx.add_window_view({
        let player_vm = player_vm.clone();
        move |_, cx| Player::new(player_vm, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-like").is_none(),
        "an anonymous session still drew the bar's heart"
    );
    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "an anonymous session still drew the bar's dislike glyph"
    );
    let control = likes.read_with(cx, |likes, _| {
        crate::features::like_control(Some("42"), false, likes.liked())
    });
    assert_eq!(
        control,
        crate::features::LikeControl::Absent,
        "the dislike glyph is drawn under this same decision, so it is drawn too"
    );
}

/// At the narrowest window the app opens (`main.rs`'s `window_min_size` is
/// 760 wide, less the shell's 17 px of horizontal inset), the three zones still
/// tile the main row: NowPlaying and Output give way, the transport keeps its
/// 272 px and stays centred in its own zone, and neither the zones nor the
/// controls inside them paint over a neighbour.
#[gpui::test]
pub(super) async fn the_zones_still_tile_the_row_at_the_smallest_window(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });

    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    // The *bar* at the narrowest window, not the window: the shell insets it by
    // `SPACE_XS` on the left and `SPACE_S` on the right, so 760 - 7 - 10 = 743
    // is the width the bar really gets and 760 gave it 17 px it never has.
    cx.simulate_resize(gpui::size(gpui::px(743.), gpui::px(520.)));
    cx.run_until_parked();

    let now_playing = cx
        .debug_bounds("player-now-playing")
        .expect("the bar drew no NowPlaying zone");
    let transport = cx
        .debug_bounds("player-transport")
        .expect("the bar drew no Transport zone");
    let output = cx
        .debug_bounds("player-output")
        .expect("the bar drew no Output zone");

    assert!(
        now_playing.right() <= transport.left(),
        "NowPlaying ({now_playing:?}) painted over the transport ({transport:?})"
    );
    assert!(
        transport.right() <= output.left(),
        "the transport ({transport:?}) painted over the Output cluster ({output:?})"
    );
    assert!(
        transport.size.width >= gpui::px(272.),
        "the transport was squeezed below the 272 px its seven controls measure"
    );

    // Centred *in its own zone*: the play circle sits between three controls on
    // each side, so the row's midpoint is the button's.
    let play = cx
        .debug_bounds("player-play")
        .expect("the transport drew no play button");
    assert!(
        (play.center().x - transport.center().x).abs() <= gpui::px(1.),
        "the play button ({play:?}) is off the transport zone's centre ({transport:?})"
    );

    // The controls, not only the zone boxes. A flex zone box is clipped to its
    // own share of the row whatever its children do, so the three boxes above
    // never overlapped even while the transport's own glyphs were painting over
    // the neighbours — the overlap this test is named for is only visible on
    // what the user actually sees.
    let shuffle = cx
        .debug_bounds("player-shuffle")
        .expect("the transport drew no shuffle toggle");

    // The heart is absent in an anonymous session, so it is asserted only when
    // it is there — the two controls above are drawn in every session state and
    // are the leftmost and the widest.
    let controls = [
        Some(("player-shuffle", shuffle)),
        Some(("player-play", play)),
        cx.debug_bounds("player-like").map(|it| ("player-like", it)),
    ];

    for (name, control) in controls.into_iter().flatten() {
        assert!(
            control.left() >= now_playing.right(),
            "{name} ({control:?}) painted over the NowPlaying zone ({now_playing:?})"
        );
        assert!(
            control.right() <= output.left(),
            "{name} ({control:?}) painted over the Output cluster ({output:?})"
        );
    }
}

/// The transport's dislike glyph carries the handler, and the click the bar
/// really draws is the one that runs.
///
/// Driven through `click_selector` rather than by calling the command: a
/// handler wired to the wrong method would pass every assertion made by hand.
/// No queue is loaded, so this is about the button and not about the skip —
/// `disliking_the_playing_track_advances_the_queue` owns that.
#[gpui::test]
pub(super) async fn the_bar_dislike_button_toggles_through_the_player(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let _likes_backend = likes_for_search(cx);

    let likes = cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        let likes = LikesVm::global(cx);
        likes.update(cx, |likes, cx| {
            likes.load_for_test(Vec::new(), cx);
            likes.load_dislikes_for_test(Vec::new(), cx);
        });

        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });

        likes
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    click_selector(cx, "player-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.disliked().contains("42"),
            "the glyph the bar draws is not wired to the dislike"
        );
    });

    // And it is a toggle: the second press takes the dislike away again.
    click_selector(cx, "player-dislike");

    likes.read_with(cx, |likes, _| {
        assert!(
            !likes.disliked().contains("42"),
            "the second press did not remove the dislike"
        );
    });
}

/// An anonymous session has no opinion to record, so the glyph is *removed*
/// rather than dimmed or left inert.
///
/// Asserted in a window that was never signed in: `Frame::clear` does not clear
/// `debug_bounds` (`gpui-0.2.2/src/window.rs:740-760`), so a selector painted
/// once stays in that window's frame buffer and absence is only observable in a
/// window that never drew it.
#[gpui::test]
pub(super) async fn the_bar_draws_no_dislike_control_without_an_account(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let _likes_backend = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "an anonymous session was offered a dislike"
    );
    assert_eq!(
        crate::features::dislike_control(Some("42"), false, &model::TrackIdSet::loaded(Vec::new())),
        None,
        "the guard the bar reads disagreed with what it drew"
    );
}

/// A set that has not answered offers no control: a glyph drawn over an unloaded
/// set would swallow every click in silence.
#[gpui::test]
pub(super) async fn the_bar_draws_no_dislike_control_before_the_set_loads(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    // The one way to reach "the likes answered and the dislikes did not": the
    // bar's own `ensure_likes_loaded` asks for *both* sets, so a disliked set
    // left `Idle` would simply load. `Failed` is the state it settles in, and
    // it is one of the three the control must stay absent over.
    likes_backend.fail_dislike_fetch.set(true);

    cx.update(|cx| {
        SessionVm::global(cx).update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        });

        LikesVm::global(cx).update(cx, |likes, cx| likes.load_for_test(Vec::new(), cx));

        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-like").is_some(),
        "the fixture did not reach the state under test: the like control is \
         drawn from the loaded liked set"
    );
    assert!(
        cx.debug_bounds("player-dislike").is_none(),
        "a dislike glyph was drawn over a set that cannot answer a click"
    );

    // Every unloaded form, not only `Idle`.
    for state in [
        model::TrackIdSet::Idle,
        model::TrackIdSet::Loading,
        model::TrackIdSet::Failed,
    ] {
        assert_eq!(
            crate::features::dislike_control(Some("42"), true, &state),
            None,
            "an unloaded disliked set offered a control"
        );
    }

    // And it appears without a restart once the set answers.
    assert_eq!(
        crate::features::dislike_control(
            Some("42"),
            true,
            &model::TrackIdSet::loaded(vec!["42".to_string()])
        ),
        Some(("42".to_string(), true))
    );
}

/// The `⋯` opens the app's own track menu, for the track the bar is playing —
/// and there is no trigger at all when nothing is loaded.
#[gpui::test]
pub(super) async fn the_bar_menu_opens_for_the_loaded_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let (_, cx) = cx.add_window_view({
        let player = player.clone();
        move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx)
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-menu-trigger").is_none(),
        "an empty bar drew a trigger that can only open an empty popup"
    );

    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("player-bar-popup").is_none(),
        "the menu was open before anything opened it"
    );

    click_selector(cx, "player-menu-trigger");

    assert!(
        cx.debug_bounds("player-bar-popup").is_some(),
        "pressing the ellipsis opened no popup"
    );
    // The items are `track_menu_items`' own, keyed to the loaded id: an
    // anonymous session offers no like pair, so `Слушать далее` is the group
    // that is always there.
    assert!(
        cx.debug_bounds("player-bar-menu-play-next").is_some(),
        "the popup carried none of the app's track actions"
    );

    // The closing half — Escape, an outside press, and a second press on the
    // trigger that closes rather than reopens — belongs to `MenuState`, which
    // every surface opening this popup shares and which
    // `the_trigger_does_not_reopen_what_the_press_just_dismissed` already pins.
    // Driving it through this window would assert the *test* window's geometry
    // instead: with no shell around it the bar sits at the top, so the upward
    // popup is snapped back down over its own trigger.
}

/// A track change under an open menu does not strand it: the popup belongs to
/// the bar, so an auto-advance leaves it open for the track now loaded and the
/// `⋯` still closes it.
#[gpui::test]
pub(super) async fn a_track_change_does_not_strand_the_open_menu(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    click_selector(cx, "player-menu-trigger");
    view.read_with(cx, |view, _| {
        assert!(
            view.menu_open_for_test().is_some(),
            "pressing the ellipsis opened nothing"
        );
    });

    // The auto-advance: a new track loaded by the player itself, with nobody
    // touching the menu.
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| {
            vm.set_track(summary("Другой", Some(180)), Some(PlaybackLimit::Full), cx)
        });
    });
    cx.run_until_parked();

    let open = view.read_with(cx, |view, _| view.menu_open_for_test());
    assert!(
        open.is_some(),
        "the track change stranded the menu: it is still recorded open, but under an id the bar \
         no longer draws"
    );
    // The user-visible half of the claim. `open.is_some()` was exactly the state
    // the bug left behind — an id recorded open that nothing renders — so only
    // the painted popup proves the menu survived the auto-advance.
    assert!(
        cx.debug_bounds("player-bar-popup").is_some(),
        "the menu is recorded open but its popup no longer paints after the track change"
    );

    // And it is still the same menu, so its own trigger closes it rather than
    // opening a second one.
    click_selector(cx, "player-menu-trigger");
    view.read_with(cx, |view, _| {
        assert!(
            view.menu_open_for_test().is_none(),
            "the ellipsis did not close the menu it had opened"
        );
    });
}

/// A volume drag keeps following the pointer once it leaves the 60×4 strip —
/// and once it leaves the 70 px bar as well. The move is heard at the window,
/// which is dispatched with no hit testing at all, so nothing about where the
/// pointer is can stop the drag.
#[gpui::test]
pub(super) async fn a_volume_drag_follows_the_pointer_off_the_strip(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    // A window taller than the bar, so there is somewhere off the bar to drag
    // to that is still inside the window.
    cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(600.)));
    cx.run_until_parked();

    let strip = cx
        .debug_bounds("player-volume")
        .expect("the Output cluster drew no volume track");

    cx.simulate_mouse_down(
        strip.center(),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let halfway = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (halfway - 0.5).abs() < 0.02,
        "pressing the middle of the strip set {halfway} rather than a half"
    );

    // Off the strip, still on the bar: the case the bar-frame handler used to
    // carry.
    let three_quarters = gpui::point(
        strip.left() + strip.size.width * 0.75,
        strip.center().y - gpui::px(20.),
    );
    cx.simulate_mouse_move(
        three_quarters,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let dragged = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (dragged - 0.75).abs() < 0.02,
        "a drag off the strip but still on the bar set {dragged} rather than three quarters"
    );

    // And off the *bar*: 400 px below a 70 px bar is past every element the
    // player paints, which is exactly where the bar-frame handler went deaf.
    let off_the_bar = gpui::point(
        strip.left() + strip.size.width * 0.25,
        strip.center().y + gpui::px(400.),
    );
    cx.simulate_mouse_move(
        off_the_bar,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    let dragged = vm.read_with(cx, |vm, _| vm.volume());
    assert!(
        (dragged - 0.25).abs() < 0.02,
        "the drag stopped following the pointer the moment it left the bar: it set {dragged}"
    );

    // The drag owns the pointer, so the progress row it was dragged across
    // raised no seek hover.
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the volume drag raised the seek hover on its way across the progress row"
        );
    });

    // A move with no button held is not a drag, whatever the flag says: this is
    // the swallowed mouse-up, which used to leave the whole bar rewriting the
    // volume on plain hover.
    cx.simulate_mouse_move(
        gpui::point(strip.right(), strip.center().y),
        None,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();
    assert!(
        (vm.read_with(cx, |vm, _| vm.volume()) - 0.25).abs() < 0.02,
        "an unpressed move rewrote the volume, so a swallowed mouse-up leaves the bar dragging"
    );

    cx.simulate_mouse_up(
        off_the_bar,
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    cx.run_until_parked();

    // The drag is over, so a move with no button down changes nothing.
    cx.simulate_mouse_move(strip.center(), None, gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(
        (vm.read_with(cx, |vm, _| vm.volume()) - 0.25).abs() < 0.02,
        "a move after the release still moved the volume"
    );
}

/// Lyrics and sound settings are drawn and are nothing else: no id, no handler,
/// and a click where they are painted changes no state and opens no surface.
#[gpui::test]
pub(super) async fn an_inert_glyph_does_nothing(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(PlaybackLimit::Full), cx)
        });
    });

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    // Both are painted, and both are painted as nothing else: `debug_selector`
    // records where a glyph lands without registering a hitbox or a listener,
    // so a box here is proof the glyph is drawn and no proof that it is
    // interactive. The click below is what says the second half.
    let lyrics = cx
        .debug_bounds("player-lyrics")
        .expect("the cluster drew no lyrics glyph");
    let settings = cx
        .debug_bounds("player-sound-settings")
        .expect("the cluster drew no sound-settings glyph");
    let lyrics = lyrics.center();
    let settings = settings.center();

    let before = vm.read_with(cx, |vm, _| {
        (
            vm.play_state(),
            vm.queue_visible(),
            vm.volume(),
            vm.repeat(),
        )
    });

    for point in [lyrics, settings] {
        cx.simulate_click(point, gpui::Modifiers::none());
        cx.run_until_parked();
    }

    let after = vm.read_with(cx, |vm, _| {
        (
            vm.play_state(),
            vm.queue_visible(),
            vm.volume(),
            vm.repeat(),
        )
    });
    assert_eq!(
        before, after,
        "a glyph this change gives no behaviour changed the player's state"
    );
    assert!(
        cx.debug_bounds("player-bar-popup").is_none(),
        "an inert glyph opened a surface"
    );
}

/// The clamp survived the geometry: a click at 70 % of the now full-width
/// progress track still lands at the end of the preview window.
#[gpui::test]
pub(super) async fn seeking_still_clamps_to_the_preview_window(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(
                summary("Хмурый", Some(240)),
                Some(PlaybackLimit::Preview {
                    duration: Duration::from_secs(30),
                }),
                cx,
            )
        });
    });

    let vm = player.clone();
    let (_, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    let track = cx
        .debug_bounds("player-progress")
        .expect("the progress row painted no track");

    let at = gpui::point(track.origin.x + track.size.width * 0.7, track.center().y);
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            Duration::from_secs(30),
            "70 % of a four-minute track with a 30-second preview did not clamp"
        );
        // The rendered width still represents the whole track, so the clamp
        // rewrote nothing about the track's length.
        assert_eq!(vm.duration(), Some(Duration::from_secs(240)));
    });
}

// --- The seek-hover state ---------------------------------------------------

/// A bar with a four-minute track loaded, mounted in a window, plus the
/// ViewModel and the fake engine behind it.
///
/// Every seek-hover test needs the same three things and the same two globals
/// the bar reads while rendering, so the setup is written once.
pub(super) fn hoverable_player(
    cx: &mut TestAppContext,
    limit: PlaybackLimit,
) -> (
    Entity<PlayerVm>,
    Arc<FakeEngine>,
    Entity<Player>,
    &mut VisualTestContext,
) {
    let (player, engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.set_track(summary("Хмурый", Some(240)), Some(limit), cx)
        });
    });

    let vm = player.clone();
    let (view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    (vm, engine, view, cx)
}

/// The progress row's painted box, which is the 12 px hit area and not the
/// 3 px track: the whole point of the change is that the two differ.
pub(super) fn progress_row_bounds(cx: &mut VisualTestContext) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds("player-progress")
        .expect("the progress row painted no bounds to hover")
}

/// The state the design draws: the pointer on the row, both pills up.
#[gpui::test]
pub(super) async fn hovering_the_progress_row_shows_the_seek_popups(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackLimit::Full);

    let row = progress_row_bounds(cx);
    assert!(
        cx.debug_bounds("player-seek-time").is_none(),
        "a popup painted before the pointer ever reached the row"
    );

    move_pointer(cx, row.center());

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            Some(row.center().x),
            "the row's centre did not put the pointer's x on the view"
        );
    });

    let track = cx
        .debug_bounds("player-progress-track")
        .expect("the hovered 8 px track did not paint");
    let time = cx
        .debug_bounds("player-seek-time")
        .expect("the current-time popup did not paint under the pointer");
    let total = cx
        .debug_bounds("player-seek-total")
        .expect("the end-time popup did not paint beside it");

    // Where the pills sit, not merely that they exist: anchoring them off the
    // view's `size_full()` root instead of the fixed-height bar frame painted
    // them hundreds of pixels below the track in a window this size, and an
    // existence assertion could not tell.
    for (name, pill) in [("player-seek-time", time), ("player-seek-total", total)] {
        assert!(
            pill.bottom() <= track.origin.y,
            "{name} painted at y {:?}..{:?}, not above the track's top at {:?}",
            pill.origin.y,
            pill.bottom(),
            track.origin.y
        );
        assert!(
            pill.origin.y >= row.bottom() - gpui::px(70.),
            "{name} painted above the bar frame entirely, at y {:?}",
            pill.origin.y
        );
    }

    let centred = (pill_centre_x(time) - row.center().x).abs();
    assert!(
        centred <= gpui::px(1.),
        "the current-time pill's centre is {centred:?} from the pointer, not on it"
    );
    // Within a pixel, not exactly: both edges come out of float layout, so an
    // `assert_eq!` on two `f32` is a knife edge that says nothing about the
    // alignment being right.
    let aligned = (total.right() - track.right()).abs();
    assert!(
        aligned <= gpui::px(1.),
        "the end-time pill's right edge is {aligned:?} off the track's, not aligned to it"
    );
}

/// A pill's horizontal centre, for the assertion that it follows the pointer.
pub(super) fn pill_centre_x(pill: gpui::Bounds<gpui::Pixels>) -> gpui::Pixels {
    pill.origin.x + pill.size.width / 2.
}

/// Leaving takes the state with it — asserted on the view rather than on
/// `debug_bounds`, which keeps answering for anything ever painted.
#[gpui::test]
pub(super) async fn leaving_the_progress_row_clears_the_seek_state(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackLimit::Full);

    let row = progress_row_bounds(cx);
    move_pointer(cx, row.center());
    view.read_with(cx, |view, _| {
        assert!(
            view.seek_hover_for_test().is_some(),
            "the hover never started, so leaving proves nothing"
        );
    });

    // Far above the bar: out of the row through its top edge.
    move_pointer(cx, gpui::point(row.center().x, gpui::px(0.)));

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the pointer left the row and the hover state stayed behind"
        );
    });
}

/// The row sits 2 px from the bar's bottom edge, so downwards out of the window
/// is the *common* way to leave it — and it produces no `MouseMoveEvent`, so
/// `on_hover(false)` never fires. Only the window-level `MouseExitEvent`
/// listener clears the state; without it the thick track, the thumb and both
/// pills stay painted over a window the pointer has left.
#[gpui::test]
pub(super) async fn leaving_the_window_clears_the_seek_state(cx: &mut TestAppContext) {
    let (_vm, _engine, view, cx) = hoverable_player(cx, PlaybackLimit::Full);

    let row = progress_row_bounds(cx);
    move_pointer(cx, row.center());
    view.read_with(cx, |view, _| {
        assert!(
            view.seek_hover_for_test().is_some(),
            "the hover never started, so leaving proves nothing"
        );
    });

    // The platform's own exit, and not a move: leaving downwards through the
    // window's edge is exactly this event and nothing else.
    cx.simulate_event(gpui::MouseExitEvent {
        position: gpui::point(row.center().x, row.bottom() + gpui::px(40.)),
        pressed_button: None,
        modifiers: gpui::Modifiers::none(),
    });
    cx.run_until_parked();

    view.read_with(cx, |view, _| {
        assert_eq!(
            view.seek_hover_for_test(),
            None,
            "the pointer left the window and the hover state stayed behind"
        );
    });
}

/// The hover is feedback and nothing else: no seek, no play-state change, and
/// nothing reaching the audio layer.
#[gpui::test]
pub(super) async fn hovering_the_progress_row_seeks_nothing(cx: &mut TestAppContext) {
    let (vm, engine, _view, cx) = hoverable_player(cx, PlaybackLimit::Full);

    let (position, state) = vm.read_with(cx, |vm, _| (vm.position(), vm.play_state()));
    let calls = engine.calls();

    let row = progress_row_bounds(cx);
    for fraction in [0.1, 0.35, 0.5, 0.9] {
        move_pointer(
            cx,
            gpui::point(row.origin.x + row.size.width * fraction, row.center().y),
        );
    }

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            position,
            "a hover moved the elapsed position"
        );
        assert_eq!(vm.play_state(), state, "a hover changed the play state");
    });
    assert_eq!(
        engine.calls(),
        calls,
        "a hover reached the audio layer, which it must never do"
    );
    assert!(
        !engine
            .calls()
            .iter()
            .any(|call| matches!(call, audio::Call::Seek(_))),
        "a hover asked the engine to seek"
    );
}

/// The pill and the click cannot drift apart: both go through `seek_preview`'s
/// own mapping of the same x.
#[gpui::test]
pub(super) async fn a_click_on_the_hovered_row_seeks_to_the_pointed_time(cx: &mut TestAppContext) {
    use crate::features::seek_preview;

    let (vm, _engine, _view, cx) = hoverable_player(cx, PlaybackLimit::Full);

    let row = progress_row_bounds(cx);
    let at = gpui::point(row.origin.x + row.size.width * 0.25, row.center().y);

    move_pointer(cx, at);
    let named = seek_preview(row, gpui::Bounds::default(), at.x, Duration::from_secs(240)).time;

    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            named,
            "the click landed somewhere other than the time the popup was naming"
        );
    });
}

/// The popup labels the track; the limit still bounds the seek. Both remain
/// true at once, and the difference is not an error.
#[gpui::test]
pub(super) async fn a_preview_limit_still_clamps_a_click_from_the_hovered_row(
    cx: &mut TestAppContext,
) {
    use crate::features::seek_preview;

    let limit = PlaybackLimit::Preview {
        duration: Duration::from_secs(30),
    };
    let (vm, _engine, _view, cx) = hoverable_player(cx, limit);

    let row = progress_row_bounds(cx);
    let at = gpui::point(row.origin.x + row.size.width * 0.75, row.center().y);

    move_pointer(cx, at);
    let named = seek_preview(row, gpui::Bounds::default(), at.x, Duration::from_secs(240)).time;
    assert!(
        named > Duration::from_secs(30),
        "the pointer was inside the preview window, so there is no clamp to observe"
    );

    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.position(),
            Duration::from_secs(30),
            "a click past the preview window was not clamped to its end"
        );
        assert!(
            vm.fault().is_none(),
            "the gap between the named time and the clamped one was reported as a fault"
        );
        // The rendered width still represents the whole track, which is what
        // lets the pill name a position the seek will not reach.
        assert_eq!(vm.duration(), Some(Duration::from_secs(240)));
    });
}

/// With no track there is no time to name — but the affordance still describes
/// the control, so the row's own hover state lives.
#[gpui::test]
pub(super) async fn no_duration_draws_no_seek_popups(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    // The bar reads the liked set to decide its heart, so that global has to
    // stand before the view is built — exactly as it does in `AppLayout::new`.
    let _likes = likes_for_search(cx);

    let vm = player.clone();
    let (_view, cx) =
        cx.add_window_view(move |_, cx| Player::new(player, cx.new(|_| AppVm::new()), cx));
    cx.run_until_parked();

    vm.read_with(cx, |vm, _| {
        assert_eq!(
            vm.duration(),
            None,
            "the empty bar had a duration after all"
        );
    });

    let row = progress_row_bounds(cx);
    let at = row.center();
    move_pointer(cx, at);

    // Asserted on what painted, not on the view's field: the requirement is that
    // the affordance still *renders*, and only the 8 px track proves that.
    let track = cx
        .debug_bounds("player-progress-track")
        .expect("the row stopped being hoverable with no track loaded");
    assert_eq!(
        track.size.height,
        gpui::px(8.),
        "the hovered track did not grow to 8 px with no track loaded"
    );
    assert!(
        cx.debug_bounds("player-seek-time").is_none(),
        "a popup named a time on a bar with no track loaded"
    );
    assert!(
        cx.debug_bounds("player-seek-total").is_none(),
        "the end-time popup named a duration that does not exist"
    );

    // And the click that produced no popup produces no seek either.
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    vm.read_with(cx, |vm, _| {
        assert_eq!(vm.position(), Duration::ZERO);
    });
}

/// A second arrival shows the second entity, with nothing of the first left —
/// including at the first frame, which is what a cache without the identity as
/// its key gets wrong.
#[gpui::test]
pub(super) async fn arriving_at_a_second_entity_shows_none_of_the_first(cx: &mut TestAppContext) {
    let (app, player) = cx.update(|cx| {
        gpui_component::init(cx);

        let session = cx.new(|_| SessionVm::new());
        SessionVm::set_global(session, cx);

        let app = cx.new(|_| AppVm::new());
        let player = cx.new(|_| PlayerVm::new(silent_engine(), FakeBackend::new()));
        (app, player)
    });

    let (playlist, cx) =
        cx.add_window_view(move |window, cx| Playlist::new(app, player, window, cx));

    let first = ContextRef::Playlist {
        uid: 139954184,
        kind: 1632,
    };
    let second = ContextRef::Album { id: 43481949 };

    cx.update(|window, cx| {
        playlist.update(cx, |playlist, cx| playlist.open(first, window, cx));
    });
    playlist.read_with(cx, |playlist, cx| {
        let vm = playlist.vm().read(cx);
        assert_eq!(vm.context(), Some(first));
        assert!(vm.detail().is_loading());
    });

    cx.update(|window, cx| {
        playlist.update(cx, |playlist, cx| playlist.open(second, window, cx));
    });
    playlist.read_with(cx, |playlist, cx| {
        let vm = playlist.vm().read(cx);
        assert_eq!(vm.context(), Some(second));
        assert!(
            vm.detail().is_loading(),
            "the second arrival must start pending rather than showing the first entity"
        );
        assert!(
            vm.query().is_empty(),
            "a query left over from the previous entity would hide most of this one"
        );
    });
}

/// The screen says what is wrong in words of its own, and its failure and its
/// empty state do not read as each other.
#[gpui::test]
pub(super) async fn the_playlist_screen_distinguishes_empty_from_failed(_cx: &mut TestAppContext) {
    let copy = crate::views::playlist_copy();

    assert!(copy.contains(&"Здесь пока нет треков"));
    assert!(copy.contains(&"Ничего не нашлось"));
    assert!(copy.contains(&"Не удалось загрузить"));
    // The retry belongs to the failure and to nothing else on this screen.
    assert!(copy.contains(&"Повторить"));

    for line in ["Здесь пока нет треков", "Ничего не нашлось"] {
        assert!(!line.contains("Не удалось"), "{line} reads as a failure");
    }
}

/// Playing a row queues the **whole** entity from that row, so a filtered view
/// does not shorten what plays.
#[gpui::test]
pub(super) async fn playing_a_row_queues_the_whole_entity(_cx: &mut TestAppContext) {
    let tracks = vec![
        TrackSummary {
            id: "1".to_string(),
            title: "Memories".to_string(),
            artists: "David Guetta".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
        },
        TrackSummary {
            id: "2".to_string(),
            title: "Warm Static".to_string(),
            artists: "Cloud Motel".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
        },
    ];

    // The filter selects positions in the entity, which is what a row hands back
    // to the play command: filtering to the second track must still start the
    // queue at index 1 of the entity rather than at index 0 of the view.
    assert_eq!(crate::model::matching(&tracks, "warm"), [1]);
    assert_eq!(crate::model::matching(&tracks, ""), [0, 1]);
}

/// One album with one track on it, exactly as the detail endpoint hands one
/// back.
///
/// Track id `42` throughout, so the row's `debug_selector` is `track-42`
/// wherever this is used and the assertions below all name the same control.
pub(super) fn album_with_one_track() -> ymapi::ContextDetail {
    ymapi::ContextDetail {
        context: ContextRef::Album { id: 43481949 },
        kind: ymapi::ContextKind::Album,
        title: "Unknown Death 2002".to_string(),
        subtitle: Some("Yung Lean".to_string()),
        description: None,
        cover_uri: Some(fixture_cover_uri("42")),
        track_count: Some(1),
        total: Some(Duration::from_secs(190)),
        likes: Some(422),
        year: Some(2013),
        tracks: vec![ymapi::TrackSummary {
            id: "42".to_string(),
            title: "Robotboy".to_string(),
            artists: "Yung Lean".to_string(),
            cover_uri: Some(fixture_cover_uri("42")),
            duration: Some(Duration::from_secs(190)),
            album_id: None,
            genre: None,
        }],
    }
}

/// The album screen with that one row on it, and the handle its rows are found
/// through.
///
/// Takes the player rather than building one, because the globals this route
/// reads have to be installed in order: `wired_player` installs the session,
/// the caller then installs the liked set and settles the session, and only
/// then may the window be opened — a `Playlist` that rendered a row before the
/// likes global existed would panic on the first one.
///
/// The detail is put in place through `load_for_test` rather than through
/// `open`, because `open` fetches through `YMApi` and no test has a service for
/// it: a real `open` here would only ever reach the failed state, which draws
/// no rows at all.
pub(super) fn album_with_one_row(
    cx: &mut TestAppContext,
    player: Entity<PlayerVm>,
) -> (Entity<Playlist>, &mut VisualTestContext) {
    cx.update(gpui_component::init);

    let app = cx.update(|cx| cx.new(|_| AppVm::new()));
    let (playlist, cx) =
        cx.add_window_view(move |window, cx| Playlist::new(app, player, window, cx));

    let vm = cx.update(|_, cx| playlist.read(cx).vm().clone());
    cx.update(|_, cx| {
        vm.update(cx, |vm, cx| vm.load_for_test(album_with_one_track(), cx));
    });
    cx.run_until_parked();

    (playlist, cx)
}

/// The hero's «⋯» paints, opens its menu where the design puts it, and closes
/// on a press outside — the same three things the row menu had to prove, on the
/// one surface where the popup hangs off a control rather than off a row.
#[gpui::test]
pub(super) async fn the_heros_menu_opens_under_its_control_and_closes_again(
    cx: &mut TestAppContext,
) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    let trigger = cx
        .debug_bounds("playlist-hero-more")
        .expect("the hero drew no «⋯»");
    assert!(
        cx.debug_bounds("playlist-hero-popup").is_none(),
        "the menu was open before anything was clicked"
    );

    click_selector(cx, "playlist-hero-more");

    let popup = cx
        .debug_bounds("playlist-hero-popup")
        .expect("the «⋯» opened nothing");
    assert!(
        popup.origin.y >= trigger.origin.y + trigger.size.height,
        "the popup covers the control that opened it"
    );

    // The three actions the screen can back, and not one of the design's four
    // it cannot.
    for selector in [
        "playlist-hero-menu-play-next",
        "playlist-hero-menu-shuffle",
        "playlist-hero-menu-share",
    ] {
        assert!(
            cx.debug_bounds(selector).is_some(),
            "the hero menu is missing {selector}"
        );
    }
    assert!(
        cx.debug_bounds("playlist-hero-menu-unlike").is_none(),
        "the hero offered a library action it cannot answer"
    );

    // A second press on the trigger closes it, which is the dismissal stamp
    // doing its job: the press lands outside the popup first.
    // A second press on the trigger leaves it closed, which is the dismissal
    // stamp doing its job: the press lands outside the popup first, closing it,
    // and the click that follows must not reopen what it just dismissed.
    //
    // Asserted on the state rather than on the painted popup: the toggle answers
    // "nothing changed" and so schedules no frame, leaving the last drawn one
    // still holding the popup.
    click_selector(cx, "playlist-hero-more");
    playlist.read_with(cx, |playlist, _| {
        assert!(
            !playlist.hero_menu_is_open(),
            "the «⋯» reopened the menu its own press had dismissed"
        );
    });
}

/// Escape closes the hero's menu. It reaches the popup only because the popup
/// takes focus when it opens: gpui dispatches from the focused element outwards,
/// and a hero that never took focus would leave the keystroke going to whatever
/// held it before.
#[gpui::test]
pub(super) async fn escape_closes_the_heros_menu(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    playlist.read_with(cx, |playlist, _| assert!(playlist.hero_menu_is_open()));

    cx.simulate_keystrokes("escape");

    playlist.read_with(cx, |playlist, _| {
        assert!(
            !playlist.hero_menu_is_open(),
            "Escape did not reach the open menu"
        );
    });
}

/// «Поделиться» copies the entity's address and says so on the screen, because
/// nothing else about it is visible.
#[gpui::test]
pub(super) async fn sharing_from_the_hero_copies_the_address_and_says_so(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-share");

    cx.update(|_, cx| {
        let copied = cx
            .read_from_clipboard()
            .and_then(|item| item.text())
            .expect("nothing was put on the clipboard");

        assert!(
            copied.starts_with("https://music.yandex.ru/album/"),
            "the hero shared {copied}"
        );
    });
    playlist.read_with(cx, |playlist, cx| {
        assert_eq!(
            playlist.vm().read(cx).notice(),
            Some(crate::viewmodel::LINK_COPIED),
            "the copy left nothing on screen to say it happened"
        );
    });
}

/// A notice describes the action that raised it. The next action clears it,
/// rather than leaving «Ссылка скопирована» beside the controls as though it
/// were about whatever the user did afterwards.
#[gpui::test]
pub(super) async fn a_second_hero_action_clears_the_first_ones_notice(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (playlist, cx) = album_with_one_row(cx, player);

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-share");
    playlist.read_with(cx, |playlist, cx| {
        assert!(playlist.vm().read(cx).notice().is_some());
    });

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-shuffle");
    cx.run_until_parked();

    playlist.read_with(cx, |playlist, cx| {
        assert!(
            playlist.vm().read(cx).notice().is_none(),
            "the share notice outlived the action it described"
        );
    });
}

/// «Слушать далее» from the hero leaves what is playing alone and puts the
/// entity behind it.
///
/// Driven with something already playing, which is the branch the action is
/// *for*. Seeding the queue is the whole point: against an empty one the
/// documented fallback starts the entity instead, so a test that ran on an empty
/// player would pass whether this queued or played.
#[gpui::test]
pub(super) async fn queueing_the_hero_next_keeps_the_current_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    cx.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.play_queue(Rc::from(["a".to_string(), "b".to_string()]), 0, cx)
        });
    });
    cx.run_until_parked();

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-play-next");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        let queued = player.queue_ids_for_test();

        assert_eq!(
            queued.first().map(String::as_str),
            Some("a"),
            "«Слушать далее» moved what was playing"
        );
        assert_eq!(
            queued.last().map(String::as_str),
            Some("b"),
            "the entity was appended rather than inserted next"
        );
        assert_eq!(queued.len(), 3, "the entity did not reach the queue");
    });
}

/// The documented exception, pinned so it cannot drift into either half of a
/// contradiction: with an empty queue there is no current entry for anything to
/// be *next* after, so the entity starts instead of the item reporting success
/// and changing nothing. Both spec deltas state it.
#[gpui::test]
pub(super) async fn queueing_next_against_an_empty_queue_starts_the_entity(
    cx: &mut TestAppContext,
) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&[]);

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    player.read_with(cx, |player, _| {
        assert!(
            player.queue_ids_for_test().is_empty(),
            "the player was not empty, so this test proves nothing"
        );
    });

    click_selector(cx, "playlist-hero-more");
    click_selector(cx, "playlist-hero-menu-play-next");
    cx.run_until_parked();

    player.read_with(cx, |player, _| {
        // The queue is the entity, and its first entry is *current* rather than
        // upcoming — which is what "started" means here. The track's metadata
        // stays absent because this player's backend resolves none.
        assert_eq!(player.queue_ids_for_test().len(), 1);
        assert_eq!(
            player.upcoming_count(),
            0,
            "the entity was queued behind something on an empty player"
        );
    });
}

/// An anonymous session gets no heart on the album screen — no heart at all,
/// not a heart without a handler.
///
/// Driven through the *rendered* row rather than through the builder, for the
/// reason the search twin of this test gives: withholding only the callback
/// leaves the glyph painted, so a builder assertion would pass against exactly
/// the defect this pins. `TrackRow` paints a `debug_selector` on its trailing
/// control, so absence is that selector finding no bounds.
///
/// Not vacuous: the same selector is looked for again once the session is
/// authenticated and the set has loaded, and it must be found.
#[gpui::test]
pub(super) async fn an_anonymous_album_row_draws_no_like_control(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["42"]);

    let (_playlist, cx) = album_with_one_row(cx, player);

    assert!(
        cx.debug_bounds("track-42-trailing").is_none(),
        "an anonymous session was drawn a like control on the album screen"
    );

    // The other half of the same rule, and the whole of the reported bug: a
    // session that was restored before this view existed still has to resolve
    // the hearts, with no restart and no re-navigation. Nothing here calls
    // `ensure_loaded` by hand — the screen's own nudge is what loads the set.
    let session = cx.update(|_, cx| SessionVm::global(cx));
    cx.update(|_, cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });
    cx.run_until_parked();

    assert!(
        cx.debug_bounds("track-42-trailing").is_some(),
        "signing in did not bring the album row's like control back, so the \
         anonymous assertion above proves nothing"
    );
}

/// Activating an album row's heart likes the track and does **not** start it.
///
/// The row's activation on this screen *plays* — and plays the whole entity
/// from that row — so a heart that leaked through to `play_from` would queue
/// music the user did not ask for.
#[gpui::test]
pub(super) async fn liking_an_album_row_does_not_start_the_track(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    // Authenticated, because that is the only session the heart is a control
    // in: an anonymous one has no library to put anything in.
    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (_playlist, cx) = album_with_one_row(cx, player.clone());

    // The heart of the row the route really built, clicked where it was
    // painted. A row built without `on_trailing_click` draws the same glyph
    // with nothing behind it, and that is exactly what this has to catch.
    click_selector(cx, "track-42-trailing");

    // Not vacuous: the handler really did fire, and the like really was asked
    // for. A test that only asserted the absence of playback would pass just as
    // well against a heart wired to nothing.
    assert_eq!(
        likes_backend.mutations(),
        vec![("42".to_string(), true)],
        "the album row's heart did not ask for the like"
    );
    player.read_with(cx, |player, _| {
        assert!(
            player.track().is_none(),
            "liking an album row started playing it"
        );
        assert!(
            player.queue().is_empty(),
            "liking an album row queued the entity"
        );
    });
}

/// A like made from the album screen is a like everywhere.
///
/// Asserted on the shared set rather than on a second rendered surface, the way
/// the search twin of this test is: every surface reads that one set, so a
/// second copy of the truth is what this forbids.
///
/// It also pins the load. The session is authenticated *before* the view is
/// built — the state a restored session leaves — and nothing calls
/// `ensure_loaded` by hand, so a screen that never nudged the set would leave
/// it `Idle`, draw no control at all, and fail on the click.
#[gpui::test]
pub(super) async fn a_like_made_from_an_album_lands_in_the_shared_set(cx: &mut TestAppContext) {
    let (player, _engine, _backend) = wired_player(cx);
    let likes_backend = likes_for_search(cx);
    likes_backend.answer_with(&["7"]);

    let session = cx.update(|cx| SessionVm::global(cx));
    cx.update(|cx| {
        session.update(cx, |session, cx| {
            session.authenticate_for_test(account(), cx)
        })
    });

    let (_playlist, cx) = album_with_one_row(cx, player);
    let likes = cx.update(|_, cx| LikesVm::global(cx));

    // The route asked for the set itself, with an authenticated session and
    // nobody calling the command.
    likes.read_with(cx, |likes, _| {
        assert_eq!(
            liked_order(likes),
            vec!["7".to_string()],
            "opening an album with a signed-in session did not load the liked set"
        );
    });

    // Through the rendered row's own trailing control, so the like this asserts
    // is one a click on screen can really produce.
    click_selector(cx, "track-42-trailing");

    likes.read_with(cx, |likes, _| {
        assert!(
            likes.liked().contains("42"),
            "a like made from the album screen is not in the set Collection reads"
        );
        // At the front, because the service's order is newest-first and the
        // track was just liked.
        assert_eq!(
            liked_order(likes),
            vec!["42".to_string(), "7".to_string()],
            "the new like did not land at the head of the order"
        );
    });
}
