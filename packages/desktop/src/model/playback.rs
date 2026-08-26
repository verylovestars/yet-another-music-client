use ymapi::PlaybackLimit;

/// What to tell the user about a constrained track, and whether signing in would
/// lift the constraint.
///
/// Built from a [`PlaybackLimit`] the API layer derived from response fields.
/// Reaching the end of a preview is an expected limit, not an error, so nothing
/// here is worded as a failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackNotice {
    pub message: String,
    /// Whether signing in is the resolution. Drives whether the notice offers a
    /// route into sign-in, so an anonymous user is never left at a dead end.
    pub sign_in_resolves: bool,
}

impl PlaybackNotice {
    /// The notice for a limit, or `None` when nothing constrains playback.
    pub fn for_limit(limit: PlaybackLimit, signed_in: bool) -> Option<Self> {
        match (limit, signed_in) {
            (PlaybackLimit::Full, _) => None,

            (PlaybackLimit::Preview { duration }, false) => Some(Self {
                message: format!(
                    "You are hearing a {}-second preview. Sign in to play the whole track.",
                    duration.as_secs()
                ),
                sign_in_resolves: true,
            }),

            (PlaybackLimit::Preview { duration }, true) => Some(Self {
                message: format!(
                    "Your plan gives a {}-second preview of this track.",
                    duration.as_secs()
                ),
                sign_in_resolves: false,
            }),

            (PlaybackLimit::Unavailable, false) => Some(Self {
                message: "This track cannot be played without an account.".to_string(),
                sign_in_resolves: true,
            }),

            (PlaybackLimit::Unavailable, true) => Some(Self {
                message: "This track is not available for your account.".to_string(),
                sign_in_resolves: false,
            }),
        }
    }

    /// The standing constraint for a session with no track loaded.
    ///
    /// States no duration, because no response has supplied one and the length
    /// of a preview is never assumed.
    pub fn for_session(signed_in: bool) -> Option<Self> {
        if signed_in {
            return None;
        }

        Some(Self {
            message: "Sign in to play whole tracks. Without an account you get previews."
                .to_string(),
            sign_in_resolves: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const PREVIEW: PlaybackLimit = PlaybackLimit::Preview {
        duration: Duration::from_secs(30),
    };

    #[test]
    fn an_unconstrained_track_says_nothing() {
        assert!(PlaybackNotice::for_limit(PlaybackLimit::Full, false).is_none());
        assert!(PlaybackNotice::for_limit(PlaybackLimit::Full, true).is_none());
    }

    /// The duration comes from the limit, so it is whatever the service said —
    /// never a hard-coded 30.
    #[test]
    fn the_preview_length_is_taken_from_the_limit() {
        let limit = PlaybackLimit::Preview {
            duration: Duration::from_secs(45),
        };

        let notice = PlaybackNotice::for_limit(limit, false).expect("a preview is constrained");

        assert!(notice.message.contains("45-second"));
    }

    #[test]
    fn an_anonymous_user_is_offered_sign_in() {
        let notice = PlaybackNotice::for_limit(PREVIEW, false).expect("constrained");

        assert!(notice.sign_in_resolves);
        assert!(notice.message.contains("Sign in"));
    }

    /// Signing in would not help someone who is already signed in, so the notice
    /// must not offer it.
    #[test]
    fn a_signed_in_user_is_not_told_to_sign_in() {
        let notice = PlaybackNotice::for_limit(PREVIEW, true).expect("constrained");

        assert!(!notice.sign_in_resolves);
        assert!(!notice.message.contains("Sign in"));
    }

    #[test]
    fn an_unavailable_track_reads_differently_by_session() {
        let anonymous = PlaybackNotice::for_limit(PlaybackLimit::Unavailable, false).unwrap();
        let signed_in = PlaybackNotice::for_limit(PlaybackLimit::Unavailable, true).unwrap();

        assert_ne!(anonymous.message, signed_in.message);
        assert!(anonymous.sign_in_resolves);
        assert!(!signed_in.sign_in_resolves);
    }

    #[test]
    fn a_signed_in_session_has_no_standing_constraint() {
        assert!(PlaybackNotice::for_session(true).is_none());
    }

    /// With no track loaded there is no response to read a duration from, so
    /// the standing notice must not state one.
    #[test]
    fn the_standing_notice_states_no_duration() {
        let notice = PlaybackNotice::for_session(false).expect("anonymous is constrained");

        assert!(notice.sign_in_resolves);
        assert!(
            !notice.message.chars().any(|c| c.is_ascii_digit()),
            "{:?} states a duration nothing supplied",
            notice.message
        );
    }

    /// Nothing here may read as a crash or a fault.
    #[test]
    fn no_notice_is_worded_as_an_error() {
        let mut messages: Vec<String> = Vec::new();

        for limit in [PREVIEW, PlaybackLimit::Unavailable] {
            for signed_in in [true, false] {
                messages.push(
                    PlaybackNotice::for_limit(limit, signed_in)
                        .expect("constrained")
                        .message,
                );
            }
        }
        messages.push(PlaybackNotice::for_session(false).unwrap().message);

        for message in messages {
            let message = message.to_lowercase();

            for word in ["error", "failed", "failure", "denied", "crash"] {
                assert!(!message.contains(word), "{message:?} contains {word:?}");
            }
        }
    }
}
