/// A tab in the Collection header (design §5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CollectionTab {
    #[default]
    Overview,
    Albums,
    Playlists,
    Artists,
}

impl CollectionTab {
    /// Every tab, in the order the design lists them.
    pub const ALL: &'static [Self] =
        &[Self::Overview, Self::Albums, Self::Playlists, Self::Artists];

    /// The Russian label, verbatim from the design (§5).
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "Обзор",
            Self::Albums => "Альбомы",
            Self::Playlists => "Плейлисты",
            Self::Artists => "Артисты",
        }
    }

    /// Whether the tab's content needs an account bound to the session.
    ///
    /// Every implemented tab does: all of them are drawn from the account's own
    /// collection. A tab with no implementation neither needs nor issues a
    /// request, so it answers `false` rather than inviting a sign-in for
    /// content that would not arrive.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(self, Self::Overview | Self::Artists)
    }

    /// Whether this tab has a backing implementation.
    ///
    /// The two that do not are each their own change: `collection-albums-tab`
    /// and `collection-playlists-tab` fill them from the snapshot `LibraryVm`
    /// already holds, which is where `Артисты` gets its grid.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Overview | Self::Artists)
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Overview | Self::Artists => None,
            Self::Albums => Some("Альбомы появятся позже"),
            Self::Playlists => Some("Плейлисты появятся позже"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_labels_are_the_designs_four_russian_names() {
        assert_eq!(CollectionTab::Overview.label(), "Обзор");
        assert_eq!(CollectionTab::Albums.label(), "Альбомы");
        assert_eq!(CollectionTab::Playlists.label(), "Плейлисты");
        assert_eq!(CollectionTab::Artists.label(), "Артисты");
    }

    #[test]
    fn the_tabs_are_listed_in_the_designed_order() {
        assert_eq!(
            CollectionTab::ALL,
            &[
                CollectionTab::Overview,
                CollectionTab::Albums,
                CollectionTab::Playlists,
                CollectionTab::Artists
            ]
        );
    }

    /// The two built tabs are account-bound and implemented; the two unbuilt
    /// ones are neither. One loop over all four, so a tab that gains an
    /// implementation without gaining its account binding fails here.
    #[test]
    fn an_implemented_tab_is_exactly_an_account_bound_tab() {
        for tab in CollectionTab::ALL.iter().copied() {
            let built = matches!(tab, CollectionTab::Overview | CollectionTab::Artists);

            assert_eq!(tab.is_implemented(), built, "{tab:?}");
            assert_eq!(
                tab.requires_account(),
                built,
                "{tab:?} is implemented but not account-bound, or the reverse"
            );
        }
    }

    /// An unimplemented tab names itself, so the two do not share one line —
    /// and an implemented one has nothing provisional to say, which is what
    /// keeps `"Раздел ещё не готов"` off it in every session state.
    #[test]
    fn every_unimplemented_tab_names_itself_and_no_built_one_does() {
        assert_eq!(CollectionTab::Overview.provisional_subtitle(), None);
        assert_eq!(CollectionTab::Artists.provisional_subtitle(), None);
        assert_eq!(
            CollectionTab::Albums.provisional_subtitle(),
            Some("Альбомы появятся позже")
        );
        assert_eq!(
            CollectionTab::Playlists.provisional_subtitle(),
            Some("Плейлисты появятся позже")
        );

        for tab in CollectionTab::ALL.iter().copied() {
            assert_eq!(
                tab.provisional_subtitle().is_none(),
                tab.is_implemented(),
                "{tab:?} has a subtitle that disagrees with its implementation"
            );
        }
    }

    #[test]
    fn the_default_tab_is_the_one_with_content() {
        assert_eq!(CollectionTab::default(), CollectionTab::Overview);
    }
}
