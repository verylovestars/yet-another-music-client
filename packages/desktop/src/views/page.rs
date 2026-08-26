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
