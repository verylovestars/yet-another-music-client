use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Corner, ElementId, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::input::{Input, InputState};
use gpui_component::popover::Popover;
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, Avatar, TypeScaleExt as _, theme};

use crate::model::{Route, Session, SignIn};
use crate::viewmodel::{AppVm, SessionVm, ThemeVm};

/// The only interface language the app ships. Stated rather than selected: there
/// is no message catalogue to switch to, so this is a fact about the app.
const LANGUAGE_VALUE: &str = "Русский";

/// Width of the popover. Wide enough for the verification URL line without
/// wrapping it into something unreadable.
const MENU_WIDTH: gpui::Pixels = px(268.);

/// The avatar and the account popover it opens.
///
/// The single entry point for identity and app-level settings. It holds no
/// session state of its own — it reads [`SessionVm`] and calls its commands.
pub struct AccountMenu {
    app: Entity<AppVm>,
    /// The paste-a-token fallback. Masked: a token is a secret even while the
    /// person who owns it is typing it.
    token_input: Entity<InputState>,
}

impl AccountMenu {
    pub fn new(app: Entity<AppVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("or paste an OAuth token")
                .masked(true)
        });

        Self { app, token_input }
    }

    /// Sign in with whatever was pasted. Validated by asking for account status,
    /// so a token that cannot fetch an account never becomes a session.
    fn submit_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).value().to_string();

        SessionVm::global(cx).update(cx, |session, cx| session.sign_in_with_token(&token, cx));
    }
}

impl Render for AccountMenu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the session here is the subscription: a sign-in or sign-out
        // notifies the ViewModel and this avatar re-renders to match, with no
        // navigation and no restart.
        let session_vm = SessionVm::global(cx);
        let session = session_vm.read(cx).session().clone();
        let tokens = theme::tokens(cx);
        let initials = session_vm.read(cx).account_initials();
        // Which mode is in effect, so the Appearance row reports what the app
        // actually resolved rather than a default. The menu reads the mode and
        // owns neither it nor the command that changes it.
        let theme_mode = ThemeVm::global(cx).read(cx).mode();

        let this = cx.entity();
        let app_vm = self.app.clone();
        let token_input = self.token_input.clone();

        Popover::new("account-menu")
            // The avatar sits at the bottom of the rail, so the menu hangs from
            // its bottom edge and opens upward and to the right.
            .anchor(Corner::BottomLeft)
            .overlay_closable(true)
            .trigger(
                // Initials on a `logo` circle once there is an account, and the
                // embedded placeholder otherwise. No Plus ring: the design draws
                // the rail avatar as a plain circle even for a Plus account, and
                // Plus is surfaced inside the popover instead.
                Avatar::new("account-avatar").initials(initials.unwrap_or_default()),
            )
            .content(move |_, _window, _cx| {
                let session = session.clone();
                let tokens = tokens;
                let this = this.clone();
                let session_vm = session_vm.clone();
                let app_vm = app_vm.clone();

                v_flex()
                    .w(MENU_WIDTH)
                    .py(theme::SPACE_XS)
                    .bg(tokens.bg_surface)
                    .type_scale(theme::TEXT_BODY)
                    .text_color(tokens.text_primary)
                    .child(identity(
                        &session,
                        &session_vm,
                        &token_input,
                        &this,
                        &tokens,
                    ))
                    .child(
                        div()
                            .w_full()
                            .h(px(1.))
                            .my(theme::SPACE_XS)
                            .bg(tokens.divider),
                    )
                    .child({
                        let app_vm = app_vm.clone();
                        row(
                            "menu-settings",
                            AppIcon::Settings,
                            "Settings",
                            None,
                            &tokens,
                        )
                        .on_click(move |_, _, cx| {
                            app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                        })
                    })
                    // Both rows now carry the live value as a trailing label and
                    // route to the real control on Настройки. There is one
                    // control per setting: the menu reports state it does not
                    // own, and the screen that owns it is one click away.
                    .child({
                        let app_vm = app_vm.clone();
                        row(
                            "menu-language",
                            AppIcon::Globe,
                            "Language",
                            Some(LANGUAGE_VALUE.into()),
                            &tokens,
                        )
                        .on_click(move |_, _, cx| {
                            app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                        })
                    })
                    .child({
                        let app_vm = app_vm.clone();
                        row(
                            "menu-appearance",
                            AppIcon::SunMoon,
                            "Appearance",
                            Some(theme_mode.label_neuter().into()),
                            &tokens,
                        )
                        .on_click(move |_, _, cx| {
                            app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                        })
                    })
            })
    }
}

/// The top of the menu: who you are, or an invitation to say so.
fn identity(
    session: &Session,
    session_vm: &Entity<SessionVm>,
    token_input: &Entity<InputState>,
    menu: &Entity<AccountMenu>,
    tokens: &theme::Tokens,
) -> impl IntoElement {
    let block = v_flex()
        .w_full()
        .gap(theme::SPACE_XS)
        .px(theme::SPACE_S)
        .pb(theme::SPACE_XS);

    match session {
        Session::Anonymous | Session::Failed(_) => {
            let vm = session_vm.clone();
            let failure = session.failure();

            block
                .child(
                    div()
                        .type_scale(theme::TEXT_BODY_STRONG)
                        .child("Please sign in in account"),
                )
                .when_some(failure, |this, reason| {
                    this.child(
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_secondary)
                            .child(reason.message()),
                    )
                })
                .child(
                    h_flex()
                        .id("menu-login")
                        .mt(theme::SPACE_XS)
                        .w_full()
                        .items_center()
                        .justify_center()
                        .py(theme::SPACE_XS)
                        .rounded(theme::RADIUS_S)
                        .bg(tokens.accent)
                        .cursor_pointer()
                        .type_scale(theme::TEXT_BODY_STRONG)
                        // `accent` is theme-independent, so the ink on it must be
                        // too: the active `text_primary` resolves to #F2F0EC in
                        // dark and gives about 1.5:1 on the yellow. The design
                        // makes the same call for the play glyph (§9).
                        .text_color(theme::Tokens::light().text_primary)
                        .hover(|this| this.opacity(0.9))
                        .child(if failure.is_some() {
                            "Try again"
                        } else {
                            "Login"
                        })
                        .on_click(move |_, _, cx| {
                            vm.update(cx, |session, cx| session.sign_in(cx));
                        }),
                )
                // The documented fallback for when the device flow will not
                // complete. Costs one field and rescues every user it breaks for.
                .child(
                    v_flex()
                        .mt(theme::SPACE_XS)
                        .w_full()
                        .gap(theme::SPACE_XS)
                        .child(Input::new(token_input))
                        .child(
                            h_flex()
                                .id("menu-use-token")
                                .w_full()
                                .items_center()
                                .justify_center()
                                .py(theme::SPACE_XS)
                                .rounded(theme::RADIUS_S)
                                .cursor_pointer()
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_secondary)
                                .hover(|this| this.bg(tokens.hover_overlay))
                                .child("Use this token")
                                .on_click({
                                    let menu = menu.clone();
                                    move |_, _, cx| {
                                        menu.update(cx, |menu, cx| menu.submit_token(cx));
                                    }
                                }),
                        ),
                )
                .into_any_element()
        }

        Session::Authenticating(progress) => block
            .child(
                div()
                    .type_scale(theme::TEXT_BODY_STRONG)
                    .child("Signing in…"),
            )
            .child(match progress {
                SignIn::Starting => div()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_secondary)
                    .child("Contacting Yandex…")
                    .into_any_element(),

                SignIn::AwaitingConfirmation {
                    user_code,
                    verification_url,
                } => v_flex()
                    .gap(theme::SPACE_XS)
                    .child(
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_secondary)
                            .child(format!("Open {verification_url} and enter this code:")),
                    )
                    .child(
                        div()
                            .px(theme::SPACE_XS)
                            .py(theme::SPACE_XS)
                            .rounded(theme::RADIUS_S)
                            .bg(tokens.hover_overlay)
                            .type_scale(theme::TEXT_BODY_STRONG)
                            .child(user_code.clone()),
                    )
                    .into_any_element(),
            })
            .into_any_element(),

        Session::Authenticated(account) => {
            let vm = session_vm.clone();
            let label = account.summary().label().unwrap_or("Signed in").to_string();

            block
                .child(div().type_scale(theme::TEXT_BODY_STRONG).child(label))
                .child(
                    h_flex()
                        .id("menu-sign-out")
                        .mt(theme::SPACE_XS)
                        .w_full()
                        .items_center()
                        .gap(theme::SPACE_XS)
                        .px(theme::SPACE_XS)
                        .py(theme::SPACE_XS)
                        .rounded(theme::RADIUS_S)
                        .cursor_pointer()
                        .hover(|this| this.bg(tokens.hover_overlay))
                        .child(
                            svg()
                                .path(AppIcon::LogOut.path())
                                .size(px(16.))
                                .text_color(tokens.text_secondary),
                        )
                        .child("Sign out")
                        .on_click(move |_, _, cx| {
                            vm.update(cx, |session, cx| session.sign_out(cx));
                        }),
                )
                .into_any_element()
        }
    }
}

/// One activatable line in the menu, with an optional trailing value.
///
/// The value is the row's current setting, read live by the caller inside the
/// popover's `content` closure. Read outside it, the value would be captured
/// when the *trigger* rendered and would go stale the moment the setting changed
/// with the menu open.
fn row(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    value: Option<SharedString>,
    tokens: &theme::Tokens,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .w_full()
        .items_center()
        .gap(theme::SPACE_XS)
        .px(theme::SPACE_S)
        .py(theme::SPACE_XS)
        .cursor_pointer()
        .hover(|this| this.bg(tokens.hover_overlay))
        .child(
            // Every svg sets its own text colour: GPUI tints an svg with the
            // colour computed on the element itself and inherits nothing, so an
            // svg without one paints nothing at all.
            svg()
                .path(icon.path())
                .size(px(16.))
                .text_color(tokens.text_secondary),
        )
        // `min_w_0` so a long label shrinks rather than widening the popover
        // past the width the design gives it.
        .child(div().flex_1().min_w_0().child(label.into()))
        .when_some(value, |this, value| {
            this.child(
                div()
                    .flex_none()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_tertiary)
                    .child(value),
            )
        })
}
