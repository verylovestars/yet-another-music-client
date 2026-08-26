use gpui::prelude::FluentBuilder as _;
use gpui::{
    ClickEvent, Context, ElementId, Entity, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, StatefulInteractiveElement, Styled, Window, div, px, rgba, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, FlexExt as _, TypeScaleExt as _, theme};

use crate::model::{PlayState, PlaybackNotice};
use crate::viewmodel::{PlayerVm, SessionVm};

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

        // Capability is re-read whenever the transport starts, so the notice
        // reflects the current session rather than a verdict from an older one.
        // With no track in hand there is nothing to ask about.
        let Some(track_id) = self.vm.read(cx).track().map(|track| track.id.clone()) else {
            return;
        };

        SessionVm::global(cx).update(cx, |session, cx| session.evaluate_playback(&track_id, cx));
    }

    fn sign_in(&mut self, _: &ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
    }
}

/// The constraint on the current track, shown before the preview runs out
/// rather than when it does.
///
/// Reaching the end of a preview is an expected limit, so this is an
/// explanation, not an error, and the transport stays interactive behind it.
fn constraint_notice(notice: &PlaybackNotice, tokens: &theme::Tokens) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id("playback-constraint")
        // `min_w_0` is what lets this shrink below the text's intrinsic width, so
        // a long message wraps inside the bar instead of running off its edge.
        .min_w_0()
        .max_w(px(320.))
        .items_center()
        .gap(theme::SPACE_XS)
        .px(theme::SPACE_XS)
        .py(theme::SPACE_XS)
        .rounded(theme::RADIUS_S)
        // The guest notice pill, which the design records as a deliberate
        // literal rather than a token (§8).
        .bg(rgba(0xFFFFFF1F))
        .type_scale(theme::TEXT_MICRO)
        .text_color(tokens.text_on_dark_dim)
        .child(div().flex_1().min_w_0().child(notice.message.clone()))
        // Never a dead end: when signing in would lift the limit, the notice is
        // itself the way there.
        .when(notice.sign_in_resolves, |this| {
            this.cursor_pointer()
                .hover(|this| this.opacity(0.85))
                .child(
                    svg()
                        .path(AppIcon::ArrowRight.path())
                        .size(px(12.))
                        .flex_none()
                        .text_color(tokens.text_on_dark_dim),
                )
        })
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

        // Reading the session here too. The global holds the *entity*, and it is
        // reading that entity that subscribes this bar to it — a global's own
        // value is not tracked. When the session becomes Authenticated the
        // notice is re-derived and disappears if it no longer applies.
        let notice = SessionVm::global(cx).read(cx).playback_notice();
        let tokens = theme::tokens(cx);

        // The bar's own copy and its empty state belong to
        // `player-bar-redesign`; this only shows the track a surface handed over.
        let (title, artist) = match self.vm.read(cx).track() {
            Some(track) => (track.title.clone(), track.artists.clone()),
            None => ("Title".to_string(), "Artist".to_string()),
        };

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
            .bg(tokens.bg_player)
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
                            .bg(tokens.cover_placeholder),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .justify_center()
                            .overflow_hidden()
                            .child(
                                div()
                                    .type_scale(theme::TEXT_BODY_STRONG)
                                    .text_color(tokens.text_on_dark)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_on_dark_dim)
                                    .child(artist),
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
                    // Every glyph is sized at its use site (§8): the design
                    // gives no generic icon size.
                    .child(control(
                        "previous",
                        AppIcon::SkipBack,
                        px(18.),
                        tokens.text_on_dark_dim,
                    ))
                    .child(
                        control("play-pause", play_icon, px(16.), tokens.accent)
                            .on_click(cx.listener(Self::toggle_play)),
                    )
                    .child(control(
                        "next",
                        AppIcon::SkipForward,
                        px(18.),
                        tokens.text_on_dark_dim,
                    )),
            )
            // `#player .meta` — the constraint notice, and eventually the
            // volume/queue cluster.
            .child(h_flex().flex_1().items_center().justify_end().when_some(
                notice,
                |this, notice| {
                    let resolves = notice.sign_in_resolves;

                    this.child(
                        constraint_notice(&notice, &tokens).when(resolves, |notice| {
                            notice.on_click(cx.listener(Self::sign_in))
                        }),
                    )
                },
            ))
    }
}
