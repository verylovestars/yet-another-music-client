//! What the application does when its last window closes.
//!
//! Framework-free by the model layer's rule: no `gpui` import. The shell asks
//! this and acts; the rule itself never sees a window.

use super::PlayState;

/// The two things a windowless application can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterLastWindow {
    /// Exit the process. The sound stops with it.
    Quit,
    /// Keep the process for the sound. The Dock is the way back to a window.
    KeepPlaying,
}

/// Whether closing the last window keeps the application running.
///
/// Only `"Продолжать в фоне"` *and* something actually playing keep it: a
/// paused player has nothing to keep alive, and a process kept for it is a
/// Dock icon with no window and no sound — which is exactly what closing the
/// window looked like before this rule existed.
#[must_use]
pub fn after_last_window(background_playback: bool, play_state: PlayState) -> AfterLastWindow {
    if background_playback && play_state == PlayState::Playing {
        AfterLastWindow::KeepPlaying
    } else {
        AfterLastWindow::Quit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_background_on_and_playing_keeps_the_process() {
        assert_eq!(
            after_last_window(true, PlayState::Playing),
            AfterLastWindow::KeepPlaying
        );
        assert_eq!(
            after_last_window(true, PlayState::Paused),
            AfterLastWindow::Quit
        );
        assert_eq!(
            after_last_window(false, PlayState::Playing),
            AfterLastWindow::Quit
        );
        assert_eq!(
            after_last_window(false, PlayState::Paused),
            AfterLastWindow::Quit
        );
    }
}
