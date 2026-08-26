use gpui::Context;

use crate::model::PlayState;

/// Transport state for the player bar.
#[derive(Debug, Default)]
pub struct PlayerVm {
    play_state: PlayState,
}

impl PlayerVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn play_state(&self) -> PlayState {
        self.play_state
    }

    /// Command: flip play/pause.
    pub fn toggle_play(&mut self, cx: &mut Context<Self>) {
        self.play_state = self.play_state.toggled();
        cx.notify();
    }
}
