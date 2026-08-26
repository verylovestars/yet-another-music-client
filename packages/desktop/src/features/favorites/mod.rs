use gpui::{App, IntoElement, ParentElement, RenderOnce, Styled, Window};
use gpui_component::h_flex;
use ui::{TypeScaleExt as _, theme};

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
                    .type_scale(theme::TEXT_SECTION_TITLE)
                    .child("Favorites"),
            )
    }
}
