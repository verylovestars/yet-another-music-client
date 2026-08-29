use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// The outlined button the design draws for `"Выйти"` in the Settings account
/// row (§6): padding `[8,14]`, `radius-m`, a 1 px `border-hairline` and a
/// 13/normal label.
///
/// The design gives one other button geometry, §12.4's [`crate::PillButton`],
/// and the two do not overlap: this one is a control on a surface that has
/// other content — a settings row, a notice with a list behind it — and the
/// pill is the action on a surface that has nothing else on it at all. A
/// secondary action anywhere else in the app reuses this rather than inventing
/// a third shape.
#[derive(IntoElement)]
pub struct BorderedButton {
    id: ElementId,
    label: SharedString,
    on_click: Option<ClickHandler>,
}

impl BorderedButton {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            on_click: None,
        }
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for BorderedButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        div()
            .id(self.id)
            .flex_none()
            .px(px(14.))
            .py(px(8.))
            .rounded(theme::RADIUS_M)
            .border_1()
            .border_color(tokens.border_hairline)
            .cursor_pointer()
            .type_scale(theme::TEXT_BODY)
            .text_color(tokens.text_primary)
            .hover(|this| this.bg(tokens.hover_overlay))
            .child(self.label)
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
