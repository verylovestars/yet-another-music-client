use gpui::Context;
use ymapi::TrackSummary;

use crate::model::PlayState;

/// Transport state for the player bar.
#[derive(Debug, Default)]
pub struct PlayerVm {
    play_state: PlayState,
    /// The track the transport is holding.
    ///
    /// `None` until a surface hands one over. It is also the guard that keeps the
    /// player from asking the API about playback it has no track for.
    track: Option<TrackSummary>,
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

    /// Command: flip play/pause.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.play_state = self.play_state.toggled();
        cx.notify();
    }

    /// Command: take a track and start it.
    ///
    /// "Start" is the transport's state, not a sound: audio decode and output
    /// remain a non-goal. What this buys is that a surface handing a track over
    /// — search results today — is never a dead end, and that the player can
    /// then read the real playback limit for the current session.
    pub fn play_track(&mut self, track: TrackSummary, cx: &mut Context<Self>) {
        self.track = Some(track);
        self.play_state = PlayState::Playing;
        cx.notify();
    }
}
