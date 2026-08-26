use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels, RenderOnce,
    StatefulInteractiveElement, Styled, Window, px, rgba, svg,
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
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        h_flex()
            .id(self.id)
            .group(ICON_BUTTON_GROUP)
            .items_center()
            .justify_center()
            .p(px(8.))
            .rounded(theme::RADIUS_XS)
            .cursor_pointer()
            .hover(|this| this.bg(theme::hover_overlay()))
            .active(|this| this.bg(theme::active_overlay()))
            .child(
                svg()
                    .path(self.icon.path())
                    .size(self.icon_size)
                    .text_color(rgba(0x00000080))
                    .group_hover(ICON_BUTTON_GROUP, |this| this.text_color(rgba(0x000000b3))),
            )
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
