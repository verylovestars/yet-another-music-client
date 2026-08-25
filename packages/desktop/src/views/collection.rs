use gpui::{Context, IntoElement, ParentElement, Render, ScrollHandle, Window};
use ui::{PageContainer, PageContent, PageHeader, PageHeaderKind};

use crate::features::Favorites;

pub struct Collection {
    scroll_handle: ScrollHandle,
}

impl Collection {
    pub fn new() -> Self {
        Self {
            scroll_handle: ScrollHandle::new(),
        }
    }
}

impl Render for Collection {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        // Scrolling the tracked handle notifies this view, so the header state is
        // recomputed from the live scroll offset on every frame that matters.
        let sticky = PageContent::is_scrolled(&self.scroll_handle);

        PageContainer::new()
            .child(PageContent::new(&self.scroll_handle).child(Favorites))
            .child(
                PageHeader::new(PageHeaderKind::Text)
                    .sticky(sticky)
                    .child("Collection"),
            )
    }
}
