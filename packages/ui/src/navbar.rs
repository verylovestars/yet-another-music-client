use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, ClickEvent, ElementId, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RenderOnce, StatefulInteractiveElement, Styled, StyledImage, Window, div, img,
    px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, theme};

/// The app icon mark drawn at the top of the rail (design §2).
///
/// A full-colour SVG with gradients, so it goes through `img()` rather than
/// `svg()`: the latter is an alpha mask tinted by `text_color`, which would
/// flatten the mark to a single colour.
const APP_ICON: &str = "images/app-icon.svg";
/// Logo size (design §2).
const LOGO_SIZE: gpui::Pixels = px(28.);
/// Gap between the logo and the destination list (design §2).
const LOGO_GAP: gpui::Pixels = px(26.);
/// Gap between destinations (design §2).
const ITEM_GAP: gpui::Pixels = px(6.);
/// Inset at the bottom of the rail (design §2).
const RAIL_BOTTOM_INSET: gpui::Pixels = px(14.);

/// The icon rail down the left edge of the window.
///
/// Two groups distributed by `justify_between`: the logo and the destinations at
/// the top, the account control at the bottom. There is no scroll container —
/// the rail holds every route the app has, four items of 38 px with three 6 px
/// gaps, inside a rail that is never shorter than about 364 px.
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
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        v_flex()
            .flex_none()
            .w(theme::NAVBAR_WIDTH)
            .h_full()
            .pt(theme::NAVBAR_TOP_INSET)
            .pb(RAIL_BOTTOM_INSET)
            .items_center()
            .justify_between()
            .child(
                v_flex()
                    .flex_none()
                    .items_center()
                    .gap(LOGO_GAP)
                    .child(
                        img(APP_ICON)
                            .size(LOGO_SIZE)
                            .object_fit(ObjectFit::Contain),
                    )
                    .child(
                        v_flex()
                            .items_center()
                            .gap(ITEM_GAP)
                            .children(self.children),
                    ),
            )
            .when_some(self.account, |this, account| {
                this.child(div().flex_none().child(account))
            })
    }
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// Hover group, so the pill fills when anywhere in the item's width is hovered.
const NAV_RAIL_ITEM_GROUP: &str = "nav-rail-item";

/// Pill geometry (design §2).
const PILL_WIDTH: gpui::Pixels = px(44.);
const PILL_HEIGHT: gpui::Pixels = px(38.);

/// A single destination in the [`Navbar`] rail.
///
/// Three states, and the showing one is a *filled pill* rather than a darker
/// icon: the design's note is that `#666666 → #1A1A1A` is too weak on a light
/// shell (§9). Hover fills the pill more faintly and leaves the icon alone, so
/// it cannot be mistaken for the showing destination.
#[derive(IntoElement)]
pub struct NavRailItem {
    id: ElementId,
    icon: AppIcon,
    active: bool,
    on_click: Option<ClickHandler>,
}

impl NavRailItem {
    pub fn new(id: impl Into<ElementId>, icon: AppIcon) -> Self {
        Self {
            id: id.into(),
            icon,
            active: false,
            on_click: None,
        }
    }

    /// Marks this destination as the one showing.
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

impl RenderOnce for NavRailItem {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let active = self.active;

        let (pill_fill, icon_color) = if active {
            (tokens.surface_raise, tokens.text_primary)
        } else {
            (tokens.transparent, tokens.text_secondary)
        };

        h_flex()
            .id(self.id)
            .group(NAV_RAIL_ITEM_GROUP)
            .flex_none()
            .w(theme::NAVBAR_WIDTH)
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(
                h_flex()
                    .flex_none()
                    .w(PILL_WIDTH)
                    .h(PILL_HEIGHT)
                    .items_center()
                    .justify_center()
                    .rounded(theme::RADIUS_L)
                    .bg(pill_fill)
                    // Hover is the *third* state, not a preview of the showing
                    // one: a fainter fill, and the icon does not change. A
                    // hovered showing destination keeps its own fill, because
                    // stacking the two washes reads as neither.
                    .when(!active, |this| {
                        this.group_hover(NAV_RAIL_ITEM_GROUP, |this| this.bg(tokens.hover_overlay))
                    })
                    .child(
                        svg()
                            .path(self.icon.path())
                            .size(theme::NAV_ICON_SIZE)
                            .text_color(icon_color),
                    ),
            )
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}
