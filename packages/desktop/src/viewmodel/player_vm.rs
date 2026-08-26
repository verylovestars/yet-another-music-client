use gpui::Context;

use crate::model::PlayState;

/// Transport state for the player bar.
#[derive(Debug, Default)]
pub struct PlayerVm {
    play_state: PlayState,
    /// The track the transport is holding.
    ///
    /// `None` throughout this change, which ships no content. It is the guard
    /// that keeps the player from issuing a request it has no track for.
    current_track: Option<String>,
}

impl PlayerVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn play_state(&self) -> PlayState {
        self.play_state
    }

    pub fn current_track(&self) -> Option<&str> {
        self.current_track.as_deref()
    }

    /// Command: flip play/pause.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.play_state = self.play_state.toggled();
        cx.notify();
    }
}
