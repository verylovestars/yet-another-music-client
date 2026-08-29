//! The empty state the design draws for "nothing here" and for "we could not
//! find out" (§12.4).

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, IntoElement, ParentElement, Pixels, RenderOnce, SharedString, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};

use crate::{AppIcon, PillButton, TypeScaleExt as _, theme};

/// The circle behind the icon, and the icon in it (§12.4).
const HALO: Pixels = px(56.);
const ICON: Pixels = px(24.);

/// The width the detail line wraps at (§12.4).
///
/// A measure, not a maximum that happens to be reached: a single sentence run
/// across a 1100 px window is not the shape the design draws, and centring it
/// would make it worse rather than better.
const DETAIL_WIDTH: Pixels = px(260.);

/// The vertical room the state takes when the body around it is taller.
///
/// A minimum rather than `h_full`: these bodies sit inside a column that is
/// itself sized by its content, and a percentage height there resolves against
/// a parent with no height of its own and collapses.
const MIN_HEIGHT: Pixels = px(240.);

/// A halo, a title, an optional detail line and up to two actions, centred
/// (§12.4).
///
/// One component for both meanings the design gives it, and the caller says
/// which by what it passes: `search-x` and `heart` are states where nothing is
/// wrong, `cloud-off` with a retry is a state where something is. Nothing here
/// decides that — a component that guessed would eventually tell someone their
/// collection is empty because the network was down.
#[derive(IntoElement)]
pub struct EmptyState {
    icon: AppIcon,
    title: SharedString,
    detail: Option<SharedString>,
    actions: Vec<PillButton>,
}

impl EmptyState {
    pub fn new(icon: AppIcon, title: impl Into<SharedString>) -> Self {
        Self {
            icon,
            title: title.into(),
            detail: None,
            actions: Vec::new(),
        }
    }

    /// The supporting line under the title. Absent when the title says it all.
    pub fn detail(mut self, detail: impl Into<SharedString>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    /// One action. Called twice for the design's two-action form; not called at
    /// all when there is nothing to do, which builds no actions row rather than
    /// an empty one.
    pub fn action(mut self, action: PillButton) -> Self {
        self.actions.push(action);
        self
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let has_actions = !self.actions.is_empty();

        v_flex()
            .w_full()
            .min_h(MIN_HEIGHT)
            .gap(px(8.))
            .p(theme::SPACE_XL)
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex_none()
                    .size(HALO)
                    // The 6 px §12.4 draws between the halo and the title, on
                    // top of the column's own 8.
                    .mb(px(6.))
                    .rounded_full()
                    .bg(tokens.bg_sunken)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path(self.icon.path())
                            .size(ICON)
                            .text_color(tokens.text_tertiary),
                    ),
            )
            .child(
                div()
                    .type_scale(theme::TEXT_STATE_TITLE)
                    .text_color(tokens.text_primary)
                    .child(self.title),
            )
            .when_some(self.detail, |this, detail| {
                this.child(
                    div()
                        .w(DETAIL_WIDTH)
                        .text_center()
                        .type_scale(theme::TEXT_SMALL)
                        .line_height(px(12. * 1.45))
                        .text_color(tokens.text_secondary)
                        .child(detail),
                )
            })
            .when(has_actions, |this| {
                this.child(
                    h_flex()
                        .flex_none()
                        // The 8 px §12.4 draws above the actions, on top of the
                        // column's own 8.
                        .mt(px(8.))
                        .gap(theme::SPACE_S)
                        .children(self.actions),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing to do means no row, not an empty one: an actions row with no
    /// children still spends the gap above it.
    #[test]
    fn a_state_with_nothing_to_do_builds_no_actions_row() {
        let state = EmptyState::new(AppIcon::Heart, "пусто");

        assert!(state.actions.is_empty());
    }

    /// The two-action form the design draws for the collection and the failure
    /// specimens.
    #[test]
    fn a_state_carries_the_two_actions_the_design_draws() {
        let state = EmptyState::new(AppIcon::CloudOff, "не удалось")
            .detail("подробность")
            .action(PillButton::primary("retry", "Повторить"))
            .action(PillButton::secondary("downloads", "Загрузки"));

        assert_eq!(state.actions.len(), 2);
        assert!(state.detail.is_some());
    }
}
