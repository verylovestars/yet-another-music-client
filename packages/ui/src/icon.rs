use gpui::SharedString;
use gpui_component::IconNamed;

/// The icons bundled in `assets/icons`.
///
/// The `*Filled`/`Previous`/`Next`/`Settings`/`Check`/`ArrowRight` glyphs come
/// from the player sprite sheet, `Globe`/`Appearance`/`Logout` are drawn in the
/// same style, and the rest come from the gravity-ui set.
/// `tools/icons/extract.py` regenerates all of them.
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
    Settings,
    Globe,
    Appearance,
    Logout,
    Check,
    ArrowRight,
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
            Self::Settings => "icons/settings.svg",
            Self::Globe => "icons/globe.svg",
            Self::Appearance => "icons/appearance.svg",
            Self::Logout => "icons/logout.svg",
            Self::Check => "icons/check.svg",
            Self::ArrowRight => "icons/arrow-right.svg",
        }
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Assets;
    use gpui::AssetSource as _;

    /// Every variant must resolve to a file that is actually embedded. GPUI
    /// cannot report a missing asset any louder than by painting nothing.
    #[test]
    fn every_icon_resolves_to_an_embedded_file() {
        let all = [
            AppIcon::MusicLogo,
            AppIcon::MusicNote,
            AppIcon::Heart,
            AppIcon::Play,
            AppIcon::Pause,
            AppIcon::PlayFilled,
            AppIcon::PauseFilled,
            AppIcon::Previous,
            AppIcon::Next,
            AppIcon::Settings,
            AppIcon::Globe,
            AppIcon::Appearance,
            AppIcon::Logout,
            AppIcon::Check,
            AppIcon::ArrowRight,
        ];

        for icon in all {
            let path = icon.path();
            let loaded = Assets.load(&path).expect("the asset source answered");

            assert!(loaded.is_some(), "{icon:?} has no file at {path}");
        }
    }
}
