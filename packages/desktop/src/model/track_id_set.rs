use std::collections::HashSet;
use std::rc::Rc;

/// A set of track ids the account has one opinion about — the liked set or the
/// disliked set. The type is named for its shape rather than for either
/// opinion, because [`crate::viewmodel::LikesVm`] holds one of each.
///
/// Four variants for the same reason [`crate::model::LibraryState`] has four:
/// `Loaded { ids: [] }` and `Failed` mean different things and must never be
/// answered alike. A bare `HashSet` plus an `is_loading: bool` collapses "the
/// request failed" into "you have liked nothing", which is how an outage ends up
/// drawing every heart in the app as unliked.
///
/// The loaded variant carries the ids **twice**, and deliberately. `ids` is the
/// order the service returned — newest first — which is the order Collection
/// renders in, so it cannot be recovered from a set. `set` is the membership
/// answer, which every `TrackRow` on every surface asks once per row per frame;
/// a `Vec::contains` there is O(n) per row and quadratic per frame, and on a
/// 1370-track library that is the exact defect the render-performance work was
/// opened for. Both are derived from one fetch, so they cannot disagree, and
/// both are behind an `Rc` so publishing the state is a refcount bump.
#[derive(Debug, Clone)]
pub enum TrackIdSet {
    /// Nothing asked for yet — no account, or nothing has needed the set.
    Idle,
    Loading,
    Loaded {
        /// Every liked id, in the order the service returned them.
        ids: Rc<[String]>,
        /// The same ids, for membership. Never mutated apart from `ids`.
        set: Rc<HashSet<String>>,
    },
    Failed,
}

impl TrackIdSet {
    /// A loaded set built from one fetch, so the order and the membership answer
    /// come from the same list by construction.
    #[must_use]
    pub fn loaded(ids: Vec<String>) -> Self {
        let set: HashSet<String> = ids.iter().cloned().collect();

        Self::Loaded {
            ids: ids.into(),
            set: Rc::new(set),
        }
    }

    /// Whether `id` is liked.
    ///
    /// Answered from the set, never by scanning the order: this is called once
    /// per rendered row, and every row of a windowed list is rebuilt every
    /// frame.
    #[must_use]
    pub fn contains(&self, id: &str) -> bool {
        match self {
            Self::Loaded { set, .. } => set.contains(id),
            _ => false,
        }
    }

    /// Every liked id, in service order.
    ///
    /// Test-only: every production reader needs either the shared handle
    /// ([`TrackIdSet::shared_ids`]) or a membership answer
    /// ([`TrackIdSet::contains`]), so a borrowed slice has no caller outside
    /// the tests that assert on order.
    #[cfg(test)]
    #[must_use]
    pub fn ids(&self) -> &[String] {
        match self {
            Self::Loaded { ids, .. } => ids,
            _ => &[],
        }
    }

    /// Every liked id, shared rather than copied.
    ///
    /// For handing the whole list to something that keeps it — Collection's
    /// hydration, the play-all queue. [`Self::ids`] is for reading.
    #[must_use]
    pub fn shared_ids(&self) -> Rc<[String]> {
        match self {
            Self::Loaded { ids, .. } => Rc::clone(ids),
            _ => Rc::from([]),
        }
    }

    /// How many tracks are liked, or `None` when nothing has loaded — which is
    /// not the same as zero and must not render as it.
    ///
    /// The id list's length, never the number of hydrated rows: the Collection
    /// Overview's card states this the frame the ids land and it does not climb
    /// as the preview's metadata arrives.
    #[must_use]
    pub fn count(&self) -> Option<usize> {
        match self {
            Self::Loaded { ids, .. } => Some(ids.len()),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Loaded { .. })
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }
}

/// An id taken out of the liked set, and where it was.
///
/// Kept so a refused unlike puts the track back at its own position rather than
/// at the end, which on a newest-first list would be a visible lie about when it
/// was liked. The same record shape as [`crate::model::LibraryState`]'s, so the
/// restore-at-index logic has one form in this codebase rather than two.
#[derive(Debug, Clone)]
pub struct RemovedId {
    index: usize,
    id: String,
}

impl RemovedId {
    /// The id that was taken out.
    ///
    /// Test-only: the refusal event carries the id already, so the record is
    /// only ever handed straight back to [`TrackIdSet::restoring`].
    #[cfg(test)]
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl TrackIdSet {
    /// This set with `id` liked, or `None` when nothing changes.
    ///
    /// The new id goes to the **front**, because the service's order is
    /// newest-first and a like made now is the newest one. `None` when the set
    /// is not loaded — an optimistic insert into a set nobody has fetched would
    /// invent a one-element library — and `None` when the id is already there,
    /// so a duplicate cannot creep into the order behind an unchanged set.
    #[must_use]
    pub fn with(&self, id: &str) -> Option<Self> {
        let Self::Loaded { ids, set } = self else {
            return None;
        };

        if set.contains(id) {
            return None;
        }

        let mut next_ids: Vec<String> = Vec::with_capacity(ids.len() + 1);
        next_ids.push(id.to_string());
        next_ids.extend(ids.iter().cloned());

        let mut next_set = HashSet::clone(set);
        next_set.insert(id.to_string());

        Some(Self::Loaded {
            ids: next_ids.into(),
            set: Rc::new(next_set),
        })
    }

    /// This set without `id`, and what was taken out.
    ///
    /// `None` when the id is not liked, or the set is not loaded — so a stale
    /// row cannot remove a track the account never liked.
    #[must_use]
    pub fn without(&self, id: &str) -> Option<(Self, RemovedId)> {
        let Self::Loaded { ids, set } = self else {
            return None;
        };

        let index = ids.iter().position(|candidate| candidate == id)?;

        let removed = RemovedId {
            index,
            id: ids[index].clone(),
        };

        let mut next_ids: Vec<String> = ids.to_vec();
        next_ids.remove(index);

        let mut next_set = HashSet::clone(set);
        next_set.remove(id);

        Some((
            Self::Loaded {
                ids: next_ids.into(),
                set: Rc::new(next_set),
            },
            removed,
        ))
    }

    /// This set with a removed id put back at its recorded index.
    ///
    /// The index is clamped rather than trusted: the list may have been
    /// refetched while the request that failed was still in flight, in which
    /// case the recorded position no longer exists. Clamping puts the id at the
    /// end; panicking would turn a network refusal into a crash.
    #[must_use]
    pub fn restoring(&self, removed: &RemovedId) -> Self {
        let Self::Loaded { ids, set } = self else {
            return self.clone();
        };

        if set.contains(&removed.id) {
            return self.clone();
        }

        let mut next_ids: Vec<String> = ids.to_vec();
        let at = removed.index.min(next_ids.len());
        next_ids.insert(at, removed.id.clone());

        let mut next_set = HashSet::clone(set);
        next_set.insert(removed.id.clone());

        Self::Loaded {
            ids: next_ids.into(),
            set: Rc::new(next_set),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loaded(ids: &[&str]) -> TrackIdSet {
        TrackIdSet::loaded(ids.iter().map(ToString::to_string).collect())
    }

    fn order(state: &TrackIdSet) -> Vec<&str> {
        state.ids().iter().map(String::as_str).collect()
    }

    /// The membership answer comes from the set, not from the order. Pinned by
    /// desynchronising the two by hand: a `contains` that scanned `ids` would
    /// answer `true` here, and the whole reason the state carries two
    /// containers is that it must not.
    #[test]
    fn membership_is_answered_from_the_set_and_not_by_scanning_the_order() {
        let state = TrackIdSet::Loaded {
            ids: vec!["1".to_string(), "2".to_string()].into(),
            set: Rc::new(HashSet::from(["1".to_string()])),
        };

        assert!(state.contains("1"));
        assert!(
            !state.contains("2"),
            "contains scanned the id order instead of asking the set"
        );
    }

    /// Nothing is liked before a load, and a failure is not an empty library.
    #[test]
    fn nothing_is_liked_before_a_load_and_a_failure_states_no_count() {
        for state in [TrackIdSet::Idle, TrackIdSet::Loading, TrackIdSet::Failed] {
            assert!(!state.contains("1"));
            assert!(state.ids().is_empty());
            assert_eq!(state.count(), None, "an unloaded set stated a count");
            assert!(state.shared_ids().is_empty());
        }

        assert!(TrackIdSet::Failed.has_failed());
        assert!(!TrackIdSet::Failed.is_loaded());
        assert!(TrackIdSet::Loading.is_loading());
    }

    /// An empty load is loaded, counts zero, and is not a failure.
    #[test]
    fn an_empty_load_counts_zero_rather_than_nothing() {
        let state = loaded(&[]);

        assert!(state.is_loaded());
        assert!(!state.has_failed());
        assert_eq!(state.count(), Some(0));
    }

    /// The service orders newest first, so a like made now belongs at the front.
    #[test]
    fn a_new_like_goes_to_the_front_of_the_order() {
        let state = loaded(&["1", "2"]).with("9").expect("a fresh id was liked");

        assert_eq!(order(&state), ["9", "1", "2"]);
        assert!(state.contains("9"));
        assert_eq!(state.count(), Some(3));
    }

    /// `with` then `without` leaves the order exactly as it was — not merely the
    /// same length.
    #[test]
    fn a_like_and_an_unlike_round_trip_to_the_original_order() {
        let original = loaded(&["1", "2", "3"]);

        let with = original.with("9").expect("a fresh id was liked");
        let (without, _) = with.without("9").expect("the id it just gained");

        assert_eq!(order(&without), ["1", "2", "3"]);
        assert_eq!(without.count(), Some(3));
    }

    /// Removing from the middle and restoring puts the id back where it was, not
    /// at either end.
    #[test]
    fn a_removed_id_is_restored_at_its_own_index() {
        let state = loaded(&["1", "2", "3", "4"]);

        let (without, removed) = state.without("3").expect("in the set");
        assert_eq!(order(&without), ["1", "2", "4"]);
        assert!(!without.contains("3"), "the set kept a removed id");
        assert_eq!(removed.id(), "3");

        let restored = without.restoring(&removed);
        assert_eq!(order(&restored), ["1", "2", "3", "4"]);
        assert!(restored.contains("3"));
        assert_eq!(restored.count(), Some(4));
    }

    /// The ends of the list, which is where an off-by-one shows.
    #[test]
    fn the_ends_of_the_order_round_trip_too() {
        for id in ["1", "4"] {
            let (without, removed) = loaded(&["1", "2", "3", "4"])
                .without(id)
                .expect("in the set");

            assert_eq!(
                order(&without.restoring(&removed)),
                ["1", "2", "3", "4"],
                "removing {id} did not round-trip"
            );
        }
    }

    /// An id that is not liked removes nothing: a stale row must not take a
    /// different track out of the library.
    #[test]
    fn an_unknown_id_removes_nothing() {
        assert!(loaded(&["1"]).without("9").is_none());
        assert!(TrackIdSet::Idle.without("1").is_none());
        assert!(TrackIdSet::Loading.without("1").is_none());
        assert!(TrackIdSet::Failed.without("1").is_none());
    }

    /// Liking an id that is already liked changes nothing, so a double
    /// activation cannot put the same id in the order twice.
    #[test]
    fn liking_an_already_liked_id_changes_nothing() {
        assert!(loaded(&["1"]).with("1").is_none());
    }

    /// An optimistic insert needs a set to insert into. Inventing one from
    /// `Idle` would claim a one-track library that was never fetched.
    #[test]
    fn an_unloaded_set_refuses_an_optimistic_like() {
        assert!(TrackIdSet::Idle.with("1").is_none());
        assert!(TrackIdSet::Loading.with("1").is_none());
        assert!(TrackIdSet::Failed.with("1").is_none());
    }

    /// A restore into a set that has been refetched in the meantime lands at the
    /// end rather than panicking on an index that no longer exists.
    #[test]
    fn a_restore_into_a_shorter_list_is_clamped() {
        let (_, removed) = loaded(&["1", "2", "3"]).without("3").expect("in the set");

        let refetched = loaded(&["7"]);
        let restored = refetched.restoring(&removed);

        assert_eq!(order(&restored), ["7", "3"]);
        assert!(restored.contains("3"));
    }

    /// A restore of an id the refetch already contains is a no-op, so the
    /// refusal path cannot duplicate an entry.
    #[test]
    fn a_restore_of_an_id_that_came_back_on_its_own_duplicates_nothing() {
        let (_, removed) = loaded(&["1", "2"]).without("2").expect("in the set");

        let refetched = loaded(&["2", "1"]);
        let restored = refetched.restoring(&removed);

        assert_eq!(order(&restored), ["2", "1"]);
    }

    /// A restore into an unloaded state leaves it unloaded: a refused unlike
    /// must not resurrect a library that a sign-out cleared.
    #[test]
    fn a_restore_into_an_unloaded_state_loads_nothing() {
        let (_, removed) = loaded(&["1"]).without("1").expect("in the set");

        assert!(!TrackIdSet::Idle.restoring(&removed).is_loaded());
        assert!(TrackIdSet::Failed.restoring(&removed).has_failed());
    }

    /// The whole list is handed out as a handle, never copied. Collection asks
    /// for it while building rows, and it builds rows every frame.
    #[test]
    fn handing_out_the_whole_list_shares_it_rather_than_copying() {
        let state = loaded(&["1", "2", "3"]);

        let first = state.shared_ids();
        let second = state.shared_ids();

        assert!(
            Rc::ptr_eq(&first, &second),
            "shared_ids copied the id list instead of sharing one allocation"
        );
    }
}
