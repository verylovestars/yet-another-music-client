use gpui::{Context, Entity, IntoElement, Render, ScrollHandle, Window};

use super::route_page;
use crate::features::{Favorites, SearchBar};
use crate::model::CollectionSection;
use crate::viewmodel::{CollectionVm, PlayerVm, SessionVm};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Коллекция";

pub struct Collection {
    vm: Entity<CollectionVm>,
    search: SearchBar,
    /// Render-local: a scroll position belongs to this instance of the view.
    scroll_handle: ScrollHandle,
}

impl Collection {
    pub fn new(
        vm: Entity<CollectionVm>,
        player: Entity<PlayerVm>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            vm,
            search: SearchBar::new(player, window, cx),
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// Move keyboard focus into this route's search field.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.focus(window, cx);
    }

    fn section(section: CollectionSection) -> impl IntoElement {
        match section {
            CollectionSection::Favorites => Favorites,
        }
    }
}

impl Render for Collection {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        route_page(
            "collection-body",
            TITLE,
            &self.search,
            &self.scroll_handle,
            cx,
            |cx| {
                // Both reads are subscriptions. Signing in notifies the session, this
                // page re-renders, and Favorites appears — no manual refresh, no
                // re-navigation. Neither borrow outlives its line.
                let signed_in = SessionVm::global(cx).read(cx).is_authenticated();
                let sections = self.vm.read(cx).sections(signed_in);

                sections
                    .into_iter()
                    .map(|section| Self::section(section).into_any_element())
                    .collect()
            },
        )
    }
}
