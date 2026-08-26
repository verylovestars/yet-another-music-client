use gpui::SharedString;
use gpui_component::IconNamed;

/// The icons bundled in `assets/icons`, one file per glyph and one name per
/// file. Names are the design's (`design/ym-app-design.md` §10).
///
/// `tools/icons/extract.py` regenerates all of them: most are flattened out of
/// `tools/icons/sprite.svg`, four come from the gravity-ui export, and the rest
/// are hand-authored there because no source draws them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    ArrowRight,
    AudioLines,
    AudioWaveform,
    Check,
    ChevronDown,
    Globe,
    Heart,
    House,
    ListMusic,
    LogOut,
    MusicLogo,
    MusicNote,
    Pause,
    PauseFilled,
    Play,
    PlayFilled,
    Repeat,
    Search,
    Settings,
    SkipBack,
    SkipForward,
    SunMoon,
    User,
    Volume2,
}

impl AppIcon {
    /// Every variant, so the resolution test cannot fall behind the enum.
    pub const ALL: &'static [Self] = &[
        Self::ArrowRight,
        Self::AudioLines,
        Self::AudioWaveform,
        Self::Check,
        Self::ChevronDown,
        Self::Globe,
        Self::Heart,
        Self::House,
        Self::ListMusic,
        Self::LogOut,
        Self::MusicLogo,
        Self::MusicNote,
        Self::Pause,
        Self::PauseFilled,
        Self::Play,
        Self::PlayFilled,
        Self::Repeat,
        Self::Search,
        Self::Settings,
        Self::SkipBack,
        Self::SkipForward,
        Self::SunMoon,
        Self::User,
        Self::Volume2,
    ];
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        match self {
            Self::ArrowRight => "icons/arrow-right.svg",
            Self::AudioLines => "icons/audio-lines.svg",
            Self::AudioWaveform => "icons/audio-waveform.svg",
            Self::Check => "icons/check.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::Globe => "icons/globe.svg",
            Self::Heart => "icons/heart.svg",
            Self::House => "icons/house.svg",
            Self::ListMusic => "icons/list-music.svg",
            Self::LogOut => "icons/log-out.svg",
            Self::MusicLogo => "icons/music-logo.svg",
            Self::MusicNote => "icons/music-note.svg",
            Self::Pause => "icons/pause.svg",
            Self::PauseFilled => "icons/pause-filled.svg",
            Self::Play => "icons/play.svg",
            Self::PlayFilled => "icons/play-filled.svg",
            Self::Repeat => "icons/repeat.svg",
            Self::Search => "icons/search.svg",
            Self::Settings => "icons/settings.svg",
            Self::SkipBack => "icons/skip-back.svg",
            Self::SkipForward => "icons/skip-forward.svg",
            Self::SunMoon => "icons/sun-moon.svg",
            Self::User => "icons/user.svg",
            Self::Volume2 => "icons/volume-2.svg",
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
        for icon in AppIcon::ALL.iter().copied() {
            let path = icon.path();
            let loaded = Assets.load(&path).expect("the asset source answered");

            assert!(loaded.is_some(), "{icon:?} has no file at {path}");
        }
    }

    /// No two variants may share a file: a glyph reachable under two names lets
    /// one of the two rot while the resolution test still passes.
    #[test]
    fn no_two_icons_share_a_file() {
        let mut paths: Vec<_> = AppIcon::ALL.iter().map(|icon| icon.path()).collect();
        paths.sort();
        let before = paths.len();
        paths.dedup();

        assert_eq!(before, paths.len(), "two variants resolve to one file");
    }

    /// And no file is an orphan: an embedded icon no name reaches is dead
    /// weight that nothing would ever catch.
    #[test]
    fn every_embedded_file_has_a_name() {
        let named: Vec<_> = AppIcon::ALL.iter().map(|icon| icon.path()).collect();

        for file in Assets.list("icons/").expect("the asset source answered") {
            assert!(named.contains(&file), "{file} is embedded but unreachable");
        }
    }
}
