use std::rc::Rc;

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
    /// The order `ids` was in when the queue was adopted, kept while the
    /// upcoming entries are shuffled and `None` otherwise.
    ///
    /// The invariant: `ids` and `original` are permutations of one another that
    /// share the prefix `[0..=index]`, so the index means the same position in
    /// both and the round trip needs no search. That is what keeps a list
    /// holding the same id twice from jumping backwards to the first
    /// occurrence when the order is put back.
    original: Option<Rc<[String]>>,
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

        Some(Self {
            ids,
            index: start,
            original: None,
        })
    }

    /// A queue of one, for a surface that hands over a single track.
    pub fn single(id: String) -> Self {
        Self {
            ids: Rc::from([id]),
            index: 0,
            original: None,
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
        ids.insert(at, id.clone());
        self.ids = Rc::from(ids);

        // The same id at the same position in the remembered order: the two
        // share the prefix `[0..=index]`, so `index + 1` means the same place
        // in both. Dropping the memory instead would make the shuffle control
        // silently stop working after an unrelated menu action.
        if let Some(original) = &self.original {
            let mut ids = original.to_vec();
            ids.insert(at, id);
            self.original = Some(Rc::from(ids));
        }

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
        queue.splice(at..at, inserted.iter().cloned());
        self.ids = Rc::from(queue);

        // Spliced into the remembered order too, at the same place and in the
        // same order — see [`Queue::insert_next`].
        if let Some(original) = &self.original {
            let mut ids = original.to_vec();
            ids.splice(at..at, inserted);
            self.original = Some(Rc::from(ids));
        }

        true
    }

    /// Put the entries *after* the current one in a random order, remembering
    /// the order they were in.
    ///
    /// The prefix `[0..=index]` is left exactly as it was, so the current entry
    /// keeps playing at the same index and the back arrow still walks the
    /// history the user actually heard. Shuffle changes what is *coming*.
    ///
    /// The memory is recorded only when there is none: two shuffles in a row do
    /// not stack, so `original` is always "the order this queue was adopted
    /// in" and [`Queue::restore_order`] always undoes the whole of it.
    ///
    /// An empty queue, or one at its last entry, has nothing to permute — but
    /// the memory is still taken, so the queue reports [`Queue::is_shuffled`]
    /// and a later restore is well defined.
    ///
    /// The randomness arrives as a seed rather than being read from the clock
    /// here, so this stays a pure function a test can pin.
    pub fn shuffle_upcoming(&mut self, seed: u64) {
        if self.original.is_none() {
            self.original = Some(Rc::clone(&self.ids));
        }

        let after = self.index.saturating_add(1).min(self.ids.len());
        let upcoming = self.ids.get(after..).unwrap_or_default();
        if upcoming.len() < 2 {
            return;
        }

        let mut ids = self.ids[..after].to_vec();
        ids.extend(crate::model::shuffled(upcoming, seed));
        self.ids = Rc::from(ids);
    }

    /// Put the remembered order back, reporting whether there was one.
    ///
    /// The index is left alone: both orders share the prefix `[0..=index]`, so
    /// the entry that is playing is still the entry at that index.
    pub fn restore_order(&mut self) -> bool {
        match self.original.take() {
            Some(ids) => {
                self.ids = ids;
                true
            }
            None => false,
        }
    }

    /// Whether this queue is holding an order to go back to.
    ///
    /// Read by the tests, and by nothing the binary draws: the player's own
    /// `shuffle` flag is what the bar tints from, and this is the queue's side
    /// of the same fact — which is exactly what the round-trip tests assert.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_shuffled(&self) -> bool {
        self.original.is_some()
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
    use super::*;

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

    /// The prefix is the claim: what is playing and what has been played are
    /// exactly where they were. Shuffle changes what is *coming*.
    #[test]
    fn shuffling_leaves_the_current_track_and_its_history_alone() {
        let mut queue = Queue::new(ids(32), 5).expect("index 5 of thirty-two exists");
        let before: Vec<String> = queue.ids[..=5].to_vec();

        queue.shuffle_upcoming(0xF00D);

        assert_eq!(queue.index(), 5);
        assert_eq!(queue.current_id(), Some("5"));
        assert_eq!(queue.ids[..=5].to_vec(), before);
        assert!(queue.is_shuffled());
    }

    /// A shuffle reorders, it does not edit: nothing dropped, nothing invented.
    #[test]
    fn a_shuffled_queue_holds_the_same_ids() {
        let input = ids(32);
        let mut queue = Queue::new(Rc::clone(&input), 3).expect("index 3 of thirty-two exists");

        queue.shuffle_upcoming(99);

        assert_eq!(queue.len(), input.len());
        let mut got = queue.ids.to_vec();
        got.sort();
        let mut expected = input.to_vec();
        expected.sort();
        assert_eq!(got, expected);
    }

    #[test]
    fn the_same_seed_shuffles_the_same_way_twice() {
        let mut one = Queue::new(ids(32), 2).expect("index 2 of thirty-two exists");
        let mut two = Queue::new(ids(32), 2).expect("index 2 of thirty-two exists");

        one.shuffle_upcoming(4_242);
        two.shuffle_upcoming(4_242);

        assert_eq!(one.ids.to_vec(), two.ids.to_vec());
    }

    /// Not the identity. Pinned on a literal seed rather than the clock, so the
    /// assertion is a fact rather than a probability.
    #[test]
    fn some_seed_reorders_a_long_queue() {
        let input = ids(32);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of thirty-two exists");

        queue.shuffle_upcoming(7);

        assert_ne!(
            queue.upcoming(),
            &input[1..],
            "the queue came back in the order it went in"
        );
    }

    #[test]
    fn restoring_puts_the_adopted_order_back_without_moving_the_index() {
        let input = ids(32);
        let mut queue = Queue::new(Rc::clone(&input), 4).expect("index 4 of thirty-two exists");

        queue.shuffle_upcoming(11);
        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.index(), 4);
        assert_eq!(queue.current_id(), Some("4"));
        assert!(!queue.is_shuffled());
    }

    #[test]
    fn restoring_an_unshuffled_queue_reports_nothing_to_do() {
        let mut queue = Queue::new(ids(4), 1).expect("index 1 of four exists");

        assert!(!queue.restore_order());
        assert_eq!(queue.ids.to_vec(), ids(4).to_vec());
        assert_eq!(queue.index(), 1);
    }

    /// The memory is "the order this queue was adopted in", not "the order it
    /// was in before the last shuffle".
    #[test]
    fn a_second_shuffle_does_not_forget_the_adopted_order() {
        let input = ids(32);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of thirty-two exists");

        queue.shuffle_upcoming(3);
        queue.shuffle_upcoming(5);
        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
    }

    /// «Слушать далее» followed by shuffle-off keeps the inserted track queued
    /// next, rather than losing it with the order it was inserted into.
    #[test]
    fn a_track_queued_next_while_shuffled_survives_the_restore() {
        let mut queue = Queue::new(ids(8), 1).expect("index 1 of eight exists");

        queue.shuffle_upcoming(21);
        assert!(queue.insert_next("x".to_string()));
        assert_eq!(queue.upcoming().first().map(String::as_str), Some("x"));

        assert!(queue.restore_order());

        assert_eq!(queue.current_id(), Some("1"));
        assert_eq!(queue.upcoming().first().map(String::as_str), Some("x"));
        assert_eq!(queue.upcoming(), ["x", "2", "3", "4", "5", "6", "7"]);
    }

    /// Nothing to permute is not nothing to remember: the queue is still
    /// shuffled, so turning the mode off is well defined.
    #[test]
    fn shuffling_an_empty_queue_or_the_last_entry_changes_nothing_and_still_restores() {
        let mut empty = Queue::default();
        empty.shuffle_upcoming(2);
        assert!(empty.is_empty());
        assert!(empty.is_shuffled());
        assert!(empty.restore_order());
        assert!(empty.is_empty());

        let mut last = Queue::new(ids(3), 2).expect("index 2 of three exists");
        last.shuffle_upcoming(2);
        assert_eq!(last.ids.to_vec(), ids(3).to_vec());
        assert!(last.is_shuffled());
        assert!(last.restore_order());
        assert_eq!(last.ids.to_vec(), ids(3).to_vec());
        assert_eq!(last.index(), 2);
    }

    /// The reason the prefix is kept rather than the current id searched for:
    /// a list may hold the same id twice, and restoring by id would silently
    /// jump the queue back to the first occurrence.
    #[test]
    fn duplicate_ids_restore_to_the_same_position() {
        let input: Rc<[String]> = Rc::from([
            "a".to_string(),
            "b".to_string(),
            "a".to_string(),
            "c".to_string(),
            "d".to_string(),
            "e".to_string(),
        ]);
        let mut queue = Queue::new(Rc::clone(&input), 2).expect("the second `a` exists");

        queue.shuffle_upcoming(13);
        assert_eq!(queue.index(), 2);
        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.index(), 2, "the restore moved to the first `a`");
        assert_eq!(queue.upcoming(), ["c", "d", "e"]);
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
