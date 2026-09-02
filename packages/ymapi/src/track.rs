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
    /// The service's size-templated cover path, carried unresolved.
    ///
    /// Not fetchable as it stands: it holds the service's size template and no
    /// scheme. [`crate::cover_url`] is the one resolver — the size belongs to the
    /// slot that draws the track, and a row, the player bar and a card each want
    /// a different one from the same summary.
    ///
    /// `None` when the service named no cover, which the caller answers by
    /// drawing its placeholder rather than by requesting anything.
    pub cover_uri: Option<String>,
    pub duration: Option<Duration>,
    /// The album this track is on, when the service named one.
    ///
    /// Carried so a row can offer `Перейти к альбому` without a second request:
    /// the route this app navigates to is `ContextRef::Album { id }`, which
    /// needs nothing else. `None` is ordinary — a single, or a search result
    /// the service returned without its albums — and the caller answers it by
    /// not offering the action rather than by offering a dead one.
    ///
    /// The **first** album when the service names several. A track can be on a
    /// compilation as well as on its own release, and there is no field on the
    /// menu item for a choice; the service lists the canonical release first.
    pub album_id: Option<u64>,
    /// The service's own genre id for the album above — `rusrap`, `electronics`
    /// — never a title, and never translated here.
    ///
    /// The **first** album's, by the same rule [`Self::album_id`] follows: a row
    /// whose chip and whose `Перейти к альбому` named different albums would be
    /// describing two releases at once. `None` when the track names no album or
    /// the album names no genre, which costs the row a chip and nothing else.
    ///
    /// It is read from the response the caller already has. Naming it in Russian
    /// is a separate, once-per-process request ([`crate::YMApi::genres`]).
    pub genre: Option<String>,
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
            // The vendor types the id as `u32`; `ContextRef::Album` takes a
            // `u64`, and the widening is lossless.
            album_id: track
                .albums
                .first()
                .and_then(|album| album.id)
                .map(u64::from),
            genre: track.albums.first().and_then(|album| album.genre.clone()),
        }
    }
}
