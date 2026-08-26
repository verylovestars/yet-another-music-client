use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{h_flex, v_flex};

use crate::{TypeScaleExt as _, theme};

/// Gap between the scroll area's children (design §4).
const BODY_GAP: gpui::Pixels = px(19.);

/// A route's root element: the fixed header row above the scrolling body.
///
/// The header is a *sibling* of the scroll area, not an overlay on it. GPUI has
/// no `position: sticky` and no backdrop filter, so a header that overlapped
/// scrolling content could only hide it by painting an opaque fill — which is
/// what the previous sticky header did. Keeping the header outside the scroller
/// removes the reason for the substitute entirely.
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
        v_flex().size_full().children(self.children)
    }
}

/// The fixed header row inside the content card: page title, then a trailing
/// slot for the search field.
///
/// Its height is whatever its padding plus its tallest child produce. The design
/// measures 64 px on Home and Collection and 54 on Settings, but every header
/// frame carries identical padding, gap and alignment — height is a consequence,
/// not a property, so there is no header height constant to keep in sync.
#[derive(IntoElement)]
pub struct PageHeader {
    title: SharedString,
    trailing: Option<AnyElement>,
}

impl PageHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            trailing: None,
        }
    }

    /// The end-aligned slot. The search field goes here.
    pub fn trailing(mut self, trailing: impl IntoElement) -> Self {
        self.trailing = Some(trailing.into_any_element());
        self
    }
}

impl RenderOnce for PageHeader {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .flex_none()
            .w_full()
            .gap(theme::SPACE_L)
            .px(theme::SPACE_L)
            .py(px(16.))
            .items_center()
            .justify_between()
            // No background of its own: nothing passes underneath, so there is
            // nothing to conceal, and the content card's surface shows through.
            .child(
                div()
                    // The title is the child that yields, so a long one shrinks
                    // instead of pushing the field off the row.
                    .flex_1()
                    .min_w_0()
                    .type_scale(theme::TEXT_PAGE_TITLE)
                    .text_color(tokens.text_primary)
                    .child(self.title),
            )
            .children(self.trailing)
    }
}

/// The scrolling body of a page, below [`PageHeader`].
///
/// Takes the route's own element id, so two routes cannot share one scroll
/// position, and the route's own `ScrollHandle`, so the position survives
/// navigating away and back: GPUI drops the element state of an element it did
/// not render last frame, and the handle is where the offset lives instead.
///
/// The handle is *only* that. Nothing derives a visual state from the offset —
/// the header is a sibling of this scroller, so there is no sticky mode to feed.
#[derive(IntoElement)]
pub struct PageContent {
    id: ElementId,
    scroll_handle: ScrollHandle,
    children: Vec<AnyElement>,
}

impl PageContent {
    pub fn new(id: impl Into<ElementId>, scroll_handle: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            scroll_handle: scroll_handle.clone(),
            children: Vec::new(),
        }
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
            .id(self.id)
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll_handle)
            .gap(BODY_GAP)
            // No top padding: the header's own bottom padding is the whole gap.
            .px(theme::SPACE_L)
            .pb(theme::SPACE_L)
            .children(self.children)
    }
}
