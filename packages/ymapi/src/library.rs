//! The account's collection: what it likes, and what a card draws for each.
//!
//! One request answers the whole collection — `POST collection/sync` — and it
//! answers in bare ids. Everything else here turns those ids into the small
//! summaries a card renders, one type per kind.
//!
//! The vendor's collection models read the live body as they stand: probed on
//! 2026-09-02 by `client::tests::probe_what_the_collection_endpoints_answer`,
//! which reported HTTP 200 and a successful `serde_json::from_value::<Collection>`
//! for all four requested sections, and the same for `artists/{id}`, the batch
//! `albums` form and `users/{uid}/playlists/list`. So this module reduces the
//! vendor's types rather than re-modelling the wire, which is what `shelf.rs`,
//! `recent.rs` and `detail.rs` had to do for the endpoints whose vendor models
//! could *not* read a real answer. The bodies that probe captured are pinned as
//! `fixtures/{collection_sync,artist,albums,own_playlists}.json`, trimmed to a
//! few entries per section but otherwise verbatim.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use yandex_music::model::album::Album;
use yandex_music::model::artist::Artist;
use yandex_music::model::collection::Collection;
use yandex_music::model::playlist::Playlist;

use crate::envelope::non_blank;
use crate::recent::ContextRef;
use crate::shelf::{WireCover, choose_cover};

/// A playlist the account has liked, as the sync states it: an owner and a
/// per-owner number, and nothing else.
///
/// Its own type rather than a [`ContextRef`] because a liked playlist ref is a
/// *plan for a later request*, not yet a card — the sync answers no title and no
/// cover for one. It converts into the route value in one step when the surface
/// that draws it hydrates it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlaylistRef {
    pub uid: u64,
    /// The vendor types this `u32` here and [`ContextRef::Playlist`] takes a
    /// `u64`; the widening is lossless.
    pub kind: u64,
}

impl From<PlaylistRef> for ContextRef {
    fn from(reference: PlaylistRef) -> Self {
        Self::Playlist {
            uid: reference.uid,
            kind: reference.kind,
        }
    }
}

/// What one account's collection holds, in ids.
///
/// **No liked track ids.** The sync's liked-tracks section is read for exactly
/// one thing — the newest timestamp on it — and its ids are dropped at this
/// boundary. `track-likes` requires the liked set to have one owner and requires
/// that no surface derive likedness from another list; a second copy here would
/// be a second owner with a different fetch time, and the two would disagree the
/// moment a heart is toggled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CollectionSnapshot {
    /// Liked artist ids, newest like first.
    pub liked_artist_ids: Vec<u64>,
    /// Liked album ids, newest like first.
    pub liked_album_ids: Vec<u64>,
    /// Liked playlists, newest like first.
    pub liked_playlists: Vec<PlaylistRef>,
    /// When the account most recently liked a track, or `None` when it never
    /// has.
    ///
    /// Derived from the entries, because the answer carries no collection-level
    /// date: the section's `info` holds a `revision` and a checksum, and a
    /// revision is a counter. Rendering a counter as a date would be inventing
    /// one.
    pub liked_tracks_updated_at: Option<DateTime<Utc>>,
}

impl CollectionSnapshot {
    /// Reduce one sync answer.
    ///
    /// Each section is sorted newest-first by its own entry timestamp. The
    /// service does not answer in that order — the probe found the album and
    /// artist sections oldest-first — and every surface that draws this data
    /// draws it newest-first, so the order is established once, here, rather
    /// than by each of the four tabs.
    ///
    /// An absent section reduces to an empty list. The request names four
    /// sections and the probe found four answered, but a section this app did
    /// not get is one empty grid rather than a failed collection.
    pub(crate) fn from_collection(collection: Collection) -> Self {
        let mut artists: Vec<_> = collection
            .liked_artists
            .map(|section| section.liked)
            .unwrap_or_default();
        artists.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

        let mut albums: Vec<_> = collection
            .liked_albums
            .map(|section| section.liked)
            .unwrap_or_default();
        albums.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

        let mut playlists: Vec<_> = collection
            .liked_playlists
            .map(|section| section.liked)
            .unwrap_or_default();
        playlists.sort_by(|a, b| b.composite_data.timestamp.cmp(&a.composite_data.timestamp));

        Self {
            liked_artist_ids: artists.iter().map(|liked| liked.artist_id).collect(),
            liked_album_ids: albums.iter().map(|liked| liked.album_id).collect(),
            liked_playlists: playlists
                .iter()
                .map(|liked| PlaylistRef {
                    uid: liked.composite_data.uid,
                    kind: u64::from(liked.composite_data.kind),
                })
                .collect(),
            // The ids in this section go no further than this expression.
            liked_tracks_updated_at: collection
                .liked_tracks
                .and_then(|section| section.liked.iter().map(|liked| liked.timestamp).max()),
        }
    }
}

/// A liked artist, reduced to what a card draws.
///
/// A bare `u64` rather than a [`ContextRef`], because there is no artist route
/// to carry: `ContextRef` is `Playlist | Album` and this app has no artist
/// screen. Inventing a variant here would hand a card a route that goes nowhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSummary {
    pub id: u64,
    /// Required: an entity with no name is not a card, so it is skipped rather
    /// than drawn blank.
    pub name: String,
    /// The service's size-templated cover path, carried unresolved.
    /// [`crate::cover_url`] is the one resolver.
    pub cover_uri: Option<String>,
}

impl ArtistSummary {
    /// Reduce one artist, or `None` when the answer is not a card.
    pub(crate) fn from_artist(artist: &Artist) -> Option<Self> {
        Some(Self {
            // The vendor types the id as an `Option<String>`, normalised from
            // either a JSON number or a string. An id that will not parse is a
            // card whose identity is unknown, which is one card fewer.
            id: artist.id.as_deref()?.trim().parse().ok()?,
            name: non_blank(artist.name.as_deref())?,
            cover_uri: artist
                .cover
                .as_ref()
                .and_then(|cover| non_blank(cover.uri.as_deref())),
        })
    }
}

/// A liked album, reduced to what a card draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumSummary {
    /// The route that opens it.
    pub context: ContextRef,
    pub title: String,
    /// Artists joined for display, the way [`crate::TrackSummary`] joins them,
    /// so a two-artist album reads the same on a card as in a track row. Empty
    /// when the service named none.
    pub artists: String,
    pub cover_uri: Option<String>,
}

impl AlbumSummary {
    /// Reduce one album, or `None` when the answer is not a card.
    pub(crate) fn from_album(album: &Album) -> Option<Self> {
        Some(Self {
            // `u32` on the wire, `u64` on the route value: lossless.
            context: ContextRef::Album {
                id: u64::from(album.id?),
            },
            title: non_blank(album.title.as_deref())?,
            artists: album
                .artists
                .iter()
                .filter_map(|artist| non_blank(artist.name.as_deref()))
                .collect::<Vec<_>>()
                .join(", "),
            cover_uri: non_blank(album.cover_uri.as_deref()),
        })
    }
}

/// A playlist, reduced to what a card draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistSummary {
    /// The route that opens it.
    pub context: ContextRef,
    pub title: String,
    pub cover_uri: Option<String>,
    /// Who made it, as the second line of a card for a playlist this account
    /// does not own. `None` when the service named nobody — the card then draws
    /// no second line rather than a blank one.
    ///
    /// Read from `owner.name`, falling back through the two other human-readable
    /// spellings the vendor's `User` carries before the login, because the
    /// service leaves `name` empty for an account that never set one and a card
    /// captioned with an empty string is a rendering fault on screen.
    pub owner_name: Option<String>,
    /// The count the service stated, and `None` when it stated none. Never a
    /// substituted zero: "no tracks" and "the service did not say" are drawn
    /// differently.
    pub track_count: Option<u64>,
}

impl PlaylistSummary {
    /// Reduce one playlist, or `None` when the answer is not a card.
    pub(crate) fn from_playlist(playlist: &Playlist) -> Option<Self> {
        Some(Self {
            context: ContextRef::Playlist {
                uid: playlist.uid,
                kind: u64::from(playlist.kind),
            },
            title: non_blank(Some(&playlist.title))?,
            cover_uri: non_blank(playlist.cover.uri.as_deref()),
            owner_name: non_blank(playlist.owner.name.as_deref())
                .or_else(|| non_blank(playlist.owner.display_name.as_deref()))
                .or_else(|| non_blank(playlist.owner.full_name.as_deref()))
                .or_else(|| non_blank(Some(&playlist.owner.login))),
            track_count: Some(u64::from(playlist.track_count)),
        })
    }
}

// ---------------------------------------------------------------------------
// The card shape the *search* results and the library listings share, and the
// wire objects that reduce into it.
//
// Merge note: the liked-albums / liked-playlists / own-playlists *fetches*
// these wire types were first written for live on `collection/sync` above —
// one request answers the whole collection — so only the reduction survives,
// as the shape `search.rs` decodes into.
// ---------------------------------------------------------------------------

/// One album or playlist in the account's library, reduced to what a card draws.
///
/// One type for both, because a card needs an identity, a title, a subtitle and
/// a cover URI and that is as true of an album as of a playlist. Two types would
/// be two loading state machines, two renderers and two sets of tests differing
/// only in which wire field became the subtitle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// What the card opens. Required, unlike [`crate::ShelfEntry::context`]: an
    /// entry from a *library* listing that cannot be identified is not a card
    /// this app can do anything with, so it is skipped at the reduction rather
    /// than drawn as a dead square.
    pub context: ContextRef,
    pub title: String,
    /// The second line, decided where the entry is reduced rather than where it
    /// is drawn: an album's is its artists, a playlist's is its track count. The
    /// card never asks what kind of thing it is holding.
    pub subtitle: Option<String>,
    /// The service's size-templated cover path, carried unresolved.
    /// [`crate::cover_url`] is the one resolver, and the size belongs to the
    /// slot that draws the card.
    pub cover_uri: Option<String>,
    /// Whether the account owns this entity rather than merely having saved it.
    ///
    /// Answered here because this is the only place in the app where it is free:
    /// `users/{uid}/playlists/list` is *by definition* the account's own
    /// playlists and `users/{uid}/likes/playlists` is by definition other
    /// people's, so the request that produced an entry already knows. Deriving
    /// it later would mean comparing the entry's owner against the account uid,
    /// which would put the uid into a public type — the one thing this crate
    /// keeps to itself.
    ///
    /// Always `false` for an album: an album belongs to its label, an account
    /// can only like one, and there is no "my albums" request to be on the other
    /// side of.
    ///
    /// Nothing reads it yet. It exists because «Удалить плейлист» is the next
    /// action anyone will ask for and it is destructive, so the answer to *may
    /// this be deleted* must not be a guess made by the screen that offers it.
    pub owned: bool,
}

/// The Russian plural for a playlist's track count, which is the subtitle the
/// design draws under a playlist card (`Board - Collection Hover States`:
/// «24 трека»).
fn tracks_line(count: u64) -> String {
    // 11–14 take the many-form regardless of their last digit, which is the case
    // a naive `count % 10` gets wrong for 111, 112, 113 and 114.
    let noun = match (count % 100, count % 10) {
        (11..=14, _) => "треков",
        (_, 1) => "трек",
        (_, 2..=4) => "трека",
        _ => "треков",
    };

    format!("{count} {noun}")
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireAlbum {
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    title: Option<String>,
    /// A plain templated path on an album, not the `pic`-or-`mosaic` object a
    /// playlist sends.
    #[serde(default)]
    cover_uri: Option<String>,
    #[serde(default)]
    artists: Vec<WireArtist>,
}

#[derive(Debug, Deserialize)]
struct WireArtist {
    #[serde(default)]
    name: Option<String>,
}

impl WireAlbum {
    /// `None` for an album this cannot draw a card for. Skipping one entry is
    /// the right failure: a library is a list, and one unreadable row must not
    /// empty it.
    fn reduce(&self) -> Option<LibraryEntry> {
        let id = self.id?;
        let title = non_blank(self.title.as_deref())?;

        let artists: Vec<&str> = self
            .artists
            .iter()
            .filter_map(|artist| artist.name.as_deref().map(str::trim))
            .filter(|name| !name.is_empty())
            .collect();

        Some(LibraryEntry {
            context: ContextRef::Album { id },
            title,
            // An album with no readable artist gets no second line rather than
            // an empty one: a blank text node under the title changes the card's
            // height, and six cards of six heights is what that costs.
            subtitle: (!artists.is_empty()).then(|| artists.join(", ")),
            cover_uri: non_blank(self.cover_uri.as_deref()),
            // An album is never owned; see `LibraryEntry::owned`.
            owned: false,
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WirePlaylist {
    #[serde(default)]
    uid: Option<u64>,
    #[serde(default)]
    kind: Option<u64>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    track_count: Option<u64>,
    #[serde(default)]
    cover: Option<WireCover>,
}

impl WirePlaylist {
    /// `owned` is a parameter rather than something read off the object because
    /// the wire object does not say: the same `{uid, kind, title, ...}` shape
    /// arrives from the own-playlists list, from the liked-playlists list and
    /// from search, and only the request it came out of distinguishes them. A
    /// caller therefore cannot forget to state it.
    fn reduce(&self, owned: bool) -> Option<LibraryEntry> {
        // Both halves or neither. A `kind` with a guessed `uid` addresses a real
        // playlist that is not this one, which is worse than one card fewer.
        let (uid, kind) = self.uid.zip(self.kind)?;
        let title = non_blank(self.title.as_deref())?;

        Some(LibraryEntry {
            context: ContextRef::Playlist { uid, kind },
            subtitle: self.track_count.map(tracks_line),
            title,
            cover_uri: self.cover.as_ref().and_then(choose_cover),
            owned,
        })
    }
}

/// An album as the *search* response states it: the same fields as a liked
/// album, sent flat rather than wrapped in `{album, timestamp}`.
///
/// A separate type from [`WireAlbum`] only because serde needs one per shape;
/// the reduction is the same one, so it delegates rather than repeating it.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSearchAlbum(WireAlbum);

impl WireSearchAlbum {
    pub(crate) fn reduce(&self) -> Option<LibraryEntry> {
        self.0.reduce()
    }
}

/// A playlist as the search response states it — the same object
/// `users/{uid}/playlists/list` sends.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireSearchPlaylist(WirePlaylist);

impl WireSearchPlaylist {
    /// Never owned. Search answers the *catalogue*, not the library, so a hit
    /// that happens to be one of the account's own playlists still arrives with
    /// nothing on it saying so — and claiming ownership on a guess is what would
    /// offer a delete action for someone else's playlist.
    pub(crate) fn reduce(&self) -> Option<LibraryEntry> {
        self.0.reduce(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use yandex_music::model::collection::liked_albums::{LikedAlbum, LikedAlbumsCollection};
    use yandex_music::model::collection::liked_artists::{LikedArtist, LikedArtistsCollection};
    use yandex_music::model::collection::liked_playlists::{
        LikedPlaylist, LikedPlaylistData, LikedPlaylistInfo, LikedPlaylistsCollection,
    };
    use yandex_music::model::collection::liked_tracks::{LikedTrack, LikedTracksCollection};
    use yandex_music::model::collection::{CollectionChecksum, CollectionInfo};

    /// The captured answer, trimmed but otherwise as the service wrote it.
    const LIVE_SYNC: &str = include_str!("../fixtures/collection_sync.json");
    const LIVE_ARTIST: &str = include_str!("../fixtures/artist.json");
    const LIVE_ALBUMS: &str = include_str!("../fixtures/albums.json");
    const LIVE_PLAYLISTS: &str = include_str!("../fixtures/own_playlists.json");
    /// A playlist this account *likes* rather than owns, so the answer comes
    /// from another user's `users/{uid}/playlists?kinds=`.
    const LIVE_LIKED_PLAYLISTS: &str = include_str!("../fixtures/liked_playlists.json");

    fn at(timestamp: &str) -> DateTime<Utc> {
        timestamp.parse().expect("a fixed timestamp parses")
    }

    fn info() -> CollectionInfo {
        CollectionInfo {
            revision: 1,
            checksum: CollectionChecksum {
                album_ids_mur_mur2: None,
                liked_artist_ids_mur_mur2: None,
                disliked_artist_ids_mur_mur2: None,
                liked_clip_ids_mur_mur2: None,
                disliked_clip_ids_mur_mur2: None,
                liked_track_ids_mur_mur2: None,
                disliked_track_ids_mur_mur2: None,
            },
        }
    }

    fn collection(
        artists: Vec<(u64, &str)>,
        albums: Vec<(u64, &str)>,
        playlists: Vec<(u64, u32, &str)>,
        tracks: Vec<(&str, &str)>,
    ) -> Collection {
        Collection {
            liked_albums: Some(LikedAlbumsCollection {
                info: info(),
                liked: albums
                    .into_iter()
                    .map(|(album_id, timestamp)| LikedAlbum {
                        album_id,
                        timestamp: at(timestamp),
                    })
                    .collect(),
            }),
            liked_artists: Some(LikedArtistsCollection {
                info: info(),
                liked: artists
                    .into_iter()
                    .map(|(artist_id, timestamp)| LikedArtist {
                        artist_id,
                        timestamp: at(timestamp),
                    })
                    .collect(),
                disliked: Vec::new(),
            }),
            liked_clips: None,
            liked_playlists: Some(LikedPlaylistsCollection {
                liked: playlists
                    .into_iter()
                    .map(|(uid, kind, timestamp)| LikedPlaylist {
                        composite_data: LikedPlaylistData {
                            uid,
                            kind,
                            timestamp: at(timestamp),
                        },
                        info: LikedPlaylistInfo {
                            revision: 0,
                            snapshot: 1,
                        },
                    })
                    .collect(),
            }),
            liked_tracks: Some(LikedTracksCollection {
                info: info(),
                liked: tracks
                    .into_iter()
                    .map(|(track_id, timestamp)| LikedTrack {
                        track_id: track_id.to_string(),
                        album_id: None,
                        timestamp: at(timestamp),
                    })
                    .collect(),
                disliked: Vec::new(),
            }),
        }
    }

    /// Every section is published newest-first, whatever order it arrived in.
    /// The probe found the album and artist sections oldest-first, so this is
    /// the rule that keeps the four grids from drawing 2024 at the top.
    #[test]
    fn every_section_is_ordered_newest_first() {
        let snapshot = CollectionSnapshot::from_collection(collection(
            vec![
                (1, "2024-08-06T17:55:24Z"),
                (2, "2026-01-02T00:00:00Z"),
                (3, "2025-06-01T00:00:00Z"),
            ],
            vec![(10, "2025-02-04T06:53:29Z"), (11, "2026-02-04T06:53:29Z")],
            vec![
                (1000000001, 1007, "2025-03-28T09:17:51Z"),
                (2287949645, 1148841, "2025-12-01T08:01:58Z"),
            ],
            vec![],
        ));

        assert_eq!(snapshot.liked_artist_ids, vec![2, 3, 1]);
        assert_eq!(snapshot.liked_album_ids, vec![11, 10]);
        assert_eq!(
            snapshot.liked_playlists,
            vec![
                PlaylistRef {
                    uid: 2287949645,
                    kind: 1148841
                },
                PlaylistRef {
                    uid: 1000000001,
                    kind: 1007
                },
            ]
        );
    }

    /// The one value the liked-tracks section is read for.
    #[test]
    fn the_liked_tracks_timestamp_is_the_newest_like() {
        let snapshot = CollectionSnapshot::from_collection(collection(
            vec![],
            vec![],
            vec![],
            vec![
                ("154625143", "2026-08-29T10:26:34Z"),
                ("41336630", "2026-08-31T11:10:33Z"),
                ("555318", "2026-08-30T13:53:13Z"),
            ],
        ));

        assert_eq!(
            snapshot.liked_tracks_updated_at,
            Some(at("2026-08-31T11:10:33Z"))
        );
    }

    /// An account that has liked no track gets no date at all — not the time of
    /// the request, and not a zero.
    #[test]
    fn an_empty_liked_tracks_section_states_no_date() {
        let snapshot =
            CollectionSnapshot::from_collection(collection(vec![], vec![], vec![], vec![]));

        assert_eq!(snapshot.liked_tracks_updated_at, None);
    }

    /// A section the answer omits is an empty list, never a failure.
    #[test]
    fn an_absent_section_is_an_empty_list() {
        let snapshot = CollectionSnapshot::from_collection(Collection {
            liked_albums: None,
            liked_artists: None,
            liked_clips: None,
            liked_playlists: None,
            liked_tracks: None,
        });

        assert_eq!(snapshot, CollectionSnapshot::default());
    }

    /// The captured body, through the exact path production takes.
    ///
    /// Pins two things at once: that the vendor's `Collection` still reads a
    /// real answer — the risk the whole design is hedged against — and that the
    /// reduction produces the counts the probe reported.
    #[test]
    fn the_captured_sync_reduces_to_a_snapshot() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_SYNC).expect("the fixture is JSON");
        let collection: Collection = serde_json::from_value(body["result"]["values"].take())
            .expect("the vendor's Collection reads the captured answer");

        let snapshot = CollectionSnapshot::from_collection(collection);

        assert_eq!(snapshot.liked_artist_ids.len(), 4);
        assert_eq!(snapshot.liked_album_ids.len(), 4);
        assert_eq!(snapshot.liked_playlists.len(), 2);
        assert_eq!(
            snapshot.liked_tracks_updated_at,
            Some(at("2026-08-31T11:10:33Z"))
        );
    }

    /// A liked playlist ref becomes the route value that opens it, and nothing
    /// is re-parsed on the way.
    #[test]
    fn a_playlist_ref_converts_into_a_route_value() {
        assert_eq!(
            ContextRef::from(PlaylistRef {
                uid: 1000000001,
                kind: 1007
            }),
            ContextRef::Playlist {
                uid: 1000000001,
                kind: 1007
            }
        );
    }

    #[test]
    fn the_captured_artist_reduces_to_a_card() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_ARTIST).expect("the fixture is JSON");
        let info: yandex_music::model::artist::ArtistInfo =
            serde_json::from_value(body["result"].take())
                .expect("the vendor's ArtistInfo reads the captured answer");

        let summary = ArtistSummary::from_artist(&info.artist).expect("a named artist is a card");

        assert_eq!(summary.id, 5466847);
        assert_eq!(summary.name, "NBSPLV");
        assert!(
            summary
                .cover_uri
                .as_deref()
                .is_some_and(|uri| uri.contains("%%")),
            "the cover path is carried unresolved, template and all"
        );
    }

    /// A nameless artist is one card fewer, not a blank card.
    #[test]
    fn an_artist_with_no_name_is_no_card() {
        let mut artist = Artist {
            id: Some("42".to_string()),
            error: None,
            reason: None,
            name: Some("  ".to_string()),
            cover: None,
            various: None,
            composer: None,
            genres: None,
            og_image: None,
            op_image: None,
            counts: None,
            available: None,
            ratings: None,
            links: Vec::new(),
            tickets_available: None,
            likes_count: None,
            popular_tracks: Vec::new(),
            regions: Vec::new(),
            decomposed: Vec::new(),
            description: None,
            countries: Vec::new(),
            en_wikipedia_link: None,
            db_aliases: Vec::new(),
            aliases: Vec::new(),
            init_date: None,
            end_date: None,
        };

        assert_eq!(ArtistSummary::from_artist(&artist), None);

        // …and an id that will not parse is not a card either, however well
        // named: there would be nothing to ask the service about.
        artist.name = Some("NBSPLV".to_string());
        artist.id = Some("not-a-number".to_string());
        assert_eq!(ArtistSummary::from_artist(&artist), None);
    }

    /// The captured batch answers for three ids and one of them is
    /// `{ "id": …, "error": "not-found" }` — a liked album the catalogue no
    /// longer serves. That entry is a real one, not a contrived one, and it is
    /// exactly the case the reduction has to cost one card rather than the
    /// whole batch.
    #[test]
    fn a_batch_carrying_an_unreadable_album_still_yields_the_others() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_ALBUMS).expect("the fixture is JSON");
        let albums: Vec<Album> = serde_json::from_value(body["result"].take())
            .expect("the vendor's Album reads the captured answer");

        assert_eq!(albums.len(), 3, "the fixture answers for three ids");

        let summaries: Vec<_> = albums.iter().filter_map(AlbumSummary::from_album).collect();

        assert_eq!(summaries.len(), 2, "the not-found album was not skipped");
        for summary in &summaries {
            assert!(matches!(summary.context, ContextRef::Album { .. }));
            assert!(!summary.title.is_empty());
        }
    }

    /// A liked playlist belongs to someone else, and the endpoint that answers
    /// for it is a different one. Pinned separately so the two cannot drift.
    #[test]
    fn the_captured_liked_playlist_reduces_to_a_card() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_LIKED_PLAYLISTS).expect("the fixture is JSON");
        let playlists: Vec<Playlist> = serde_json::from_value(body["result"].take())
            .expect("the vendor's Playlist reads another owner's answer too");

        let summaries: Vec<_> = playlists
            .iter()
            .filter_map(PlaylistSummary::from_playlist)
            .collect();

        assert_eq!(
            summaries.first().map(|summary| summary.context),
            Some(ContextRef::Playlist {
                uid: 2287949645,
                kind: 1148841
            }),
            "a liked playlist opens at its own owner's route, not this account's"
        );
        assert_eq!(
            summaries.first().map(|summary| summary.title.as_str()),
            Some("Мой 2025")
        );
        assert!(
            summaries
                .first()
                .and_then(|summary| summary.owner_name.as_deref())
                .is_some(),
            "a liked playlist's card is captioned with whoever made it, and the \
             captured answer names them"
        );
    }

    /// The second line a card draws for a playlist this account does not own.
    ///
    /// The service leaves `name` empty for an account that never set one, so
    /// the reduction falls through the vendor's other human-readable spellings
    /// before the login rather than captioning a card with an empty string. A
    /// playlist nobody is named for reduces to `None`, which is what makes "draw
    /// no second line" expressible at all.
    #[test]
    fn an_owner_with_no_name_falls_through_rather_than_captioning_a_blank() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_LIKED_PLAYLISTS).expect("the fixture is JSON");
        let mut playlists: Vec<Playlist> = serde_json::from_value(body["result"].take())
            .expect("the vendor's Playlist reads the captured answer");

        let playlist = playlists.first_mut().expect("the fixture answers for one");
        playlist.owner.name = Some("   ".to_string());
        playlist.owner.display_name = None;
        playlist.owner.full_name = None;
        playlist.owner.login = "ada".to_string();

        assert_eq!(
            PlaylistSummary::from_playlist(playlist)
                .expect("it is still a card")
                .owner_name
                .as_deref(),
            Some("ada")
        );

        playlist.owner.login = String::new();
        assert_eq!(
            PlaylistSummary::from_playlist(playlist)
                .expect("it is still a card")
                .owner_name,
            None,
            "a playlist nobody is named for must reduce to no second line, not \
             to a blank one"
        );
    }

    #[test]
    fn the_captured_playlists_reduce_to_cards() {
        let mut body: serde_json::Value =
            serde_json::from_str(LIVE_PLAYLISTS).expect("the fixture is JSON");
        let playlists: Vec<Playlist> = serde_json::from_value(body["result"].take())
            .expect("the vendor's Playlist reads the captured answer");

        let summaries: Vec<_> = playlists
            .iter()
            .filter_map(PlaylistSummary::from_playlist)
            .collect();

        assert_eq!(summaries.len(), playlists.len());
        assert!(
            summaries
                .iter()
                .all(|summary| summary.track_count.is_some()),
            "the service states a track count for an own playlist"
        );
        assert!(
            summaries
                .iter()
                .all(|summary| matches!(summary.context, ContextRef::Playlist { .. })),
            "a playlist card opens a playlist route"
        );
    }

    // --- The shared card shape (`LibraryEntry`) and its wire reductions -------

    fn wire_album(id: Option<u64>, title: Option<&str>, artists: &[&str]) -> WireAlbum {
        WireAlbum {
            id,
            title: title.map(str::to_owned),
            cover_uri: Some("avatars.yandex.net/a/%%".to_string()),
            artists: artists
                .iter()
                .map(|name| WireArtist {
                    name: Some((*name).to_string()),
                })
                .collect(),
        }
    }

    fn wire_playlist(uid: Option<u64>, kind: Option<u64>, tracks: Option<u64>) -> WirePlaylist {
        WirePlaylist {
            uid,
            kind,
            title: Some("Для дороги".to_string()),
            track_count: tracks,
            cover: None,
        }
    }

    #[test]
    fn an_album_reduces_to_a_card() {
        assert_eq!(
            wire_album(Some(9_018_708), Some("Пыль"), &["Aigel"]).reduce(),
            Some(LibraryEntry {
                context: ContextRef::Album { id: 9_018_708 },
                title: "Пыль".to_string(),
                subtitle: Some("Aigel".to_string()),
                cover_uri: Some("avatars.yandex.net/a/%%".to_string()),
                owned: false,
            })
        );
    }

    #[test]
    fn several_artists_are_one_line() {
        let entry = wire_album(Some(1), Some("Сплит"), &["Aigel", "Мукка"])
            .reduce()
            .expect("a readable album");

        assert_eq!(entry.subtitle.as_deref(), Some("Aigel, Мукка"));
    }

    /// A blank second line is not no second line: an empty text node under the
    /// title changes the card's height and desynchronises it from its row.
    #[test]
    fn an_album_with_no_readable_artist_gets_no_second_line() {
        let entry = wire_album(Some(1), Some("Сингл"), &["  ", ""])
            .reduce()
            .expect("a readable album");

        assert_eq!(entry.subtitle, None);
    }

    /// An unreadable entry reduces to `None`, so the listing that holds it draws
    /// one card fewer rather than becoming an empty library.
    #[test]
    fn an_unreadable_album_reduces_to_nothing() {
        assert!(
            wire_album(None, Some("Без id"), &["Aigel"])
                .reduce()
                .is_none()
        );
        assert!(
            wire_album(Some(2), Some("  "), &["Aigel"])
                .reduce()
                .is_none()
        );
        assert!(wire_album(Some(3), None, &["Aigel"]).reduce().is_none());
    }

    #[test]
    fn a_playlist_reduces_to_a_card() {
        let entry = wire_playlist(Some(692_529_388), Some(186_618_111), Some(24))
            .reduce(true)
            .expect("a readable playlist");

        assert_eq!(
            entry.context,
            ContextRef::Playlist {
                uid: 692_529_388,
                kind: 186_618_111,
            }
        );
        assert_eq!(entry.subtitle.as_deref(), Some("24 трека"));
    }

    /// Which request an entry came out of is the whole answer to `owned`, so the
    /// caller states it and the wire object never guesses.
    #[test]
    fn the_caller_decides_whether_a_reduced_playlist_is_owned() {
        let wire = wire_playlist(Some(1), Some(2), Some(3));

        assert!(wire.reduce(true).expect("readable").owned);
        assert!(!wire.reduce(false).expect("readable").owned);
    }

    /// Half an identity addresses a real playlist that is not this one.
    #[test]
    fn a_playlist_missing_half_its_identity_is_skipped() {
        assert!(wire_playlist(Some(1), None, Some(4)).reduce(true).is_none());
        assert!(wire_playlist(None, Some(1), Some(4)).reduce(true).is_none());
        assert!(wire_playlist(None, None, Some(4)).reduce(true).is_none());
    }

    /// The catalogue counts every number, and 11–14 take the many-form whatever
    /// their last digit is — the case a bare `count % 10` gets wrong.
    #[test]
    fn the_track_count_agrees_with_russian() {
        for (count, expected) in [
            (0, "0 треков"),
            (1, "1 трек"),
            (2, "2 трека"),
            (4, "4 трека"),
            (5, "5 треков"),
            (11, "11 треков"),
            (12, "12 треков"),
            (14, "14 треков"),
            (21, "21 трек"),
            (22, "22 трека"),
            (24, "24 трека"),
            (25, "25 треков"),
            (111, "111 треков"),
            (112, "112 треков"),
            (114, "114 треков"),
            (121, "121 трек"),
            (1002, "1002 трека"),
        ] {
            assert_eq!(tracks_line(count), expected, "wrong plural for {count}");
        }
    }

    /// A playlist with no stated count gets no second line rather than "0 треков",
    /// which would be a claim the response did not make.
    #[test]
    fn a_playlist_with_no_count_makes_no_claim_about_one() {
        assert_eq!(
            wire_playlist(Some(1), Some(2), None)
                .reduce(true)
                .unwrap()
                .subtitle,
            None
        );
    }
}
