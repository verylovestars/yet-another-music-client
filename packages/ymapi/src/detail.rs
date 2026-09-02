use std::time::Duration;

use serde::{Deserialize, Deserializer};

use crate::envelope::{Envelope, non_blank};
use crate::error::ApiError;
use crate::recent::ContextRef;
use crate::track::TrackSummary;

/// Which of the two detail shapes an answer came from.
///
/// Kept as a field on one struct rather than expressed as two types: the screen
/// draws one layout, and two types would mean two renderers for one design. What
/// differs by kind — the kicker, and whether the second line is an owner or a
/// list of artists — is resolved during reduction, where the wire shape is still
/// in view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextKind {
    Playlist,
    Album,
}

/// One playlist or album, reduced to what the screen draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextDetail {
    pub context: ContextRef,
    pub kind: ContextKind,
    pub title: String,
    /// A playlist's owner, or an album's artists. `None` when the service named
    /// neither, which the screen answers by omitting the line rather than by
    /// substituting anything.
    pub subtitle: Option<String>,
    pub description: Option<String>,
    /// The service's size-templated cover path, carried unresolved.
    /// [`crate::cover_url`] is the one resolver.
    pub cover_uri: Option<String>,
    /// The count the service states, which is **not** `tracks.len()`: a track the
    /// reduction skipped, or one the service withheld, leaves the two disagreeing,
    /// and the metadata line quotes the service rather than what survived.
    pub track_count: Option<u64>,
    pub total: Option<Duration>,
    pub likes: Option<u64>,
    /// Albums only.
    pub year: Option<u32>,
    /// Every track the answer carried, in the order it carried them. Both
    /// endpoints send the whole list inline, so nothing pages and nothing needs
    /// a second round trip.
    pub tracks: Vec<TrackSummary>,
}

// --- The wire model ---------------------------------------------------------
//
// Hand-written for the reason `shelf.rs` sets out at length: `yandex-music`
// 0.7.0's `Playlist` requires a `playlistUuid` the service does not always send,
// and its landing models are untagged unit enums. Every field below is optional
// and defaulted, nothing is `#[serde(untagged)]`, and a track that cannot be read
// is skipped rather than failing the screen.
//
// Both bodies were captured from the live service on 2026-08-29 and are pinned by
// `packages/ymapi/fixtures/playlist_detail.json` and `album_with_tracks.json`,
// which a regression test in `packages/desktop` drives end to end.

/// `GET /users/{uid}/playlists/{kind}`.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct PlaylistResponse(Envelope<PlaylistBody>);

/// `GET /albums/{id}/with-tracks`.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct AlbumResponse(Envelope<AlbumBody>);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlaylistBody {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    owner: Option<WireOwner>,
    #[serde(default)]
    cover: Option<WireCover>,
    #[serde(default)]
    track_count: Option<u64>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    likes_count: Option<u64>,
    /// `tracks[].track`: the wrapper carries the position and the timestamp,
    /// neither of which this screen draws.
    #[serde(default)]
    tracks: Vec<WireTrackItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AlbumBody {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    cover_uri: Option<String>,
    #[serde(default)]
    artists: Vec<WireArtist>,
    #[serde(default)]
    track_count: Option<u64>,
    #[serde(default)]
    likes_count: Option<u64>,
    #[serde(default)]
    year: Option<u32>,
    /// A disc each, in order. Flattened, because the design draws one list.
    #[serde(default)]
    volumes: Vec<Vec<WireTrack>>,
}

#[derive(Debug, Default, Deserialize)]
struct WireOwner {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WireCover {
    #[serde(default)]
    uri: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WireArtist {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireTrackItem {
    #[serde(default)]
    track: Option<WireTrack>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireTrack {
    /// Sent as a JSON string in every body observed, but the service is not
    /// consistent about this across endpoints, and a number here would otherwise
    /// fail the *whole* response rather than one row. Read through
    /// [`id_as_string`], which accepts both spellings and nothing else — the
    /// point being to widen one field, not to reach for `#[serde(untagged)]`.
    #[serde(default, deserialize_with = "id_as_string")]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    duration_ms: Option<u64>,
    #[serde(default)]
    cover_uri: Option<String>,
    #[serde(default)]
    artists: Vec<WireArtist>,
    /// The releases this track is on. Only the id and the genre are read: the
    /// row that offers `Перейти к альбому` navigates by id and captions the
    /// destination from the album screen's own response, and the genre is what
    /// the Liked screen's chips are counted over.
    #[serde(default)]
    albums: Vec<WireAlbum>,
}

/// An album reference on a track, reduced to the one field a row needs.
#[derive(Debug, Deserialize)]
struct WireAlbum {
    /// Read through [`album_id_as_number`] for the same reason the track id is
    /// read through [`id_as_string`]: the service is not consistent about
    /// whether an id is a JSON number or a JSON string, and a track whose album
    /// id arrives in the other spelling should lose the album action, not fail
    /// the whole response.
    #[serde(default, deserialize_with = "album_id_as_number")]
    id: Option<u64>,
    /// The service's genre id for this album, carried so a track read from an
    /// album or playlist body agrees with the same track read through
    /// `YMApi::tracks`. Optional on the wire and optional here.
    #[serde(default)]
    genre: Option<String>,
}

/// Accept an album id written as `364729` or as `"364729"`, and answer `None`
/// for anything else -- a malformed id costs this track its album action and
/// nothing more.
fn album_id_as_number<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Number(u64),
        Text(String),
    }

    Ok(
        Option::<Id>::deserialize(deserializer)?.and_then(|id| match id {
            Id::Number(number) => Some(number),
            Id::Text(text) => text.parse().ok(),
        }),
    )
}

/// Accept a track id written as `"364729"` or as `364729`.
fn id_as_string<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Id {
        Text(String),
        Number(u64),
    }

    // The one `untagged` in this crate, and deliberately so: its arms are a
    // `String` and a `u64`, which serde discriminates by JSON type with no
    // ambiguity. The hazard written up in `shelf.rs` is untagged over *unit*
    // variants, which accept only `null` and silently fail every object.
    Ok(Option::<Id>::deserialize(deserializer)?.map(|id| match id {
        Id::Text(text) => text,
        Id::Number(number) => number.to_string(),
    }))
}

impl PlaylistResponse {
    pub fn into_detail(self, context: ContextRef) -> Result<ContextDetail, ApiError> {
        let body = self.0.into_result("the playlist")?;

        Ok(ContextDetail {
            context,
            kind: ContextKind::Playlist,
            // A playlist with no title still has tracks to play, so it is not a
            // failure — the header simply has nothing to caption it with, and
            // says so rather than inventing a name.
            title: non_blank(body.title.as_deref()).unwrap_or_default(),
            subtitle: body
                .owner
                .as_ref()
                .and_then(|owner| non_blank(owner.name.as_deref())),
            description: non_blank(body.description.as_deref()),
            cover_uri: body
                .cover
                .as_ref()
                .and_then(|cover| non_blank(cover.uri.as_deref())),
            track_count: body.track_count,
            total: body.duration_ms.map(Duration::from_millis),
            likes: body.likes_count,
            year: None,
            tracks: body
                .tracks
                .iter()
                .filter_map(|item| item.track.as_ref())
                .filter_map(WireTrack::reduce)
                .collect(),
        })
    }
}

impl AlbumResponse {
    pub fn into_detail(self, context: ContextRef) -> Result<ContextDetail, ApiError> {
        let body = self.0.into_result("the album")?;

        let tracks: Vec<TrackSummary> = body
            .volumes
            .iter()
            .flatten()
            .filter_map(WireTrack::reduce)
            .collect();

        // An album states no duration of its own, so it is summed from the
        // tracks — and only when every one of them carried a duration, because a
        // partial sum under a total is a wrong number rather than a missing one.
        let total = tracks
            .iter()
            .map(|track| track.duration)
            .try_fold(Duration::ZERO, |sum, duration| Some(sum + duration?));

        Ok(ContextDetail {
            context,
            kind: ContextKind::Album,
            title: non_blank(body.title.as_deref()).unwrap_or_default(),
            subtitle: join_artists(&body.artists),
            description: None,
            cover_uri: non_blank(body.cover_uri.as_deref()),
            track_count: body.track_count,
            total: (!tracks.is_empty()).then_some(total).flatten(),
            likes: body.likes_count,
            year: body.year,
            tracks,
        })
    }
}

impl WireTrack {
    /// One row, or `None` when there is not enough of it to be one.
    ///
    /// An id is required because it is what the player resolves a stream by; a
    /// title is required because it is the row's own label. Everything else is
    /// optional and the row draws around it.
    pub(crate) fn reduce(&self) -> Option<TrackSummary> {
        Some(TrackSummary {
            id: non_blank(self.id.as_deref())?,
            title: non_blank(self.title.as_deref())?,
            artists: join_artists(&self.artists).unwrap_or_default(),
            cover_uri: non_blank(self.cover_uri.as_deref()),
            duration: self.duration_ms.map(Duration::from_millis),
            album_id: self.albums.first().and_then(|album| album.id),
            // The same first album as `album_id`, so the two never name
            // different releases.
            genre: self
                .albums
                .first()
                .and_then(|album| non_blank(album.genre.as_deref())),
        })
    }
}

/// Artist names joined the way [`TrackSummary`] joins them, so the same artists
/// read identically in a row, on a card and in a header.
fn join_artists(artists: &[WireArtist]) -> Option<String> {
    let names: Vec<String> = artists
        .iter()
        .filter_map(|artist| non_blank(artist.name.as_deref()))
        .collect();

    (!names.is_empty()).then(|| names.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn album(id: u64, genre: Option<&str>) -> WireAlbum {
        WireAlbum {
            id: Some(id),
            genre: genre.map(ToString::to_string),
        }
    }

    fn track(albums: Vec<WireAlbum>) -> WireTrack {
        WireTrack {
            id: Some("42".to_string()),
            title: Some("Хмурый".to_string()),
            duration_ms: None,
            cover_uri: None,
            artists: Vec::new(),
            albums,
        }
    }

    /// The genre and the album id must come from the **same** album, or a row's
    /// chip and its `Перейти к альбому` would name two different releases. A
    /// track on its own rap release and on a pop compilation is the case that
    /// tells them apart.
    #[test]
    fn the_genre_comes_from_the_same_first_album_as_the_id() {
        let reduced = track(vec![album(1, Some("rusrap")), album(2, Some("pop"))])
            .reduce()
            .expect("an id and a title are enough");

        assert_eq!(reduced.genre.as_deref(), Some("rusrap"));
        assert_eq!(reduced.album_id, Some(1));
    }

    /// A missing genre costs the row a chip, not the row.
    #[test]
    fn a_track_with_no_album_genre_still_reduces() {
        let none = track(Vec::new()).reduce().expect("still a row");
        assert_eq!(none.genre, None);
        assert_eq!(none.album_id, None);

        let untagged = track(vec![album(1, None)]).reduce().expect("still a row");
        assert_eq!(untagged.genre, None);

        let blank = track(vec![album(1, Some("  "))]).reduce().expect("a row");
        assert_eq!(blank.genre, None, "a blank genre is an absent one");
    }
}
