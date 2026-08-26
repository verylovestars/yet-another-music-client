use std::time::Duration;

use yandex_music::model::track::Track;

/// A track, reduced to what this app renders.
///
/// Keeps the vendor's models out of every other package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackSummary {
    pub id: String,
    pub title: String,
    /// Artists joined for display. Empty when the service named none.
    pub artists: String,
    pub cover_uri: Option<String>,
    pub duration: Option<Duration>,
}

impl From<&Track> for TrackSummary {
    fn from(track: &Track) -> Self {
        let artists = track
            .artists
            .iter()
            .filter_map(|artist| artist.name.as_deref())
            .collect::<Vec<_>>()
            .join(", ");

        Self {
            id: track.id.clone(),
            title: track.title.clone().unwrap_or_default(),
            artists,
            cover_uri: track.cover_uri.clone(),
            duration: track.duration,
        }
    }
}
