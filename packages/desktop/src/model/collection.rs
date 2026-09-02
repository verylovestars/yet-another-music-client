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
    /// True of every tab that has an implementation, because every one of them
    /// draws the signed-in account's own collection. A tab with no
    /// implementation neither needs nor issues a request, so it answers `false`
    /// rather than inviting a sign-in for content that would not arrive.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(self, Self::Overview | Self::Artists | Self::Albums)
    }

    /// Whether this tab has a backing implementation.
    ///
    /// The one that does not is its own change: `collection-playlists-tab` will
    /// fill it from the snapshot `LibraryVm` already holds, exactly as
    /// `collection-artists-tab` and `collection-albums-tab` filled `Артисты`
    /// and `Альбомы`.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Overview | Self::Artists | Self::Albums)
    }

    /// Whether this tab draws the account's collection, and so has to ask for it
    /// on the tab-selection path.
    ///
    /// Derived rather than listed: a tab that is implemented *and* account-bound
    /// is one that reads the library, and there is no fifth answer to keep in
    /// step with the other two. The one unbuilt tab becomes a reader by becoming
    /// implemented, so its change does not have to touch this.
    #[must_use]
    pub fn reads_library(self) -> bool {
        self.is_implemented() && self.requires_account()
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Overview | Self::Artists | Self::Albums => None,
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

    /// A tab is account-bound exactly when it is implemented, because every
    /// implemented tab draws the signed-in account's own collection — and a tab
    /// that reads the library is exactly that pair. One loop over all four, so
    /// a tab that gains an implementation without gaining its account binding
    /// fails here.
    #[test]
    fn the_implemented_tabs_are_the_account_bound_ones() {
        for tab in CollectionTab::ALL.iter().copied() {
            let implemented = !matches!(tab, CollectionTab::Playlists);

            assert_eq!(tab.is_implemented(), implemented, "{tab:?}");
            assert_eq!(
                tab.requires_account(),
                implemented,
                "{tab:?} is implemented but not account-bound, or the reverse"
            );
            assert_eq!(tab.reads_library(), implemented, "{tab:?}");
        }
    }

    /// An unimplemented tab names itself, so no two share one line — and an
    /// implemented one has nothing provisional to say, which is what keeps
    /// `"Раздел ещё не готов"` off it in every session state.
    #[test]
    fn every_unimplemented_tab_names_itself_and_no_built_one_does() {
        assert_eq!(CollectionTab::Overview.provisional_subtitle(), None);
        assert_eq!(CollectionTab::Artists.provisional_subtitle(), None);
        assert_eq!(
            CollectionTab::Albums.provisional_subtitle(),
            None,
            "`Альбомы` still calls itself provisional"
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
