use crate::model::CollectionSection;

/// Domain state for the Collections route.
///
/// The section list lives here rather than on the view because it survives the
/// view being destroyed and recreated. The view's `ScrollHandle` does not, so it
/// stays on the view.
#[derive(Debug, Default)]
pub struct CollectionVm;

impl CollectionVm {
    pub fn new() -> Self {
        Self
    }

    /// The sections to render, in order.
    pub fn sections(&self) -> &'static [CollectionSection] {
        &[CollectionSection::Favorites]
    }
}
