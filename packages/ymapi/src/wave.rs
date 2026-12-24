//! "Моя волна" batches and the feedback the rotor learns from.

use std::time::Duration;

use chrono::{DateTime, SecondsFormat, Utc};
use serde_json::{Value, json};

use crate::TrackSummary;

/// One batch of wave tracks, and the id the rotor gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct WaveBatch {
    pub batch_id: String,
    pub tracks: Vec<TrackSummary>,
}

/// Something the listener did in the wave.
#[derive(Debug, Clone, PartialEq)]
pub enum WaveFeedback {
    /// The wave was started.
    RadioStarted,
    /// A wave track began to play.
    TrackStarted { track_id: String, batch_id: String },
    /// A wave track played to its end.
    TrackFinished {
        track_id: String,
        batch_id: String,
        played: Duration,
    },
    /// The listener left a wave track before its end.
    Skip {
        track_id: String,
        batch_id: String,
        played: Duration,
    },
}

/// The `from` value sent with `radioStarted`.
const FROM: &str = "desktop-home-rotor-wave";

impl WaveFeedback {
    pub(crate) fn batch_id(&self) -> Option<&str> {
        match self {
            Self::RadioStarted => None,
            Self::TrackStarted { batch_id, .. }
            | Self::TrackFinished { batch_id, .. }
            | Self::Skip { batch_id, .. } => Some(batch_id),
        }
    }

    /// The JSON body, stamped with `now`. Pure, so it is testable.
    pub fn body(&self, now: DateTime<Utc>) -> Value {
        let timestamp = now.to_rfc3339_opts(SecondsFormat::Millis, true);
        match self {
            Self::RadioStarted => json!({
                "type": "radioStarted",
                "timestamp": timestamp,
                "from": FROM,
            }),
            Self::TrackStarted { track_id, .. } => json!({
                "type": "trackStarted",
                "timestamp": timestamp,
                "trackId": track_id,
            }),
            Self::TrackFinished {
                track_id, played, ..
            } => json!({
                "type": "trackFinished",
                "timestamp": timestamp,
                "trackId": track_id,
                "totalPlayedSeconds": played.as_secs_f64(),
            }),
            Self::Skip {
                track_id, played, ..
            } => json!({
                "type": "skip",
                "timestamp": timestamp,
                "trackId": track_id,
                "totalPlayedSeconds": played.as_secs_f64(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skip_carries_the_track_and_the_seconds_played() {
        let now = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        let body = WaveFeedback::Skip {
            track_id: "42".into(),
            batch_id: "b".into(),
            played: Duration::from_millis(12_500),
        }
        .body(now);

        assert_eq!(body["type"], "skip");
        assert_eq!(body["trackId"], "42");
        assert_eq!(body["totalPlayedSeconds"], 12.5);
        assert_eq!(body["timestamp"], "2026-01-01T00:00:00.000Z");
    }

    #[test]
    fn radio_started_has_no_batch() {
        assert_eq!(WaveFeedback::RadioStarted.batch_id(), None);
    }
}
