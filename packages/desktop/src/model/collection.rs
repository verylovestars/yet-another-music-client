/// A tab in the Collection toolbar (design §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollectionTab {
    #[default]
    Tracks,
    Albums,
    Playlists,
    Artists,
}

impl CollectionTab {
    /// Every tab, in the order the design lists them.
    pub const ALL: &'static [Self] = &[Self::Tracks, Self::Albums, Self::Playlists, Self::Artists];

    /// The Russian label, verbatim from the design (§5).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Tracks => "Треки",
            Self::Albums => "Альбомы",
            Self::Playlists => "Плейлисты",
            Self::Artists => "Артисты",
        }
    }

    /// Whether the tab's content needs an account bound to the session.
    ///
    /// Only `Треки` does — the other three have no implementation at all, so
    /// they neither need nor issue a request.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(self, Self::Tracks)
    }

    /// Whether this tab has a backing implementation.
    ///
    /// `yandex-music` 0.7.0 exposes no `get_liked_albums`, `get_liked_artists`
    /// or `get_liked_playlists`; the only route to any of them is
    /// `collection_sync`, which returns bare ids needing a second fan-out
    /// through calls that have no batch form.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Tracks)
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Tracks => None,
            Self::Albums => Some("Альбомы появятся позже"),
            Self::Playlists => Some("Плейлисты появятся позже"),
            Self::Artists => Some("Артисты появятся позже"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_are_the_designs_four_russian_names() {
        assert_eq!(CollectionTab::Tracks.label(), "Треки");
        assert_eq!(CollectionTab::Albums.label(), "Альбомы");
        assert_eq!(CollectionTab::Playlists.label(), "Плейлисты");
        assert_eq!(CollectionTab::Artists.label(), "Артисты");
    }

    #[test]
    fn the_tabs_are_listed_in_the_designed_order() {
        assert_eq!(
            CollectionTab::ALL,
            &[
                CollectionTab::Tracks,
                CollectionTab::Albums,
                CollectionTab::Playlists,
                CollectionTab::Artists
            ]
        );
    }

    #[test]
    fn only_tracks_needs_an_account_and_only_tracks_is_implemented() {
        for tab in CollectionTab::ALL.iter().copied() {
            let is_tracks = tab == CollectionTab::Tracks;

            assert_eq!(tab.requires_account(), is_tracks, "{tab:?}");
            assert_eq!(tab.is_implemented(), is_tracks, "{tab:?}");
        }
    }

    /// An unimplemented tab names itself, so the three do not share one line.
    #[test]
    fn every_unimplemented_tab_names_itself() {
        assert_eq!(CollectionTab::Tracks.provisional_subtitle(), None);
        assert_eq!(
            CollectionTab::Albums.provisional_subtitle(),
            Some("Альбомы появятся позже")
        );
        assert_eq!(
            CollectionTab::Playlists.provisional_subtitle(),
            Some("Плейлисты появятся позже")
        );
        assert_eq!(
            CollectionTab::Artists.provisional_subtitle(),
            Some("Артисты появятся позже")
        );
    }

    #[test]
    fn the_default_tab_is_the_one_with_content() {
        assert_eq!(CollectionTab::default(), CollectionTab::Tracks);
    }
}
