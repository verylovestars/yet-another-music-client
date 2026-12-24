//! The running "Моя волна": which batch each track came from, and when to ask
//! the rotor for more.

use std::collections::{HashMap, HashSet};

use ya_music::WaveBatch;

/// Ask for the next batch when this few tracks are left after the current one.
///
/// Two, not zero: the request takes a round trip and a crossfade starts the
/// next track before the current one ends, so waiting for the last track would
/// let the queue run dry.
pub const WAVE_REFILL_AT: usize = 2;

/// One wave, from the press of the button until the listener plays something
/// else.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WaveSession {
    /// Track id → the batch the rotor sent it in. Feedback names the batch.
    batches: HashMap<String, String>,
    /// The last id handed to the queue. The next batch continues after it.
    last_id: Option<String>,
}

impl WaveSession {
    /// A session holding `batch`, and the ids to queue from it in order.
    pub fn start(batch: &WaveBatch) -> (Self, Vec<String>) {
        let mut session = Self::default();
        let ids = session.extend(batch);
        (session, ids)
    }

    /// Take a further batch. Returns the ids that are new to this wave, in
    /// order: the rotor sometimes repeats a track it already sent, and queuing
    /// it twice would play it twice.
    pub fn extend(&mut self, batch: &WaveBatch) -> Vec<String> {
        let mut seen = HashSet::new();
        let ids: Vec<String> = batch
            .tracks
            .iter()
            .map(|track| track.id.clone())
            .filter(|id| !self.batches.contains_key(id) && seen.insert(id.clone()))
            .collect();

        for id in &ids {
            self.batches.insert(id.clone(), batch.batch_id.clone());
        }
        if let Some(last) = ids.last() {
            self.last_id = Some(last.clone());
        }

        ids
    }

    /// The batch `track_id` came in, or `None` when it is not part of this wave.
    pub fn batch_of(&self, track_id: &str) -> Option<&str> {
        self.batches.get(track_id).map(String::as_str)
    }

    pub fn last_id(&self) -> Option<&str> {
        self.last_id.as_deref()
    }

    /// Whether `upcoming` tracks left is few enough to ask for more.
    pub fn needs_refill(upcoming: usize) -> bool {
        upcoming <= WAVE_REFILL_AT
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ya_music::Track;

    fn batch(id: &str, tracks: &[&str]) -> WaveBatch {
        WaveBatch {
            batch_id: id.into(),
            tracks: tracks
                .iter()
                .map(|t| Track {
                    id: (*t).into(),
                    title: String::new(),
                    artists: String::new(),
                    cover_uri: None,
                    duration: None,
                    album_id: None,
                    genre_id: None,
                    artist_refs: Vec::new(),
                    album_title: None,
                })
                .collect(),
        }
    }

    #[test]
    fn each_track_remembers_its_batch() {
        let (mut session, ids) = WaveSession::start(&batch("b1", &["1", "2"]));
        assert_eq!(ids, ["1", "2"]);
        let more = session.extend(&batch("b2", &["3"]));
        assert_eq!(more, ["3"]);
        assert_eq!(session.batch_of("1"), Some("b1"));
        assert_eq!(session.batch_of("3"), Some("b2"));
        assert_eq!(session.batch_of("9"), None);
        assert_eq!(session.last_id(), Some("3"));
    }

    #[test]
    fn a_repeated_track_is_not_queued_twice() {
        let (mut session, _) = WaveSession::start(&batch("b1", &["1", "2"]));
        assert_eq!(session.extend(&batch("b2", &["2", "3", "3"])), ["3"]);
        assert_eq!(session.batch_of("2"), Some("b1"));
    }

    #[test]
    fn an_empty_refill_keeps_the_last_id() {
        let (mut session, _) = WaveSession::start(&batch("b1", &["1"]));
        assert!(session.extend(&batch("b2", &[])).is_empty());
        assert_eq!(session.last_id(), Some("1"));
    }

    #[test]
    fn refill_starts_while_tracks_are_still_left() {
        assert!(WaveSession::needs_refill(2));
        assert!(!WaveSession::needs_refill(3));
    }
}
