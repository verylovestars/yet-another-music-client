//! When a track hands over to the next one early.
//!
//! Framework-free by the model layer's rule: no `gpui` import.

use std::time::Duration;

/// How long the outgoing and incoming tracks overlap.
///
/// The design draws `"Плавный переход между треками"` as a toggle with no
/// length control, so the length is a product constant rather than a
/// preference. Three seconds is long enough to hear as a blend and short enough
/// that the end of a song is still the end of that song.
pub const CROSSFADE: Duration = Duration::from_secs(3);

/// Whether the position has reached the point where the next track should
/// start fading in.
///
/// False for a track whose duration is unknown — there is no end to measure
/// from, so it plays to the engine's end-of-track event like any other — and
/// false at position zero, which is where a stream sits before it has produced
/// anything and would otherwise make a track shorter than the fade hand over
/// before it was heard.
#[must_use]
pub fn crossfade_due(position: Duration, duration: Option<Duration>) -> bool {
    let Some(duration) = duration else {
        return false;
    };

    position > Duration::ZERO && position + CROSSFADE >= duration
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRACK: Duration = Duration::from_secs(200);

    #[test]
    fn an_unknown_duration_is_never_due() {
        assert!(!crossfade_due(Duration::from_secs(1_000), None));
    }

    #[test]
    fn position_zero_is_never_due() {
        assert!(!crossfade_due(Duration::ZERO, Some(Duration::from_secs(1))));
    }

    #[test]
    fn one_step_before_the_fade_is_not_due() {
        let before = TRACK - CROSSFADE - Duration::from_millis(1);
        assert!(!crossfade_due(before, Some(TRACK)));
    }

    #[test]
    fn exactly_the_fade_length_before_the_end_is_due() {
        assert!(crossfade_due(TRACK - CROSSFADE, Some(TRACK)));
    }

    #[test]
    fn past_the_point_stays_due() {
        assert!(crossfade_due(TRACK - Duration::from_secs(1), Some(TRACK)));
        assert!(crossfade_due(TRACK, Some(TRACK)));
    }
}
