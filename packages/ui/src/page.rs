use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    ScrollHandle, StatefulInteractiveElement, Styled, Window, div,
};
use gpui_component::v_flex;

use crate::theme;

/// A route's root element. Positions the scrolling [`PageContent`] and the
/// overlaid [`PageHeader`] against each other.
#[derive(IntoElement)]
pub struct PageContainer {
    children: Vec<AnyElement>,
}

impl PageContainer {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
        }
    }
}

impl Default for PageContainer {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for PageContainer {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageContainer {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        div().relative().size_full().children(self.children)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageHeaderKind {
    /// A plain headline, styled by the header itself.
    Text,
    /// Arbitrary content, laid out by the caller.
    Any,
}

/// The page title, overlaid on top of [`PageContent`]. It shrinks into a
/// translucent bar once the content scrolls underneath it.
#[derive(IntoElement)]
pub struct PageHeader {
    kind: PageHeaderKind,
    sticky: bool,
    children: Vec<AnyElement>,
}

impl PageHeader {
    pub fn new(kind: PageHeaderKind) -> Self {
        Self {
            kind,
            sticky: false,
            children: Vec::new(),
        }
    }

    /// Collapses the header into its compact, translucent form.
    pub fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }
}

impl ParentElement for PageHeader {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageHeader {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let sticky = self.sticky;

        div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            // Spans exactly the band [`PageContent`] reserves, so that once the
            // header turns opaque nothing scrolls out from behind it.
            .h(theme::STICKY_HEADER_HEIGHT)
            .flex()
            .items_start()
            .when(self.kind == PageHeaderKind::Text, |this| {
                this.px(theme::SPACE_L)
                    .py(theme::SPACE_L)
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text_primary())
                    .text_size(if sticky {
                        theme::FONT_SIZE_HEADLINE_XS
                    } else {
                        theme::FONT_SIZE_HEADLINE_XL
                    })
            })
            .when(sticky, |this| {
                // GPUI has no backdrop filter, so the blur behind the sticky bar
                // is approximated with a flat fill of the page background.
                this.bg(theme::content_background())
            })
            .children(self.children)
    }
}

/// The scrolling body of a page. Reserves room at the top for [`PageHeader`].
#[derive(IntoElement)]
pub struct PageContent {
    scroll_handle: ScrollHandle,
    children: Vec<AnyElement>,
}

impl PageContent {
    pub fn new(scroll_handle: &ScrollHandle) -> Self {
        Self {
            scroll_handle: scroll_handle.clone(),
            children: Vec::new(),
        }
    }

    /// Whether the content has scrolled far enough for the header to collapse.
    pub fn is_scrolled(scroll_handle: &ScrollHandle) -> bool {
        -scroll_handle.offset().y > theme::SPACE_L
    }
}

impl ParentElement for PageContent {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for PageContent {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        v_flex()
            .id("page-content")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .px(theme::SPACE_L)
            .child(
                v_flex()
                    .w_full()
                    .gap(theme::SPACE_L)
                    .pt(theme::STICKY_HEADER_HEIGHT)
                    .pb(theme::SPACE_L)
                    .children(self.children),
            )
    }
}
