use gpui::{AnyElement, Context, IntoElement, ParentElement, ScrollHandle};
use ui::{PageContainer, PageContent, PageHeader};

use crate::features::SearchBar;

/// The scaffold every route shares: the fixed header row above the scroll area.
///
/// While a query is active the search surface replaces the route's own children,
/// so the answer lands in the same container as the question and the header —
/// with the field, its text and its caret — never moves.
pub fn route_page<V: 'static>(
    id: &'static str,
    title: &'static str,
    search: &SearchBar,
    scroll_handle: &ScrollHandle,
    cx: &mut Context<V>,
    body: impl FnOnce(&mut Context<V>) -> Vec<AnyElement>,
) -> impl IntoElement {
    let children = if search.is_active(cx) {
        search.body(cx)
    } else {
        body(cx)
    };

    PageContainer::new()
        .child(PageHeader::new(title).trailing(search.field()))
        .child(PageContent::new(id, scroll_handle).children(children))
}

/// The same scaffold for a route whose body owns its own scrolling.
///
/// A windowed list handles its own scroll wheel, and GPUI's scroll listeners are
/// bubble-phase without `stop_propagation`, so nesting one inside a scrolling
/// body would apply a single wheel event's delta twice. This variant frames the
/// body instead of scrolling it.
///
/// `windowed` is called only when no search query is active. A query replaces
/// the route's body with the search surface, whose length the design fixes and
/// which therefore still wants the ordinary scrolling column — so the two forms
/// are chosen per frame rather than per route.
pub fn windowed_route_page<V: 'static>(
    id: &'static str,
    title: &'static str,
    search: &SearchBar,
    scroll_handle: &ScrollHandle,
    cx: &mut Context<V>,
    windowed: impl FnOnce(&mut Context<V>) -> AnyElement,
) -> impl IntoElement {
    let header = PageHeader::new(title).trailing(search.field());

    if search.is_active(cx) {
        let children = search.body(cx);

        return PageContainer::new()
            .child(header)
            .child(PageContent::new(id, scroll_handle).children(children));
    }

    PageContainer::new()
        .child(header)
        .child(PageContent::framed(id).child(windowed(cx)))
}
