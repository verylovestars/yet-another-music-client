use std::time::Duration;

use ymapi::{ApiError, ShelfEntry, TrackSummary};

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
/// Placeholder in both session states, and not because the endpoint is missing —
/// though it is: `yandex-music` 0.7.0 has no play-history call at all. The
/// reason is that with audio output a non-goal, nothing in this app has been
/// played, so any source would put content under a heading that claims the user
/// listened to it.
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
    Loaded(Vec<ShelfEntry>),
    /// The fetch failed and a retry is offered. The shelf still shows the
    /// designed six behind the notice.
    Failed,
}

impl ShelfState {
    /// Whether the real entities are showing.
    #[must_use]
    pub fn entries(&self) -> Option<&[ShelfEntry]> {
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
    /// `RequiresAccount` is deliberately *not* a failure: the anonymous form is
    /// the correct rendering, and offering a retry for something only signing in
    /// resolves is a dead end.
    pub fn for_result(result: Result<Vec<ShelfEntry>, ApiError>) -> Self {
        match result {
            Ok(entries) if entries.is_empty() => Self::Placeholder,
            Ok(entries) => Self::Loaded(entries),
            Err(ApiError::RequiresAccount) => Self::Placeholder,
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
    pub fn for_result(result: Result<Vec<TrackSummary>, ApiError>) -> (Self, Vec<String>) {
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

    fn entry(title: &str) -> ShelfEntry {
        ShelfEntry {
            id: "1".to_string(),
            title: title.to_string(),
            subtitle: None,
            cover_uri: None,
        }
    }

    /// Signing in resolves it, so it is the anonymous rendering and not a
    /// failure with a retry.
    #[test]
    fn requires_account_is_the_placeholder_state() {
        let state = ShelfState::for_result(Err(ApiError::RequiresAccount));

        assert!(matches!(state, ShelfState::Placeholder));
        assert!(!state.has_failed());
        assert!(state.entries().is_none());
    }

    #[test]
    fn a_real_failure_is_a_failure() {
        let state = ShelfState::for_result(Err(ApiError::Service("500".to_string())));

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
            TrackSummary {
                id: "1".to_string(),
                title: "Моя волна".to_string(),
                artists: String::new(),
                cover_uri: None,
                duration: None,
            },
            TrackSummary {
                id: "2".to_string(),
                title: "Второй".to_string(),
                artists: String::new(),
                cover_uri: None,
                duration: None,
            },
        ];

        let (state, ids) = WaveState::for_result(Ok(tracks));

        assert!(!state.has_failed());
        assert_eq!(ids, ["1".to_string(), "2".to_string()]);
    }

    /// A real `landing3?blocks=personalplaylists` response, captured from the
    /// live service on 2026-08-28 by
    /// `ymapi::client::tests::probe_what_the_landing_feed_names_as_a_cover`,
    /// reduced to the keys the app reads and redacted: `invocationInfo` and
    /// `contentId` are `REDACTED`. Nothing account-identifying survives — both
    /// entities are Yandex's own generated playlists owned by the service accounts
    /// `yamusic-premiere` and `yamusic-dejavu`, so every `uid` in it is theirs and
    /// none is the signed-in user's.
    ///
    /// The fixture lives in `packages/ymapi/fixtures/` beside the model it pins.
    /// The test lives here because deserialising it needs a JSON parser and
    /// `ymapi` has none: its request path decodes through
    /// `reqwest::Response::json`, and declaring `serde_json` there even as a
    /// dev-dependency adds a line to `Cargo.lock`, which this change must not
    /// touch. This crate already depends on it (`Cargo.toml:20`).
    const LIVE_LANDING_BODY: &str =
        include_str!("../../../ymapi/fixtures/landing3_personal_playlists.json");

    /// The body the service actually sends has to reach a drawable card.
    ///
    /// This is the guard the change that added covers lacked, and the one that
    /// would have caught the defect. Two shapes in the fixture are the point, and
    /// neither can be deserialised by `yandex-music` 0.7.0, which is what
    /// `YMApi::shelf_entries` used to call:
    ///
    /// - the block carries `"data": {"isWizardPassed": true}`, and `BlockData` is
    ///   `#[serde(untagged)]` over two *unit* variants, which accept only `null`
    ///   (`yandex-music-0.7.0/src/model/landing/mod.rs:42-47`);
    /// - neither playlist carries a `playlistUuid` key, and
    ///   `Playlist::playlist_uuid` is a required `String`
    ///   (`yandex-music-0.7.0/src/model/playlist/mod.rs:18`).
    ///
    /// Either one failed the whole `Landing`, so the fetch errored on every call
    /// and Home fell back to `DESIGNED_CARDS` — six tinted squares with no
    /// artwork, which is also Home's *correct* anonymous rendering. That is why
    /// nothing on screen gave the failure away, and why this has to be asserted
    /// rather than looked at. `signing_in_while_home_is_open_updates_the_feed`
    /// could not catch it either: it calls `load_shelf` itself and asserts only
    /// which branch the command takes, never seeing a response body.
    ///
    /// Asserts the whole chain in the order it happens: the body deserialises, the
    /// entities survive the reduction, `ShelfState` reports them as showing rather
    /// than falling back, and each `cover_uri` resolves to a `400x400` address.
    /// The URLs are compared literally because a resolver that dropped the
    /// `?version` query or left the `%%` template in place would still return
    /// `Some`. Those two URLs were confirmed to serve — HTTP 200, 141575 and
    /// 126305 bytes of PNG — by the probe named above; a URL that resolves and
    /// then 404s looks identical on screen to no cover at all.
    ///
    /// Do not "tidy" the fixture by adding a `playlistUuid` or dropping the
    /// block's `data`. Either edit removes exactly the coverage this exists for.
    #[test]
    fn the_real_landing_body_yields_drawable_cards() {
        let response: ymapi::LandingResponse = serde_json::from_str(LIVE_LANDING_BODY)
            .expect("the body the service actually sends must deserialise");

        let state = ShelfState::for_result(response.into_entries());
        let entries = state
            .entries()
            .expect("real entities must replace the designed cards");

        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.title.as_str())
                .collect::<Vec<_>>(),
            ["Премьера", "Дежавю"]
        );
        assert_eq!(
            entries[0].subtitle.as_deref(),
            Some("Только новинки, подобранные по вашим предпочтениям")
        );

        assert_eq!(
            entries
                .iter()
                .map(|entry| entry
                    .cover_uri
                    .as_deref()
                    .and_then(|uri| ymapi::cover_url(uri, ymapi::CoverSize::Card)))
                .collect::<Vec<_>>(),
            [
                Some(
                    "https://avatars.yandex.net/get-music-user-playlist/27701/sm9mbsY99OpXHv/400x400?1730453322475"
                        .to_string()
                ),
                Some(
                    "https://avatars.yandex.net/get-music-user-playlist/11300361/sm9iywbJziAOVn/400x400?1730448970240"
                        .to_string()
                ),
            ]
        );
    }

    #[test]
    fn a_failed_wave_hands_over_nothing() {
        let (state, ids) = WaveState::for_result(Err(ApiError::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(ids.is_empty());
    }
}
