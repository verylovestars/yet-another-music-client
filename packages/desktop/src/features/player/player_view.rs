use gpui::{
    ClickEvent, Context, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Pixels, Render, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, FlexExt as _, theme};

use crate::model::PlayState;
use crate::viewmodel::PlayerVm;

/// The transport bar pinned to the bottom of the window.
///
/// Holds no transport state of its own: `play_state` lives on [`PlayerVm`] so
/// that surfaces other than this bar can read and drive it.
pub struct Player {
    vm: Entity<PlayerVm>,
}

impl Player {
    pub fn new(vm: Entity<PlayerVm>) -> Self {
        Self { vm }
    }

    fn toggle_play(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        // The command owns both the mutation and the notify. Updating a
        // *different* entity from inside this one's context is not re-entrant.
        self.vm.update(cx, |vm, cx| vm.toggle_play(cx));
    }
}

/// A transport control: a transparent hit target around a tinted glyph.
///
/// GPUI's `svg` paints with its own computed text colour rather than inheriting
/// one, so the tint is applied to the glyph and not to the surrounding button.
fn control(
    id: impl Into<ElementId>,
    icon: AppIcon,
    size: Pixels,
    color: impl Into<gpui::Hsla>,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .p(px(12.))
        .flex_none()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .opacity(0.9)
        .hover(|this| this.opacity(1.))
        .child(svg().path(icon.path()).size(size).text_color(color))
}

impl Render for Player {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the ViewModel here is the subscription: it registers `vm` as a
        // dependency of the window, so `toggle_play`'s notify redraws this bar
        // without an explicit observation. `PlayState` is `Copy`, so the borrow
        // on the context ends on this line rather than spanning the builder.
        let play_state = self.vm.read(cx).play_state();

        let play_icon = match play_state {
            PlayState::Paused => AppIcon::PlayFilled,
            PlayState::Playing => AppIcon::PauseFilled,
        };

        h_flex()
            .id("player")
            .size_full()
            .items_center()
            .justify_between()
            .px(theme::SPACE_XS)
            .rounded(theme::RADIUS_M)
            .bg(theme::player_background())
            .child(
                // Cover art and track description.
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(theme::SPACE_XS)
                    .pr(theme::SPACE_L)
                    .child(
                        div()
                            .flex_none()
                            .size(theme::COVER_SIZE)
                            .rounded(theme::RADIUS_S)
                            .bg(theme::cover_placeholder()),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_size(theme::FONT_SIZE_HEADLINE_XS)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::player_title())
                                    .child("Title"),
                            )
                            .child(
                                div()
                                    .text_size(px(12.25))
                                    .text_color(theme::player_artist())
                                    .child("Artist"),
                            ),
                    ),
            )
            .child(
                // Transport controls.
                h_flex()
                    .flex_n(2.)
                    .items_center()
                    .justify_center()
                    .gap(theme::SPACE_XS)
                    .pl(theme::SPACE_XS)
                    .child(control(
                        "previous",
                        AppIcon::Previous,
                        theme::ICON_SIZE_XXS,
                        theme::player_artist(),
                    ))
                    .child(
                        control("play-pause", play_icon, theme::ICON_SIZE, theme::primary())
                            .on_click(cx.listener(Self::toggle_play)),
                    )
                    .child(control(
                        "next",
                        AppIcon::Next,
                        theme::ICON_SIZE_XXS,
                        theme::player_artist(),
                    )),
            )
            // `#player .meta` — reserved for the volume/queue cluster.
            .child(h_flex().flex_1())
    }
}
