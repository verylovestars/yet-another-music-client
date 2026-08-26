/// Whether the transport is running.
///
/// This is the transport's own state, not the audio backend's — nothing in the
/// workspace decodes audio yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayState {
    #[default]
    Paused,
    Playing,
}

impl PlayState {
    /// The state reached by pressing play/pause once.
    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Paused => Self::Playing,
            Self::Playing => Self::Paused,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggling_twice_returns_to_the_start() {
        let state = PlayState::default();
        assert_eq!(state, PlayState::Paused);
        assert_eq!(state.toggled(), PlayState::Playing);
        assert_eq!(state.toggled().toggled(), PlayState::Paused);
    }
}
