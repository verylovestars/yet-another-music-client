use gpui::{App, Entity, IntoElement, ParentElement, RenderOnce, Styled, Window, px, svg};
use gpui_component::input::{Input, InputState};
use gpui_component::{IconNamed as _, h_flex};

use crate::{AppIcon, theme};

/// The placeholder, verbatim from the design (§3).
pub const SEARCH_PLACEHOLDER: &str = "Трек, альбом, исполнитель";

/// The search field in the page header (design §3).
///
/// Stateless: the editing buffer lives in a `gpui_component` `InputState` the
/// caller owns. That is a widget-library entity, not a ViewModel, so this crate
/// stays free of ViewModels — it draws the chrome and nothing else.
#[derive(IntoElement)]
pub struct SearchField {
    state: Entity<InputState>,
    tab_index: isize,
}

impl SearchField {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            tab_index: 0,
        }
    }

    /// Position in the window's tab order, so the field is reachable with no
    /// mouse even if the focus shortcut is unavailable.
    pub fn tab_index(mut self, index: isize) -> Self {
        self.tab_index = index;
        self
    }
}

impl RenderOnce for SearchField {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .flex_none()
            .w(px(260.))
            .h(px(32.))
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .rounded(theme::RADIUS_M)
            .bg(tokens.bg_sunken)
            .child(
                // The glyph sets its own colour: `svg()` is an alpha mask tinted
                // by the element's own computed text colour and inherits none.
                svg()
                    .path(AppIcon::Search.path())
                    .size(px(15.))
                    .flex_none()
                    .text_color(tokens.text_tertiary),
            )
            .child(
                Input::new(&self.state)
                    // The chrome above is the whole field; gpui-component must
                    // not paint a second border inside it.
                    .appearance(false)
                    .bordered(false)
                    .focus_bordered(false)
                    .tab_index(self.tab_index),
            )
    }
}
