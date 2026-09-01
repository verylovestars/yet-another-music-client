//! The per-track context menu a [`crate::TrackRow`]'s ellipsis opens
//! (design: `Board - TrackRow States`, `MENU OPEN`, and
//! `Board - Context Menus` note 7).

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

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
pub struct TrackMenuItem {
    id: ElementId,
    icon: AppIcon,
    label: SharedString,
    group: u8,
    on_click: ClickHandler,
}

impl TrackMenuItem {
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

    /// The group this item belongs to. Read by [`TrackRowMenu`] to place the
    /// dividers, and by the tests that assert an absent group leaves no rule.
    pub fn group(&self) -> u8 {
        self.group
    }
}

/// The popup itself: a surface, and the items the caller could wire.
///
/// Stateless, like every widget in this crate. Whether it is drawn at all is
/// the caller's `menu_open`, and it is the caller that closes it — this type
/// knows only how to draw a list of actions.
#[derive(IntoElement)]
pub struct TrackRowMenu {
    items: Vec<TrackMenuItem>,
}

impl TrackRowMenu {
    pub fn new(items: Vec<TrackMenuItem>) -> Self {
        Self { items }
    }

    /// Whether the menu has anything to draw.
    ///
    /// A menu whose every action was left unwired is not an empty popup, it is
    /// no popup: the row that would open it draws no ellipsis either, which is
    /// the same rule the trailing control follows.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

impl RenderOnce for TrackRowMenu {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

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

        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(group: u8) -> TrackMenuItem {
        TrackMenuItem::new("i", AppIcon::Heart, "Нравится", group, |_, _, _| {})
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
        assert!(TrackRowMenu::new(Vec::new()).is_empty());
        assert!(!TrackRowMenu::new(vec![item(1)]).is_empty());
    }

    /// The group is carried on the item rather than inferred from its position,
    /// so reordering the wired actions cannot silently move a rule.
    #[test]
    fn an_item_carries_its_own_group() {
        assert_eq!(item(3).group(), 3);
    }
}
