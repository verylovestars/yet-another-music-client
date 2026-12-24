use rodio_http_player::AudioFault;

/// Playback failed.
///
/// A fault describes something that did not work, and is worded that way. It is
/// the only thing the bar says about playback: the *limit* a service applies —
/// a guest's 30-second preview — is now silent by design, clamped in
/// `PlayerVm::seekable_to` and never narrated, so there is no second copy type
/// beside this one to keep the two registers apart.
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
    /// What the player bar's artist line reads while the fault applies.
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
