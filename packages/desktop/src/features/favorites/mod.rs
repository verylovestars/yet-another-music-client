use gpui::{App, FontWeight, IntoElement, ParentElement, RenderOnce, Styled, Window};
use gpui_component::h_flex;
use ui::theme;

#[derive(IntoElement)]
pub struct Favorites;

impl RenderOnce for Favorites {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .w_full()
            .justify_between()
            .gap(theme::SPACE_M)
            .child(
                gpui::div()
                    .text_size(theme::FONT_SIZE_HEADLINE_S)
                    .font_weight(FontWeight::BOLD)
                    .child("Favorites"),
            )
    }
}
