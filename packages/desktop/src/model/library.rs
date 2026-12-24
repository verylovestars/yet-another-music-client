use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use ya_music::Track;

/// What the Liked screen has to show.
///
/// Four variants, because `Loaded { rows: [] }` and `Failed` mean different
/// things and must never render alike. A `is_loading: bool` plus a `Vec<Row>`
/// makes "failed" and "empty" the same value, which is how a network outage ends
/// up telling a user their library is empty.
#[derive(Debug, Clone)]
pub enum LibraryState {
    /// Nothing asked for yet — no account, or the tab has not been opened.
    Idle,
    Loading,
    Loaded {
        /// Every liked id, in the order the service returned them. The count is
        /// this length, so it is right from the first frame after the ids land
        /// and does not creep upward as metadata batches arrive.
        ids: Rc<[String]>,
        /// The rows whose metadata has arrived, in id order.
        rows: Rc<[Track]>,
    },
    Failed,
}

impl LibraryState {
    /// The rows a loaded library holds, empty for every other state.
    ///
    /// Not what the Collection page draws — that reads the ViewModel's filtered
    /// handles, which are these when no filter is in force ([`Self::filtered`]).
    /// This stays because it is how a test states "what the library holds",
    /// which is a different assertion from "what is on screen".
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn rows(&self) -> &[Track] {
        match self {
            Self::Loaded { rows, .. } => rows,
            _ => &[],
        }
    }

    /// Every liked id, which is what the play-all queue is.
    #[must_use]
    pub fn ids(&self) -> &[String] {
        match self {
            Self::Loaded { ids, .. } => ids,
            _ => &[],
        }
    }

    /// Every liked id, shared rather than copied.
    ///
    /// [`Self::ids`] is for reading — a length, a membership test, an
    /// assertion. This is for handing the list to the player, which is the one
    /// thing a view does with it per row. The rows are built in `render`, so a
    /// view that copied the container instead of sharing it would copy it once
    /// per row, every frame: at 1370 liked tracks that was 1.88 million string
    /// allocations a frame. The state already stores an `Rc`, so the correct
    /// cost here is a refcount bump and nothing else.
    /// No production caller today: the `Слушать всё` pill that queued the whole
    /// liked library left with the `Треки` tab, and the Liked screen queues the
    /// *visible* ids from its own memo. Kept rather than deleted because it is
    /// the shape a queue is handed over in, and the tests that pin that cost
    /// still read it.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn queue_ids(&self) -> Rc<[String]> {
        match self {
            Self::Loaded { ids, .. } => Rc::clone(ids),
            _ => Rc::from([]),
        }
    }

    /// Whether there is anything to play. The actions cluster — the count and the
    /// play-all pill — is absent entirely when there is not, rather than drawn
    /// disabled.
    #[must_use]
    pub fn has_playable_rows(&self) -> bool {
        !self.ids().is_empty()
    }

    /// The number the count line states, or `None` when no count should be
    /// drawn at all.
    ///
    /// No production caller today, for the same reason [`Self::queue_ids`] has
    /// none: the Collection Overview's card counts the liked *ids*
    /// (`TrackIdSet::count`), which is right a hydration earlier than this.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn count(&self) -> Option<usize> {
        match self {
            Self::Loaded { ids, .. } if !ids.is_empty() => Some(ids.len()),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Whether every liked id now has a hydrated row.
    ///
    /// The one question that separates "this library has no rap track" from
    /// "the rap tracks have not arrived yet", which are the same shape while
    /// batches are landing. A caller that acts on the absence of a genre — the
    /// Liked screen resets a selection no row carries — must wait for this, or
    /// a reload would clear the selection the moment a first batch without it
    /// arrives.
    #[must_use]
    pub fn is_fully_hydrated(&self) -> bool {
        matches!(self, Self::Loaded { ids, rows } if rows.len() >= ids.len())
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// Whether the collection loaded and is genuinely empty — which is not a
    /// failure and offers no retry.
    #[must_use]
    pub fn is_empty_collection(&self) -> bool {
        matches!(self, Self::Loaded { ids, .. } if ids.is_empty())
    }
}

/// A string reduced to the form both sides of a match are compared in.
///
/// Lowercased with `to_lowercase` rather than `to_ascii_lowercase`, which is a
/// no-op on the alphabet this screen is mostly filled with, and with `ё` folded
/// to `е`. The fold is not a nicety: the catalogue spells both ways — `Ёлка`,
/// `Всё как у людей` — so a user who types `елка` and is told their collection
/// holds no such track has been told something false by a rounding decision.
///
/// Applied identically to the query and to the row, so the two sides cannot
/// disagree about what they are comparing.
#[must_use]
pub fn fold(text: &str) -> String {
    text.to_lowercase().replace('\u{451}', "\u{435}")
}

/// Whether a row answers a query that has already been through [`fold`].
///
/// Title and artist, and nothing else: the field sits above a list drawing
/// exactly those two lines, so those two lines are what it is read as searching.
#[must_use]
pub fn row_matches(row: &Track, folded_query: &str) -> bool {
    fold(&row.title).contains(folded_query) || fold(&row.artists).contains(folded_query)
}

impl LibraryState {
    /// The rows the two filters leave visible, and the ids of exactly those
    /// rows.
    ///
    /// **Neither filter in force hands back the library's own handles**, so the
    /// unfiltered screen — the common one — does no work and allocates nothing.
    /// The ids returned are the *rows'* ids rather than [`Self::ids`], because
    /// they are what the play-all queue must be once a filter is in force: a
    /// queue built from the full id list would play tracks the user filtered
    /// away.
    ///
    /// The two filters combine as **AND**, in one pass. The field and the genre
    /// chips sit in one row over one list, so a user who has narrowed to
    /// `Русский рэп` and then types is asking a question about the rap rows, not
    /// widening the list back out.
    ///
    /// `genre` is the service's own id ([`ya_music::Track::genre`]), never a
    /// title: two genres can share a title across the catalogue's levels, and no
    /// id is ever displayed.
    ///
    /// Only hydrated rows can match. The ids arrive before the metadata does, so
    /// a title that has not been fetched cannot be compared to anything, and
    /// neither can a genre — the match set grows as batches land.
    #[must_use]
    pub fn filtered(&self, query: &str, genre: Option<&str>) -> (Rc<[Track]>, Rc<[String]>) {
        let Self::Loaded { ids, rows } = self else {
            return (Rc::from([]), Rc::from([]));
        };

        let folded = fold(query.trim());
        if folded.is_empty() && genre.is_none() {
            return (Rc::clone(rows), Rc::clone(ids));
        }

        let matched: Vec<Track> = rows
            .iter()
            .filter(|row| {
                (folded.is_empty() || row_matches(row, &folded))
                    && genre.is_none_or(|genre| row.genre_id.as_deref() == Some(genre))
            })
            .cloned()
            .collect();
        let matched_ids: Vec<String> = matched.iter().map(|row| row.id.clone()).collect();

        (matched.into(), matched_ids.into())
    }
}

/// A row taken out of a loaded library, and where it came from.
///
/// Kept so a refused unlike can put it back exactly where it was rather than at
/// the end of the list.
#[derive(Debug, Clone)]
pub struct RemovedTrack {
    id_index: usize,
    id: String,
    row_index: Option<usize>,
    row: Option<Track>,
}

impl LibraryState {
    /// This library without `track_id`, and what was taken out.
    ///
    /// `None` when the id is not in the library, or the library is not loaded —
    /// so a stale row cannot silently remove someone else's track.
    #[must_use]
    pub fn without(&self, track_id: &str) -> Option<(Self, RemovedTrack)> {
        let Self::Loaded { ids, rows } = self else {
            return None;
        };

        let id_index = ids.iter().position(|id| id == track_id)?;
        let row_index = rows.iter().position(|row| row.id == track_id);

        let removed = RemovedTrack {
            id_index,
            id: ids[id_index].clone(),
            row_index,
            row: row_index.map(|index| rows[index].clone()),
        };

        let mut next_ids: Vec<String> = ids.to_vec();
        next_ids.remove(id_index);

        let mut next_rows: Vec<Track> = rows.to_vec();
        if let Some(index) = row_index {
            next_rows.remove(index);
        }

        Some((
            Self::Loaded {
                ids: next_ids.into(),
                rows: next_rows.into(),
            },
            removed,
        ))
    }

    /// This library with a removed row put back where it was.
    ///
    /// Indices are clamped rather than trusted: the list may have been reloaded
    /// while the request was in flight.
    #[must_use]
    pub fn restoring(&self, removed: &RemovedTrack) -> Self {
        let Self::Loaded { ids, rows } = self else {
            return self.clone();
        };

        // Already there, so putting it back would put it back twice. The same
        // guard `TrackIdSet::restoring` carries, for the same reason: the two
        // halves of one restore must not each insert the row. A duplicate id
        // here is not a cosmetic double row — the list keys its elements by
        // track id, so two rows would claim one `ElementId`.
        if ids.iter().any(|id| id == &removed.id) {
            return self.clone();
        }

        let mut next_ids: Vec<String> = ids.to_vec();
        let at = removed.id_index.min(next_ids.len());
        next_ids.insert(at, removed.id.clone());

        let mut next_rows: Vec<Track> = rows.to_vec();
        if let (Some(index), Some(row)) = (removed.row_index, removed.row.clone()) {
            let at = index.min(next_rows.len());
            next_rows.insert(at, row);
        }

        Self::Loaded {
            ids: next_ids.into(),
            rows: next_rows.into(),
        }
    }

    /// This library with a batch of freshly fetched metadata spliced in.
    ///
    /// Hydration arrives in batches while the list is on screen and being
    /// mutated, so a batch must be *merged into whatever the library is now*
    /// rather than published on top of the id list it was requested from.
    /// Re-publishing that snapshot is how an unlike made between two batches
    /// gets undone by the next one: the row reappears, the count climbs back,
    /// and the heart on the resurrected row disagrees with the liked set.
    ///
    /// So the current `ids` are the authority here and are never rewritten:
    ///
    /// * a row whose id has since left the library is dropped,
    /// * a row already hydrated is not added a second time,
    /// * everything else is inserted at its position in `ids`, which is what
    ///   keeps the rows in the requested order however the batches interleave.
    ///
    /// `None` when the library is not loaded — cleared, failed or reloaded
    /// underneath the task — which is the caller's signal to stop hydrating.
    #[must_use]
    pub fn with_rows(&self, answered: Vec<Track>) -> Option<Self> {
        let Self::Loaded { ids, rows } = self else {
            return None;
        };

        // One pass to index the order, rather than a `position` scan per row:
        // this runs once per batch on a list that reaches thousands of ids.
        let order: HashMap<&str, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();

        let capacity = rows.len() + answered.len();
        // Deduplicated by position rather than by id, so nothing is cloned to
        // key a set with.
        let mut hydrated: HashSet<usize> = HashSet::with_capacity(capacity);
        let mut merged: Vec<(usize, Track)> = Vec::with_capacity(capacity);

        for row in rows.iter() {
            let Some(&index) = order.get(row.id.as_str()) else {
                continue;
            };
            if hydrated.insert(index) {
                merged.push((index, row.clone()));
            }
        }

        for row in answered {
            let Some(&index) = order.get(row.id.as_str()) else {
                // Unliked while this batch was in flight. Dropping it is the
                // whole point: the id is gone from `ids`, so the row must not
                // come back with it.
                continue;
            };
            if hydrated.insert(index) {
                merged.push((index, row));
            }
        }

        merged.sort_by_key(|(index, _)| *index);

        Some(Self::Loaded {
            ids: Rc::clone(ids),
            rows: merged
                .into_iter()
                .map(|(_, row)| row)
                .collect::<Vec<_>>()
                .into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(ids: &[&str]) -> LibraryState {
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();

        LibraryState::Loaded {
            ids: ids.into(),
            rows: Vec::new().into(),
        }
    }

    fn row(id: &str, title: &str, artists: &str) -> Track {
        Track {
            id: id.to_string(),
            title: title.to_string(),
            artists: artists.to_string(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    fn library_of(rows: Vec<Track>) -> LibraryState {
        let ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();

        LibraryState::Loaded {
            ids: ids.into(),
            rows: rows.into(),
        }
    }

    /// The alphabet this screen is mostly filled with is not ASCII, so the
    /// lowercasing has to be the Unicode one — `to_ascii_lowercase` leaves
    /// `ЛАУД` alone and the field would answer "nothing found" to a caps-lock
    /// query.
    #[test]
    fn matching_is_case_insensitive_in_cyrillic() {
        let track = row("1", "Хмурый", "Лауд");

        assert!(row_matches(&track, &fold("ХМУР")));
        assert!(row_matches(&track, &fold("лауд")));
        assert!(!row_matches(&track, &fold("кассета")));
    }

    /// The catalogue spells both ways, so the two spellings have to be one
    /// query. Asserted in both directions: a folded query against an unfolded
    /// title and the reverse, because folding only one side is the bug this
    /// guards.
    #[test]
    fn matching_folds_yo_onto_ye() {
        assert!(row_matches(&row("1", "Ёлка", ""), &fold("елка")));
        assert!(row_matches(&row("2", "Елка", ""), &fold("ёлка")));
        assert!(row_matches(
            &row("3", "Всё как у людей", ""),
            &fold("все как")
        ));
    }

    /// A field holding only spaces is a field the user has emptied, not a query
    /// no track can answer.
    #[test]
    fn a_blank_query_is_no_filter_at_all() {
        let state = library_of(vec![row("1", "Хмурый", "Лауд"), row("2", "Пыль", "Молли")]);

        let (rows, ids) = state.filtered("   ", None);

        assert_eq!(rows.len(), 2);
        assert_eq!(ids.len(), 2);
    }

    /// The unfiltered screen is the common one and it is redrawn on every frame
    /// of every scroll, so it must not filter, allocate or copy: it hands back
    /// the library's own handles. Pinned on pointer identity because an equal
    /// copy behaves identically and only costs.
    #[test]
    fn an_empty_query_shares_the_library_rather_than_copying_it() {
        let state = library_of(vec![row("1", "Хмурый", "Лауд")]);
        let LibraryState::Loaded { ids, rows } = &state else {
            unreachable!("the fixture is loaded");
        };

        let (filtered_rows, filtered_ids) = state.filtered("", None);

        assert!(
            Rc::ptr_eq(rows, &filtered_rows),
            "the unfiltered rows were copied"
        );
        assert!(
            Rc::ptr_eq(ids, &filtered_ids),
            "the unfiltered ids were copied"
        );
    }

    /// The ids returned are the visible rows' ids, in the visible order — the
    /// play-all queue is built from them, and a queue taken from the full id
    /// list would play what the filter excluded.
    #[test]
    fn a_filter_yields_the_matched_rows_and_only_their_ids() {
        let state = library_of(vec![
            row("1", "Хмурый", "Лауд"),
            row("2", "Кассета", "Скриптонит"),
            row("3", "Хмурое утро", "Мукка"),
        ]);

        let (rows, ids) = state.filtered("хмур", None);

        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec!["1", "3"]
        );
        assert_eq!(ids.as_ref(), ["1".to_string(), "3".to_string()]);
    }

    /// The ids land before the metadata does, so a filter applied mid-hydration
    /// can only see the rows that have arrived. Stated as a test because the
    /// alternative reading — "the filter searches my whole collection" — is the
    /// one a user would assume.
    #[test]
    fn only_hydrated_rows_can_match() {
        let state = LibraryState::Loaded {
            ids: vec!["1".to_string(), "2".to_string()].into(),
            rows: vec![row("1", "Хмурый", "Лауд")].into(),
        };

        let (rows, _) = state.filtered("хмур", None);
        assert_eq!(rows.len(), 1);

        let (none, ids) = state.filtered("кассета", None);
        assert!(
            none.is_empty(),
            "an unhydrated id matched a title it has not"
        );
        assert!(ids.is_empty());
    }

    fn genre_row(id: &str, title: &str, artists: &str, genre: Option<&str>) -> Track {
        Track {
            genre_id: genre.map(ToString::to_string),
            ..row(id, title, artists)
        }
    }

    fn genre_library() -> LibraryState {
        library_of(vec![
            genre_row("1", "Хмурый", "Лауд", Some("rusrap")),
            genre_row("2", "Кассета", "Скриптонит", Some("rusrap")),
            genre_row("3", "Хмурое утро", "Мукка", Some("pop")),
            genre_row("4", "Пыль", "Молли", None),
        ])
    }

    /// The chip alone narrows the list, and the ids it answers are the matched
    /// rows' — the play-all queue under an active chip must play the chip's
    /// rows, not the library's.
    #[test]
    fn a_genre_alone_narrows_to_the_rows_carrying_it() {
        let (rows, ids) = genre_library().filtered("", Some("rusrap"));

        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec!["1", "2"]
        );
        assert_eq!(ids.as_ref(), ["1".to_string(), "2".to_string()]);
    }

    /// The two filters are one question about one list, so they intersect. The
    /// pair is asserted in both orders because an implementation that applied
    /// one and forgot the other would still pass one of them.
    #[test]
    fn a_genre_and_a_query_combine_as_and() {
        let state = genre_library();

        let (rows, ids) = state.filtered("хмур", Some("rusrap"));
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            vec!["1"],
            "the query matched a row outside the selected genre"
        );
        assert_eq!(ids.as_ref(), ["1".to_string()]);

        // The same pair the other way round: `pop` holds a `хмур` row, and
        // `rusrap` holds a `кассета` row, so neither filter alone would be
        // enough to exclude the other's.
        let (rows, _) = state.filtered("кассета", Some("pop"));
        assert!(
            rows.is_empty(),
            "the genre was ignored once a query was in force"
        );
    }

    /// A genre no row carries is a filter over nothing, not a filter over
    /// everything.
    #[test]
    fn a_genre_no_row_carries_matches_nothing() {
        let (rows, ids) = genre_library().filtered("", Some("jazz"));

        assert!(rows.is_empty());
        assert!(ids.is_empty(), "an unmatched genre still queued ids");
    }

    /// A genre is a filter, so it must break the shared-handle fast path exactly
    /// as a query does. Sharing here would hand the whole library back under an
    /// active chip.
    #[test]
    fn a_genre_with_a_blank_query_does_not_share_the_library() {
        let state = genre_library();
        let LibraryState::Loaded { ids, rows } = &state else {
            unreachable!("the fixture is loaded");
        };

        let (filtered_rows, filtered_ids) = state.filtered("", Some("rusrap"));

        assert!(
            !Rc::ptr_eq(rows, &filtered_rows),
            "a selected genre handed back the whole library"
        );
        assert!(!Rc::ptr_eq(ids, &filtered_ids));
    }

    /// A filter against a library that is not loaded has nothing to match, and
    /// must not panic looking for it.
    #[test]
    fn filtering_an_unloaded_library_yields_nothing() {
        for state in [
            LibraryState::Idle,
            LibraryState::Loading,
            LibraryState::Failed,
        ] {
            let (rows, ids) = state.filtered("хмур", None);
            assert!(rows.is_empty());
            assert!(ids.is_empty());
        }
    }

    /// The Collection page asks for this list once per row while building rows,
    /// and it builds rows inside `render`, which runs every frame during a
    /// scroll. So the accessor must hand out a handle, never a copy.
    ///
    /// This is pinned on the refcount rather than on behaviour because a copy
    /// behaves identically and only costs: at 1370 liked tracks the copying
    /// version allocated 1371 vectors and roughly 1.88 million strings per
    /// frame, and nothing about the screen looked wrong.
    #[test]
    fn handing_out_the_queue_ids_shares_them_rather_than_copying() {
        let state = loaded(&["1", "2", "3"]);

        let first = state.queue_ids();
        let second = state.queue_ids();

        assert!(
            Rc::ptr_eq(&first, &second),
            "queue_ids copied the id list instead of sharing one allocation"
        );
        assert_eq!(
            Rc::strong_count(&first),
            3,
            "expected the state's own handle plus the two taken here"
        );
    }

    /// Taking the handle a thousand times costs a thousand refcount bumps and
    /// not one allocation. This is the shape of the per-row loop.
    #[test]
    fn taking_the_queue_ids_per_row_allocates_nothing() {
        let state = loaded(&["1", "2", "3"]);
        let baseline = state.queue_ids();

        let per_row: Vec<Rc<[String]>> = (0..1000).map(|_| state.queue_ids()).collect();

        assert!(
            per_row.iter().all(|ids| Rc::ptr_eq(ids, &baseline)),
            "a row got its own copy of the id list"
        );
        assert_eq!(
            Rc::strong_count(&baseline),
            1002,
            "expected the state, the baseline handle and one per row"
        );
    }

    /// A state with no ids still answers, and answers cheaply.
    #[test]
    fn a_state_with_no_library_hands_out_an_empty_handle() {
        for state in [
            LibraryState::Idle,
            LibraryState::Loading,
            LibraryState::Failed,
        ] {
            assert!(state.queue_ids().is_empty());
        }
    }

    /// An empty collection is empty, not failed. This is the distinction the
    /// four-variant shape exists to keep.
    #[test]
    fn an_empty_load_is_empty_and_not_failed() {
        let state = loaded(&[]);

        assert!(state.is_empty_collection());
        assert!(!state.has_failed());
        assert!(!state.has_playable_rows());
        assert_eq!(state.count(), None, "an empty collection stated a count");
    }

    #[test]
    fn a_failure_is_neither_empty_nor_playable() {
        let state = LibraryState::Failed;

        assert!(state.has_failed());
        assert!(!state.is_empty_collection());
        assert!(!state.has_playable_rows());
        assert_eq!(state.count(), None);
    }

    /// The count is the id list's length, not the number of hydrated rows, so it
    /// is stable while metadata is still arriving.
    #[test]
    fn the_count_is_the_id_list_not_the_hydrated_rows() {
        let state = loaded(&["1", "2", "3"]);

        assert_eq!(state.count(), Some(3));
        assert!(state.rows().is_empty(), "no metadata has arrived yet");
        assert!(state.has_playable_rows());
    }

    fn track(id: &str) -> Track {
        Track {
            id: id.to_string(),
            title: format!("Трек {id}"),
            artists: String::new(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre_id: None,
            artist_refs: Vec::new(),
            album_title: None,
        }
    }

    fn hydrated(ids: &[&str]) -> LibraryState {
        LibraryState::Loaded {
            ids: ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .into(),
            rows: ids.iter().map(|id| track(id)).collect::<Vec<_>>().into(),
        }
    }

    /// The middle row, so a restore at the wrong index would show.
    #[test]
    fn a_removed_row_is_restored_at_its_own_index() {
        let library = hydrated(&["1", "2", "3"]);

        let (without, removed) = library.without("2").expect("the id is in the library");
        assert_eq!(without.ids(), ["1".to_string(), "3".to_string()]);
        assert_eq!(without.count(), Some(2), "the count did not drop");

        let restored = without.restoring(&removed);
        assert_eq!(
            restored.ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()]
        );
        assert_eq!(
            restored
                .rows()
                .iter()
                .map(|r| r.id.as_str())
                .collect::<Vec<_>>(),
            ["1", "2", "3"],
            "the row came back in the wrong place"
        );
    }

    /// The first and last rows, which are where off-by-one shows up.
    #[test]
    fn the_ends_of_the_list_round_trip_too() {
        for id in ["1", "3"] {
            let library = hydrated(&["1", "2", "3"]);
            let (without, removed) = library.without(id).expect("in the library");

            assert_eq!(
                without.restoring(&removed).ids(),
                ["1".to_string(), "2".to_string(), "3".to_string()],
                "removing {id} did not round-trip"
            );
        }
    }

    /// A row whose metadata has not arrived still leaves the id list, and comes
    /// back into it.
    #[test]
    fn an_unhydrated_id_round_trips_without_a_row() {
        let library = LibraryState::Loaded {
            ids: vec!["1".to_string(), "2".to_string()].into(),
            rows: vec![track("1")].into(),
        };

        let (without, removed) = library.without("2").expect("in the library");
        assert_eq!(without.ids(), ["1".to_string()]);
        assert_eq!(without.rows().len(), 1);

        let restored = without.restoring(&removed);
        assert_eq!(restored.ids(), ["1".to_string(), "2".to_string()]);
        assert_eq!(restored.rows().len(), 1, "a row was invented");
    }

    /// An id that is not there removes nothing: a stale row must not take
    /// someone else's track out.
    #[test]
    fn an_unknown_id_removes_nothing() {
        assert!(hydrated(&["1"]).without("9").is_none());
        assert!(LibraryState::Idle.without("1").is_none());
        assert!(LibraryState::Failed.without("1").is_none());
    }

    /// The defect this guard exists for, in the model: hydration lands in
    /// batches while the list is live, and a batch requested before an unlike
    /// answers after it. Merging into the current library drops the row; the
    /// old code re-published the snapshot the batch was requested from, and the
    /// row came back.
    #[test]
    fn a_batch_that_lands_after_an_unlike_does_not_bring_the_row_back() {
        let library = LibraryState::Loaded {
            ids: ["1", "2", "3", "4"]
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .into(),
            rows: vec![track("1"), track("2")].into(),
        };

        // The user unlikes a row whose metadata is still on its way.
        let (library, _removed) = library.without("3").expect("in the library");

        // The batch that was already in flight answers, and it still carries
        // the unliked track.
        let next = library
            .with_rows(vec![track("3"), track("4")])
            .expect("the library is loaded");

        assert_eq!(
            next.ids(),
            ["1".to_string(), "2".to_string(), "4".to_string()],
            "a metadata batch put an unliked id back in the library"
        );
        assert_eq!(
            row_ids(&next),
            ["1", "2", "4"],
            "the unliked row came back when its batch landed"
        );
        assert_eq!(next.count(), Some(3), "the count climbed back up");
    }

    /// Batches arrive one after another and each one is spliced at its ids'
    /// positions, so the rows stay in the requested order even when a batch
    /// answers out of order or with holes.
    #[test]
    fn batches_are_spliced_at_their_positions_in_the_id_order() {
        let library = LibraryState::Loaded {
            ids: ["1", "2", "3", "4"]
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .into(),
            rows: Vec::new().into(),
        };

        let library = library
            .with_rows(vec![track("2"), track("4")])
            .expect("loaded");
        assert_eq!(row_ids(&library), ["2", "4"]);

        let library = library
            .with_rows(vec![track("3"), track("1")])
            .expect("loaded");
        assert_eq!(
            row_ids(&library),
            ["1", "2", "3", "4"],
            "the rows were appended rather than spliced into the id order"
        );
    }

    /// A batch that repeats a row the library already has adds nothing: two
    /// rows with one track id would claim one `ElementId`.
    #[test]
    fn a_repeated_row_is_not_hydrated_twice() {
        let library = hydrated(&["1", "2"]);

        let next = library
            .with_rows(vec![track("1"), track("2")])
            .expect("loaded");

        assert_eq!(row_ids(&next), ["1", "2"], "a row was hydrated twice");
    }

    /// No loaded library, nothing to splice into — which is what tells the
    /// hydration task to stop rather than publish over a cleared route.
    #[test]
    fn a_batch_has_nowhere_to_land_before_a_load() {
        for state in [
            LibraryState::Idle,
            LibraryState::Loading,
            LibraryState::Failed,
        ] {
            assert!(state.with_rows(vec![track("1")]).is_none());
        }
    }

    /// The refusal path's half of the same defect. If anything else has already
    /// put the id back — a batch that landed in the meantime, a reload, a second
    /// delivery of the event — restoring must not insert it a second time.
    /// `TrackIdSet::restoring` has carried this guard from the start.
    #[test]
    fn restoring_a_row_that_is_already_there_inserts_nothing() {
        let library = hydrated(&["1", "2", "3"]);
        let (_without, removed) = library.without("2").expect("in the library");

        // `library` still has "2": the removal was undone by something else.
        let restored = library.restoring(&removed);

        assert_eq!(
            restored.ids(),
            ["1".to_string(), "2".to_string(), "3".to_string()],
            "the id was restored on top of itself"
        );
        assert_eq!(
            row_ids(&restored),
            ["1", "2", "3"],
            "a duplicate row was inserted, so two rows share one ElementId"
        );
        assert_eq!(restored.count(), Some(3), "the count was inflated");
    }

    fn row_ids(library: &LibraryState) -> Vec<&str> {
        library.rows().iter().map(|row| row.id.as_str()).collect()
    }

    #[test]
    fn nothing_is_playable_before_a_load() {
        for state in [LibraryState::Idle, LibraryState::Loading] {
            assert!(!state.has_playable_rows());
            assert_eq!(state.count(), None);
            assert!(state.rows().is_empty());
            assert!(state.ids().is_empty());
        }
    }
}
