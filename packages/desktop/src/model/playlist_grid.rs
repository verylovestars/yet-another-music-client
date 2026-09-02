//! What the `Плейлисты` grid holds, and in what order.
//!
//! Framework-free by the model layer's rule: no `gpui` import, so the order and
//! the two dedup rules are exercised in an ordinary `cargo test` with no `App`,
//! `Window` or `Context`.

use std::collections::HashSet;

use ymapi::{ContextRef, PlaylistSummary};

/// The service's own identity for the account's liked-tracks pseudo-playlist.
///
/// It has its own route (`Route::Liked`) and its own card on the Overview, so a
/// third door to it in this grid would be a card whose meaning changes with the
/// screen it is drawn on.
const LIKED_TRACKS_KIND: u64 = 3;

/// One cell of the grid, after the Create card.
///
/// A provisional entry is **not** a [`PlaylistSummary`]: a playlist the service
/// has not confirmed has no `(uid, kind)`, and inventing one would give the card
/// a route that opens nothing. The token is what tells two creations in flight
/// apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistCell {
    /// A playlist the service has answered for.
    Playlist(PlaylistSummary),
    /// A playlist this app has asked for and not yet been given.
    Provisional { id: ProvisionalId, title: String },
}

/// A client-side identity for a playlist that has none yet.
///
/// Handed out by `LibraryVm` when a creation starts and handed back when it
/// resolves, so a second creation confirmed first cannot resolve the first one's
/// card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProvisionalId(pub u64);

impl PlaylistCell {
    /// The title the card draws, whichever kind of cell this is.
    #[must_use]
    pub fn title(&self) -> &str {
        match self {
            Self::Playlist(playlist) => &playlist.title,
            Self::Provisional { title, .. } => title,
        }
    }

    /// The route this cell opens, or `None` for one with no identity yet — which
    /// is what makes it un-activatable rather than a card that navigates
    /// nowhere.
    #[must_use]
    pub fn context(&self) -> Option<ContextRef> {
        match self {
            Self::Playlist(playlist) => Some(playlist.context),
            Self::Provisional { .. } => None,
        }
    }

    #[must_use]
    pub fn is_provisional(&self) -> bool {
        matches!(self, Self::Provisional { .. })
    }
}

/// The grid's cells, in the one order the tab renders and never re-sorts: the
/// account's own playlists as the service listed them, then the liked ones in
/// the snapshot's ref order.
///
/// Two entries are dropped before rendering, both because the same playlist
/// reaching the grid twice is two doors into one room:
///
/// * a `(uid, kind)` that has already appeared, keeping the **first** — so a
///   playlist the account both owns and likes shows once, in the owned group;
/// * the account's own `kind == 3`, outright.
///
/// `account_uid` is what makes the second rule about *this* account rather than
/// about every kind 3 there is: another user's liked-tracks playlist is an
/// ordinary playlist here and has no other door. `None` — no own playlist has
/// arrived to say what the uid is — drops nothing, which is right: with no own
/// playlists there is no Overview card competing with the grid either.
///
/// The Create card is **not** in this list. It is the grid's first cell, drawn
/// by the view, and it is not a playlist.
#[must_use]
pub fn cells(
    own: &[PlaylistCell],
    liked: &[PlaylistSummary],
    account_uid: Option<u64>,
) -> Vec<PlaylistCell> {
    let mut seen: HashSet<ContextRef> = HashSet::new();
    let mut cells = Vec::with_capacity(own.len() + liked.len());

    let mut push = |cell: PlaylistCell, cells: &mut Vec<PlaylistCell>| {
        let Some(context) = cell.context() else {
            // A provisional cell has no identity, so it cannot be a duplicate of
            // anything and cannot be the liked-tracks playlist either.
            cells.push(cell);
            return;
        };

        if let ContextRef::Playlist { uid, kind } = context
            && kind == LIKED_TRACKS_KIND
            && Some(uid) == account_uid
        {
            return;
        }

        if seen.insert(context) {
            cells.push(cell);
        }
    };

    for cell in own {
        push(cell.clone(), &mut cells);
    }
    for playlist in liked {
        push(PlaylistCell::Playlist(playlist.clone()), &mut cells);
    }

    cells
}

/// The account's own user id, as the playlists it owns state it.
///
/// The session carries no uid — `AccountSummary` is a display name, a login and
/// two flags — so the only place the app learns its own uid is the answer to
/// `users/{uid}/playlists/list`, where every entry is by definition this
/// account's. `None` until one arrives.
#[must_use]
pub fn account_uid(own: &[PlaylistSummary]) -> Option<u64> {
    own.iter().find_map(|playlist| match playlist.context {
        ContextRef::Playlist { uid, .. } => Some(uid),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playlist(uid: u64, kind: u64, title: &str) -> PlaylistSummary {
        PlaylistSummary {
            context: ContextRef::Playlist { uid, kind },
            title: title.to_string(),
            cover_uri: None,
            owner_name: None,
            track_count: None,
        }
    }

    fn owned(uid: u64, kind: u64, title: &str) -> PlaylistCell {
        PlaylistCell::Playlist(playlist(uid, kind, title))
    }

    #[test]
    fn the_own_playlists_come_first_and_neither_group_is_re_sorted() {
        let own = [owned(1, 1001, "Я"), owned(1, 1000, "А")];
        let liked = [playlist(2, 5, "Ю"), playlist(3, 6, "Б")];

        let grid = cells(&own, &liked, Some(1));
        let titles: Vec<&str> = grid.iter().map(PlaylistCell::title).collect();

        assert_eq!(titles, vec!["Я", "А", "Ю", "Б"]);
    }

    /// A playlist the account both owns and has liked is one playlist. It keeps
    /// the owned group's position, because that is the first occurrence.
    #[test]
    fn a_playlist_that_is_both_owned_and_liked_renders_once() {
        let own = [owned(1, 1000, "Вечер"), owned(1, 1001, "Утро")];
        let liked = [playlist(1, 1001, "Утро"), playlist(2, 7, "Чужой")];

        let cells = cells(&own, &liked, Some(1));

        assert_eq!(cells.len(), 3);
        assert_eq!(
            cells.iter().map(PlaylistCell::title).collect::<Vec<_>>(),
            vec!["Вечер", "Утро", "Чужой"]
        );
    }

    /// The account's own kind 3 is `Мне нравится`, which has its own route and
    /// its own Overview card. It draws no cell here at all.
    #[test]
    fn the_accounts_own_liked_tracks_playlist_is_dropped_entirely() {
        let own = [owned(1, 3, "Мне нравится"), owned(1, 1000, "Вечер")];
        let liked = [playlist(1, 3, "Мне нравится")];

        assert_eq!(
            cells(&own, &liked, Some(1))
                .iter()
                .map(PlaylistCell::title)
                .collect::<Vec<_>>(),
            vec!["Вечер"]
        );
    }

    /// Another user's kind 3 is an ordinary playlist with no other door, so the
    /// rule is about this account and not about the number.
    #[test]
    fn someone_elses_kind_three_is_an_ordinary_playlist() {
        let liked = [playlist(2, 3, "Их подборка")];

        assert_eq!(
            cells(&[], &liked, Some(1))
                .iter()
                .map(PlaylistCell::title)
                .collect::<Vec<_>>(),
            vec!["Их подборка"]
        );
    }

    /// A provisional cell has no identity, so it is never deduplicated away —
    /// including against a second provisional cell carrying the same title.
    #[test]
    fn provisional_cells_are_never_deduplicated() {
        let own = [
            PlaylistCell::Provisional {
                id: ProvisionalId(1),
                title: "Вечер".to_string(),
            },
            PlaylistCell::Provisional {
                id: ProvisionalId(2),
                title: "Вечер".to_string(),
            },
        ];

        let cells = cells(&own, &[], Some(1));

        assert_eq!(cells.len(), 2);
        assert!(cells.iter().all(PlaylistCell::is_provisional));
        assert!(cells.iter().all(|cell| cell.context().is_none()));
    }

    #[test]
    fn the_account_uid_is_read_from_the_playlists_it_owns() {
        assert_eq!(account_uid(&[]), None);
        assert_eq!(account_uid(&[playlist(42, 1000, "Вечер")]), Some(42));
    }

    /// With no own playlist to say what the uid is, nothing is dropped — and
    /// nothing should be: there is no Overview card competing with the grid
    /// either.
    #[test]
    fn an_unknown_account_uid_drops_nothing() {
        let liked = [playlist(1, 3, "Мне нравится")];

        assert_eq!(cells(&[], &liked, None).len(), 1);
    }
}
