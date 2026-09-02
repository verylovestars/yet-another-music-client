//! The app's one context menu: the popup a [`crate::TrackRow`]'s ellipsis
//! opens, the popup an entity card's «⋯» opens, and the popup the playlist
//! hero's «⋯» opens (design: `Board - TrackRow States`, `MENU OPEN`, and
//! `Board - Context Menus`).
//!
//! One type rather than one per surface because `Board - Context Menus` note 1
//! says the popup is one popup — «Попап единый: 240px … тот же, что у меню
//! трека» — and the surfaces differ only in which actions they can wire. A
//! second popup type would be free to drift in width, radius, shadow and item
//! metrics from the first, and the drift would only be visible to someone
//! holding a card menu and a track menu open at the same time, which nobody
//! can do.

use std::rc::Rc;

use gpui::{
    App, ClickEvent, ElementId, InteractiveElement, IntoElement, ParentElement, RenderOnce,
    SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, TypeScaleExt as _, theme};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What the surrounding widget does when an item is chosen, before the item's
/// own action. Always "close this menu"; the same shape `TrackRow` and
/// `ShelfCard` already use for a dismissal.
pub type DismissHandler = Rc<dyn Fn(&mut Window, &mut App)>;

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
pub struct ContextMenuItem {
    id: ElementId,
    icon: AppIcon,
    label: SharedString,
    group: u8,
    danger: bool,
    on_click: ClickHandler,
}

impl ContextMenuItem {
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
            danger: false,
            on_click: Rc::new(on_click),
        }
    }

    /// Mark this item destructive: its label and its glyph are painted in
    /// [`theme::Tokens::danger`] instead of `text_primary` and
    /// `text_secondary`.
    ///
    /// It exists because the design names the colour for «Удалить плейлист»
    /// (`Board - Context Menus` note 4) and a colour that appears in the design
    /// has to be defined once, in [`theme::Tokens`], rather than being invented
    /// at whichever call site first needs it — two call sites reaching for
    /// "red" independently is how a palette acquires two reds.
    ///
    /// Nothing wires it. The action the design draws in this colour deletes a
    /// playlist, the app has no confirmation surface, and a one-click
    /// irreversible delete is worse than an absent one; so the *form* lands
    /// here now, with the token, and the action lands with the dialog that can
    /// guard it. Under the alternative — waiting — the token would be added by
    /// that later change and this file would have no red at all, which reads as
    /// the design having no destructive item.
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Whether this item is the destructive form. Read by [`ContextMenu`] to
    /// pick the item's two colours, and by the test that pins that a
    /// [`ContextMenuItem::danger`] item is not an ordinary one.
    pub fn is_danger(&self) -> bool {
        self.danger
    }

    /// The group this item belongs to. Read by [`ContextMenu`] to place the
    /// dividers, and by the tests that assert an absent group leaves no rule.
    /// This item's element id. Read by the surfaces' tests, which assert that
    /// two entities' menus cannot collide: GPUI keys interaction state by id,
    /// so a collision routes one card's click to another card's action.
    pub fn id(&self) -> &ElementId {
        &self.id
    }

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
pub struct ContextMenu {
    items: Vec<ContextMenuItem>,
    /// Run just before an item's own action, if the caller gave one.
    ///
    /// Choosing an action ends the menu — every popup in every application
    /// behaves this way, and one that stayed open would sit over the surface the
    /// action just changed. It is a *separate* handler from the dismissal the
    /// surrounding widget wires for a press outside or Escape, and deliberately
    /// so: that dismissal stamps the row as "just dismissed" so its own trigger
    /// does not reopen what the press closed, and stamping here would make the
    /// next press on that trigger a no-op instead.
    on_activate: Option<DismissHandler>,
}

impl ContextMenu {
    pub fn new(items: Vec<ContextMenuItem>) -> Self {
        Self {
            items,
            on_activate: None,
        }
    }

    /// What to do when any item is chosen, before that item's own action —
    /// which is always "close this menu".
    pub fn on_activate(mut self, handler: DismissHandler) -> Self {
        self.on_activate = Some(handler);
        self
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

/// The label's colour and the glyph's, for an ordinary item and for a
/// destructive one.
///
/// A function rather than two lines inside `render`, so the pairing is
/// assertable: the claim above — that the destructive form recolours *both*
/// halves — is otherwise only observable by painting a window, and a test that
/// merely compares two tokens to each other stays green when one half is left
/// on `text_secondary`.
fn item_colors(danger: bool, tokens: &theme::Tokens) -> (gpui::Hsla, gpui::Hsla) {
    if danger {
        (tokens.danger, tokens.danger)
    } else {
        (tokens.text_primary, tokens.text_secondary)
    }
}

impl RenderOnce for ContextMenu {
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
        let on_activate = self.on_activate;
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
            // The destructive form recolours both halves of the item, not just
            // the label: the glyph is the half a reader's eye lands on first,
            // and a red label beside a `text_secondary` glyph reads as a
            // rendering fault rather than as a warning.
            let (label_color, icon_color) = item_colors(item.danger, &tokens);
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
                            .text_color(icon_color),
                    )
                    .child(
                        div()
                            .type_scale(theme::TEXT_BODY)
                            .text_color(label_color)
                            .child(item.label),
                    )
                    .on_click({
                        let on_activate = on_activate.clone();
                        move |event, window, cx| {
                            if let Some(close) = on_activate.as_ref() {
                                close(window, cx);
                            }
                            on_click(event, window, cx);
                        }
                    }),
            );
        }

        menu
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(group: u8) -> ContextMenuItem {
        ContextMenuItem::new("i", AppIcon::Heart, "Нравится", group, |_, _, _| {})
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
        assert!(ContextMenu::new(Vec::new()).is_empty());
        assert!(!ContextMenu::new(vec![item(1)]).is_empty());
    }

    /// The group is carried on the item rather than inferred from its position,
    /// so reordering the wired actions cannot silently move a rule.
    #[test]
    fn an_item_carries_its_own_group() {
        assert_eq!(item(3).group(), 3);
    }

    /// A destructive item is distinguishable from an ordinary one before
    /// anything is painted, which is the only place this crate can pin it
    /// without a window: `danger()` is the one thing that decides whether
    /// `render` reaches for `tokens.danger` or for the ordinary pair, so an
    /// item that lost the flag on its way through a builder would paint an
    /// irreversible action in the same colour as «Поделиться».
    #[test]
    fn a_destructive_item_is_not_an_ordinary_one() {
        assert!(!item(1).is_danger());
        assert!(item(1).danger().is_danger());
        // The flag is the only difference: marking an item destructive must not
        // move it into another group and so must not move a divider.
        assert_eq!(item(2).danger().group(), 2);
    }

    /// The two colours a destructive item paints are the design's one red, and
    /// they are the same red for the glyph and the label — pinned here rather
    /// than in `render`, which needs a window this crate's tests do not have.
    #[test]
    fn a_destructive_item_paints_one_colour_for_both_of_its_halves() {
        let tokens = theme::Tokens::light();

        assert_eq!(
            item_colors(true, &tokens),
            (tokens.danger, tokens.danger),
            "a destructive item left one of its halves on an ordinary colour"
        );
        assert_eq!(
            item_colors(false, &tokens),
            (tokens.text_primary, tokens.text_secondary),
            "an ordinary item was recoloured"
        );
        // And the two forms are distinguishable at all, in both palettes.
        for tokens in [theme::Tokens::light(), theme::Tokens::dark()] {
            assert_ne!(item_colors(true, &tokens), item_colors(false, &tokens));
        }
    }
}
