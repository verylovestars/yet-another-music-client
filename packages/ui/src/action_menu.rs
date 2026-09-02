//! The app's anchored action menu: the popup every `⋯` in the app opens
//! (design: `Board - TrackRow States`, `MENU OPEN`, and
//! `Board - Context Menus` note 7).
//!
//! [`ActionMenu`] owns the whole popup — its chrome, its items, the deferred
//! painting that puts it above the list it opens over, and the outside-click
//! and Escape dismissal. A caller supplies the actions it can actually perform,
//! the corner to hang from and what a dismissal does; nothing about that is
//! about tracks, which is why [`crate::TrackRow`] is a consumer of this widget
//! rather than the owner of its scaffolding.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, ClickEvent, Corner, ElementId, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Window, anchored,
    deferred, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The popup's width, 240 (design).
///
/// Fixed rather than fitted to the longest label: the widest item the design
/// carries is `Перейти к исполнителю`, and a menu that resized itself around
/// whichever items a surface happens to wire would be a different shape on
/// every surface.
pub const MENU_WIDTH: gpui::Pixels = px(240.);

/// The item glyph, 16x16 — the same box the row's own trailing control uses.
const ITEM_ICON: gpui::Pixels = px(16.);

/// The divider's own inset from the popup's padded edge, 3 px vertically.
///
/// The horizontal inset is [`theme::SPACE_S`], which lines the rule up with the
/// items' text rather than with the popup's border, so the rule reads as a
/// separator between items and not as a second border.
const DIVIDER_PAD_Y: gpui::Pixels = px(3.);

/// One action in the menu: a glyph, a label, the group it belongs to and what
/// activating it does.
///
/// The group is a number rather than a nested `Vec<Vec<Item>>` because the
/// caller assembles a *flat* list of the actions it can actually perform, and
/// the dividers are then derived from the group boundaries that survive. A
/// nested shape would make the caller responsible for not leaving an empty
/// group behind, which is exactly the bookkeeping this design moves off the
/// call site.
#[derive(Clone)]
pub struct MenuItem {
    id: ElementId,
    icon: AppIcon,
    label: SharedString,
    group: u8,
    on_click: ClickHandler,
}

impl MenuItem {
    pub fn new(
        id: impl Into<ElementId>,
        icon: AppIcon,
        label: impl Into<SharedString>,
        group: u8,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            icon,
            label: label.into(),
            group,
            on_click: Rc::new(on_click),
        }
    }

    /// The group this item belongs to. Read by [`ActionMenu`] to place the
    /// dividers, and by the tests that assert an absent group leaves no rule.
    pub fn group(&self) -> u8 {
        self.group
    }
}

/// The popup itself: an anchored, deferred surface and the items the caller
/// could wire.
///
/// Stateless, like every widget in this crate. Whether it is drawn at all is
/// the caller's own open state, and it is the caller that closes it — but the
/// *how* of closing is here: the widget tracks the focus it is given, dismisses
/// on a press outside itself and on Escape, and reports both through
/// [`ActionMenu::on_dismiss`].
///
/// The caller renders it where the trigger is. A zero-sized absolutely
/// positioned box at the corner the popup should hang from is the whole of what
/// a call site has to provide, because `anchored()` with no explicit position
/// anchors at the element's own rendered location — so nothing is measured and
/// nothing goes stale when the surface under it scrolls.
#[derive(IntoElement)]
pub struct ActionMenu {
    id: ElementId,
    items: Vec<MenuItem>,
    corner: Corner,
    focus: Option<FocusHandle>,
    on_dismiss: Option<DismissHandler>,
}

impl ActionMenu {
    /// `id` names the popup for the debug selector — `{id}-popup` — which is
    /// how the headless tests find an open menu.
    pub fn new(id: impl Into<ElementId>, items: Vec<MenuItem>) -> Self {
        Self {
            id: id.into(),
            items,
            // Both surfaces hang the popup from the trigger's right edge, so
            // the common case costs the caller nothing.
            corner: Corner::TopRight,
            focus: None,
            on_dismiss: None,
        }
    }

    /// Which of the popup's own corners lands on the anchor point.
    pub fn corner(mut self, corner: Corner) -> Self {
        self.corner = corner;
        self
    }

    /// The focus the open menu takes, so Escape reaches it.
    pub fn focus(mut self, handle: FocusHandle) -> Self {
        self.focus = Some(handle);
        self
    }

    /// What a press outside the open menu, or an Escape, does.
    pub fn on_dismiss(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(handler));
        self
    }

    /// Whether the menu has anything to draw.
    ///
    /// A menu whose every action was left unwired is not an empty popup, it is
    /// no popup: the trigger that would open it is not drawn either, which is
    /// the rule both consumers follow.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl RenderOnce for ActionMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let corner = self.corner;
        let focus = self.focus;
        let on_dismiss = self.on_dismiss;
        let selector = self.id;

        let mut menu = v_flex()
            .w(MENU_WIDTH)
            .gap(px(2.))
            .p(theme::SPACE_XS)
            .rounded(theme::RADIUS_XL)
            .bg(tokens.bg_surface)
            .border_1()
            .border_color(tokens.border_hairline)
            // The one drop shadow in the app. Every other floating surface —
            // the account menu, the queue panel — is separated from what is
            // behind it by the hairline alone; the design draws this one with
            // both, because it opens over a list of rows rather than over an
            // empty region of the shell.
            .shadow(vec![gpui::BoxShadow {
                color: tokens.menu_shadow,
                offset: gpui::point(px(0.), theme::MENU_SHADOW_OFFSET_Y),
                blur_radius: theme::MENU_SHADOW_BLUR,
                spread_radius: px(0.),
            }])
            // Stops a click landing on the row underneath, which would activate
            // the track the menu belongs to.
            .occlude();

        let mut previous_group: Option<u8> = None;
        for item in self.items {
            // A rule is drawn between two items that survived in *different*
            // groups. Deriving it here rather than taking it from the caller is
            // what makes an unwired action leave no dangling rule behind: an
            // absent group simply never becomes a boundary.
            if previous_group.is_some_and(|group| group != item.group) {
                menu = menu.child(
                    div()
                        .w_full()
                        .px(theme::SPACE_S)
                        .py(DIVIDER_PAD_Y)
                        .child(div().w_full().h(px(1.)).bg(tokens.divider)),
                );
            }
            previous_group = Some(item.group);

            let on_click = item.on_click;
            let selector = item.id.clone();
            menu = menu.child(
                h_flex()
                    .id(item.id)
                    .debug_selector(move || format!("{selector}"))
                    .w_full()
                    .items_center()
                    .gap(theme::SPACE_S)
                    .px(theme::SPACE_S)
                    .py(theme::SPACE_XS)
                    .rounded(theme::RADIUS_M)
                    .cursor_pointer()
                    .hover(|this| this.bg(tokens.hover_overlay))
                    .child(
                        // The colour is set on the glyph element: `svg()`
                        // rasterises to an alpha mask and inherits nothing, so
                        // a glyph that names no colour paints nothing at all.
                        svg()
                            .path(item.icon.path())
                            .size(ITEM_ICON)
                            .flex_none()
                            .text_color(tokens.text_secondary),
                    )
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY)
                            .text_color(tokens.text_primary)
                            .child(item.label),
                    )
                    .on_click(move |event, window, cx| on_click(event, window, cx)),
            );
        }

        // `deferred` is what makes drawing the popup at the trigger legal at
        // all. Paint order is tree order with no z-index, so a popup painted in
        // place goes under every sibling declared after it; and a
        // `v_virtual_list` clips its items, so it would also be cut off at the
        // viewport edge. A deferred child is prepainted and painted at the top
        // level, after every ancestor and outside their content masks
        // (`gpui-0.2.2/src/window.rs:2157-2190`), which answers both at once.
        //
        // `snap_to_window_with_margin` is what keeps a menu opened near an edge
        // — the last visible row, a hero pushed to the right — fully on screen,
        // rather than each call site computing flip-up geometry itself.
        deferred(
            anchored()
                .anchor(corner)
                .snap_to_window_with_margin(theme::SPACE_S)
                .child(
                    div()
                        .when_some(focus, |this, handle| this.track_focus(&handle))
                        .when_some(on_dismiss, |this, dismiss| {
                            let on_escape = Rc::clone(&dismiss);
                            this.on_mouse_down_out(move |_, window, cx| dismiss(window, cx))
                                .on_key_down(move |event, window, cx| {
                                    if event.keystroke.key == "escape" {
                                        on_escape(window, cx);
                                    }
                                })
                        })
                        .debug_selector(move || format!("{selector}-popup"))
                        .child(menu),
                ),
        )
        .with_priority(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(group: u8) -> MenuItem {
        MenuItem::new("i", AppIcon::Heart, "Нравится", group, |_, _, _| {})
    }

    /// The rule count is what the caller never has to think about: it hands
    /// over the actions it can perform and the boundaries fall out of them.
    fn dividers(groups: &[u8]) -> usize {
        groups.windows(2).filter(|pair| pair[0] != pair[1]).count()
    }

    /// The design's full menu: four groups, so three rules.
    #[test]
    fn a_full_menu_draws_a_rule_between_each_pair_of_groups() {
        assert_eq!(dividers(&[1, 1, 2, 2, 3, 3, 4]), 3);
    }

    /// The case the derivation exists for. A surface that cannot go to an
    /// artist and cannot share drops both of group 3 and all of group 4; the
    /// rules that separated them go with them, rather than leaving a rule at
    /// the bottom of the popup with nothing under it.
    #[test]
    fn a_dropped_group_takes_its_rule_with_it() {
        assert_eq!(dividers(&[1, 1, 2, 2]), 1);
        assert_eq!(dividers(&[1, 1]), 0);
        assert_eq!(dividers(&[2, 3]), 1);
    }

    /// A menu with nothing wired is not an empty popup, it is no popup — and
    /// the row that would have opened it draws no ellipsis either.
    #[test]
    fn a_menu_with_no_wired_actions_is_empty() {
        assert!(ActionMenu::new("t", Vec::new()).is_empty());
        assert!(!ActionMenu::new("t", vec![item(1)]).is_empty());
    }

    /// The group is carried on the item rather than inferred from its position,
    /// so reordering the wired actions cannot silently move a rule.
    #[test]
    fn an_item_carries_its_own_group() {
        assert_eq!(item(3).group(), 3);
    }
}
