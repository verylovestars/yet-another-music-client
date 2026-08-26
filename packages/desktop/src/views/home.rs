use gpui::{Context, Entity, IntoElement, Render, ScrollHandle, Window};

use super::route_page;
use crate::features::SearchBar;
use crate::viewmodel::PlayerVm;

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Главное";

pub struct Home {
    search: SearchBar,
    /// Render-local, and the reason the body's offset survives navigating away:
    /// GPUI drops the element state of an element it did not render last frame.
    scroll_handle: ScrollHandle,
}

impl Home {
    pub fn new(player: Entity<PlayerVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            search: SearchBar::new(player, window, cx),
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// Move keyboard focus into this route's search field.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.focus(window, cx);
    }
}

impl Render for Home {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The feed itself belongs to `home-feed`; this change owns the header,
        // the field and the search surface that replaces the body.
        route_page(
            "home-body",
            TITLE,
            &self.search,
            &self.scroll_handle,
            cx,
            |_| Vec::new(),
        )
    }
}
