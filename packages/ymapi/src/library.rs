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
use yandex_music::model::album::Album;
use yandex_music::model::artist::Artist;
use yandex_music::model::collection::Collection;
use yandex_music::model::playlist::Playlist;

use crate::envelope::non_blank;
use crate::recent::ContextRef;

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
}
