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
    /// True of all four, because every one of them draws the signed-in
    /// account's own collection. Enumerated rather than written `true` so a
    /// fifth tab has to answer the question rather than inherit an answer.
    #[must_use]
    pub fn requires_account(self) -> bool {
        matches!(
            self,
            Self::Overview | Self::Albums | Self::Playlists | Self::Artists
        )
    }

    /// Whether this tab reads the account's collection from
    /// [`LibraryVm`](crate::viewmodel::LibraryVm), and so has to ask for it on
    /// the tab-selection path.
    ///
    /// Its own question rather than a second list, so the selection path does
    /// not enumerate tabs: a tab reads the library exactly when it is built and
    /// account-bound, and now that all four are built that is exactly
    /// [`Self::requires_account`]. A fifth tab that is account-bound but draws
    /// something other than the collection is where the two answers part again.
    #[must_use]
    pub fn reads_library(self) -> bool {
        self.requires_account()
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

    /// Every tab is account-bound, every tab reads the library, and the two
    /// answers move together. One loop over all four, so a tab added without
    /// deciding either fails here rather than drawing an empty grid.
    #[test]
    fn every_tab_is_account_bound_and_reads_the_library() {
        for tab in CollectionTab::ALL.iter().copied() {
            assert!(tab.requires_account(), "{tab:?}");
            assert_eq!(
                tab.reads_library(),
                tab.requires_account(),
                "{tab:?} reads the library without being account-bound, or the reverse"
            );
        }
    }

    #[test]
    fn the_default_tab_is_the_one_with_content() {
        assert_eq!(CollectionTab::default(), CollectionTab::Overview);
    }
}
