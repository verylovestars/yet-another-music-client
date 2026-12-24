use std::rc::Rc;

use ya_music::{Album, Error, Playlist, SearchPage, Track, TracklistId};

use super::track_count;

/// An album or a playlist a search found, reduced to what its card draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchEntity {
    /// What the card opens.
    pub context: TracklistId,
    pub title: String,
    /// An album's artists, or a playlist's track count. The card never asks
    /// which kind of thing it is holding.
    pub subtitle: Option<String>,
    pub cover_uri: Option<String>,
}

impl From<&Album> for SearchEntity {
    fn from(album: &Album) -> Self {
        Self {
            context: TracklistId::Album(album.id),
            title: album.title.clone(),
            subtitle: Some(album.artists.clone()).filter(|artists| !artists.is_empty()),
            cover_uri: album.cover_uri.clone(),
        }
    }
}

impl From<&Playlist> for SearchEntity {
    fn from(playlist: &Playlist) -> Self {
        Self {
            context: playlist.id.into(),
            title: playlist.title.clone(),
            // No stated count gets no second line rather than "0 треков", which
            // would be a claim the response did not make.
            subtitle: playlist
                .track_count
                .map(|count| track_count(count as usize)),
            cover_uri: playlist.cover_uri.clone(),
        }
    }
}

/// The page's cards. A scope fills one of the two lists and never both.
fn entities_of(page: &SearchPage) -> Vec<SearchEntity> {
    page.albums
        .iter()
        .map(SearchEntity::from)
        .chain(page.playlists.iter().map(SearchEntity::from))
        .collect()
}

/// What the search surface has to show.
///
/// Five visible outcomes, and they are deliberately distinct: a search that
/// matched nothing is not a failure, one that is still running is neither, and
/// a filter the wrapper cannot answer for is none of the three.
///
/// `Rc` on both payloads so a view can take a cheap snapshot in `render` — a
/// clone per frame of a result list would be an allocation per frame.
#[derive(Debug, Clone)]
pub enum SearchState {
    /// No query. The route shows its own body.
    Idle,
    /// A query is set and no outcome has landed yet. Covers the debounce wait as
    /// well as the request, so it does not blink between keystrokes.
    Pending,
    /// The search matched, and the rows accumulate as further pages arrive.
    ///
    /// `more` is a flag *on* the results rather than a sixth top-level variant,
    /// because all five variants here are mutually exclusive with having rows —
    /// a sixth that carried them would mean `views/search.rs` matched two
    /// variants that both render the list. The distinction that matters, *are
    /// we fetching more*, is a property of a results list rather than a peer of
    /// not having one.
    Results {
        tracks: Rc<[Track]>,
        /// Albums or playlists, for the scopes that answer them.
        ///
        /// A second field on the same variant rather than a sixth top-level one,
        /// for the reason the doc above gives: pending, empty, failed and
        /// provisional are all mutually exclusive with *having results*, and the
        /// kind of result a scope answers is a property of the results rather
        /// than a peer of not having any. A scope answers one or the other, so
        /// exactly one of these is ever non-empty.
        entities: Rc<[SearchEntity]>,
        more: MoreState,
    },
    /// The search succeeded and matched nothing.
    Empty,
    /// The search did not complete. The `Error` is kept rather than reduced
    /// to a string: every failure has the same remedy today, so the UI shows one
    /// message, but a later change can split it without changing this shape.
    /// Stored, and read only by tests today: every failure has the same remedy,
    /// so the surface shows one message. `expect` rather than `allow` so the
    /// lint fires again if a later change starts splitting the message.
    Failed(#[cfg_attr(not(test), expect(dead_code, reason = "kept for a future split"))] Rc<Error>),
    /// A chip is selected that the wrapper cannot answer for, so no request was
    /// issued. Not a failure and not an empty result — nothing was asked.
    Provisional,
}

/// Whether there is another page, and what the last attempt at one did.
///
/// Reachable only from inside [`SearchState::Results`], which is what enforces
/// the rule that **a failed page 2 may not destroy page 1**: there is no
/// assignment here that can discard the rows. The top-level
/// [`SearchState::Failed`] keeps the meaning it has always had — the *first*
/// page of a query failed and there is nothing to show.
#[derive(Debug, Clone)]
pub enum MoreState {
    /// The last page was full, so there may be another. The only state from
    /// which a page is requested.
    Available,
    /// A page is in flight. The rows on screen are untouched while it runs.
    Loading,
    /// The last page was short, so there is no next one. Sticky: no page can
    /// move it back to `Available`, and only a new query or scope clears it.
    Exhausted,
    /// A page was asked for and did not arrive. The rows stay, the footer
    /// reports it, and the same page can be asked for again.
    ///
    /// The error is kept rather than reduced to a string, for the reason
    /// [`SearchState::Failed`] keeps its own: the footer shows one message
    /// today because every failure has the same remedy, and a later change can
    /// split it without changing this shape. `expect` rather than `allow` so
    /// the lint fires again the moment one does.
    Failed(#[cfg_attr(not(test), expect(dead_code, reason = "kept for a future split"))] Rc<Error>),
}

impl MoreState {
    /// Whether a page may be requested from here.
    #[must_use]
    pub fn is_available(&self) -> bool {
        matches!(self, Self::Available)
    }

    /// Terminality, decided in one place from two stated conditions.
    ///
    /// **A page carrying fewer tracks than the page size is the last page.**
    /// That covers the natural end of a small result set and a query that
    /// matched nothing, with no page number involved. Stated on `per_page` and
    /// never dividing by it, so a `per_page` of `0` reads as terminal rather
    /// than panicking.
    ///
    /// **And [`ya_music::LAST_SEARCH_PAGE`] is the last page.** The short-page rule
    /// cannot see the service's own cap, because a result set larger than the
    /// reachable depth returns a *full* page at the boundary — so the rule would
    /// read it as "not terminal" and the next extension would ask for a page the
    /// service answers `400` to. That would show the user who scrolled to the end
    /// of a popular query a failure with a retry that could never succeed. The
    /// bound is the service's and is documented where the rest of that endpoint's
    /// shape is; here it is only read.
    ///
    /// The two are independent, and neither is an exception to the other: a
    /// short page ends a small result set wherever it falls, and the cap ends a
    /// large one. If the service ever lowers its cap, the first condition still
    /// terminates correctly on the empty page that results.
    fn after(page: &SearchPage) -> Self {
        // `len()` rather than `tracks.len()`: the termination rule is the same
        // for a page of entities as for a page of tracks, and asking the page
        // itself keeps the two from drifting.
        let short = (page.len() as u32) < page.per_page;
        let capped = page.page >= ya_music::LAST_SEARCH_PAGE;

        if short || capped {
            Self::Exhausted
        } else {
            Self::Available
        }
    }
}

impl SearchState {
    /// Whether the route draws a query body rather than its discovery body.
    ///
    /// "Replaces the route's own body" is what this used to mean and stopped
    /// being true: there is no other body to replace. `views/search.rs` matches
    /// the state exhaustively rather than branching on this, so the predicate's
    /// only callers are the tests that assert the distinction directly.
    #[cfg(test)]
    #[must_use]
    pub fn has_query_body(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    /// The outcome of a completed *first* request: results, or emptiness, or
    /// failure.
    ///
    /// **Terminality is decided here and in [`Self::extended`], from the same
    /// [`MoreState::after`], and nowhere else** — so the rule has one home and
    /// the first page and the fifth cannot disagree about what an ending is.
    pub fn for_page(result: Result<SearchPage, Error>) -> Self {
        match result {
            Ok(page) if page.is_empty() => Self::Empty,
            Ok(page) => Self::Results {
                more: MoreState::after(&page),
                entities: entities_of(&page).into(),
                tracks: page.tracks.into(),
            },
            Err(error) => Self::Failed(Rc::new(error)),
        }
    }

    /// The same results with one more page appended.
    ///
    /// Returns the state unchanged when there are no rows to extend. An
    /// extension arriving for a state that has none is a bug in the caller's
    /// guard, and the type absorbs it rather than panicking: the alternative
    /// would be a crash on a race nobody can reproduce.
    ///
    /// `Exhausted` is never cleared. A page that arrives after the end was
    /// established cannot re-open it — only a new query or a new scope resets
    /// the whole state.
    #[must_use]
    pub fn extended(&self, page: SearchPage) -> Self {
        let Self::Results {
            tracks,
            entities,
            more,
        } = self
        else {
            return self.clone();
        };

        // Rebuilding the `Rc<[_]>` is one allocation *per page* — at most a
        // hundred over a whole query, and never in `render`. The `Rc` is still
        // doing the job it was chosen for: the view takes a refcount bump per
        // frame rather than a copy of up to two thousand tracks.
        let mut extended = Vec::with_capacity(tracks.len() + page.tracks.len());
        extended.extend(tracks.iter().cloned());
        extended.extend(page.tracks.iter().cloned());

        let mut extended_entities = entities.to_vec();
        extended_entities.extend(entities_of(&page));

        Self::Results {
            tracks: extended.into(),
            entities: extended_entities.into(),
            more: match more {
                MoreState::Exhausted => MoreState::Exhausted,
                _ => MoreState::after(&page),
            },
        }
    }

    /// The same results, reporting that a page did not arrive.
    ///
    /// The rows are carried across untouched — this is the assignment that
    /// *would* be able to destroy page 1 if the failure were a top-level state,
    /// and it structurally cannot.
    #[must_use]
    pub fn extension_failed(&self, error: Error) -> Self {
        let Self::Results {
            tracks, entities, ..
        } = self
        else {
            return self.clone();
        };

        Self::Results {
            tracks: Rc::clone(tracks),
            entities: Rc::clone(entities),
            more: MoreState::Failed(Rc::new(error)),
        }
    }

    /// The entity cards on show, if any. `&[]` in every state that has none, so
    /// a caller needs no match.
    #[must_use]
    pub fn entities(&self) -> &[SearchEntity] {
        match self {
            Self::Results { entities, .. } => entities,
            _ => &[],
        }
    }

    /// The rows on show, if any. `&[]` in every state that has none, so a
    /// caller counting rows needs no match.
    #[must_use]
    pub fn rows(&self) -> &[Track] {
        match self {
            Self::Results { tracks, .. } => tracks,
            _ => &[],
        }
    }

    /// The extension's sub-state, if there is a results list to extend.
    #[must_use]
    pub fn more(&self) -> Option<&MoreState> {
        match self {
            Self::Results { more, .. } => Some(more),
            _ => None,
        }
    }
}

/// Whether a typed string is a query at all. Whitespace is not.
#[must_use]
pub fn is_query(text: &str) -> bool {
    !text.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str) -> Track {
        Track {
            id: "1".to_string(),
            title: title.to_string(),
            artists: "Лауд".to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    /// A page of `count` distinct tracks at the service's observed page size.
    ///
    /// Ids are distinct so an append can be checked for order and for
    /// duplicates rather than only for length.
    fn page(page: u32, count: usize) -> SearchPage {
        SearchPage {
            tracks: (0..count)
                .map(|index| Track {
                    id: format!("{page}-{index}"),
                    ..track("Хмурый")
                })
                .collect(),
            artists: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            page,
            per_page: 20,
        }
    }

    fn results(state: &SearchState) -> (&[Track], &MoreState) {
        match state {
            SearchState::Results { tracks, more, .. } => (tracks, more),
            other => panic!("expected results, got {other:?}"),
        }
    }

    /// The second line is what the service stated, and nothing when it stated
    /// nothing.
    #[test]
    fn a_search_card_claims_only_what_the_service_stated() {
        let mut album = Album {
            id: 7,
            title: "Пыль".to_string(),
            artists: "Aigel".to_string(),
            artist_refs: Vec::new(),
            cover_uri: None,
        };
        let card = SearchEntity::from(&album);
        assert_eq!(card.context, TracklistId::Album(7));
        assert_eq!(card.subtitle.as_deref(), Some("Aigel"));

        album.artists.clear();
        assert_eq!(SearchEntity::from(&album).subtitle, None);

        let id = ya_music::PlaylistId {
            owner_uid: 1,
            kind: 2,
        };
        let mut playlist = Playlist {
            id,
            title: "Вечер".to_string(),
            cover_uri: None,
            owner_name: None,
            track_count: Some(24),
        };
        let card = SearchEntity::from(&playlist);
        assert_eq!(card.context, TracklistId::Playlist(id));
        assert_eq!(card.subtitle.as_deref(), Some("24 трека"));

        playlist.track_count = None;
        assert_eq!(SearchEntity::from(&playlist).subtitle, None);
    }

    #[test]
    fn only_idle_draws_the_discovery_body() {
        assert!(!SearchState::Idle.has_query_body());
        assert!(SearchState::Pending.has_query_body());
        assert!(SearchState::Empty.has_query_body());
        assert!(SearchState::for_page(Ok(page(0, 20))).has_query_body());
    }

    /// An empty success is its own state, not a failure and not "no results yet".
    #[test]
    fn an_empty_success_is_not_a_failure() {
        assert!(matches!(
            SearchState::for_page(Ok(page(0, 0))),
            SearchState::Empty
        ));
    }

    #[test]
    fn results_are_carried_through() {
        let state = SearchState::for_page(Ok(SearchPage {
            tracks: vec![track("Хмурый")],
            artists: Vec::new(),
            albums: Vec::new(),
            playlists: Vec::new(),
            page: 0,
            per_page: 20,
        }));

        let (tracks, _) = results(&state);
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].title, "Хмурый");
    }

    /// The error survives, so a later change can tell failures apart without
    /// changing this shape.
    #[test]
    fn a_failure_keeps_the_error() {
        let state = SearchState::for_page(Err(Error::Service("500".to_string())));

        match state {
            SearchState::Failed(error) => {
                assert!(matches!(&*error, Error::Service(status) if status == "500"));
            }
            other => panic!("expected a failure, got {other:?}"),
        }
    }

    /// A full first page leaves the door open; a short one closes it on arrival.
    ///
    /// The second half is what stops a result set of six from ever showing a
    /// loading footer: it is terminal before anything is scrolled.
    #[test]
    fn a_short_first_page_is_terminal_on_arrival() {
        let full = SearchState::for_page(Ok(page(0, 20)));
        assert!(matches!(results(&full).1, MoreState::Available));

        let short = SearchState::for_page(Ok(page(0, 6)));
        assert!(matches!(results(&short).1, MoreState::Exhausted));
    }

    /// Appending: a full page leaves more available, a short one ends it, and an
    /// empty one ends it while keeping every row already fetched.
    #[test]
    fn an_extension_appends_and_re_reads_the_short_page_rule() {
        let first = SearchState::for_page(Ok(page(0, 20)));

        let full = first.extended(page(1, 20));
        let (tracks, more) = results(&full);
        assert_eq!(tracks.len(), 40);
        assert!(matches!(more, MoreState::Available));
        // In order, and no page re-appended over the other.
        assert_eq!(tracks[0].id, "0-0");
        assert_eq!(tracks[19].id, "0-19");
        assert_eq!(tracks[20].id, "1-0");

        let short = first.extended(page(1, 6));
        let (tracks, more) = results(&short);
        assert_eq!(tracks.len(), 26);
        assert!(matches!(more, MoreState::Exhausted));

        // The shape the service produces for a query that has run out. The
        // rows already fetched are untouched.
        let empty = first.extended(page(1, 0));
        let (tracks, more) = results(&empty);
        assert_eq!(tracks.len(), 20);
        assert!(matches!(more, MoreState::Exhausted));
    }

    /// **The service's last page is terminal even when it is full.**
    ///
    /// This is the case the short-page rule cannot see: a result set larger than
    /// the reachable depth returns twenty tracks at the boundary, so length
    /// alone says "there is more" — and the page after it is the one the service
    /// refuses. Without this the app would ask for it and report a permanent
    /// failure at the end of every large result set.
    #[test]
    fn the_services_last_page_is_terminal_even_when_it_is_full() {
        let mut page = page(ya_music::LAST_SEARCH_PAGE, 20);
        assert_eq!(page.tracks.len() as u32, page.per_page, "not a short page");

        let state = SearchState::for_page(Ok(page.clone()));
        assert!(
            matches!(results(&state).1, MoreState::Exhausted),
            "the last reachable page reported another one after it"
        );

        // And the page before it is still open, so the constant stops one page
        // late rather than one page early.
        page.page = ya_music::LAST_SEARCH_PAGE - 1;
        let earlier = SearchState::for_page(Ok(page));
        assert!(matches!(results(&earlier).1, MoreState::Available));
    }

    /// `Exhausted` is sticky: nothing an extension carries can re-open an
    /// ending. Only a new query or scope resets the state, and neither goes
    /// through here.
    #[test]
    fn exhausted_is_sticky_through_an_extension() {
        let ended = SearchState::for_page(Ok(page(0, 6)));
        assert!(matches!(results(&ended).1, MoreState::Exhausted));

        // A full page — the one input that would otherwise say `Available`.
        let after = ended.extended(page(1, 20));
        let (tracks, more) = results(&after);
        assert!(
            matches!(more, MoreState::Exhausted),
            "a page after the end re-opened it"
        );
        assert_eq!(tracks.len(), 26, "the page was still appended");
    }

    /// **A failed page 2 does not destroy page 1.** The failure is reachable
    /// only from inside `Results`, so there is no assignment that discards the
    /// rows — and the state is emphatically not the top-level `Failed`, which
    /// means "the first page failed and there is nothing to show".
    #[test]
    fn a_failed_extension_keeps_every_row() {
        let first = SearchState::for_page(Ok(page(0, 20)));
        let failed = first.extension_failed(Error::Service("503".to_string()));

        let (tracks, more) = results(&failed);
        assert_eq!(tracks.len(), 20, "a failed page 2 destroyed page 1");
        for (index, row) in tracks.iter().enumerate() {
            assert_eq!(row.id, format!("0-{index}"), "the rows were reordered");
        }
        // The error survives on the flag, so a later change can tell an
        // extension failure's causes apart without changing this shape.
        match more {
            MoreState::Failed(error) => {
                assert!(matches!(&**error, Error::Service(status) if status == "503"));
            }
            other => panic!("expected a failed extension, got {other:?}"),
        }
        assert!(
            !matches!(failed, SearchState::Failed(_)),
            "an extension failure became a whole-screen failure"
        );
    }

    /// An extension arriving for a state with no rows is absorbed rather than
    /// panicking — a guard the ViewModel also holds, doubled here because a
    /// crash on an unreproducible race is the worse failure.
    #[test]
    fn an_extension_without_rows_changes_nothing() {
        assert!(matches!(
            SearchState::Idle.extended(page(1, 20)),
            SearchState::Idle
        ));
        assert!(matches!(
            SearchState::Empty.extension_failed(Error::Service("503".to_string())),
            SearchState::Empty
        ));
    }

    /// `rows` reads through every state, so a caller counting rows needs no
    /// match and cannot forget one.
    #[test]
    fn rows_are_empty_in_every_state_that_has_none() {
        assert!(SearchState::Idle.rows().is_empty());
        assert!(SearchState::Pending.rows().is_empty());
        assert!(SearchState::Empty.rows().is_empty());
        assert!(SearchState::Provisional.rows().is_empty());
        assert_eq!(SearchState::for_page(Ok(page(0, 20))).rows().len(), 20);
    }

    #[test]
    fn whitespace_is_not_a_query() {
        assert!(!is_query(""));
        assert!(!is_query("   "));
        assert!(!is_query("\t\n"));
        assert!(is_query("х"));
        assert!(is_query(" Хмурый "));
    }
}
