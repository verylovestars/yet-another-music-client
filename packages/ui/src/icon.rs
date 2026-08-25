use gpui::SharedString;
use gpui_component::IconNamed;

/// The icons bundled in `assets/icons`.
///
/// The `*Filled`/`Previous`/`Next` glyphs come from the player sprite sheet, the
/// rest from the gravity-ui set. `tools/icons/extract.py` regenerates them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    MusicLogo,
    MusicNote,
    Heart,
    Play,
    Pause,
    PlayFilled,
    PauseFilled,
    Previous,
    Next,
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        match self {
            Self::MusicLogo => "icons/music-logo.svg",
            Self::MusicNote => "icons/music-note.svg",
            Self::Heart => "icons/heart.svg",
            Self::Play => "icons/play.svg",
            Self::Pause => "icons/pause.svg",
            Self::PlayFilled => "icons/play-filled.svg",
            Self::PauseFilled => "icons/pause-filled.svg",
            Self::Previous => "icons/previous.svg",
            Self::Next => "icons/next.svg",
        }
        .into()
    }
}
