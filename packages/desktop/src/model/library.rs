use std::rc::Rc;

use ymapi::TrackSummary;

/// What the `Треки` tab has to show.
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
        rows: Rc<[TrackSummary]>,
    },
    Failed,
}

impl LibraryState {
    /// The rows to draw, empty for every state but a loaded one.
    #[must_use]
    pub fn rows(&self) -> &[TrackSummary] {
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

/// A row taken out of a loaded library, and where it came from.
///
/// Kept so a refused unlike can put it back exactly where it was rather than at
/// the end of the list.
#[derive(Debug, Clone)]
pub struct RemovedTrack {
    id_index: usize,
    id: String,
    row_index: Option<usize>,
    row: Option<TrackSummary>,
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

        let mut next_rows: Vec<TrackSummary> = rows.to_vec();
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

        let mut next_ids: Vec<String> = ids.to_vec();
        let at = removed.id_index.min(next_ids.len());
        next_ids.insert(at, removed.id.clone());

        let mut next_rows: Vec<TrackSummary> = rows.to_vec();
        if let (Some(index), Some(row)) = (removed.row_index, removed.row.clone()) {
            let at = index.min(next_rows.len());
            next_rows.insert(at, row);
        }

        Self::Loaded {
            ids: next_ids.into(),
            rows: next_rows.into(),
        }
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

    fn track(id: &str) -> TrackSummary {
        TrackSummary {
            id: id.to_string(),
            title: format!("Трек {id}"),
            artists: String::new(),
            cover_uri: None,
            duration: None,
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
