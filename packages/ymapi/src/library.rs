//! The account's own library of albums and playlists, reduced to what a card
//! draws.
//!
//! Modelled here rather than taken from `yandex_music`, for the same reason the
//! landing feed is (`shelf.rs:118-125`): the vendored crate ships no
//! liked-albums or liked-playlists call at all, and its `Playlist` has ten
//! non-`Option` fields, so decoding through it would fail a whole response on
//! one field the service stopped sending.
//!
//! The shapes below were read from the live service by
//! `client::tests::probe_what_the_library_endpoints_answer`, not from
//! documentation — there is none — and not from the vendored crate's types,
//! which is what the archived reasoning did and got wrong. That probe is kept in
//! the tree so the next person to doubt one of these field names can re-run it.

use serde::Deserialize;

use crate::envelope::{Envelope, non_blank};
use crate::error::ApiError;
use crate::recent::ContextRef;
use crate::shelf::{WireCover, choose_cover};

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

/// `GET users/{uid}/likes/albums?rich=true`.
///
/// `?rich=true` is the whole reason this is one request rather than two: without
/// it the same endpoint answers `[{id, timestamp}]` and every card would need a
/// second fetch. With it, the album arrives whole.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct LikedAlbumsResponse(Envelope<Vec<LikedAlbum>>);

#[derive(Debug, Deserialize)]
struct LikedAlbum {
    /// The `timestamp` beside this is deliberately unmodelled. The design shows
    /// no sort control, so service order is what renders, and a field parsed by
    /// nothing cannot drift.
    #[serde(default)]
    album: Option<WireAlbum>,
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

impl LikedAlbumsResponse {
    pub fn into_entries(self) -> Result<Vec<LibraryEntry>, ApiError> {
        Ok(self
            .0
            .into_result("the liked albums")?
            .iter()
            .filter_map(|liked| liked.album.as_ref().and_then(WireAlbum::reduce))
            .collect())
    }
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

/// `GET users/{uid}/likes/playlists`.
///
/// Carries a `pager` **beside** `result` rather than inside it, so this is a
/// flattened envelope rather than a transparent one: the error mapping stays in
/// [`Envelope::into_result`], which is the one place that knows the service's
/// error names, and the pager is read alongside it.
#[derive(Debug, Deserialize)]
pub struct LikedPlaylistsResponse {
    #[serde(flatten)]
    envelope: Envelope<Vec<LikedPlaylist>>,
    #[serde(default)]
    pager: Option<Pager>,
}

/// What the service says the whole list is, against what this response carried.
///
/// Read only to notice a disagreement. A library rendered short says nothing is
/// missing, which is a worse failure than an error, and whether this endpoint
/// paginates could not be settled from an account with one liked playlist.
#[derive(Debug, Deserialize)]
struct Pager {
    #[serde(default)]
    total: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct LikedPlaylist {
    #[serde(default)]
    playlist: Option<WirePlaylist>,
}

/// `GET users/{uid}/playlists/list` — the account's own playlists, sent flat
/// rather than wrapped, and otherwise the same object.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct OwnPlaylistsResponse(Envelope<Vec<WirePlaylist>>);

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

impl LikedPlaylistsResponse {
    /// The entries, and what the pager claimed the whole list was.
    ///
    /// The count is handed back rather than compared here, because this layer
    /// has nowhere to report a disagreement to.
    pub fn into_entries(self) -> Result<(Vec<LibraryEntry>, Option<u64>), ApiError> {
        let total = self.pager.and_then(|pager| pager.total);

        Ok((
            self.envelope
                .into_result("the liked playlists")?
                .iter()
                // Saved, not owned: this endpoint is the definition of the
                // other person's playlist.
                .filter_map(|liked| liked.playlist.as_ref().and_then(|it| it.reduce(false)))
                .collect(),
            total,
        ))
    }
}

impl OwnPlaylistsResponse {
    pub fn into_entries(self) -> Result<Vec<LibraryEntry>, ApiError> {
        Ok(self
            .0
            .into_result("the account's playlists")?
            .iter()
            // The one request whose entries are owned by definition.
            .filter_map(|playlist| playlist.reduce(true))
            .collect())
    }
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

    fn album(id: Option<u64>, title: Option<&str>, artists: &[&str]) -> LikedAlbum {
        LikedAlbum {
            album: Some(WireAlbum {
                id,
                title: title.map(str::to_owned),
                cover_uri: Some("avatars.yandex.net/a/%%".to_string()),
                artists: artists
                    .iter()
                    .map(|name| WireArtist {
                        name: Some((*name).to_string()),
                    })
                    .collect(),
            }),
        }
    }

    fn albums(entries: Vec<LikedAlbum>) -> LikedAlbumsResponse {
        LikedAlbumsResponse(Envelope::for_test(Some(entries), None))
    }

    fn playlist(uid: Option<u64>, kind: Option<u64>, tracks: Option<u64>) -> WirePlaylist {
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
        let entries = albums(vec![album(Some(9_018_708), Some("Пыль"), &["Aigel"])])
            .into_entries()
            .expect("a result envelope is not an error");

        assert_eq!(
            entries,
            vec![LibraryEntry {
                context: ContextRef::Album { id: 9_018_708 },
                title: "Пыль".to_string(),
                subtitle: Some("Aigel".to_string()),
                cover_uri: Some("avatars.yandex.net/a/%%".to_string()),
                owned: false,
            }]
        );
    }

    #[test]
    fn several_artists_are_one_line() {
        let entries = albums(vec![album(Some(1), Some("Сплит"), &["Aigel", "Мукка"])])
            .into_entries()
            .expect("not an error");

        assert_eq!(entries[0].subtitle.as_deref(), Some("Aigel, Мукка"));
    }

    /// A blank second line is not no second line: an empty text node under the
    /// title changes the card's height and desynchronises it from its row.
    #[test]
    fn an_album_with_no_readable_artist_gets_no_second_line() {
        let entries = albums(vec![album(Some(1), Some("Сингл"), &["  ", ""])])
            .into_entries()
            .expect("not an error");

        assert_eq!(entries[0].subtitle, None);
    }

    /// One unreadable entry is one card fewer, never an empty library — the
    /// distinction the whole four-state machine exists to keep.
    #[test]
    fn an_unreadable_album_is_skipped_and_the_rest_survive() {
        let entries = albums(vec![
            album(None, Some("Без id"), &["Aigel"]),
            album(Some(2), Some("  "), &["Aigel"]),
            LikedAlbum { album: None },
            album(Some(3), Some("Читается"), &["Aigel"]),
        ])
        .into_entries()
        .expect("not an error");

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Читается");
    }

    #[test]
    fn a_playlist_reduces_to_a_card() {
        let entry = playlist(Some(692_529_388), Some(186_618_111), Some(24))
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

    /// Which request an entry came out of is the whole answer to `owned`, so
    /// this pins that each of the two playlist listings states its own — a
    /// listing that forgot would offer a destructive action on someone else's
    /// playlist, or withhold it on the account's own.
    #[test]
    fn the_request_an_entry_came_from_decides_whether_it_is_owned() {
        let own = OwnPlaylistsResponse(Envelope::for_test(
            Some(vec![playlist(Some(1), Some(2), Some(3))]),
            None,
        ))
        .into_entries()
        .expect("not an error");

        let (saved, _) = LikedPlaylistsResponse {
            envelope: Envelope::for_test(
                Some(vec![LikedPlaylist {
                    playlist: Some(playlist(Some(9), Some(8), Some(7))),
                }]),
                None,
            ),
            pager: None,
        }
        .into_entries()
        .expect("not an error");

        assert!(own[0].owned, "the account's own playlists list is owned");
        assert!(!saved[0].owned, "a saved playlist belongs to someone else");
    }

    /// One unreadable row is one card fewer, on the owned list as much as on the
    /// liked one — and the rows that survive keep their ownership answer rather
    /// than being reduced by a fallback path that forgot it.
    #[test]
    fn an_unreadable_own_playlist_is_skipped_and_the_rest_stay_owned() {
        let entries = OwnPlaylistsResponse(Envelope::for_test(
            Some(vec![
                playlist(Some(1), None, Some(3)),
                playlist(None, None, None),
                playlist(Some(4), Some(5), Some(6)),
            ]),
            None,
        ))
        .into_entries()
        .expect("one bad row is not a bad response");

        assert_eq!(entries.len(), 1);
        assert!(entries[0].owned);
    }

    /// Half an identity addresses a real playlist that is not this one.
    #[test]
    fn a_playlist_missing_half_its_identity_is_skipped() {
        assert!(playlist(Some(1), None, Some(4)).reduce(true).is_none());
        assert!(playlist(None, Some(1), Some(4)).reduce(true).is_none());
        assert!(playlist(None, None, Some(4)).reduce(true).is_none());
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
            playlist(Some(1), Some(2), None)
                .reduce(true)
                .unwrap()
                .subtitle,
            None
        );
    }

    /// The error wins over the result and reaches the caller through the one
    /// mapping that knows the service's error names.
    #[test]
    fn a_reported_error_is_not_an_empty_library() {
        let response = LikedAlbumsResponse(Envelope::for_test(
            None,
            Some(yandex_music::error::YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        ));

        assert!(matches!(response.into_entries(), Err(ApiError::Expired)));
    }

    /// Neither a result nor an error is not "no albums": guessing emptiness would
    /// tell a user their library is empty on the strength of a malformed body.
    #[test]
    fn an_envelope_with_nothing_in_it_is_a_service_error() {
        let response = LikedAlbumsResponse(Envelope::for_test(None, None));

        assert!(matches!(response.into_entries(), Err(ApiError::Service(_))));
    }
}
