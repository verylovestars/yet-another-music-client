use std::rc::Rc;

use rand::Rng;
use rand::seq::SliceRandom as _;

use crate::model::RepeatMode;

/// What plays next.
///
/// Track **ids**, not summaries: a list can be activated before its metadata has
/// arrived — Collection queues the ids it is showing, and Home queues a wave —
/// and a queue that could only hold fully-described tracks would silently drop
/// everything still in flight.
///
/// The index is part of the queue rather than derived from the player's current
/// track, because two entries can carry the same id and "which one is playing"
/// then has no answer from the id alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Queue {
    /// Shared, never copied. A queue is built from a list the caller is already
    /// holding — Collection's liked ids, a wave — and that list can be
    /// thousands of entries. Deep-copying it per activation, and worse per row
    /// while building the rows, is the one thing this type must not invite.
    ids: Rc<[String]>,
    index: usize,
}

impl Queue {
    /// A queue positioned at `start`, or `None` when there is nothing to play
    /// there.
    ///
    /// `None` rather than a clamp: the caller is a list that may have changed
    /// under it, and starting the wrong track is worse than starting none.
    pub fn new(ids: Rc<[String]>, start: usize) -> Option<Self> {
        if start >= ids.len() {
            return None;
        }

        Some(Self { ids, index: start })
    }

    /// A queue holding every id of `ids` in a random order, positioned at the
    /// first entry — or `None` when there is nothing to play, the same contract
    /// as [`Queue::new`].
    ///
    /// The shuffled order **is** the queue's ids, so `next_index`,
    /// `previous_index`, `upcoming` and repeat's wrap all read it without
    /// learning that a shuffle happened. There is deliberately no `shuffled`
    /// flag and no permutation table: that would be a mode, and a mode has to be
    /// displayed, toggled off and preserved across `insert_next`. The point of
    /// ids-plus-index is that "what is at index 3" has one answer.
    ///
    /// Randomness arrives by argument rather than from the OS generator, because
    /// a permutation is the one piece of logic here worth a plain `#[test]` and a
    /// function that reaches for its own entropy cannot be pinned by one. The
    /// caller in `PlayerVm` passes `rand::rng()`; the tests pass a seeded
    /// `StdRng`.
    ///
    /// Copies the list once — the same trade [`Queue::insert_next`] records. The
    /// sharing exists to keep row building free, not to forbid a copy per click.
    pub fn shuffled(ids: Rc<[String]>, rng: &mut impl Rng) -> Option<Self> {
        if ids.is_empty() {
            return None;
        }

        let mut shuffled = ids.to_vec();
        shuffled.shuffle(rng);

        Some(Self {
            ids: Rc::from(shuffled),
            index: 0,
        })
    }

    /// A queue of one, for a surface that hands over a single track.
    pub fn single(id: String) -> Self {
        Self {
            ids: Rc::from([id]),
            index: 0,
        }
    }

    pub fn current_id(&self) -> Option<&str> {
        self.ids.get(self.index).map(String::as_str)
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// The ids queued after the current one — what the queue panel lists.
    pub fn upcoming(&self) -> &[String] {
        let after = self.index.saturating_add(1);
        self.ids.get(after..).unwrap_or_default()
    }

    /// Where the next track is, or `None` when there is none.
    ///
    /// `RepeatMode::All` wraps; `Off` stops. Wrapping a single-track queue
    /// returns that track: a user who set repeat on one track asked for it to
    /// repeat.
    pub fn next_index(&self, repeat: RepeatMode) -> Option<usize> {
        if self.is_empty() {
            return None;
        }

        let next = self.index + 1;
        match (next < self.len(), repeat) {
            (true, _) => Some(next),
            (false, RepeatMode::All) => Some(0),
            (false, RepeatMode::Off) => None,
        }
    }

    /// Where the previous track is, or `None` at the first entry.
    ///
    /// `None` is not "do nothing" — the caller restarts the current track, which
    /// is what every player does at the first entry. Repeat is deliberately not
    /// consulted: stepping backwards off the start into the last track is a
    /// surprise, where stepping forwards off the end into the first is the point
    /// of repeat.
    pub fn previous_index(&self) -> Option<usize> {
        self.index.checked_sub(1)
    }

    /// Put `id` immediately after the current entry, so it plays next.
    ///
    /// The index does not move: the current track keeps playing and the
    /// insertion lands in front of whatever was going to follow it. Inserting
    /// into an empty queue is refused with `false` rather than making the new
    /// id the current one -- an empty queue has no current entry for anything
    /// to be *next* after, and silently starting playback is not what the
    /// caller asked for.
    ///
    /// Rebuilds the `Rc<[String]>`, which is the one place this type copies the
    /// list it otherwise shares. That is affordable because this is a user
    /// action taken once, not a per-row or per-frame cost -- the sharing exists
    /// to stop a queue of thousands being copied while *building rows*, and one
    /// copy per menu activation is not that.
    pub fn insert_next(&mut self, id: String) -> bool {
        if self.is_empty() {
            return false;
        }

        let at = self.index + 1;
        let mut ids = self.ids.to_vec();
        ids.insert(at, id);
        self.ids = Rc::from(ids);
        true
    }

    /// Put every id in `ids` immediately after the current entry, in order.
    ///
    /// The whole-list form of [`Queue::insert_next`], and it exists rather than
    /// a loop over that one for three reasons: N calls would be N memmoves over
    /// a queue the size of a library, each would rebuild the `Rc<[String]>`,
    /// and each inserting at `index + 1` would leave the list *reversed* unless
    /// the caller tracked an offset. One `Vec::splice` does all of it, keeps
    /// the order, and copies the list exactly once.
    ///
    /// Refused with `false` for an empty queue, for the reason
    /// [`Queue::insert_next`] gives — there is no current entry for anything to
    /// be next after — and for an empty input, where there is nothing to insert
    /// and reporting success would be a lie.
    pub fn insert_next_all(&mut self, ids: impl IntoIterator<Item = String>) -> bool {
        let inserted: Vec<String> = ids.into_iter().collect();
        if self.is_empty() || inserted.is_empty() {
            return false;
        }

        let at = self.index + 1;
        let mut queue = self.ids.to_vec();
        queue.splice(at..at, inserted);
        self.ids = Rc::from(queue);
        true
    }

    /// Move to `index` and hand back the id there.
    pub fn go_to(&mut self, index: usize) -> Option<&str> {
        if index >= self.len() {
            return None;
        }

        self.index = index;
        self.current_id()
    }
}

#[cfg(test)]
mod tests {

    /// The insertion goes after the current entry and the current entry does
    /// not move: the whole point is that what is playing keeps playing.
    #[test]
    fn an_inserted_id_plays_next_and_does_not_disturb_the_current_track() {
        let mut queue = Queue::new(Rc::from(["a".into(), "b".into(), "c".into()]), 0)
            .expect("a queue of three starting at the first");

        assert!(queue.insert_next("x".into()));

        assert_eq!(queue.current_id(), Some("a"));
        assert_eq!(queue.index(), 0);
        assert_eq!(queue.upcoming(), ["x", "b", "c"]);
        assert_eq!(queue.len(), 4);
    }

    /// Inserting behind a later entry inserts behind *that* entry, not at the
    /// front. The index is where the queue is, not where it started.
    #[test]
    fn the_insertion_follows_the_index_rather_than_the_start() {
        let mut queue = Queue::new(Rc::from(["a".into(), "b".into(), "c".into()]), 1)
            .expect("a queue of three starting at the second");

        assert!(queue.insert_next("x".into()));

        assert_eq!(queue.current_id(), Some("b"));
        assert_eq!(queue.upcoming(), ["x", "c"]);
    }

    /// Inserting after the last entry is an ordinary append, and the queue is
    /// no longer at its end -- `next_index` has somewhere to go.
    #[test]
    fn inserting_after_the_last_entry_appends() {
        let mut queue =
            Queue::new(Rc::from(["a".into(), "b".into()]), 1).expect("a queue at its last entry");

        assert_eq!(queue.next_index(RepeatMode::Off), None);
        assert!(queue.insert_next("x".into()));
        assert_eq!(queue.upcoming(), ["x"]);
        assert_eq!(queue.next_index(RepeatMode::Off), Some(2));
    }

    /// An empty queue has no current entry, so nothing can be next after it.
    /// Refused rather than turned into a queue of one, which would start
    /// playback the caller did not ask for.
    #[test]
    fn an_empty_queue_refuses_the_insertion() {
        let mut queue = Queue::default();

        assert!(!queue.insert_next("x".into()));
        assert!(queue.is_empty());
    }

    /// A whole list goes in behind the current entry **in its own order**, and
    /// the current entry does not move. Order is the claim: a loop over
    /// `insert_next` would have put `z` first.
    #[test]
    fn an_inserted_list_keeps_its_order_behind_the_current_track() {
        let mut queue = Queue::new(Rc::from(["a".into(), "b".into(), "c".into()]), 0)
            .expect("a queue of three starting at the first");

        assert!(queue.insert_next_all(["x".to_string(), "y".to_string(), "z".to_string()]));

        assert_eq!(queue.current_id(), Some("a"));
        assert_eq!(queue.index(), 0);
        assert_eq!(queue.upcoming(), ["x", "y", "z", "b", "c"]);
        assert_eq!(queue.len(), 6);
    }

    /// The splice follows the index, not the start — the same claim
    /// `insert_next` makes, and the one an offset-free loop would break.
    #[test]
    fn the_list_insertion_follows_the_index_rather_than_the_start() {
        let mut queue = Queue::new(Rc::from(["a".into(), "b".into(), "c".into()]), 1)
            .expect("a queue of three starting at the second");

        assert!(queue.insert_next_all(["x".to_string(), "y".to_string()]));

        assert_eq!(queue.current_id(), Some("b"));
        assert_eq!(queue.upcoming(), ["x", "y", "c"]);
    }

    /// After the last entry the splice is an ordinary append, and the queue is
    /// no longer at its end.
    #[test]
    fn inserting_a_list_after_the_last_entry_appends() {
        let mut queue =
            Queue::new(Rc::from(["a".into(), "b".into()]), 1).expect("a queue at its last entry");

        assert_eq!(queue.next_index(RepeatMode::Off), None);
        assert!(queue.insert_next_all(["x".to_string(), "y".to_string()]));

        assert_eq!(queue.upcoming(), ["x", "y"]);
        assert_eq!(queue.next_index(RepeatMode::Off), Some(2));
    }

    /// An empty queue refuses, and so does an empty list: both would report a
    /// success that changed nothing.
    #[test]
    fn an_empty_queue_or_an_empty_list_refuses_the_insertion() {
        let mut empty = Queue::default();
        assert!(!empty.insert_next_all(["x".to_string()]));
        assert!(empty.is_empty());

        let mut queue = Queue::new(Rc::from(["a".into(), "b".into()]), 0).expect("a queue of two");
        assert!(!queue.insert_next_all(Vec::new()));
        assert_eq!(queue.upcoming(), ["b"]);
    }

    use super::*;
    use rand::SeedableRng as _;
    use rand::rngs::StdRng;

    fn ids(count: usize) -> Rc<[String]> {
        (0..count).map(|n| n.to_string()).collect()
    }

    /// A queue takes the caller's handle. It does not copy the list.
    ///
    /// Pinned on the refcount because a copying queue is indistinguishable by
    /// behaviour and differs only in cost — and the callers are a 1370-track
    /// library and a rotor wave, so the cost is the whole point.
    #[test]
    fn a_queue_takes_the_handle_it_was_given_rather_than_copying() {
        let ids = ids(3);
        let queue = Queue::new(Rc::clone(&ids), 0).expect("index 0 of three exists");

        assert!(
            Rc::ptr_eq(&ids, &queue.ids),
            "the queue copied the id list instead of taking the handle"
        );
        assert_eq!(
            Rc::strong_count(&ids),
            2,
            "expected one handle here and one in the queue"
        );
    }

    /// Cloning a queue clones a handle, not a list. `PlayerVm` clones its queue
    /// wherever it reads one out.
    #[test]
    fn cloning_a_queue_does_not_copy_its_ids() {
        let queue = Queue::new(ids(3), 0).expect("index 0 of three exists");
        let copy = queue.clone();

        assert!(Rc::ptr_eq(&queue.ids, &copy.ids));
    }

    #[test]
    fn a_start_past_the_end_is_no_queue_at_all() {
        assert!(Queue::new(ids(3), 3).is_none());
        assert!(Queue::new([].into(), 0).is_none());
    }

    #[test]
    fn a_queue_knows_what_is_playing_and_what_follows() {
        let queue = Queue::new(ids(4), 1).expect("index 1 of four exists");

        assert_eq!(queue.current_id(), Some("1"));
        assert_eq!(queue.upcoming(), ["2".to_string(), "3".to_string()]);
        assert_eq!(queue.index(), 1);
    }

    #[test]
    fn the_last_entry_has_nothing_upcoming() {
        let queue = Queue::new(ids(2), 1).expect("index 1 of two exists");

        assert!(queue.upcoming().is_empty());
    }

    /// The difference the repeat control makes, and the only thing it changes.
    #[test]
    fn repeat_decides_what_follows_the_last_entry() {
        let queue = Queue::new(ids(3), 2).expect("index 2 of three exists");

        assert_eq!(queue.next_index(RepeatMode::Off), None);
        assert_eq!(queue.next_index(RepeatMode::All), Some(0));
    }

    #[test]
    fn repeat_does_not_change_what_follows_a_middle_entry() {
        let queue = Queue::new(ids(3), 1).expect("index 1 of three exists");

        assert_eq!(queue.next_index(RepeatMode::Off), Some(2));
        assert_eq!(queue.next_index(RepeatMode::All), Some(2));
    }

    /// Repeat on a queue of one means that one track again, not silence.
    #[test]
    fn repeating_a_single_track_queue_returns_it() {
        let queue = Queue::single("42".to_string());

        assert_eq!(queue.next_index(RepeatMode::Off), None);
        assert_eq!(queue.next_index(RepeatMode::All), Some(0));
    }

    /// At the first entry there is no previous index. The caller restarts the
    /// current track rather than treating this as a refusal.
    #[test]
    fn the_first_entry_has_no_previous() {
        let queue = Queue::new(ids(3), 0).expect("index 0 of three exists");

        assert_eq!(queue.previous_index(), None);
    }

    /// Backwards never wraps, whatever repeat says.
    #[test]
    fn stepping_back_off_the_start_does_not_wrap_under_repeat() {
        let queue = Queue::new(ids(3), 0).expect("index 0 of three exists");

        assert_eq!(queue.previous_index(), None);
        // Nothing about repeat is reachable from `previous_index`, which is the
        // point: the asymmetry is deliberate and this test is what states it.
        assert_eq!(queue.next_index(RepeatMode::All), Some(1));
    }

    /// Nothing to shuffle is no queue at all, the same answer `Queue::new`
    /// gives for a start past the end. The caller is a list whose ids may still
    /// be loading, and starting nothing is correct.
    #[test]
    fn shuffling_nothing_is_no_queue_at_all() {
        let mut rng = StdRng::seed_from_u64(1);

        assert!(Queue::shuffled(Rc::from([]), &mut rng).is_none());
    }

    /// One id has exactly one permutation, and the queue is positioned on it.
    #[test]
    fn shuffling_one_id_queues_that_one_id() {
        let mut rng = StdRng::seed_from_u64(2);
        let queue = Queue::shuffled(ids(1), &mut rng).expect("one id is a queue of one");

        assert_eq!(queue.current_id(), Some("0"));
        assert_eq!(queue.len(), 1);
        assert!(queue.upcoming().is_empty());
    }

    /// The seed decides the order, which is the whole reason randomness is an
    /// argument: the same seed twice is the same queue twice.
    #[test]
    fn the_same_seed_shuffles_the_same_way_twice() {
        let first = Queue::shuffled(ids(32), &mut StdRng::seed_from_u64(7))
            .expect("thirty-two ids are a queue");
        let second = Queue::shuffled(ids(32), &mut StdRng::seed_from_u64(7))
            .expect("thirty-two ids are a queue");

        assert_eq!(first, second);
    }

    /// A permutation, not a sample: the same ids, the same count, nothing
    /// dropped, duplicated or invented -- and, for this seed, not the order it
    /// was handed. Asserted as properties rather than against a literal order,
    /// because `StdRng`'s stream is not promised to be stable across `rand`
    /// major versions and a literal would pin the wrong thing.
    #[test]
    fn a_shuffle_is_a_permutation_of_what_it_was_given() {
        let original = ids(32);
        let mut rng = StdRng::seed_from_u64(11);
        let queue =
            Queue::shuffled(Rc::clone(&original), &mut rng).expect("thirty-two ids are a queue");

        assert_eq!(queue.len(), original.len());
        assert_eq!(queue.index(), 0);

        let mut sorted = queue.ids.to_vec();
        sorted.sort();
        let mut expected = original.to_vec();
        expected.sort();
        assert_eq!(sorted, expected, "the shuffle lost or invented an id");

        assert_ne!(
            queue.ids.to_vec(),
            original.to_vec(),
            "a seeded shuffle of thirty-two ids returned the original order"
        );
    }

    /// The shuffled order *is* the queue, so what follows the current entry is
    /// the rest of that order and nothing has to look a permutation up.
    #[test]
    fn what_follows_a_shuffle_is_the_rest_of_the_shuffled_order() {
        let mut rng = StdRng::seed_from_u64(13);
        let queue = Queue::shuffled(ids(5), &mut rng).expect("five ids are a queue");

        assert_eq!(queue.upcoming(), &queue.ids[1..]);
        assert_eq!(queue.next_index(RepeatMode::Off), Some(1));
    }

    #[test]
    fn moving_to_an_index_reports_the_track_there() {
        let mut queue = Queue::new(ids(3), 0).expect("index 0 of three exists");

        assert_eq!(queue.go_to(2), Some("2"));
        assert_eq!(queue.index(), 2);
        assert_eq!(queue.go_to(9), None);
        assert_eq!(queue.index(), 2, "a refused move left the index alone");
    }
}
