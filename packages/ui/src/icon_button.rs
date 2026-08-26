use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce,
    StatefulInteractiveElement, Styled, Window, px, svg,
};
use gpui_component::{IconNamed as _, h_flex};

use crate::{AppIcon, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

const ICON_BUTTON_GROUP: &str = "icon-button";

/// A square, transparent button wrapping a single icon.
#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    icon: AppIcon,
    icon_size: Pixels,
    on_click: Option<ClickHandler>,
}

impl IconButton {
    pub fn new(id: impl Into<ElementId>, icon: AppIcon) -> Self {
        Self {
            id: id.into(),
            icon,
            icon_size: px(24.),
            on_click: None,
        }
    }

    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.icon_size = size;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .id(self.id)
            .group(ICON_BUTTON_GROUP)
            .items_center()
            .justify_center()
            .p(px(8.))
            .rounded(theme::RADIUS_S)
            .cursor_pointer()
            .hover(|this| this.bg(tokens.hover_overlay))
            .active(|this| this.bg(tokens.surface_raise))
            .child(
                svg()
                    .path(self.icon.path())
                    .size(self.icon_size)
                    .text_color(tokens.text_secondary)
                    .group_hover(ICON_BUTTON_GROUP, |this| {
                        this.text_color(tokens.text_primary)
                    }),
            )
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
