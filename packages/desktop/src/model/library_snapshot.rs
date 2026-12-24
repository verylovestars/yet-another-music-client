use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use ya_music::{Album, Artist, LikesSnapshot, Playlist, TracklistId};

/// What the account's collection is, as one answer.
///
/// Four variants for the same reason [`crate::model::LibraryState`] has four:
/// `Loaded` with nothing in it and `Failed` mean different things and must never
/// render alike, and a `bool` beside a snapshot makes them the same value.
#[derive(Debug, Clone)]
pub enum LibrarySnapshotState {
    /// Nothing asked for yet — no account, or nothing has asked.
    Idle,
    Loading,
    Loaded(LikesSnapshot),
    Failed,
}

impl LibrarySnapshotState {
    /// The snapshot a loaded state holds.
    #[must_use]
    pub fn snapshot(&self) -> Option<&LikesSnapshot> {
        match self {
            Self::Loaded(snapshot) => Some(snapshot),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Loaded(_))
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

/// What identifies one hydrated entity, so one merge rule serves all of them.
///
/// The key is what the snapshot planned the request by: an artist's bare id, an
/// album's or a playlist's [`TracklistId`]. `Copy` because every implementor's key
/// is a small value type, which keeps the plan a list of keys rather than a list
/// of clones.
pub trait Hydrated {
    type Key: Copy + Eq + Hash;

    fn key(&self) -> Self::Key;
}

impl Hydrated for Artist {
    type Key = u64;

    fn key(&self) -> u64 {
        self.id
    }
}

impl Hydrated for Album {
    type Key = TracklistId;

    fn key(&self) -> TracklistId {
        TracklistId::Album(self.id)
    }
}

impl Hydrated for Playlist {
    type Key = TracklistId;

    fn key(&self) -> TracklistId {
        self.id.into()
    }
}

/// One part of the collection, on its way from bare ids to cards.
///
/// Four states, and one of them carries three separate facts a grid needs:
///
/// * `keys` — the ids the snapshot named, in the order they are to be drawn.
///   Its length is what a header counts, so the count is right from the first
///   frame after the snapshot lands rather than creeping upward as answers
///   arrive. It is also the *plan*: a batch is merged into it, never published
///   on top of it.
/// * `items` — the summaries that have arrived, in `keys` order.
/// * `complete` — whether hydration has finished. This is what separates "this
///   account likes no artist" from "not hydrated yet", which is the difference
///   between an empty state and a skeleton.
///
/// A part is `Loaded` with no items the moment the snapshot lands, not once the
/// first answer does. `Loading` means the snapshot itself is still on its way,
/// and there is nothing to count yet.
#[derive(Debug, Default)]
pub enum HydrationState<T: Hydrated> {
    #[default]
    Idle,
    Loading,
    Loaded {
        keys: Rc<[T::Key]>,
        items: Rc<[T]>,
        /// Where each hydrated item sits in `items`, keyed by its own key.
        ///
        /// Built once per splice rather than per frame: a grid asks "which
        /// summary is at this key" once per visible cell, and a scan per cell is
        /// quadratic in the length of a list the service decides.
        index: Rc<HashMap<T::Key, usize>>,
        complete: bool,
    },
    Failed,
}

// `#[derive(Clone)]` would demand `T: Clone` *and* place bounds on `T::Key` that
// the associated type cannot express here. Every field is an `Rc` or a `bool`, so
// a clone is a handful of refcount bumps whatever `T` is.
impl<T: Hydrated> Clone for HydrationState<T> {
    fn clone(&self) -> Self {
        match self {
            Self::Idle => Self::Idle,
            Self::Loading => Self::Loading,
            Self::Loaded {
                keys,
                items,
                index,
                complete,
            } => Self::Loaded {
                keys: Rc::clone(keys),
                items: Rc::clone(items),
                index: Rc::clone(index),
                complete: *complete,
            },
            Self::Failed => Self::Failed,
        }
    }
}

impl<T: Hydrated> HydrationState<T> {
    /// The part as it stands the moment the snapshot names its ids: the plan is
    /// known, nothing has been hydrated, and hydration has not finished.
    ///
    /// An account that likes nothing produces this with an empty plan; one
    /// [`Self::completed`] later, that is the empty collection.
    #[must_use]
    pub fn planned(keys: Vec<T::Key>) -> Self {
        Self::Loaded {
            keys: keys.into(),
            items: Rc::from([]),
            index: Rc::new(HashMap::new()),
            complete: false,
        }
    }

    /// This part with a batch of freshly hydrated summaries spliced in.
    ///
    /// The merge rule is [`crate::model::LibraryState::with_rows`]'s, with the
    /// element type left open, and it is written down at length there. In short:
    /// the *current* plan is the authority and is never rewritten, so
    ///
    /// * an answer whose key the plan no longer names is dropped,
    /// * a key already hydrated is not added a second time,
    /// * everything else is inserted at its position in `keys`, which is what
    ///   keeps the list in the requested order however the batches interleave.
    ///
    /// `None` when there is no plan to splice into — cleared, failed or replaced
    /// underneath the task — which is the caller's signal to stop hydrating.
    #[must_use]
    pub fn with_batch(&self, answered: Vec<T>) -> Option<Self>
    where
        T: Clone,
    {
        let Self::Loaded {
            keys,
            items,
            complete,
            ..
        } = self
        else {
            return None;
        };

        // One pass to index the plan, rather than a `position` scan per answer.
        let order: HashMap<T::Key, usize> = keys
            .iter()
            .enumerate()
            .map(|(position, key)| (*key, position))
            .collect();

        let capacity = items.len() + answered.len();
        let mut placed: HashMap<T::Key, usize> = HashMap::with_capacity(capacity);
        let mut merged: Vec<(usize, T)> = Vec::with_capacity(capacity);

        for item in items.iter().cloned().chain(answered) {
            let key = item.key();
            let Some(&position) = order.get(&key) else {
                continue;
            };
            if placed.contains_key(&key) {
                continue;
            }

            placed.insert(key, position);
            merged.push((position, item));
        }

        merged.sort_by_key(|(position, _)| *position);

        let index = merged
            .iter()
            .enumerate()
            .map(|(at, (_, item))| (item.key(), at))
            .collect();

        Some(Self::Loaded {
            keys: Rc::clone(keys),
            items: merged.into_iter().map(|(_, item)| item).collect(),
            index: Rc::new(index),
            complete: *complete,
        })
    }

    /// This part with hydration declared finished.
    ///
    /// What a surface reads to tell an empty collection from an unfinished one.
    /// A part that is not loaded is returned unchanged: there is nothing to
    /// declare finished about a failure.
    #[must_use]
    pub fn completed(&self) -> Self {
        match self {
            Self::Loaded {
                keys,
                items,
                index,
                complete: _,
            } => Self::Loaded {
                keys: Rc::clone(keys),
                items: Rc::clone(items),
                index: Rc::clone(index),
                complete: true,
            },
            other => other.clone(),
        }
    }

    /// How many entities this part will hold once it is hydrated, which is what
    /// a header counts. Zero for every state that has no plan.
    #[must_use]
    pub fn expected(&self) -> usize {
        match self {
            Self::Loaded { keys, .. } => keys.len(),
            _ => 0,
        }
    }

    /// The ids the plan names, in the order they are to be drawn.
    #[must_use]
    pub fn keys(&self) -> &[T::Key] {
        match self {
            Self::Loaded { keys, .. } => keys,
            _ => &[],
        }
    }

    /// The summaries that have arrived, in plan order.
    #[must_use]
    pub fn items(&self) -> &[T] {
        match self {
            Self::Loaded { items, .. } => items,
            _ => &[],
        }
    }

    /// The summaries, shared rather than copied — what a view hands to a list
    /// it builds every frame.
    #[must_use]
    pub fn shared_items(&self) -> Rc<[T]> {
        match self {
            Self::Loaded { items, .. } => Rc::clone(items),
            _ => Rc::from([]),
        }
    }

    /// The summary hydrated for one planned id, or `None` while it is still on
    /// its way.
    ///
    /// The lookup a grid needs: it draws one cell per *planned* id — so the
    /// geometry is settled before any answer arrives — and asks this for each
    /// one. Answered from a map built at splice time, so a frame costs one hash
    /// per cell rather than a scan.
    #[must_use]
    pub fn get(&self, key: &T::Key) -> Option<&T> {
        match self {
            Self::Loaded { items, index, .. } => index.get(key).and_then(|at| items.get(*at)),
            _ => None,
        }
    }

    #[must_use]
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Whether there is a plan to splice into — the question a hydration task
    /// asks before publishing, since the part may have been cleared, failed or
    /// replaced while it was away.
    #[must_use]
    pub fn is_loaded(&self) -> bool {
        matches!(self, Self::Loaded { .. })
    }

    #[must_use]
    pub fn has_failed(&self) -> bool {
        matches!(self, Self::Failed)
    }

    /// Whether every answer this part is going to get has arrived.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        matches!(self, Self::Loaded { complete: true, .. })
    }

    /// Whether this part loaded, finished, and holds nothing — which is not a
    /// failure and offers no retry.
    #[must_use]
    pub fn is_empty_collection(&self) -> bool {
        matches!(
            self,
            Self::Loaded {
                keys,
                complete: true,
                ..
            } if keys.is_empty()
        )
    }
}

#[cfg(test)]
mod tests {
    use ya_music::PlaylistId;

    use super::*;

    fn artist(id: u64) -> Artist {
        Artist {
            id,
            name: format!("artist {id}"),
            cover_uri: None,
        }
    }

    fn planned(ids: &[u64]) -> HydrationState<Artist> {
        HydrationState::planned(ids.to_vec())
    }

    fn hydrated_ids(state: &HydrationState<Artist>) -> Vec<u64> {
        state.items().iter().map(|item| item.id).collect()
    }

    /// The count is the plan's length from the first frame, not the number of
    /// answers that happen to have arrived.
    #[test]
    fn the_count_is_the_plan_and_not_the_arrivals() {
        let state = planned(&[1, 2, 3, 4]);

        assert_eq!(state.expected(), 4);
        assert!(state.items().is_empty());
        assert!(!state.is_complete());

        let state = state.with_batch(vec![artist(3)]).expect("a plan to splice");

        assert_eq!(state.expected(), 4, "the count followed the arrivals");
        assert_eq!(hydrated_ids(&state), vec![3]);
        assert!(!state.is_complete());
    }

    /// Two chunks landing out of order still draw in the snapshot's order.
    /// Artists are hydrated one request per id, several at a time, so this is
    /// the ordinary case rather than a contrived one.
    #[test]
    fn batches_that_interleave_still_produce_the_planned_order() {
        let state = planned(&[10, 20, 30, 40, 50]);

        let state = state
            .with_batch(vec![artist(40), artist(20)])
            .expect("loaded");
        let state = state
            .with_batch(vec![artist(50), artist(10)])
            .expect("loaded");

        assert_eq!(hydrated_ids(&state), vec![10, 20, 40, 50]);
    }

    /// A key the plan does not name is dropped rather than appended, and an
    /// answer that arrives twice is added once.
    #[test]
    fn an_unplanned_or_repeated_answer_does_not_reach_the_list() {
        let state = planned(&[1, 2])
            .with_batch(vec![artist(2), artist(99)])
            .expect("loaded");

        assert_eq!(hydrated_ids(&state), vec![2]);

        let state = state
            .with_batch(vec![artist(2), artist(1)])
            .expect("loaded");

        assert_eq!(hydrated_ids(&state), vec![1, 2]);
    }

    /// The signal that ends a hydration: there is no plan left to splice into.
    #[test]
    fn a_batch_spliced_into_a_part_with_no_plan_answers_none() {
        for state in [
            HydrationState::<Artist>::Idle,
            HydrationState::Loading,
            HydrationState::Failed,
        ] {
            assert!(state.with_batch(vec![artist(1)]).is_none());
        }
    }

    /// An empty collection is a finished plan with nothing in it, and it is not
    /// a failure.
    #[test]
    fn an_empty_collection_is_not_a_failure_and_not_a_skeleton() {
        let state = planned(&[]);

        assert!(
            !state.is_empty_collection(),
            "an unfinished plan must still read as loading"
        );

        let state = state.completed();

        assert!(state.is_empty_collection());
        assert!(state.is_complete());
        assert!(!state.has_failed());
        assert_eq!(state.expected(), 0);
    }

    /// Completing a part keeps what arrived: a hydration that ended early
    /// because a chunk failed still shows the cards it got.
    #[test]
    fn completing_a_part_keeps_what_arrived() {
        let state = planned(&[1, 2, 3])
            .with_batch(vec![artist(1)])
            .expect("loaded")
            .completed();

        assert_eq!(hydrated_ids(&state), vec![1]);
        assert_eq!(state.expected(), 3);
        assert!(state.is_complete());
        assert!(!state.is_empty_collection());
    }

    /// The lookup the grids draw through: a cell exists per planned id and asks
    /// for its summary, which is `None` until that id's answer lands.
    #[test]
    fn a_planned_id_is_looked_up_by_key() {
        let state = planned(&[7, 8])
            .with_batch(vec![artist(8)])
            .expect("loaded");

        assert_eq!(state.get(&8), Some(&artist(8)));
        assert_eq!(state.get(&7), None);
        assert_eq!(state.get(&999), None);
        assert_eq!(state.keys(), [7, 8]);

        // A view rebuilds its list every frame, so it takes the items by
        // sharing them rather than by copying the container.
        let shared = state.shared_items();
        assert!(Rc::ptr_eq(&shared, &state.shared_items()));
    }

    /// The index keeps up with the list it points into: an entry spliced in
    /// front of another must not leave the second one's key pointing at the
    /// first.
    #[test]
    fn the_lookup_survives_a_splice_in_front_of_it() {
        let state = planned(&[1, 2, 3])
            .with_batch(vec![artist(3)])
            .expect("loaded")
            .with_batch(vec![artist(1)])
            .expect("loaded");

        assert_eq!(hydrated_ids(&state), vec![1, 3]);
        assert_eq!(state.get(&3).map(|item| item.id), Some(3));
        assert_eq!(state.get(&1).map(|item| item.id), Some(1));
    }

    /// Albums and playlists key on the route value that opens them, so a
    /// playlist and an album can never collide in one part's index.
    #[test]
    fn a_context_keyed_part_uses_the_route_value() {
        let album = Album {
            id: 42,
            title: "Robotboy".to_string(),
            artists: "Yung Lean".to_string(),
            cover_uri: None,
            artist_refs: Vec::new(),
        };

        let state = HydrationState::planned(vec![TracklistId::Album(42)])
            .with_batch(vec![album.clone()])
            .expect("loaded");

        assert_eq!(state.get(&TracklistId::Album(42)), Some(&album));
        assert_eq!(
            state.get(&TracklistId::Playlist(PlaylistId {
                owner_uid: 1,
                kind: 42
            })),
            None
        );
    }

    /// Failure and emptiness are different values, which is the whole reason
    /// there are four states.
    #[test]
    fn a_failed_part_is_not_an_empty_one() {
        let failed = HydrationState::<Artist>::Failed;

        assert!(failed.has_failed());
        assert!(!failed.is_empty_collection());
        assert!(!failed.is_complete());
        assert!(failed.items().is_empty());
        assert_eq!(failed.expected(), 0);
    }

    #[test]
    fn a_snapshot_state_tells_failure_from_emptiness() {
        let empty = LibrarySnapshotState::Loaded(LikesSnapshot::default());

        assert!(empty.is_loaded());
        assert!(!empty.has_failed());
        assert!(
            empty
                .snapshot()
                .is_some_and(|snapshot| snapshot.artist_ids.is_empty())
        );

        assert!(LibrarySnapshotState::Failed.has_failed());
        assert!(LibrarySnapshotState::Failed.snapshot().is_none());
        assert!(LibrarySnapshotState::Loading.is_loading());
    }
}
