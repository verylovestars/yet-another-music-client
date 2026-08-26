use gpui::{Context, Entity, IntoElement, ParentElement, Render, ScrollHandle, Window};
use ui::{PageContainer, PageContent, PageHeader, PageHeaderKind};

use crate::features::Favorites;
use crate::model::CollectionSection;
use crate::viewmodel::{CollectionVm, SessionVm};

pub struct Collection {
    vm: Entity<CollectionVm>,
    /// Render-local: a scroll position belongs to this instance of the view and
    /// is meaningless once the view is gone, so it stays off the ViewModel.
    scroll_handle: ScrollHandle,
}

impl Collection {
    pub fn new(vm: Entity<CollectionVm>) -> Self {
        Self {
            vm,
            scroll_handle: ScrollHandle::new(),
        }
    }

    fn section(section: CollectionSection) -> impl IntoElement {
        match section {
            CollectionSection::Favorites => Favorites,
        }
    }
}

impl Render for Collection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Both reads are subscriptions. Signing in notifies the session, this
        // page re-renders, and Favorites appears — no manual refresh, no
        // re-navigation. Neither borrow outlives its line.
        let signed_in = SessionVm::global(cx).read(cx).is_authenticated();
        let sections = self.vm.read(cx).sections(signed_in);

        // Scrolling the tracked handle notifies this view, so the header state is
        // recomputed from the live scroll offset on every frame that matters.
        let sticky = PageContent::is_scrolled(&self.scroll_handle);

        PageContainer::new()
            .child(
                PageContent::new(&self.scroll_handle)
                    .children(sections.into_iter().map(Self::section)),
            )
            .child(
                PageHeader::new(PageHeaderKind::Text)
                    .sticky(sticky)
                    .child("Collection"),
            )
    }
}
