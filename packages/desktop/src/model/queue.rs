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
    /// The invariant: `original.positions[i]` is where `ids[i]` sits in
    /// `original.ids`, for every `i`, at every moment — not only at the instant
    /// of the shuffle. So [`Queue::restore_order`] puts the queue back at
    /// `positions[index]`, wherever the index has wandered to in between: an
    /// advance, a wrap under [`RepeatMode::All`], a step back, a click in the
    /// panel, an insertion. The map is positional, so a list holding the same
    /// id twice restores to *its* occurrence rather than to the first match an
    /// id search would find.
    original: Option<AdoptedOrder>,
}

/// The order a queue was adopted in, plus where each live entry came from.
///
/// Kept as one value rather than two fields on [`Queue`] because the two are
/// one fact: a list and a bijection onto its positions. `positions` always has
/// the length of the live `ids` and holds each index of `ids` exactly once, and
/// every method that changes one changes the other in the same statement.
#[derive(Debug, Clone, PartialEq, Eq)]
struct AdoptedOrder {
    /// The ids in the order the queue was adopted in.
    ids: Rc<[String]>,
    /// `positions[i]` is the index in [`AdoptedOrder::ids`] of the entry that
    /// the live queue holds at `i` — the permutation map, live order to
    /// adopted order.
    positions: Vec<usize>,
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

        // Into the remembered order too, immediately after the entry that is
        // playing *there* — `positions[index] + 1`, which is not `index + 1`
        // once the queue has been shuffled and walked. Dropping the memory
        // instead would make the shuffle control silently stop working after
        // an unrelated menu action. `positions` and `ids` share a length with
        // the live queue, so `self.index` is always in range here, but this
        // reaches with `.get()` rather than indexing so a future desync stays
        // a clamp, not a panic — the same non-panicking policy `restore_order`
        // uses.
        if let Some(order) = &mut self.original {
            let into = order
                .positions
                .get(self.index)
                .copied()
                .unwrap_or_else(|| order.ids.len().saturating_sub(1))
                + 1;

            let mut ids = order.ids.to_vec();
            ids.insert(into, id);
            order.ids = Rc::from(ids);

            // Everything that sat at or after the hole moved up one, and the
            // new live entry at `at` is the entry now at `into`.
            for position in &mut order.positions {
                if *position >= into {
                    *position += 1;
                }
            }
            order.positions.insert(at, into);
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

        // Spliced into the remembered order too, in the same order, after the
        // entry that is playing there — see [`Queue::insert_next`].
        if let Some(order) = &mut self.original {
            let into = order
                .positions
                .get(self.index)
                .copied()
                .unwrap_or_else(|| order.ids.len().saturating_sub(1))
                + 1;
            let count = inserted.len();

            let mut ids = order.ids.to_vec();
            ids.splice(into..into, inserted);
            order.ids = Rc::from(ids);

            for position in &mut order.positions {
                if *position >= into {
                    *position += count;
                }
            }
            order.positions.splice(at..at, into..into + count);
        }

        true
    }

    /// Add ids at the very end of the queue.
    ///
    /// Refused with `false` for an empty queue (nothing is playing to continue
    /// from) and for an empty input. Under shuffle the ids go at the end of the
    /// remembered order too, so restoring keeps them last.
    pub fn append(&mut self, ids: impl IntoIterator<Item = String>) -> bool {
        let appended: Vec<String> = ids.into_iter().collect();
        if self.is_empty() || appended.is_empty() {
            return false;
        }

        let at = self.ids.len();
        let count = appended.len();
        let mut queue = self.ids.to_vec();
        queue.extend(appended.iter().cloned());
        self.ids = Rc::from(queue);

        if let Some(order) = &mut self.original {
            let into = order.ids.len();
            let mut ids = order.ids.to_vec();
            ids.extend(appended);
            order.ids = Rc::from(ids);
            order.positions.extend(into..into + count);
        }

        debug_assert_eq!(self.ids.len(), at + count);
        true
    }

    /// Put the entries *after* the current one in a random order, remembering
    /// the order they were in.
    ///
    /// The prefix `[0..=index]` is left exactly as it was, so the current entry
    /// keeps playing at the same index and the back arrow still walks the
    /// history the user actually heard. Shuffle changes what is *coming*.
    ///
    /// The permutation map moves with the ids: the same positions are permuted
    /// in `original.positions`, so the invariant "`positions[i]` is where
    /// `ids[i]` sits in the adopted order" survives this call.
    ///
    /// The adopted order is recorded only when there is none, so it is always
    /// "the order this queue was adopted in" however many times the mode is
    /// turned on. A second shuffle **composes**: it permutes what is coming
    /// again and updates the map, rather than forgetting the order to go back
    /// to. Nothing in the binary calls this with `original` already `Some` —
    /// [`Queue::restore_order`] `take()`s it on the way out and adopting a new
    /// queue builds one with no memory of its own — so this branch is kept
    /// not because a production path exercises it, but so the operation stays
    /// closed: applying it twice in a row is still well-defined and still
    /// undoes cleanly, whatever calls it that way in the future.
    ///
    /// An empty queue records nothing: there is no entry for a map to be about,
    /// and reporting [`Queue::is_shuffled`] for a queue that holds nothing
    /// would make [`Queue::restore_order`] claim work it did not do. A queue at
    /// its last entry has nothing to permute but is still recorded, because a
    /// wrap under [`RepeatMode::All`] moves the index back into a queue that
    /// must then restore.
    ///
    /// The randomness arrives as a seed rather than being read from the clock
    /// here, so this stays a pure function a test can pin.
    pub fn shuffle_upcoming(&mut self, seed: u64) {
        if self.ids.is_empty() {
            return;
        }

        if self.original.is_none() {
            self.original = Some(AdoptedOrder {
                ids: Rc::clone(&self.ids),
                positions: (0..self.ids.len()).collect(),
            });
        }

        let after = self.index.saturating_add(1).min(self.ids.len());
        let count = self.ids.len() - after;
        if count < 2 {
            return;
        }

        let Some(order) = self.original.as_mut() else {
            return;
        };

        // Permute *offsets* rather than the ids, so the same permutation can be
        // applied to the ids and to the map in one pass. Applying `shuffled`
        // twice, once to each, would give two different orders and break the
        // invariant silently.
        let permutation = crate::model::shuffled(&(0..count).collect::<Vec<usize>>(), seed);

        let mut ids = self.ids[..after].to_vec();
        let mut positions = order.positions[..after].to_vec();
        for offset in permutation {
            ids.push(self.ids[after + offset].clone());
            positions.push(order.positions[after + offset]);
        }

        self.ids = Rc::from(ids);
        order.positions = positions;
    }

    /// Put the remembered order back, reporting whether there was one.
    ///
    /// The index moves to `positions[index]` — where the entry that is playing
    /// sits in the adopted order. That is the whole point of the map: the index
    /// may have walked anywhere since the shuffle (forward, a wrap under
    /// [`RepeatMode::All`], back, a click in the panel), and the entry that is
    /// playing must still be the current entry afterwards. Being positional, it
    /// is exact for a list holding the same id twice, where a search for the
    /// current id would jump to the first occurrence.
    pub fn restore_order(&mut self) -> bool {
        let Some(order) = self.original.take() else {
            return false;
        };

        // `positions` has the length of `ids` and the index is in range
        // whenever the queue is non-empty, so the fallback is unreachable; it
        // is a clamp rather than a panic because a panic here would take the
        // whole player down over a reordering. The fallback lands on the last
        // entry of the *restored* order rather than echoing `self.index` back
        // unchanged, so it stays in bounds of `order.ids` even if `self.index`
        // is not — the same policy [`Queue::insert_next`] and
        // [`Queue::insert_next_all`] use when they reach into this map.
        let restored_index = order.ids.len().saturating_sub(1);
        self.index = order
            .positions
            .get(self.index)
            .copied()
            .unwrap_or(restored_index);
        self.ids = order.ids;
        true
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

    /// Appending keeps the current entry and puts the new ids last, in order.
    #[test]
    fn appended_ids_go_last_and_survive_a_restore() {
        let mut queue = Queue::new(Rc::from(["a".into(), "b".into(), "c".into()]), 0).unwrap();
        queue.shuffle_upcoming(7);
        assert!(queue.append(["d".to_string(), "e".to_string()]));
        assert_eq!(queue.current_id(), Some("a"));
        assert_eq!(queue.len(), 5);
        assert!(queue.restore_order());
        assert_eq!(queue.upcoming(), ["b", "c", "d", "e"]);
    }

    #[test]
    fn an_empty_queue_refuses_to_append() {
        assert!(!Queue::default().append(["a".to_string()]));
    }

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

    /// An empty queue holds nothing for a map to be about, so it records
    /// nothing and reports no order to go back to. The last entry has nothing
    /// to permute but is still recorded: a wrap under `RepeatMode::All` moves
    /// the index back into a queue that must then restore.
    #[test]
    fn shuffling_an_empty_queue_remembers_nothing_and_the_last_entry_still_restores() {
        let mut empty = Queue::default();
        empty.shuffle_upcoming(2);
        assert!(empty.is_empty());
        assert!(!empty.is_shuffled());
        assert!(!empty.restore_order());
        assert!(empty.is_empty());

        let mut last = Queue::new(ids(3), 2).expect("index 2 of three exists");
        last.shuffle_upcoming(2);
        assert_eq!(last.ids.to_vec(), ids(3).to_vec());
        assert!(last.is_shuffled());
        assert!(last.restore_order());
        assert_eq!(last.ids.to_vec(), ids(3).to_vec());
        assert_eq!(last.index(), 2);
    }

    /// The reason the restore is positional rather than an id search: a list
    /// may hold the same id twice, and restoring by id would silently jump the
    /// queue back to the first occurrence.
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

    /// The claim the permutation map exists for: the index moves after the
    /// shuffle, and the restore still lands on the entry that is playing.
    #[test]
    fn restoring_after_advancing_lands_on_the_track_that_is_playing() {
        let input = ids(16);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of sixteen exists");

        queue.shuffle_upcoming(0xBEEF);
        for step in 1..=3 {
            assert!(queue.go_to(step).is_some(), "the advance ran off the queue");
        }
        let playing = queue.current_id().map(str::to_string).expect("an entry");

        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(
            queue.index(),
            input
                .iter()
                .position(|id| *id == playing)
                .expect("in the list"),
            "the restore landed somewhere other than the playing entry"
        );
        assert_eq!(queue.upcoming(), &input[queue.index() + 1..]);
    }

    /// The same claim after the wrap `RepeatMode::All` performs: the index goes
    /// back to 0 and then forward again through the shuffled order.
    #[test]
    fn restoring_after_a_repeat_wrap_lands_on_the_track_that_is_playing() {
        let input = ids(8);
        let mut queue = Queue::new(Rc::clone(&input), 2).expect("index 2 of eight exists");

        queue.shuffle_upcoming(0xC0FFEE);
        queue.go_to(7);
        assert_eq!(
            queue.next_index(RepeatMode::All),
            Some(0),
            "no wrap to take"
        );
        queue.go_to(0);
        queue.go_to(4);
        let playing = queue.current_id().map(str::to_string).expect("an entry");

        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(queue.upcoming(), &input[queue.index() + 1..]);
    }

    /// Backwards moves the index too, and the back arrow is the one direction
    /// the shared-prefix reading got right by accident.
    #[test]
    fn restoring_after_stepping_back_lands_on_the_track_that_is_playing() {
        let input = ids(12);
        let mut queue = Queue::new(Rc::clone(&input), 1).expect("index 1 of twelve exists");

        queue.shuffle_upcoming(5);
        queue.go_to(6);
        let back = queue.previous_index().expect("something behind the sixth");
        queue.go_to(back);
        let playing = queue.current_id().map(str::to_string).expect("an entry");

        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(queue.upcoming(), &input[queue.index() + 1..]);
    }

    /// Positional, not by id: the queue lands on the occurrence it was on, even
    /// when an identical id sits earlier in the adopted order.
    #[test]
    fn restoring_after_advancing_onto_a_duplicate_keeps_that_occurrence() {
        let input: Rc<[String]> = Rc::from([
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
            "a".to_string(),
            "d".to_string(),
            "e".to_string(),
        ]);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("a queue of six");

        queue.shuffle_upcoming(17);
        // Walk to whichever position now holds the *second* `a` — the entry the
        // adopted order keeps at index 3.
        let landing = (1..queue.len())
            .find(|position| queue.ids[*position] == "a")
            .expect("the duplicate is still queued");
        queue.go_to(landing);
        assert_eq!(queue.current_id(), Some("a"));

        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.index(), 3, "the restore jumped to the first `a`");
        assert_eq!(queue.upcoming(), ["d", "e"]);
    }

    /// Shuffle, walk, restore, shuffle again: the second press is a working
    /// control, not a no-op, and it can be undone in its turn.
    #[test]
    fn a_shuffle_after_a_restore_works_again() {
        let input = ids(16);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of sixteen exists");

        queue.shuffle_upcoming(0xAB);
        queue.go_to(4);
        assert!(queue.restore_order());

        let restored = queue.index();
        assert!(
            restored <= 13,
            "need at least two upcoming entries for the second shuffle to have \
             anything to permute, and `go_to(restored + 2)` below to land in range"
        );
        queue.shuffle_upcoming(0xCD);

        assert!(queue.is_shuffled());
        assert_ne!(
            queue.upcoming(),
            &input[restored + 1..],
            "the second shuffle left the order alone"
        );

        assert!(
            queue.go_to(restored + 2).is_some(),
            "restored + 2 should still be a valid index"
        );
        let playing = queue.current_id().map(str::to_string).expect("an entry");
        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.current_id(), Some(playing.as_str()));
    }

    /// A shuffle on top of a shuffled queue composes: what is coming is
    /// permuted again, and the order to go back to is still the adopted one.
    #[test]
    fn a_second_shuffle_after_advancing_still_restores_the_adopted_order() {
        let input = ids(16);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of sixteen exists");

        queue.shuffle_upcoming(2);
        queue.go_to(5);
        queue.shuffle_upcoming(9);
        queue.go_to(9);
        let playing = queue.current_id().map(str::to_string).expect("an entry");

        assert!(queue.restore_order());

        assert_eq!(queue.ids.to_vec(), input.to_vec());
        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(queue.upcoming(), &input[queue.index() + 1..]);
    }

    /// «Слушать далее» after the queue has moved: the inserted track lands next
    /// in the live order *and* next in the adopted one, so the restore keeps it
    /// there rather than dropping it somewhere the user never asked for.
    #[test]
    fn a_track_queued_next_after_advancing_survives_the_restore() {
        let input = ids(16);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of sixteen exists");

        queue.shuffle_upcoming(31);
        queue.go_to(6);
        let playing = queue.current_id().map(str::to_string).expect("an entry");
        assert!(queue.insert_next("x".to_string()));
        assert_eq!(queue.upcoming().first().map(String::as_str), Some("x"));

        assert!(queue.restore_order());

        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(queue.upcoming().first().map(String::as_str), Some("x"));
        assert_eq!(queue.len(), input.len() + 1);

        let mut sorted = queue.ids.to_vec();
        sorted.sort();
        let mut expected = input.to_vec();
        expected.push("x".to_string());
        expected.sort();
        assert_eq!(sorted, expected, "the round trip lost or invented an id");
    }

    /// The list form of the same claim, and the one that would come back
    /// reversed if the splice tracked no offset.
    #[test]
    fn a_list_queued_next_after_advancing_survives_the_restore() {
        let input = ids(16);
        let mut queue = Queue::new(Rc::clone(&input), 0).expect("index 0 of sixteen exists");

        queue.shuffle_upcoming(41);
        queue.go_to(3);
        let playing = queue.current_id().map(str::to_string).expect("an entry");
        assert!(queue.insert_next_all(["x".to_string(), "y".to_string()]));

        assert!(queue.restore_order());

        assert_eq!(queue.current_id(), Some(playing.as_str()));
        assert_eq!(queue.upcoming()[..2], ["x".to_string(), "y".to_string()]);
        assert_eq!(queue.len(), input.len() + 2);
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
