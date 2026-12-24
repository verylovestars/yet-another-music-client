use ya_music::{Error, Track, Tracklist};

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
    Loaded(Box<Tracklist>),
    /// The fetch failed and a retry is offered. The screen stays laid out and
    /// the back control stays usable.
    Failed,
}

impl DetailState {
    #[must_use]
    pub fn detail(&self) -> Option<&Tracklist> {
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
    /// Every error is a failure with a retry, including `AccountRequired` —
    /// which cannot in fact arrive, because neither detail endpoint is
    /// account-bound (both answer HTTP 200 anonymously, probed 2026-08-29). If
    /// one ever became account-bound, a retry that fails the same way is a
    /// better answer than a screen that quietly pretends the entity is empty.
    pub fn for_result(result: Result<Tracklist, Error>) -> Self {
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
pub fn matching(tracks: &[Track], query: &str) -> Vec<usize> {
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

    use super::*;

    fn track(title: &str, artists: &str) -> Track {
        Track {
            id: title.to_string(),
            title: title.to_string(),
            artists: artists.to_string(),
            cover_uri: None,
            duration: Some(Duration::from_secs(180)),
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    fn tracks() -> Vec<Track> {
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
        let state = DetailState::for_result(Err(Error::Service("500".to_string())));

        assert!(state.has_failed());
        assert!(state.detail().is_none());
    }
}
