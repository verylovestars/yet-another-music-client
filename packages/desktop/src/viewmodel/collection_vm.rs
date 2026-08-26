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

    /// The sections to render, in order, for the given session.
    ///
    /// Account-bound sections are *removed* rather than disabled or given an
    /// empty state, so the layout closes up and nothing is left where they would
    /// have been. Every other section is identical in both states.
    pub fn sections(&self, signed_in: bool) -> Vec<CollectionSection> {
        CollectionSection::ALL
            .iter()
            .copied()
            .filter(|section| signed_in || !section.requires_account())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorites_is_absent_while_anonymous() {
        let sections = CollectionVm::new().sections(false);

        assert!(!sections.contains(&CollectionSection::Favorites));
    }

    #[test]
    fn favorites_is_present_once_signed_in() {
        let sections = CollectionVm::new().sections(true);

        assert!(sections.contains(&CollectionSection::Favorites));
    }

    /// Every non-account-bound section renders identically in both states.
    #[test]
    fn only_account_bound_sections_differ_between_states() {
        let anonymous = CollectionVm::new().sections(false);
        let signed_in = CollectionVm::new().sections(true);

        let expected: Vec<_> = signed_in
            .iter()
            .copied()
            .filter(|section| !section.requires_account())
            .collect();

        assert_eq!(anonymous, expected);
    }
}
