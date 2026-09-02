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
    crumb_page(PageHeader::new(title), id, scroll_handle, cx, body)
}

/// The same scaffold for a route whose header is more than a title.
///
/// A screen reached from content carries a back control and names the
/// destination it returns to, which `PageHeader` already builds
/// (`packages/ui/src/page.rs`) and a `&'static str` parameter cannot express. So
/// the header is handed in whole rather than derived here, and [`route_page`]
/// becomes the case where it is only a title — one scaffold either way, so a
/// route with a crumb cannot drift from a route without one.
pub fn crumb_page<V: 'static>(
    header: PageHeader,
    id: &'static str,
    scroll_handle: &ScrollHandle,
    cx: &mut Context<V>,
    body: impl FnOnce(&mut Context<V>) -> Vec<AnyElement>,
) -> impl IntoElement {
    PageContainer::new()
        .child(header)
        .child(PageContent::new(id, scroll_handle).children(body(cx)))
}

/// The same scaffold for a route whose body owns its own scrolling.
///
/// A windowed list handles its own scroll wheel, and GPUI's scroll listeners are
/// bubble-phase without `stop_propagation`, so nesting one inside a scrolling
/// body would apply a single wheel event's delta twice. This variant frames the
/// body instead of scrolling it.
///
/// Which form a route uses is a property of the route for every route but
/// Search. It used to be chosen per frame because an active search query
/// replaced *another* route's body with a design-length surface that wanted the
/// scrolling column; with search on its own route there is nothing left to swap
/// in, and Collection's windowed list stays windowed in every state that has
/// rows.
///
/// **Search chooses per state, and the reason is not the old one.** Its results
/// list is paged, so its length is decided by a service response and
/// `render-performance` requires it to be windowed — while its idle, pending,
/// empty, failure and provisional bodies are design-length, and the same
/// capability requires those *not* to be. Forcing them through a windowed list
/// to keep one form would break the rule in the other direction. It builds both
/// forms in its own `render` rather than calling either function here, because
/// its header carries the search field and these two build a bare title; what
/// it does with `PageContent` is exactly what they do.
pub fn windowed_route_page<V: 'static>(
    id: &'static str,
    title: &'static str,
    cx: &mut Context<V>,
    windowed: impl FnOnce(&mut Context<V>) -> AnyElement,
) -> impl IntoElement {
    windowed_crumb_page(PageHeader::new(title), id, cx, windowed)
}

/// [`windowed_route_page`] for a route whose header carries a back control, for
/// the reason [`crumb_page`] records.
pub fn windowed_crumb_page<V: 'static>(
    header: PageHeader,
    id: &'static str,
    cx: &mut Context<V>,
    windowed: impl FnOnce(&mut Context<V>) -> AnyElement,
) -> impl IntoElement {
    PageContainer::new()
        .child(header)
        .child(PageContent::framed(id).child(windowed(cx)))
}
