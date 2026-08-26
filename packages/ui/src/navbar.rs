use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement,
    RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, div, linear_color_stop,
    linear_gradient, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, theme};

/// Height of the gradients that fade the link list out at the top and bottom.
const FADE_HEIGHT: gpui::Pixels = px(14.); // 1rem

/// The collapsed icon rail down the left edge of the window.
#[derive(IntoElement)]
pub struct Navbar {
    children: Vec<AnyElement>,
    account: Option<AnyElement>,
}

impl Navbar {
    pub fn new() -> Self {
        Self {
            children: Vec::new(),
            account: None,
        }
    }

    /// The account control pinned to the bottom of the rail.
    ///
    /// Taken as an element rather than built here, because what it opens — and
    /// what it knows about the session — belongs to `packages/desktop`.
    pub fn account(mut self, account: impl IntoElement) -> Self {
        self.account = Some(account.into_any_element());
        self
    }
}

impl Default for Navbar {
    fn default() -> Self {
        Self::new()
    }
}

impl ParentElement for Navbar {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Navbar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        // Angle 0 points the gradient line at the top of the element, so the first
        // stop sits at the bottom edge and 180 flips it.
        let fade = |angle: f32| {
            linear_gradient(
                angle,
                linear_color_stop(tokens.bg_shell, 0.),
                linear_color_stop(tokens.bg_shell_transparent(), 1.),
            )
        };

        v_flex()
            .id("navbar")
            .flex_none()
            .relative()
            .w(theme::NAVBAR_WIDTH)
            .h_full()
            .pt(theme::NAVBAR_TOP_INSET)
            .items_center()
            .child(
                svg()
                    .path(AppIcon::MusicLogo.path())
                    // The rail logo is 28x28 (design §2).
                    .size(px(28.))
                    .text_color(tokens.logo),
            )
            .child(
                // Scrollable link list, fading out against the window background at
                // both ends the way `#navbar .scrollable-container` did.
                div()
                    .relative()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .mt(theme::SPACE_XL)
                    .child(
                        v_flex()
                            .id("navbar-links")
                            .size_full()
                            .overflow_y_scroll()
                            .items_center()
                            .gap(theme::SPACE_XL)
                            .py(FADE_HEIGHT)
                            .children(self.children),
                    )
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .h(FADE_HEIGHT)
                            .bg(fade(180.)),
                    )
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w_full()
                            .h(FADE_HEIGHT)
                            .bg(fade(0.)),
                    ),
            )
            .when_some(self.account, |this, account| {
                this.child(
                    h_flex()
                        .flex_none()
                        .py(FADE_HEIGHT)
                        .justify_center()
                        .child(account),
                )
            })
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Hover group so the icon recolours when any part of the link is hovered.
const NAV_LINK_GROUP: &str = "nav-link";

/// A single entry in the [`Navbar`] rail.
#[derive(IntoElement)]
pub struct NavLink {
    id: ElementId,
    icon: AppIcon,
    caption: SharedString,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl NavLink {
    pub fn new(id: impl Into<ElementId>, icon: AppIcon) -> Self {
        Self {
            id: id.into(),
            icon,
            caption: SharedString::default(),
            active: false,
            on_click: None,
        }
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = caption.into();
        self
    }

    /// Highlights the link, replacing the router's `active_class`.
    pub fn active(mut self, active: bool) -> Self {
        self.active = active;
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

impl RenderOnce for NavLink {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let color = if self.active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        };

        h_flex()
            .id(self.id)
            .group(NAV_LINK_GROUP)
            .cursor_pointer()
            .items_center()
            .gap(px(10.))
            .text_color(color)
            .hover(|this| this.text_color(tokens.text_primary))
            .child(
                svg()
                    .path(self.icon.path())
                    .size(theme::NAV_ICON_SIZE)
                    .text_color(color)
                    .group_hover(NAV_LINK_GROUP, |this| {
                        this.text_color(tokens.text_primary)
                    }),
            )
            .when(!self.caption.is_empty(), |this| {
                this.child(self.caption.clone())
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
