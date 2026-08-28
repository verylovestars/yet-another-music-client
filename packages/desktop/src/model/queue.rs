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

    #[test]
    fn moving_to_an_index_reports_the_track_there() {
        let mut queue = Queue::new(ids(3), 0).expect("index 0 of three exists");

        assert_eq!(queue.go_to(2), Some("2"));
        assert_eq!(queue.index(), 2);
        assert_eq!(queue.go_to(9), None);
        assert_eq!(queue.index(), 2, "a refused move left the index alone");
    }
}
