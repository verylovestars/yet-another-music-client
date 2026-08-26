/// A section of the Collections route.
///
/// Sections are structural: each one owns a heading and a layout, and none of
/// them fetches content yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionSection {
    Favorites,
}

impl CollectionSection {
    /// Every section, in the order they render.
    pub const ALL: &'static [Self] = &[Self::Favorites];

    /// Whether the section needs an account bound to the session to mean
    /// anything. A section that does is *removed* when there is no account —
    /// not disabled, not rendered as an empty state — so nothing is left behind
    /// where it would have been.
    #[must_use]
    pub fn requires_account(self) -> bool {
        match self {
            Self::Favorites => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_needs_an_account() {
        assert!(CollectionSection::Favorites.requires_account());
    }

    #[test]
    fn every_section_is_listed() {
        assert!(CollectionSection::ALL.contains(&CollectionSection::Favorites));
    }
}
