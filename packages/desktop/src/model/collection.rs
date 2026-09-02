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
    /// `Обзор` and `Плейлисты` do. The two that remain have no implementation
    /// at all, so they neither need nor issue a request.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(self, Self::Overview | Self::Playlists)
    }

    /// Whether this tab has a backing implementation.
    ///
    /// The two that do not are each their own change: `collection-albums-tab`
    /// and `collection-artists-tab` fill them from the snapshot `LibraryVm`
    /// already holds.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        matches!(self, Self::Overview | Self::Playlists)
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Overview | Self::Playlists => None,
            Self::Albums => Some("Альбомы появятся позже"),
            Self::Artists => Some("Артисты появятся позже"),
        }
    }

    /// Whether this tab reads the account's collection from
    /// [`LibraryVm`](crate::viewmodel::LibraryVm).
    ///
    /// Distinct from [`Self::requires_account`], which answers "is this content
    /// account-bound": a tab could be account-bound without reading the library,
    /// and selecting a tab is what asks the library to load. Kept as its own
    /// question so the selection path does not have to enumerate tabs.
    #[must_use]
    pub fn reads_library(self) -> bool {
        matches!(self, Self::Overview | Self::Playlists)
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

    /// A tab with a body is account-bound and implemented; a tab without one is
    /// neither. The two answers move together, so they are pinned together.
    #[test]
    fn the_built_tabs_are_the_account_bound_ones() {
        for tab in CollectionTab::ALL.iter().copied() {
            let built = matches!(tab, CollectionTab::Overview | CollectionTab::Playlists);

            assert_eq!(tab.requires_account(), built, "{tab:?}");
            assert_eq!(tab.is_implemented(), built, "{tab:?}");
            assert_eq!(tab.reads_library(), built, "{tab:?}");
        }
    }

    /// An unimplemented tab names itself, so the two do not share one line —
    /// and a tab that has a body states nothing provisional at all.
    #[test]
    fn every_unimplemented_tab_names_itself() {
        assert_eq!(CollectionTab::Overview.provisional_subtitle(), None);
        assert_eq!(
            CollectionTab::Playlists.provisional_subtitle(),
            None,
            "Плейлисты has a body, four states and a create control; it must \
             never render the provisional placeholder again"
        );
        assert_eq!(
            CollectionTab::Albums.provisional_subtitle(),
            Some("Альбомы появятся позже")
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
