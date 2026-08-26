/// A section of the Collections route.
///
/// Sections are structural: each one owns a heading and a layout, and none of
/// them fetches content yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectionSection {
    Favorites,
}
