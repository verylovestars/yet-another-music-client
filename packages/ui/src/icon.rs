use gpui::SharedString;
use gpui_component::IconNamed;

/// The icons bundled in `assets/icons`, one file per glyph and one name per
/// file. Names are the design's (`design/ym-app-design.md` §10).
///
/// `tools/icons/extract.py` regenerates all of them: most are flattened out of
/// `tools/icons/sprite.svg`, three come from the gravity-ui export, one — the
/// filled heart — is derived from the outlined heart's own outer contour, and
/// the rest are hand-authored there because no source draws them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppIcon {
    AddToPlaylist,
    Album,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    Artist,
    AudioLines,
    AudioWaveform,
    Check,
    ChevronDown,
    CloudOff,
    Dislike,
    Ellipsis,
    Globe,
    Heart,
    HeartFilled,
    House,
    Link,
    ListMusic,
    LoaderArc,
    LogOut,
    Pause,
    PauseFilled,
    Play,
    PlayFilled,
    PlayNext,
    Plus,
    Repeat,
    Search,
    SearchX,
    Settings,
    Share,
    Shuffle,
    SkipBack,
    SkipForward,
    SlidersHorizontal,
    SunMoon,
    User,
    Volume2,
    X,
}

impl AppIcon {
    /// Every variant, so the resolution test cannot fall behind the enum.
    pub const ALL: &'static [Self] = &[
        Self::AddToPlaylist,
        Self::Album,
        Self::ArrowLeft,
        Self::ArrowRight,
        Self::ArrowUp,
        Self::Artist,
        Self::AudioLines,
        Self::AudioWaveform,
        Self::Check,
        Self::ChevronDown,
        Self::CloudOff,
        Self::Dislike,
        Self::Ellipsis,
        Self::Globe,
        Self::Heart,
        Self::HeartFilled,
        Self::House,
        Self::Link,
        Self::ListMusic,
        Self::LoaderArc,
        Self::LogOut,
        Self::Pause,
        Self::PauseFilled,
        Self::Play,
        Self::PlayFilled,
        Self::PlayNext,
        Self::Plus,
        Self::Repeat,
        Self::Search,
        Self::SearchX,
        Self::Settings,
        Self::Share,
        Self::Shuffle,
        Self::SkipBack,
        Self::SkipForward,
        Self::SlidersHorizontal,
        Self::SunMoon,
        Self::User,
        Self::Volume2,
        Self::X,
    ];
}

impl IconNamed for AppIcon {
    fn path(self) -> SharedString {
        match self {
            Self::AddToPlaylist => "icons/add-to-playlist.svg",
            Self::Album => "icons/album.svg",
            Self::ArrowLeft => "icons/arrow-left.svg",
            Self::ArrowRight => "icons/arrow-right.svg",
            Self::ArrowUp => "icons/arrow-up.svg",
            Self::Artist => "icons/artist.svg",
            Self::AudioLines => "icons/audio-lines.svg",
            Self::AudioWaveform => "icons/audio-waveform.svg",
            Self::Check => "icons/check.svg",
            Self::ChevronDown => "icons/chevron-down.svg",
            Self::CloudOff => "icons/cloud-off.svg",
            Self::Dislike => "icons/dislike.svg",
            Self::Ellipsis => "icons/ellipsis.svg",
            Self::Globe => "icons/globe.svg",
            Self::Heart => "icons/heart.svg",
            Self::HeartFilled => "icons/heart-filled.svg",
            Self::House => "icons/house.svg",
            Self::Link => "icons/link.svg",
            Self::ListMusic => "icons/list-music.svg",
            Self::LoaderArc => "icons/loader-arc.svg",
            Self::LogOut => "icons/log-out.svg",
            Self::Pause => "icons/pause.svg",
            Self::PauseFilled => "icons/pause-filled.svg",
            Self::Play => "icons/play.svg",
            Self::PlayFilled => "icons/play-filled.svg",
            Self::PlayNext => "icons/play-next.svg",
            Self::Plus => "icons/plus.svg",
            Self::Repeat => "icons/repeat.svg",
            Self::Search => "icons/search.svg",
            Self::SearchX => "icons/search-x.svg",
            Self::Settings => "icons/settings.svg",
            Self::Share => "icons/share.svg",
            Self::Shuffle => "icons/shuffle.svg",
            Self::SkipBack => "icons/skip-back.svg",
            Self::SkipForward => "icons/skip-forward.svg",
            Self::SlidersHorizontal => "icons/sliders-horizontal.svg",
            Self::SunMoon => "icons/sun-moon.svg",
            Self::User => "icons/user.svg",
            Self::Volume2 => "icons/volume-2.svg",
            Self::X => "icons/x.svg",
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

    /// The filled heart is the outlined heart's own outer contour with the
    /// inner hole dropped, so the two states of the like control are one
    /// silhouette and a toggle between them cannot move a pixel. `extract.py`
    /// derives it that way, but the script runs when somebody remembers it and
    /// this test runs on every `cargo test`, so the guarantee is asserted here:
    /// the filled glyph must be exactly one subpath, and that subpath must be
    /// byte-identical to the outlined glyph's first one. Editing either file's
    /// path data by hand fails here.
    #[test]
    fn the_two_hearts_are_one_silhouette() {
        let outline_file = read_icon(AppIcon::Heart);
        let filled_file = read_icon(AppIcon::HeartFilled);
        let outline = subpaths(&outline_file);
        let filled = subpaths(&filled_file);

        assert_eq!(
            outline.len(),
            2,
            "heart.svg is no longer a silhouette plus one hole"
        );
        assert_eq!(
            filled.len(),
            1,
            "heart-filled.svg is no longer a single contour"
        );
        assert_eq!(
            filled[0], outline[0],
            "the filled heart's contour has drifted from the outlined heart's \
             outer contour; regenerate both with tools/icons/extract.py"
        );
    }

    /// One icon file's text, as embedded.
    fn read_icon(icon: AppIcon) -> String {
        let bytes = Assets
            .load(&icon.path())
            .expect("the asset source answered")
            .unwrap_or_else(|| panic!("{icon:?} is not embedded"));

        String::from_utf8(bytes.to_vec()).expect("an icon file is UTF-8")
    }

    /// The subpaths of the single `<path>` in an icon file, in document order.
    ///
    /// `M` and `m` are the only commands that can begin a subpath, so splitting
    /// on them is the whole parse this needs — these files are one flat `d`
    /// string of arcs and curves and nothing else.
    fn subpaths(svg: &str) -> Vec<&str> {
        let data = svg
            .split_once(" d=\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .expect("the icon file carries path data")
            .0;

        data.match_indices(['M', 'm'])
            .map(|(start, _)| start)
            .chain(std::iter::once(data.len()))
            .collect::<Vec<_>>()
            .windows(2)
            .map(|bounds| &data[bounds[0]..bounds[1]])
            .collect()
    }
}
