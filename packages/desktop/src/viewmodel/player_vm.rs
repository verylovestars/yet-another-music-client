use std::time::Duration;

use gpui::{Context, Task};
use ymapi::{PlaybackLimit, TrackSummary, YMApi};

use crate::model::{PlayState, RepeatMode};
use crate::viewmodel::SessionVm;

/// The volume a fresh launch starts at, reproducing the design board's 64 % fill.
const DEFAULT_VOLUME: f32 = 0.64;

/// Transport state for the player bar.
///
/// Position, volume, repeat and the queue are all real observable state, mutated
/// only through the commands below. What none of it does is produce sound: there
/// is no decoder, no output device and no stream fetch in this workspace, and in
/// particular **nothing advances `position` on a clock**. A progress bar that
/// crept forward with no audio behind it would be a lie told sixty times a
/// second, so the only writer of `position` is `seek_to`.
#[derive(Debug)]
pub struct PlayerVm {
    play_state: PlayState,
    /// The track the transport is holding, straight from the API model.
    track: Option<TrackSummary>,
    /// What this session may do with that track, read from response fields.
    /// Bounds seeking; `None` until a response has said.
    limit: Option<PlaybackLimit>,
    position: Duration,
    volume: f32,
    repeat: RepeatMode,
    /// The tracks queued after the current one. Real state with a real command;
    /// nothing calls that command yet, because the surfaces that would select a
    /// queue are sibling changes.
    queue: Vec<TrackSummary>,
    queue_visible: bool,
    /// Held so the metadata fetch is not cancelled by being dropped.
    task: Option<Task<()>>,
}

impl Default for PlayerVm {
    fn default() -> Self {
        Self {
            play_state: PlayState::default(),
            track: None,
            limit: None,
            position: Duration::ZERO,
            volume: DEFAULT_VOLUME,
            repeat: RepeatMode::default(),
            queue: Vec::new(),
            queue_visible: false,
            task: None,
        }
    }
}

impl PlayerVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn play_state(&self) -> PlayState {
        self.play_state
    }

    pub fn track(&self) -> Option<&TrackSummary> {
        self.track.as_ref()
    }

    pub fn position(&self) -> Duration {
        self.position
    }

    /// The whole track's length, which is what the progress track's width and the
    /// total label represent — not the seekable window.
    pub fn duration(&self) -> Option<Duration> {
        self.track.as_ref().and_then(|track| track.duration)
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn queue(&self) -> &[TrackSummary] {
        &self.queue
    }

    pub fn queue_visible(&self) -> bool {
        self.queue_visible
    }

    /// How far along the whole track the position sits, in `0.0..=1.0`.
    pub fn progress(&self) -> f32 {
        match self.duration() {
            Some(total) if !total.is_zero() => {
                (self.position.as_secs_f32() / total.as_secs_f32()).clamp(0., 1.)
            }
            _ => 0.,
        }
    }

    /// The furthest position this session may seek to, or `None` when the track
    /// cannot be played at all.
    fn seekable_to(&self) -> Option<Duration> {
        let total = self.duration().unwrap_or(Duration::ZERO);

        match self.limit {
            Some(PlaybackLimit::Unavailable) => None,
            Some(PlaybackLimit::Preview { duration }) => Some(duration.min(total)),
            // `Full`, and "nothing has said yet": the whole track.
            Some(PlaybackLimit::Full) | None => Some(total),
        }
    }

    // --- Commands ---------------------------------------------------------

    /// Command: flip play/pause.
    ///
    /// Starts nothing. No timer, no stream, no ticker.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.play_state = self.play_state.toggled();
        cx.notify();
    }

    /// Command: take already-resolved metadata and its limit.
    pub fn set_track(
        &mut self,
        track: TrackSummary,
        limit: Option<PlaybackLimit>,
        cx: &mut Context<Self>,
    ) {
        self.track = Some(track);
        self.limit = limit;
        self.position = Duration::ZERO;
        self.play_state = PlayState::Playing;
        cx.notify();
    }

    /// Command: fetch a track's metadata and its playback limit, then hold it.
    ///
    /// One fetch answers both questions this app asks about a track, so the
    /// limit is also pushed to the session, which owns the notice — otherwise
    /// the same endpoint would be called twice for one activation.
    ///
    /// The client carries the session's token when there is one. An anonymous
    /// client is not a harmless default here: a signed-in user's library holds
    /// tracks the service will not describe to a token-less caller, so building
    /// one unconditionally made activating them do nothing at all.
    pub fn load_track(&mut self, track_id: &str, cx: &mut Context<Self>) {
        let track_id = track_id.to_string();
        let token = SessionVm::global(cx).read(cx).account_token();

        self.task = Some(cx.spawn(async move |this, cx| {
            let built = match token {
                Some(token) => YMApi::authenticated(&token),
                None => YMApi::anonymous(),
            };
            let Ok(api) = built else {
                return;
            };

            let Ok(track) = api.track(&track_id).await else {
                return;
            };

            // Unknown is not permission, so a failure here leaves the limit
            // `None` and the whole track seekable only because nothing has said
            // otherwise — the notice still comes from the session.
            let limit = api.playback_limit(&track_id).await.ok();

            this.update(cx, |this, cx| {
                this.set_track(track, limit, cx);

                if let Some(limit) = limit {
                    SessionVm::global(cx)
                        .update(cx, |session, cx| session.record_playback_limit(limit, cx));
                }
            })
            .ok();
        }));
    }

    /// Command: move the position.
    ///
    /// Clamped to what the limit permits. The bar's geometry still represents the
    /// whole track, so a click at 70 % of a four-minute track with a 30-second
    /// preview lands at 0:30 — rescaling the bar instead would make the total
    /// label state something false about the track.
    pub fn seek_to(&mut self, position: Duration, cx: &mut Context<Self>) {
        let Some(furthest) = self.seekable_to() else {
            // Unavailable: nothing to seek within.
            return;
        };

        let clamped = position.min(furthest);
        if self.position == clamped {
            return;
        }

        self.position = clamped;
        cx.notify();
    }

    /// Command: set the volume, clamped to `0.0..=1.0`.
    pub fn set_volume(&mut self, level: f32, cx: &mut Context<Self>) {
        let clamped = level.clamp(0., 1.);
        if (self.volume - clamped).abs() < f32::EPSILON {
            return;
        }

        self.volume = clamped;
        cx.notify();
    }

    /// Command: advance the repeat mode.
    pub fn cycle_repeat(&mut self, cx: &mut Context<Self>) {
        self.repeat = self.repeat.next();
        cx.notify();
    }

    /// Command: show or hide the queue panel.
    pub fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_visible = !self.queue_visible;
        cx.notify();
    }

    /// Command: hide the queue panel. Separate from the toggle so an outside
    /// click or Escape cannot accidentally reopen it.
    pub fn close_queue(&mut self, cx: &mut Context<Self>) {
        if !self.queue_visible {
            return;
        }

        self.queue_visible = false;
        cx.notify();
    }

    /// Command: take an ordered queue of track ids and start one of them.
    ///
    /// A no-op for an empty queue or an out-of-range index rather than a panic:
    /// the caller is a list that may have changed under it.
    pub fn play_queue(&mut self, ids: Vec<String>, start: usize, cx: &mut Context<Self>) {
        let Some(id) = ids.get(start).cloned() else {
            return;
        };

        self.position = Duration::ZERO;
        self.play_state = PlayState::Playing;
        cx.notify();

        // The metadata and the limit for the chosen track, in one fetch. The
        // queue itself is ids only until something needs their metadata.
        self.load_track(&id, cx);
    }

    /// Command: replace the queue.
    ///
    /// Defined and called by nothing here: a surface that invented queue content
    /// would be showing tracks the user never chose.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "consumed by collection-library")
    )]
    pub fn set_queue(&mut self, tracks: Vec<TrackSummary>, cx: &mut Context<Self>) {
        self.queue = tracks;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_player_starts_at_the_boards_volume() {
        let player = PlayerVm::new();

        assert_eq!(player.volume(), 0.64);
        assert_eq!(player.position(), Duration::ZERO);
        assert_eq!(player.repeat(), RepeatMode::Off);
        assert!(player.track().is_none());
        assert!(player.queue().is_empty());
        assert!(!player.queue_visible());
    }

    /// Progress is zero whenever there is no duration to measure against, rather
    /// than a division by zero.
    #[test]
    fn progress_without_a_duration_is_zero() {
        let player = PlayerVm::new();

        assert_eq!(player.progress(), 0.);
    }
}
