/// The type filter the chip row selects.
///
/// A local enum rather than the vendored `SearchType`, which derives nothing at
/// all (`yandex-music-0.7.0/src/model/search/mod.rs:39-45`) — it can be neither
/// held in state nor compared against a selection — and which has no
/// `Playlists` variant, so two of the design's six chips have nothing to map to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Tracks,
    Artists,
    Albums,
    Playlists,
    Podcasts,
}

impl SearchScope {
    /// The chip row, in the order the design draws it.
    pub const ALL: &'static [Self] = &[
        Self::All,
        Self::Tracks,
        Self::Artists,
        Self::Albums,
        Self::Playlists,
        Self::Podcasts,
    ];

    /// The chip's label, verbatim from the design.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "Всё",
            Self::Tracks => "Треки",
            Self::Artists => "Исполнители",
            Self::Albums => "Альбомы",
            Self::Playlists => "Плейлисты",
            Self::Podcasts => "Подкасты",
        }
    }

    /// The scope to search with, when the wrapper can answer for it.
    ///
    /// The honesty rule is a type rather than a branch somebody can forget: an
    /// unwired chip yields no value, so there is nothing to pass at the call
    /// site. `ymapi::SearchScope` is deliberately the smaller enum.
    #[must_use]
    pub fn wired(self) -> Option<ymapi::SearchScope> {
        match self {
            Self::All => Some(ymapi::SearchScope::All),
            Self::Tracks => Some(ymapi::SearchScope::Tracks),
            Self::Albums => Some(ymapi::SearchScope::Albums),
            Self::Playlists => Some(ymapi::SearchScope::Playlists),
            Self::Artists | Self::Podcasts => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Adding a chip without deciding its wiring fails here rather than at the
    /// call site, and the row's order is pinned rather than incidental.
    #[test]
    fn the_row_is_six_chips_and_exactly_four_are_wired() {
        assert_eq!(
            SearchScope::ALL,
            &[
                SearchScope::All,
                SearchScope::Tracks,
                SearchScope::Artists,
                SearchScope::Albums,
                SearchScope::Playlists,
                SearchScope::Podcasts,
            ]
        );

        let wired: Vec<_> = SearchScope::ALL
            .iter()
            .copied()
            .filter(|scope| scope.wired().is_some())
            .collect();

        assert_eq!(
            wired,
            vec![
                SearchScope::All,
                SearchScope::Tracks,
                SearchScope::Albums,
                SearchScope::Playlists,
            ]
        );
    }

    /// A wired chip answers tracks or entities and never both. The route draws a
    /// card grid for one kind and a windowed track list for the other, so a
    /// chip that claimed both would put a grid over a list.
    #[test]
    fn exactly_the_two_entity_chips_answer_entities() {
        for scope in SearchScope::ALL.iter().copied() {
            assert_eq!(
                scope.wired().is_some_and(ymapi::SearchScope::is_entities),
                matches!(scope, SearchScope::Albums | SearchScope::Playlists),
                "{scope:?}"
            );
        }

        // An unwired chip issues no request at all, so it answers neither.
        assert_eq!(SearchScope::Artists.wired(), None);
        assert_eq!(SearchScope::Podcasts.wired(), None);
    }
}
