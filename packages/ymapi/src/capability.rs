use std::time::Duration;

use yandex_music::model::account::status::AccountStatus;
use yandex_music::model::track::Track;

/// What the current session may do with one specific track.
///
/// This is derived from fields the service returns, never from an HTTP status.
/// The API does not refuse restricted playback with an error — it answers 200
/// and marks the restriction in the payload, so treating a success response as
/// permission to play the full track is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackLimit {
    /// The full track may be played.
    Full,
    /// Only a preview segment, of the length the service reported. The duration
    /// is always read from the response and never assumed.
    Preview { duration: Duration },
    /// The track cannot be played at all for this session.
    Unavailable,
}

impl PlaybackLimit {
    pub fn is_full(self) -> bool {
        matches!(self, Self::Full)
    }

    pub fn preview_duration(self) -> Option<Duration> {
        match self {
            Self::Preview { duration } => Some(duration),
            _ => None,
        }
    }

    /// Refine the metadata-derived limit with what the stream endpoint actually
    /// returned.
    ///
    /// The stream response is the final word: the service can hand back a
    /// preview slice for a track whose metadata looked unrestricted.
    #[must_use]
    pub fn refined_by_stream(self, stream_is_preview: bool, duration: Option<Duration>) -> Self {
        match (self, stream_is_preview) {
            (Self::Unavailable, _) => Self::Unavailable,
            (_, true) => match duration.or_else(|| self.preview_duration()) {
                Some(duration) => Self::Preview { duration },
                // A preview with no stated length is still a restriction, and
                // guessing 30s here is exactly the hard-coding to avoid.
                None => Self::Unavailable,
            },
            (limit, false) => limit,
        }
    }
}

/// Derive the limit from track metadata and the account tier.
///
/// `account` is `None` for an anonymous session.
pub(crate) fn playback_limit(track: &Track, account: Option<&AccountStatus>) -> PlaybackLimit {
    if track.available == Some(false) {
        return PlaybackLimit::Unavailable;
    }

    // Explicitly marked as playable by anyone: no account needed.
    if track.available_full_without_permission == Some(true) {
        return PlaybackLimit::Full;
    }

    let has_plus = account.is_some_and(|status| status.plus.has_plus);
    if has_plus {
        return PlaybackLimit::Full;
    }

    let restricted =
        track.available_for_premium_users == Some(true) || track.preview_duration.is_some();

    if !restricted {
        return PlaybackLimit::Full;
    }

    match track.preview_duration {
        Some(duration) => PlaybackLimit::Preview { duration },
        // Restricted, and the service offered no preview at all.
        None => PlaybackLimit::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THIRTY_SECONDS: Duration = Duration::from_secs(30);

    #[test]
    fn an_unavailable_track_stays_unavailable_whatever_the_stream_says() {
        let limit = PlaybackLimit::Unavailable;

        assert_eq!(
            limit.refined_by_stream(false, Some(THIRTY_SECONDS)),
            PlaybackLimit::Unavailable
        );
    }

    /// The stream response overrides optimistic metadata.
    #[test]
    fn a_preview_stream_downgrades_a_full_limit() {
        let limit = PlaybackLimit::Full;

        assert_eq!(
            limit.refined_by_stream(true, Some(THIRTY_SECONDS)),
            PlaybackLimit::Preview {
                duration: THIRTY_SECONDS
            }
        );
    }

    /// The duration comes from the response. When the response carries none and
    /// the metadata carries none, the honest answer is "cannot play", not an
    /// invented 30 seconds.
    #[test]
    fn a_preview_with_no_stated_duration_is_not_guessed() {
        assert_eq!(
            PlaybackLimit::Full.refined_by_stream(true, None),
            PlaybackLimit::Unavailable
        );
    }

    #[test]
    fn a_preview_keeps_its_metadata_duration_when_the_stream_states_none() {
        let limit = PlaybackLimit::Preview {
            duration: THIRTY_SECONDS,
        };

        assert_eq!(
            limit.refined_by_stream(true, None),
            PlaybackLimit::Preview {
                duration: THIRTY_SECONDS
            }
        );
    }

    #[test]
    fn a_full_stream_leaves_a_full_limit_alone() {
        assert_eq!(
            PlaybackLimit::Full.refined_by_stream(false, None),
            PlaybackLimit::Full
        );
        assert!(PlaybackLimit::Full.is_full());
    }

    #[test]
    fn only_a_preview_reports_a_duration() {
        assert_eq!(PlaybackLimit::Full.preview_duration(), None);
        assert_eq!(PlaybackLimit::Unavailable.preview_duration(), None);
        assert_eq!(
            PlaybackLimit::Preview {
                duration: THIRTY_SECONDS
            }
            .preview_duration(),
            Some(THIRTY_SECONDS)
        );
    }
}
