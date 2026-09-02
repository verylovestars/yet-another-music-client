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
    /// implementation issues no request and so needs no account.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(self, Self::Overview | Self::Albums)
    }

    /// Whether this tab has a backing implementation.
    ///
    /// The two that do not are each their own change: `collection-playlists-tab`
    /// and `collection-artists-tab` fill them from the snapshot `LibraryVm`
    /// already holds, exactly as `collection-albums-tab` filled `Альбомы`.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Overview | Self::Albums)
    }

    /// Whether this tab draws the account's collection, and so has to ask for it
    /// on the tab-selection path.
    ///
    /// Derived rather than listed: a tab that is implemented *and* account-bound
    /// is one that reads the library, and there is no fifth answer to keep in
    /// step with the other two. The two unbuilt tabs become readers by becoming
    /// implemented, so neither sibling change has to touch this.
    #[must_use]
    pub fn reads_library(self) -> bool {
        self.is_implemented() && self.requires_account()
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Overview | Self::Albums => None,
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
    /// that reads the library is exactly that pair.
    #[test]
    fn the_implemented_tabs_are_the_account_bound_ones() {
        for tab in CollectionTab::ALL.iter().copied() {
            let implemented = matches!(tab, CollectionTab::Overview | CollectionTab::Albums);

            assert_eq!(tab.is_implemented(), implemented, "{tab:?}");
            assert_eq!(tab.requires_account(), implemented, "{tab:?}");
            assert_eq!(tab.reads_library(), implemented, "{tab:?}");
        }
    }

    /// An unimplemented tab names itself, so the two do not share one line — and
    /// an implemented one says nothing provisional about itself at all.
    #[test]
    fn every_unimplemented_tab_names_itself() {
        assert_eq!(CollectionTab::Overview.provisional_subtitle(), None);
        assert_eq!(
            CollectionTab::Albums.provisional_subtitle(),
            None,
            "`Альбомы` still calls itself provisional"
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
        assert_eq!(CollectionTab::default(), CollectionTab::Overview);
    }
}
