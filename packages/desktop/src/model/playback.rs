use audio::AudioFault;
use ymapi::PlaybackLimit;

use crate::model::plural::seconds;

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
    ///
    /// The guest message is the design's string (§8) *rendered* from the limit
    /// rather than pasted: the design writes `"Гостям доступно 30 секунд трека"`,
    /// and taking the 30 literally would contradict the standing rule that a
    /// preview duration is read from the response and never assumed. Formatted
    /// from `duration.as_secs()`, it reproduces the design's string exactly in
    /// the 30-second case and stays true in every other.
    pub fn for_limit(limit: PlaybackLimit, signed_in: bool) -> Option<Self> {
        match (limit, signed_in) {
            (PlaybackLimit::Full, _) => None,

            (PlaybackLimit::Preview { duration }, false) => {
                let n = duration.as_secs();

                Some(Self {
                    message: format!("Гостям доступно {n} {} трека", seconds(n)),
                    sign_in_resolves: true,
                })
            }

            (PlaybackLimit::Preview { duration }, true) => {
                let n = duration.as_secs();

                Some(Self {
                    message: format!("По вашей подписке доступно {n} {} трека", seconds(n)),
                    sign_in_resolves: false,
                })
            }

            (PlaybackLimit::Unavailable, false) => Some(Self {
                message: "Трек доступен после входа в аккаунт".to_string(),
                sign_in_resolves: true,
            }),

            (PlaybackLimit::Unavailable, true) => Some(Self {
                message: "Трек недоступен для вашего аккаунта".to_string(),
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
            message: "Войдите, чтобы слушать треки целиком".to_string(),
            sign_in_resolves: true,
        })
    }
}

/// Playback failed.
///
/// A separate type from [`PlaybackNotice`] on purpose, and the distinction is
/// the whole point of it. A notice describes a *limit* the service applied and
/// may never be worded as an error — a rule a test enforces by scanning notice
/// copy for Russian error stems. A fault describes something that did not work,
/// and dressing that up as a feature would be a lie in the other direction.
///
/// Carries no detail beyond the variant. The engine's own fault type carries
/// none either: a stream URL is a signed, account-bearing secret, and a message
/// able to hold one is a message that eventually shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackFault {
    /// No stream could be resolved, or the bytes were not decodable.
    NotStarted,
    /// The machine has no usable audio output.
    NoOutput,
    /// Playback began and then stopped for a reason that was not the end of the
    /// track.
    Interrupted,
}

impl PlaybackFault {
    /// What the player bar shows in place of the Output cluster.
    ///
    /// Russian, like every other string the app renders, and plainly worded:
    /// these say that something failed, because something did.
    pub fn message(self) -> &'static str {
        match self {
            Self::NotStarted => "Не удалось начать воспроизведение",
            Self::NoOutput => "Нет доступного аудиоустройства",
            Self::Interrupted => "Воспроизведение прервалось",
        }
    }

    /// Translate the engine's fault into what the user is told.
    ///
    /// The mapping collapses `Stream` and `Decode` into one message: the
    /// difference between "the bytes never came" and "the bytes were not audio"
    /// is a difference in what *we* should investigate, not in anything the user
    /// can act on.
    pub fn from_audio(fault: AudioFault) -> Self {
        match fault {
            AudioFault::Output => Self::NoOutput,
            AudioFault::Stream | AudioFault::Decode => Self::NotStarted,
            AudioFault::Seek => Self::Interrupted,
        }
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

    /// The 30-second case must reproduce the design's string (§8) exactly.
    #[test]
    fn the_guest_notice_is_the_designs_string() {
        let notice = PlaybackNotice::for_limit(PREVIEW, false).expect("a preview is constrained");

        assert_eq!(notice.message, "Гостям доступно 30 секунд трека");
    }

    /// The duration comes from the limit, so it is whatever the service said —
    /// never a hard-coded 30 — and the noun agrees with it.
    #[test]
    fn the_preview_length_is_taken_from_the_limit() {
        let limit = PlaybackLimit::Preview {
            duration: Duration::from_secs(45),
        };

        let notice = PlaybackNotice::for_limit(limit, false).expect("a preview is constrained");

        assert_eq!(notice.message, "Гостям доступно 45 секунд трека");
    }

    #[test]
    fn the_seconds_noun_agrees_with_the_number() {
        let for_secs = |n: u64| {
            PlaybackNotice::for_limit(
                PlaybackLimit::Preview {
                    duration: Duration::from_secs(n),
                },
                false,
            )
            .expect("a preview is constrained")
            .message
        };

        assert_eq!(for_secs(21), "Гостям доступно 21 секунда трека");
        assert_eq!(for_secs(22), "Гостям доступно 22 секунды трека");
        assert_eq!(for_secs(30), "Гостям доступно 30 секунд трека");
    }

    #[test]
    fn an_anonymous_user_is_offered_sign_in() {
        let notice = PlaybackNotice::for_limit(PREVIEW, false).expect("constrained");

        assert!(notice.sign_in_resolves);
        assert!(notice.message.contains("Гостям"));
    }

    /// Signing in would not help someone who is already signed in, so the notice
    /// must not offer it.
    #[test]
    fn a_signed_in_user_is_not_told_to_sign_in() {
        let notice = PlaybackNotice::for_limit(PREVIEW, true).expect("constrained");

        assert!(!notice.sign_in_resolves);
        assert!(notice.message.contains("подписке"));
        assert!(!notice.message.contains("Войдите"));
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
    ///
    /// The stems are Russian because the copy is: scanning for `error` or
    /// `failed` against Russian strings would pass trivially and prove nothing.
    /// `недоступ` is deliberately *not* banned — it appears in "Трек недоступен
    /// для вашего аккаунта", which states an availability fact rather than a
    /// failure.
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

            for stem in ["ошиб", "сбой", "не удалось", "отказ", "авари"]
            {
                assert!(!message.contains(stem), "{message:?} contains {stem:?}");
            }
        }
    }
}
