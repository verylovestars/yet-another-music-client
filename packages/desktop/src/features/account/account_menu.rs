use gpui::prelude::FluentBuilder as _;
use gpui::{
    AppContext as _, Context, Corner, ElementId, Entity, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled, Window,
    div, px, svg,
};
use gpui_component::input::{Input, InputState};
use gpui_component::popover::Popover;
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, Avatar, theme};

use super::{StubPicker, appearance_options, language_options};
use crate::model::{Route, Session, SignIn};
use crate::viewmodel::{AppVm, SessionVm};

/// Width of the popover. Wide enough for the verification URL line without
/// wrapping it into something unreadable.
const MENU_WIDTH: gpui::Pixels = px(268.);

/// Which inline picker is expanded. Render-local: closing the menu forgets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Picker {
    Language,
    Appearance,
}

/// The avatar and the account popover it opens.
///
/// The single entry point for identity and app-level settings. It holds no
/// session state of its own — it reads [`SessionVm`] and calls its commands.
pub struct AccountMenu {
    app: Entity<AppVm>,
    /// The paste-a-token fallback. Masked: a token is a secret even while the
    /// person who owns it is typing it.
    token_input: Entity<InputState>,
    open_picker: Option<Picker>,
}

impl AccountMenu {
    pub fn new(app: Entity<AppVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("or paste an OAuth token")
                .masked(true)
        });

        Self {
            app,
            token_input,
            open_picker: None,
        }
    }

    /// Sign in with whatever was pasted. Validated by asking for account status,
    /// so a token that cannot fetch an account never becomes a session.
    fn submit_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).value().to_string();

        SessionVm::global(cx).update(cx, |session, cx| session.sign_in_with_token(&token, cx));
    }

    fn toggle_picker(&mut self, picker: Picker, cx: &mut Context<Self>) {
        self.open_picker = if self.open_picker == Some(picker) {
            None
        } else {
            Some(picker)
        };
        cx.notify();
    }
}

impl Render for AccountMenu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading the session here is the subscription: a sign-in or sign-out
        // notifies the ViewModel and this avatar re-renders to match, with no
        // navigation and no restart.
        let session_vm = SessionVm::global(cx);
        let session = session_vm.read(cx).session().clone();
        let open_picker = self.open_picker;

        let this = cx.entity();
        let app_vm = self.app.clone();
        let token_input = self.token_input.clone();

        Popover::new("account-menu")
            // The avatar sits at the bottom of the rail, so the menu hangs from
            // its bottom edge and opens upward and to the right.
            .anchor(Corner::BottomLeft)
            .overlay_closable(true)
            .trigger(
                Avatar::new("account-avatar")
                    // Anonymous renders the embedded placeholder, and the Plus
                    // ring is drawn only when the account actually holds Plus.
                    .plus(session.has_plus()),
            )
            .content(move |_, _window, _cx| {
                let session = session.clone();
                let this = this.clone();
                let session_vm = session_vm.clone();
                let app_vm = app_vm.clone();

                v_flex()
                    .w(MENU_WIDTH)
                    .py(theme::SPACE_XS)
                    .bg(theme::menu_background())
                    .text_size(theme::FONT_SIZE_BASE)
                    .text_color(theme::text_primary())
                    .child(identity(&session, &session_vm, &token_input, &this))
                    .child(
                        div()
                            .w_full()
                            .h(px(1.))
                            .my(theme::SPACE_XXS)
                            .bg(theme::divider()),
                    )
                    .child({
                        let app_vm = app_vm.clone();
                        row("menu-settings", AppIcon::Settings, "Settings", false).on_click(
                            move |_, _, cx| {
                                app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                            },
                        )
                    })
                    .child({
                        let this = this.clone();
                        row(
                            "menu-language",
                            AppIcon::Globe,
                            "Language",
                            open_picker == Some(Picker::Language),
                        )
                        .on_click(move |_, _, cx| {
                            this.update(cx, |menu, cx| menu.toggle_picker(Picker::Language, cx));
                        })
                    })
                    .when(open_picker == Some(Picker::Language), |this| {
                        this.child(
                            // Choosing an option deliberately does not call
                            // `gpui_component::set_locale`. The wiring is known;
                            // this change does not do it.
                            StubPicker::new("language-picker", language_options())
                                .selected("en")
                                .on_select(|_, _, _| {}),
                        )
                    })
                    .child({
                        let this = this.clone();
                        row(
                            "menu-appearance",
                            AppIcon::Appearance,
                            "Appearance",
                            open_picker == Some(Picker::Appearance),
                        )
                        .on_click(move |_, _, cx| {
                            this.update(cx, |menu, cx| menu.toggle_picker(Picker::Appearance, cx));
                        })
                    })
                    .when(open_picker == Some(Picker::Appearance), |this| {
                        this.child(
                            // Likewise: no `Theme::change` call.
                            StubPicker::new("appearance-picker", appearance_options())
                                .selected("light")
                                .on_select(|_, _, _| {}),
                        )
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
) -> impl IntoElement {
    let block = v_flex()
        .w_full()
        .gap(theme::SPACE_XXS)
        .px(theme::SPACE_S)
        .pb(theme::SPACE_XXS);

    match session {
        Session::Anonymous | Session::Failed(_) => {
            let vm = session_vm.clone();
            let failure = session.failure();

            block
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Please sign in in account"),
                )
                .when_some(failure, |this, reason| {
                    this.child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_secondary())
                            .child(reason.message()),
                    )
                })
                .child(
                    h_flex()
                        .id("menu-login")
                        .mt(theme::SPACE_XXS)
                        .w_full()
                        .items_center()
                        .justify_center()
                        .py(theme::SPACE_XS)
                        .rounded(theme::RADIUS_S)
                        .bg(theme::primary())
                        .cursor_pointer()
                        .font_weight(FontWeight::SEMIBOLD)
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
                        .mt(theme::SPACE_XXS)
                        .w_full()
                        .gap(theme::SPACE_XXS)
                        .child(Input::new(token_input))
                        .child(
                            h_flex()
                                .id("menu-use-token")
                                .w_full()
                                .items_center()
                                .justify_center()
                                .py(theme::SPACE_XXS)
                                .rounded(theme::RADIUS_XS)
                                .cursor_pointer()
                                .text_size(px(12.))
                                .text_color(theme::text_secondary())
                                .hover(|this| this.bg(theme::hover_overlay()))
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
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Signing in…"))
            .child(match progress {
                SignIn::Starting => div()
                    .text_size(px(12.))
                    .text_color(theme::text_secondary())
                    .child("Contacting Yandex…")
                    .into_any_element(),

                SignIn::AwaitingConfirmation {
                    user_code,
                    verification_url,
                } => v_flex()
                    .gap(theme::SPACE_XXS)
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::text_secondary())
                            .child(format!("Open {verification_url} and enter this code:")),
                    )
                    .child(
                        div()
                            .px(theme::SPACE_XS)
                            .py(theme::SPACE_XXS)
                            .rounded(theme::RADIUS_XS)
                            .bg(theme::hover_overlay())
                            .font_weight(FontWeight::BOLD)
                            .child(user_code.clone()),
                    )
                    .into_any_element(),
            })
            .into_any_element(),

        Session::Authenticated(account) => {
            let vm = session_vm.clone();
            let label = account.summary().label().unwrap_or("Signed in").to_string();

            block
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(
                    h_flex()
                        .id("menu-sign-out")
                        .mt(theme::SPACE_XXS)
                        .w_full()
                        .items_center()
                        .gap(theme::SPACE_XS)
                        .px(theme::SPACE_XS)
                        .py(theme::SPACE_XS)
                        .rounded(theme::RADIUS_S)
                        .cursor_pointer()
                        .hover(|this| this.bg(theme::hover_overlay()))
                        .child(
                            svg()
                                .path(AppIcon::Logout.path())
                                .size(px(16.))
                                .text_color(theme::text_secondary()),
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

/// One activatable line in the menu.
fn row(
    id: impl Into<ElementId>,
    icon: AppIcon,
    label: impl Into<SharedString>,
    expanded: bool,
) -> gpui::Stateful<gpui::Div> {
    h_flex()
        .id(id)
        .w_full()
        .items_center()
        .gap(theme::SPACE_XS)
        .px(theme::SPACE_S)
        .py(theme::SPACE_XS)
        .cursor_pointer()
        .hover(|this| this.bg(theme::hover_overlay()))
        .when(expanded, |this| this.bg(theme::hover_overlay()))
        .child(
            // Every svg sets its own text colour: GPUI tints an svg with the
            // colour computed on the element itself and inherits nothing, so an
            // svg without one paints nothing at all.
            svg()
                .path(icon.path())
                .size(px(16.))
                .text_color(theme::text_secondary()),
        )
        .child(div().flex_1().child(label.into()))
}
