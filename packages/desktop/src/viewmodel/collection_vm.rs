use gpui::Context;

use crate::model::CollectionTab;

/// State for the Collection route.
///
/// Route-scoped, and now route-scoped in the narrowest sense: which tab is
/// selected, and nothing else. The liked library it used to own — the
/// `LibraryState`, the batched hydration, the filter and its memo, the unlike
/// notice and the two [`LikesVm`] subscriptions — moved to
/// [`LikedVm`](crate::viewmodel::LikedVm) with the screen those things now
/// belong to, so exactly one entity holds the liked library and it is hydrated
/// once.
///
/// It survives the move at almost nothing because `collection-overview-tab`
/// immediately grows it again with four tabs and two shelves; deleting and
/// re-creating it would make that change's diff unreadable.
///
/// [`LikesVm`]: crate::viewmodel::LikesVm
#[derive(Debug, Default)]
pub struct CollectionVm {
    tab: CollectionTab,
}

impl CollectionVm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tab(&self) -> CollectionTab {
        self.tab
    }

    // --- Commands ---------------------------------------------------------

    /// Command: show a different tab.
    ///
    /// It no longer clears an unlike notice: the notice is the liked library's,
    /// and a tab switch has no opinion about it.
    pub fn select_tab(&mut self, tab: CollectionTab, cx: &mut Context<Self>) {
        if self.tab == tab {
            return;
        }

        self.tab = tab;
        cx.notify();
    }
}
