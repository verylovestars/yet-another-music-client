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

    /// A stable Latin name for this tab.
    ///
    /// Only a test selector uses it, and that is exactly why it is not the
    /// label: a selector spelled in the design's Russian would change the day
    /// the wording did, and a renamed control is not a renamed test.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Tracks => "tracks",
            Self::Albums => "albums",
            Self::Playlists => "playlists",
            Self::Artists => "artists",
        }
    }

    /// Whether the tab's content needs an account bound to the session.
    ///
    /// Every implemented tab does: all three endpoints behind them are addressed
    /// by user id and refuse without one. `Артисты` has no implementation, so it
    /// neither needs nor issues a request.
    #[must_use]
    pub fn requires_account(self) -> bool {
        self.is_implemented()
    }

    /// Whether this tab has a backing implementation.
    ///
    /// `Артисты` alone does not. The archived reason all three were
    /// unimplemented — that the only route to a liked album was
    /// `collection_sync`, which returns bare ids needing a fan-out through calls
    /// with no batch form — was read off the vendored crate rather than the
    /// service, and it was **wrong**: `users/{uid}/likes/albums?rich=true` and
    /// `users/{uid}/likes/playlists` each answer whole, in one request. Verified
    /// by `ymapi`'s `probe_what_the_library_endpoints_answer`.
    ///
    /// Artists is a different matter and stays unimplemented: it is neither an
    /// album nor a playlist, and this app has no artist route to open one with.
    #[must_use]
    pub fn is_implemented(self) -> bool {
        !matches!(self, Self::Artists)
    }

    /// Whether the tab draws a grid of cards rather than a list of rows.
    ///
    /// `Треки` is the only list; it is also the only tab that is windowed, that
    /// carries the filter field and that offers the play-all pill, so the three
    /// places that name it by name (`views/collection.rs`) keep naming it.
    #[must_use]
    pub fn draws_cards(self) -> bool {
        matches!(self, Self::Albums | Self::Playlists)
    }

    /// What an unimplemented tab says about itself, or `None` for a tab that
    /// has an implementation.
    #[must_use]
    pub fn provisional_subtitle(self) -> Option<&'static str> {
        match self {
            Self::Tracks | Self::Albums | Self::Playlists => None,
            Self::Artists => Some("Артисты появятся позже"),
        }
    }

    /// What an implemented card tab says when it loaded and holds nothing.
    ///
    /// Not the not-implemented wording and not the tracks tab's: an empty
    /// library is a real, correct answer about the account, and it must not read
    /// as either a missing feature or a failure.
    #[must_use]
    pub const fn empty_title(self) -> &'static str {
        match self {
            Self::Albums => "Пока нет любимых альбомов",
            Self::Playlists => "Пока нет плейлистов",
            _ => "",
        }
    }

    /// The line under [`Self::empty_title`], saying what fills the tab.
    #[must_use]
    pub const fn empty_detail(self) -> &'static str {
        match self {
            Self::Albums => "Альбомы, которые вы отметите, появятся здесь",
            Self::Playlists => "Ваши плейлисты и сохранённые чужие появятся здесь",
            _ => "",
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

    /// Was `only_tracks_needs_an_account_and_only_tracks_is_implemented`, and
    /// it is rewritten rather than deleted: the claim it made is no longer true,
    /// but the property it was protecting — that these two predicates are stated
    /// per tab and not inferred from each other — still is.
    #[test]
    fn only_artists_is_unimplemented_and_every_implemented_tab_needs_an_account() {
        for tab in CollectionTab::ALL.iter().copied() {
            let is_artists = tab == CollectionTab::Artists;

            assert_eq!(tab.is_implemented(), !is_artists, "{tab:?}");
            // Every implemented tab is account-bound: all three endpoints behind
            // them are addressed by user id.
            assert_eq!(tab.requires_account(), !is_artists, "{tab:?}");
        }
    }

    /// `Треки` is a list and the other two implemented tabs are grids. The
    /// distinction is what keeps the windowed path, the filter field and the
    /// play-all pill naming `Треки` by name rather than inferring themselves
    /// from `is_implemented`, which is exactly the trap the view's own comment
    /// warns about (`views/collection.rs`).
    #[test]
    fn only_tracks_draws_a_list() {
        for tab in CollectionTab::ALL.iter().copied() {
            assert_eq!(
                tab.draws_cards(),
                matches!(tab, CollectionTab::Albums | CollectionTab::Playlists),
                "{tab:?}"
            );
        }

        assert!(!CollectionTab::Tracks.draws_cards());
    }

    /// An empty implemented tab says something true about the account, and it
    /// must not borrow either the not-implemented wording or the tracks tab's.
    #[test]
    fn an_empty_card_tab_speaks_for_itself() {
        for tab in [CollectionTab::Albums, CollectionTab::Playlists] {
            assert!(tab.provisional_subtitle().is_none(), "{tab:?}");
            assert!(!tab.empty_title().is_empty(), "{tab:?}");
            assert!(!tab.empty_detail().is_empty(), "{tab:?}");
            assert!(
                !tab.empty_title().contains("не готов"),
                "{tab:?} reused the not-implemented wording"
            );
            assert!(
                !tab.empty_title().contains("появятся позже"),
                "{tab:?} reused the not-implemented wording"
            );
        }

        assert_ne!(
            CollectionTab::Albums.empty_title(),
            CollectionTab::Playlists.empty_title(),
            "the two tabs share one empty line and cannot be told apart"
        );
    }

    #[test]
    fn the_default_tab_is_the_one_with_content() {
        assert_eq!(CollectionTab::default(), CollectionTab::Tracks);
    }
}
