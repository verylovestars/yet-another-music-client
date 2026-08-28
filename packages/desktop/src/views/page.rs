use gpui::{AnyElement, Context, IntoElement, ParentElement, ScrollHandle};
use ui::{PageContainer, PageContent, PageHeader};

/// The scaffold every route shares: the fixed header above the scroll area.
///
/// The header is a title. Nothing else is a parameter of every route any more —
/// search has a route of its own, so a route's body is its own content in every
/// state, and the one header that fills the slot beneath the title builds
/// itself.
pub fn route_page<V: 'static>(
    id: &'static str,
    title: &'static str,
    scroll_handle: &ScrollHandle,
    cx: &mut Context<V>,
    body: impl FnOnce(&mut Context<V>) -> Vec<AnyElement>,
) -> impl IntoElement {
    PageContainer::new()
        .child(PageHeader::new(title))
        .child(PageContent::new(id, scroll_handle).children(body(cx)))
}

/// The same scaffold for a route whose body owns its own scrolling.
///
/// A windowed list handles its own scroll wheel, and GPUI's scroll listeners are
/// bubble-phase without `stop_propagation`, so nesting one inside a scrolling
/// body would apply a single wheel event's delta twice. This variant frames the
/// body instead of scrolling it.
///
/// Which form a route uses is now a property of the route, not of the frame. It
/// used to be chosen per frame because an active search query replaced the
/// route's body with a design-length surface that wanted the scrolling column;
/// with search on its own route there is nothing left to swap in, so a windowed
/// list stays windowed in every state that has rows.
pub fn windowed_route_page<V: 'static>(
    id: &'static str,
    title: &'static str,
    cx: &mut Context<V>,
    windowed: impl FnOnce(&mut Context<V>) -> AnyElement,
) -> impl IntoElement {
    PageContainer::new()
        .child(PageHeader::new(title))
        .child(PageContent::framed(id).child(windowed(cx)))
}
