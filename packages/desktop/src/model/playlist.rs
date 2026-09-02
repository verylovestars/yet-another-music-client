use ymapi::{ApiError, ContextDetail, TrackSummary};

/// What the playlist screen has to show.
///
/// Three states and no fourth: there is no placeholder rendering here, because
/// unlike Home this screen exists *for* one entity — designed content under a
/// real playlist's title would be a lie about that playlist rather than filler in
/// a section. An empty answer is a loaded entity with no tracks, which the screen
/// says outright.
/// `Loaded` is boxed because it is two hundred bytes beside two unit variants,
/// and this enum is cloned once per frame by the view that renders it.
#[derive(Debug, Clone, Default)]
pub enum DetailState {
    #[default]
    Loading,
    Loaded(Box<ContextDetail>),
    /// The fetch failed and a retry is offered. The screen stays laid out and
    /// the back control stays usable.
    Failed,
}

impl DetailState {
    #[must_use]
    pub fn detail(&self) -> Option<&ContextDetail> {
        match self {
            Self::Loaded(detail) => Some(detail),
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
    /// Every error is a failure with a retry, including `RequiresAccount` —
    /// which cannot in fact arrive, because neither detail endpoint is
    /// account-bound (both answer HTTP 200 anonymously, probed 2026-08-29). If
    /// one ever became account-bound, a retry that fails the same way is a
    /// better answer than a screen that quietly pretends the entity is empty.
    pub fn for_result(result: Result<ContextDetail, ApiError>) -> Self {
        match result {
            Ok(detail) => Self::Loaded(Box::new(detail)),
            Err(_) => Self::Failed,
        }
    }
}

/// The positions of the tracks a query matches, in the entity's own order.
///
/// **Positions, not tracks.** Activating a filtered row has to queue the whole
/// entity starting at that track, so the row must carry its index in the entity
/// rather than its index in the filtered view — filtering with a `Vec<&Track>`
/// and then playing `index` would start the queue at the wrong track for every
/// query that skips anything.
///
/// A blank query is every position rather than none, so clearing the field
/// restores the list without a second code path.
#[must_use]
pub fn matching(tracks: &[TrackSummary], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();

    tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            query.is_empty()
                || track.title.to_lowercase().contains(&query)
                || track.artists.to_lowercase().contains(&query)
        })
        .map(|(index, _)| index)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ymapi::{ContextKind, ContextRef};

    use super::*;

    fn track(title: &str, artists: &str) -> TrackSummary {
        TrackSummary {
            id: title.to_string(),
            title: title.to_string(),
            artists: artists.to_string(),
            cover_uri: None,
            duration: Some(Duration::from_secs(180)),
            album_id: None,
            genre: None,
        }
    }

    fn tracks() -> Vec<TrackSummary> {
        vec![
            track("Memories", "David Guetta, Kid Cudi"),
            track("Window Rain", "Tokyo Sketchbook"),
            track("Warm Static", "Cloud Motel"),
        ]
    }

    #[test]
    fn a_blank_query_matches_everything() {
        assert_eq!(matching(&tracks(), ""), [0, 1, 2]);
        assert_eq!(matching(&tracks(), "   "), [0, 1, 2]);
    }

    #[test]
    fn a_query_matches_a_title_whatever_its_case() {
        assert_eq!(matching(&tracks(), "WARM"), [2]);
        assert_eq!(matching(&tracks(), "rain"), [1]);
    }

    /// The artist is searched too: the design's placeholder says "трека", but a
    /// list of a hundred tracks is navigated by artist as often as by title.
    #[test]
    fn a_query_matches_an_artist() {
        assert_eq!(matching(&tracks(), "cudi"), [0]);
    }

    /// The whole reason this returns positions: row 2 of the filtered view is
    /// track 2 of the entity, and playing it must start the queue there.
    #[test]
    fn positions_are_the_entitys_own() {
        assert_eq!(matching(&tracks(), "Cloud Motel"), [2]);
    }

    #[test]
    fn a_query_that_matches_nothing_matches_nothing() {
        assert!(matching(&tracks(), "полночь").is_empty());
    }

    #[test]
    fn a_failure_is_a_failure_and_not_an_empty_entity() {
        let state = DetailState::for_result(Err(ApiError::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(state.detail().is_none());
    }

    /// The two bodies the service actually sends, captured live on 2026-08-29
    /// and redacted to `invocationInfo: "REDACTED"`. The playlist's `tracks`
    /// array is trimmed to three, which is deliberate and load-bearing: the
    /// header must quote the service's `trackCount` of 162 rather than the
    /// length of the list it happens to hold, and a fixture where the two agree
    /// could not tell the difference.
    ///
    /// Both playlists here are public editorial ones. Neither carries an account
    /// identity.
    const LIVE_PLAYLIST: &str = include_str!("../../../ymapi/fixtures/playlist_detail.json");
    const LIVE_ALBUM: &str = include_str!("../../../ymapi/fixtures/album_with_tracks.json");

    #[test]
    fn the_real_playlist_body_yields_a_drawable_screen() {
        let context = ContextRef::Playlist {
            uid: 139954184,
            kind: 1632,
        };
        let response: ymapi::PlaylistResponse = serde_json::from_str(LIVE_PLAYLIST)
            .expect("the body the service actually sends must deserialise");

        let detail = DetailState::for_result(response.into_detail(context))
            .detail()
            .cloned()
            .expect("the playlist must load");

        assert_eq!(detail.kind, ContextKind::Playlist);
        assert_eq!(detail.title, "Авиарежим: плейлист в самолёт");
        assert_eq!(detail.subtitle.as_deref(), Some("Музыкальная редакция"));
        assert!(
            detail
                .description
                .as_deref()
                .is_some_and(|text| text.starts_with("Треки, которые погружают"))
        );
        assert_eq!(detail.track_count, Some(162));
        assert_eq!(detail.total, Some(Duration::from_millis(31_244_920)));
        assert_eq!(detail.likes, Some(80_503));

        // The service's count, not the list's: the fixture holds three tracks
        // under a `trackCount` of 162.
        assert_eq!(detail.tracks.len(), 3);
        assert_eq!(detail.tracks[0].id, "364729");
        assert_eq!(detail.tracks[0].title, "Memories");
        assert_eq!(detail.tracks[0].artists, "David Guetta, Kid Cudi");
        assert_eq!(
            detail.tracks[0].duration,
            Some(Duration::from_millis(210_840))
        );

        assert!(
            detail
                .cover_uri
                .as_deref()
                .and_then(|uri| ymapi::cover_url(uri, ymapi::CoverSize::Card))
                .is_some_and(|url| url.contains("/400x400")),
            "the hero cover must resolve"
        );
    }

    #[test]
    fn the_real_album_body_yields_a_drawable_screen() {
        let context = ContextRef::Album { id: 43481949 };
        let response: ymapi::AlbumResponse =
            serde_json::from_str(LIVE_ALBUM).expect("the body must deserialise");

        let detail = response.into_detail(context).expect("the album must load");

        assert_eq!(detail.kind, ContextKind::Album);
        assert_eq!(detail.title, "Robotboy");
        assert_eq!(detail.subtitle.as_deref(), Some("Yung Lean"));
        assert_eq!(detail.description, None);
        assert_eq!(detail.year, Some(2026));
        assert_eq!(detail.track_count, Some(1));

        // Flattened out of `volumes`, in order.
        assert_eq!(detail.tracks.len(), 1);
        assert_eq!(detail.tracks[0].id, "154645470");
        // An album states no duration of its own, so it is summed from tracks
        // that all carried one.
        assert_eq!(detail.total, Some(Duration::from_millis(154_830)));
    }
}
