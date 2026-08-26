/// Whether the queue repeats.
///
/// Two reachable modes, not three. The icon inventory has `repeat` and no
/// `repeat-1`, and one glyph with one tint axis cannot tell `All` from `One` —
/// an indistinguishable state is worse than an absent one. It stays an enum so
/// that adding `One` later touches the enum and one render arm, not every caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
}

impl RepeatMode {
    /// The mode reached by pressing repeat once.
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::Off,
        }
    }

    #[must_use]
    pub fn is_on(self) -> bool {
        matches!(self, Self::All)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycling_twice_returns_to_the_start() {
        let mode = RepeatMode::default();

        assert_eq!(mode, RepeatMode::Off);
        assert_eq!(mode.next(), RepeatMode::All);
        assert_eq!(mode.next().next(), RepeatMode::Off);
    }

    #[test]
    fn only_all_reads_as_on() {
        assert!(!RepeatMode::Off.is_on());
        assert!(RepeatMode::All.is_on());
    }
}
