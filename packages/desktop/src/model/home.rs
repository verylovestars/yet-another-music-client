use std::time::Duration;

use ya_music::{Error, PersonalPlaylist, RecentTracklist, Track};

/// One of the design's six placeholder shelf cards (§4.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesignedCard {
    pub title: &'static str,
    pub subtitle: &'static str,
    /// The design's cover tint, as an `0xRRGGBB` literal.
    pub tint: u32,
}

/// The six cards, verbatim from §4.2.
///
/// These are the baseline the shelf renders whenever real landing entities are
/// not available — anonymous, in flight and failed alike. Three of the subtitles
/// are first-person claims about the user's listening, which is exactly why the
/// cards are marked provisional wherever they are drawn.
pub const DESIGNED_CARDS: &[DesignedCard] = &[
    DesignedCard {
        title: "Плейлист дня",
        subtitle: "Обновлён сегодня",
        tint: 0xC9CFD3,
    },
    DesignedCard {
        title: "Дежавю",
        subtitle: "Треки, которые вы любили",
        tint: 0xDCD3C2,
    },
    DesignedCard {
        title: "Премьера",
        subtitle: "Новое у ваших артистов",
        tint: 0xCBD2C8,
    },
    DesignedCard {
        title: "Тайник",
        subtitle: "Редко слушаете",
        tint: 0xD5CBD2,
    },
    DesignedCard {
        title: "Кинопоиск",
        subtitle: "Саундтреки недели",
        tint: 0xD2D6DC,
    },
    DesignedCard {
        title: "Ночь",
        subtitle: "Спокойный вечер",
        tint: 0xCFD4CB,
    },
];

/// One of the design's four placeholder recent rows (§4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DesignedRow {
    pub title: &'static str,
    pub artist: &'static str,
    pub seconds: u64,
}

impl DesignedRow {
    pub fn duration(self) -> Duration {
        Duration::from_secs(self.seconds)
    }
}

/// The four rows, verbatim from §4.3.
///
/// No longer the *only* thing `"Недавно прослушанное"` can show — the account's
/// own history reaches it through [`RecentState`] — but still what it shows when
/// there is no history to show: anonymous, in flight, failed, and an account that
/// has played nothing yet. They are marked provisional wherever they are drawn,
/// because three of the four rows would otherwise read as claims about this
/// user's listening.
pub const DESIGNED_ROWS: &[DesignedRow] = &[
    DesignedRow {
        title: "Хмурый",
        artist: "Лауд",
        seconds: 84,
    },
    DesignedRow {
        title: "Кассета",
        artist: "Скриптонит",
        seconds: 251,
    },
    DesignedRow {
        title: "Тлеет",
        artist: "Мукка",
        seconds: 172,
    },
    DesignedRow {
        title: "Полночь",
        artist: "Три дня дождя",
        seconds: 187,
    },
];

/// What the shelf has to show.
///
/// One enum rather than a flag plus an option plus an error, so "loading and
/// failed at once" cannot be represented.
#[derive(Debug, Clone)]
pub enum ShelfState {
    /// The designed six. Anonymous sessions land here, and so does a failure.
    Placeholder,
    Loading,
    Loaded(Vec<PersonalPlaylist>),
    /// The fetch failed and a retry is offered. The shelf still shows the
    /// designed six behind the notice.
    Failed,
}

impl ShelfState {
    /// Whether the real entities are showing.
    #[must_use]
    pub fn entries(&self) -> Option<&[PersonalPlaylist]> {
        match self {
            Self::Loaded(entries) if !entries.is_empty() => Some(entries),
            _ => None,
        }
    }

    /// Whether a fetch is in flight.
    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// The state a completed fetch lands in.
    ///
    /// `AccountRequired` is deliberately *not* a failure: the anonymous form is
    /// the correct rendering, and offering a retry for something only signing in
    /// resolves is a dead end.
    pub fn for_result(result: Result<Vec<PersonalPlaylist>, Error>) -> Self {
        match result {
            Ok(entries) if entries.is_empty() => Self::Placeholder,
            Ok(entries) => Self::Loaded(entries),
            Err(Error::AccountRequired) => Self::Placeholder,
            Err(_) => Self::Failed,
        }
    }
}

/// What `"Недавно прослушанное"` has to show.
///
/// The same four states as [`ShelfState`], and deliberately a separate type
/// rather than a shared generic: the two differ in payload and in what they fall
/// back to, and a `Section<T>` would earn nothing but a type parameter at every
/// call site. What they *do* share is the rule that matters — `AccountRequired`
/// is not a failure — and that rule is written the same way in both because
/// getting it wrong offers a retry button that can never succeed.
#[derive(Debug, Clone)]
pub enum RecentState {
    /// The designed four rows. Anonymous sessions land here, so does an account
    /// with no history yet, and so does a failure.
    Placeholder,
    Loading,
    Loaded(Vec<RecentTracklist>),
    /// The fetch failed and a retry is offered. The section still shows the
    /// designed rows behind the notice.
    Failed,
}

impl RecentState {
    /// The account's own history, when that is what is showing.
    #[must_use]
    pub fn contexts(&self) -> Option<&[RecentTracklist]> {
        match self {
            Self::Loaded(contexts) if !contexts.is_empty() => Some(contexts),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// The state a completed fetch lands in.
    ///
    /// An empty answer is the placeholder rendering rather than an empty rail: an
    /// account that has played nothing yet gets the designed rows, marked
    /// provisional, not a heading over blank space.
    pub fn for_result(result: Result<Vec<RecentTracklist>, Error>) -> Self {
        match result {
            Ok(contexts) if contexts.is_empty() => Self::Placeholder,
            Ok(contexts) => Self::Loaded(contexts),
            Err(Error::AccountRequired) => Self::Placeholder,
            Err(_) => Self::Failed,
        }
    }
}

/// What the hero's primary action is doing.
#[derive(Debug, Clone, Default)]
pub enum WaveState {
    #[default]
    Idle,
    Loading,
    /// The wave failed to start. The hero stays usable.
    Failed,
}

impl WaveState {
    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// The state a completed wave request lands in, and the ordered track ids to
    /// hand to the player.
    ///
    /// Ids, and all of them: the wave is a stream of tracks, so the queue is the
    /// whole answer rather than its first element. Keeping only the first — as
    /// this did while there was no audio to advance — meant a wave that stopped
    /// after one track.
    pub fn for_result(result: Result<Vec<Track>, Error>) -> (Self, Vec<String>) {
        match result {
            Ok(tracks) if tracks.is_empty() => {
                // A wave that answered with no tracks is not a failure of this
                // app, but there is nothing to start either.
                (Self::Failed, Vec::new())
            }
            Ok(tracks) => (
                Self::Idle,
                tracks.into_iter().map(|track| track.id).collect(),
            ),
            Err(_) => (Self::Failed, Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six cards are the design's, character for character, including ё.
    #[test]
    fn the_designed_shelf_cards_match_the_design() {
        let expected = [
            ("Плейлист дня", "Обновлён сегодня", 0xC9CFD3),
            ("Дежавю", "Треки, которые вы любили", 0xDCD3C2),
            ("Премьера", "Новое у ваших артистов", 0xCBD2C8),
            ("Тайник", "Редко слушаете", 0xD5CBD2),
            ("Кинопоиск", "Саундтреки недели", 0xD2D6DC),
            ("Ночь", "Спокойный вечер", 0xCFD4CB),
        ];

        assert_eq!(DESIGNED_CARDS.len(), 6);
        for (card, (title, subtitle, tint)) in DESIGNED_CARDS.iter().zip(expected) {
            assert_eq!(card.title, title);
            assert_eq!(card.subtitle, subtitle);
            assert_eq!(card.tint, tint);
        }
    }

    /// The four rows are the design's, with the durations it writes as `m:ss`.
    #[test]
    fn the_designed_recent_rows_match_the_design() {
        let expected = [
            ("Хмурый", "Лауд", 84),
            ("Кассета", "Скриптонит", 251),
            ("Тлеет", "Мукка", 172),
            ("Полночь", "Три дня дождя", 187),
        ];

        assert_eq!(DESIGNED_ROWS.len(), 4);
        for (row, (title, artist, seconds)) in DESIGNED_ROWS.iter().zip(expected) {
            assert_eq!(row.title, title);
            assert_eq!(row.artist, artist);
            assert_eq!(row.seconds, seconds);
            assert_eq!(row.duration(), Duration::from_secs(seconds));
        }
    }

    fn entry(title: &str) -> PersonalPlaylist {
        PersonalPlaylist {
            entity_id: "1".to_string(),
            title: title.to_string(),
            description: None,
            cover_uri: None,
            id: None,
        }
    }

    /// Signing in resolves it, so it is the anonymous rendering and not a
    /// failure with a retry.
    #[test]
    fn requires_account_is_the_placeholder_state() {
        let state = ShelfState::for_result(Err(Error::AccountRequired));

        assert!(matches!(state, ShelfState::Placeholder));
        assert!(!state.has_failed());
        assert!(state.entries().is_none());
    }

    #[test]
    fn a_real_failure_is_a_failure() {
        let state = ShelfState::for_result(Err(Error::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(state.entries().is_none());
    }

    /// Real entities replace the designed six wholesale; a short block renders
    /// short rather than being topped up.
    #[test]
    fn loaded_entries_are_never_topped_up() {
        let state = ShelfState::for_result(Ok(vec![entry("Мой плейлист")]));

        let entries = state.entries().expect("entries are showing");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Мой плейлист");
    }

    /// An empty block is the placeholder rendering, not an empty shelf.
    #[test]
    fn an_empty_block_falls_back_to_the_designed_six() {
        let state = ShelfState::for_result(Ok(Vec::new()));

        assert!(matches!(state, ShelfState::Placeholder));
        assert!(state.entries().is_none());
    }

    #[test]
    fn a_wave_with_no_tracks_has_nothing_to_start() {
        let (state, ids) = WaveState::for_result(Ok(Vec::new()));

        assert!(state.has_failed());
        assert!(ids.is_empty());
    }

    /// The whole wave, in order — not its first track. A queue of one would stop
    /// after one track now that something advances it.
    #[test]
    fn a_wave_hands_over_every_track_in_order() {
        let tracks = vec![
            Track {
                id: "1".to_string(),
                title: "Моя волна".to_string(),
                artists: String::new(),
                cover_uri: None,
                duration: None,
                album_id: None,
                genre_id: None,
                artist_refs: Vec::new(),
                album_title: None,
            },
            Track {
                id: "2".to_string(),
                title: "Второй".to_string(),
                artists: String::new(),
                cover_uri: None,
                duration: None,
                album_id: None,
                genre_id: None,
                artist_refs: Vec::new(),
                album_title: None,
            },
        ];

        let (state, ids) = WaveState::for_result(Ok(tracks));

        assert!(!state.has_failed());
        assert_eq!(ids, ["1".to_string(), "2".to_string()]);
    }

    fn recent(title: &str) -> ya_music::RecentTracklist {
        ya_music::RecentTracklist {
            id: ya_music::TracklistId::Album(1),
            title: title.to_string(),
            subtitle: None,
            cover_uri: None,
        }
    }

    /// Signing in resolves it, so it is the anonymous rendering of the section
    /// and not a failure with a retry that could never succeed.
    #[test]
    fn a_recent_fetch_that_needs_an_account_is_the_placeholder_state() {
        let state = RecentState::for_result(Err(Error::AccountRequired));

        assert!(matches!(state, RecentState::Placeholder));
        assert!(!state.has_failed());
        assert!(state.contexts().is_none());
    }

    #[test]
    fn a_real_recent_failure_is_a_failure() {
        let state = RecentState::for_result(Err(Error::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(state.contexts().is_none());
    }

    /// An account that has played nothing yet gets the designed rows, not a
    /// heading over blank space.
    #[test]
    fn an_empty_history_falls_back_to_the_designed_rows() {
        let state = RecentState::for_result(Ok(Vec::new()));

        assert!(matches!(state, RecentState::Placeholder));
        assert!(state.contexts().is_none());
    }

    /// The service's order is the only order the heading can honestly claim, so
    /// nothing sorts, truncates or pads it.
    #[test]
    fn history_is_shown_in_the_order_it_arrived() {
        let state = RecentState::for_result(Ok(vec![recent("Robotboy"), recent("GO")]));

        let contexts = state.contexts().expect("history is showing");
        assert_eq!(
            contexts
                .iter()
                .map(|c| c.title.as_str())
                .collect::<Vec<_>>(),
            ["Robotboy", "GO"]
        );
    }

    #[test]
    fn a_failed_wave_hands_over_nothing() {
        let (state, ids) = WaveState::for_result(Err(Error::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(ids.is_empty());
    }
}
