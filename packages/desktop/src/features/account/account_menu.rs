use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AppContext as _, Context, Corner, ElementId, Entity, FocusHandle,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};
use gpui_component::input::{Input, InputState};
use gpui_component::popover::Popover;
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, Avatar, TypeScaleExt as _, theme};

use crate::model::{Identity, Route, Session, SignIn};
use crate::viewmodel::{AppVm, SessionVm, ThemeVm};

/// Width of the popover (§7).
///
/// A designed value, not a text-fitting accident. The verification URL that used
/// to drive it wider wraps across the 220 px of content width instead, which is
/// legible at 11/normal and is displayed for transcription rather than clicking.
/// A popover whose width changed with session state would read as a bug.
const MENU_WIDTH: gpui::Pixels = px(248.);

/// The header portrait (§7). The rail's is 32; this one is 36.
const HEADER_AVATAR: gpui::Pixels = px(36.);

/// §7's group padding, entry padding and entry gap. 6 and 10 are not tokens; 8
/// is `radius-s` and is written as one.
const GROUP_PAD: gpui::Pixels = px(6.);
const ENTRY_GAP: gpui::Pixels = px(10.);
const HEADER_PAD: gpui::Pixels = theme::SPACE_M;
/// Gap between the two identity lines (§7).
const IDENTITY_GAP: gpui::Pixels = px(1.);
const ICON_SIZE: gpui::Pixels = px(16.);

// --- Copy -------------------------------------------------------------------

/// Entry labels, verbatim from §7.
const PROFILE: &str = "Мой профиль";
const LANGUAGE: &str = "Язык";
const APPEARANCE: &str = "Оформление";
const SIGN_OUT: &str = "Выйти из аккаунта";

/// The only interface language the app ships. A statement, not a selection:
/// there is no message catalogue to switch to.
const LANGUAGE_VALUE: &str = "Русский";

/// The four states §7 does not draw. All of this copy is proposed by
/// `account-menu-redesign`, not extracted from the design, and is listed in its
/// Open Questions for the designer to overrule.
const SIGN_IN_PROMPT: &str = "Войдите в аккаунт";
const SIGN_IN: &str = "Войти";
const TOKEN_DISCLOSURE: &str = "Войти по токену";
const TOKEN_PLACEHOLDER: &str = "Вставьте OAuth-токен";
const TOKEN_SUBMIT: &str = "Использовать токен";
const SIGNING_IN: &str = "Вход…";
const CONTACTING: &str = "Соединяемся с Яндексом…";
const CONFIRM_PROMPT: &str = "Откройте страницу и введите код:";

/// The avatar and the account popover it opens.
///
/// The single entry point for identity. It holds no session state of its own —
/// it reads [`SessionVm`] and calls its commands. The only view-local state is
/// the token disclosure's open flag and the avatar's focus handle.
pub struct AccountMenu {
    app: Entity<AppVm>,
    /// The paste-a-token fallback. Masked: a token is a secret even while the
    /// person who owns it is typing it.
    token_input: Entity<InputState>,
    /// Whether the token fallback is expanded. Render-local by nature: closing
    /// the menu forgets it, which is what should happen.
    token_open: bool,
    /// Focus returns here when the popover closes.
    ///
    /// Not handed to `Popover::track_focus`, which focuses the *trigger* while
    /// the menu is open and so stops Escape from ever reaching the popover's key
    /// context.
    avatar_focus: FocusHandle,
    /// Whether the avatar is currently a focus target.
    ///
    /// False while the menu is closed and while it is open, true only from a
    /// dismissal until the next open. The avatar cannot simply stay focusable:
    /// GPUI focuses a focusable element on mouse-down, and that mouse-down is
    /// the one that opens the menu — so the trigger would take focus back
    /// *after* the popover claimed it, and Escape would reach nothing. Verified
    /// by hand: with the trigger permanently focusable, Escape stopped closing
    /// the menu at all.
    focus_returning: bool,
}

impl AccountMenu {
    pub fn new(app: Entity<AppVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let token_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(TOKEN_PLACEHOLDER)
                .masked(true)
        });

        Self {
            app,
            token_input,
            token_open: false,
            avatar_focus: cx.focus_handle(),
            focus_returning: false,
        }
    }

    /// Sign in with whatever was pasted. Validated by asking for account status,
    /// so a token that cannot fetch an account never becomes a session.
    fn submit_token(&mut self, cx: &mut Context<Self>) {
        let token = self.token_input.read(cx).value().to_string();

        SessionVm::global(cx).update(cx, |session, cx| session.sign_in_with_token(&token, cx));
    }

    fn toggle_token(&mut self, cx: &mut Context<Self>) {
        self.token_open = !self.token_open;
        cx.notify();
    }
}

impl Render for AccountMenu {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session_vm = SessionVm::global(cx);
        let this = cx.entity();
        let app_vm = self.app.clone();
        let token_input = self.token_input.clone();
        let token_open = self.token_open;
        let focus = self.avatar_focus.clone();

        Popover::new("account-menu")
            // The avatar sits at the bottom of the rail, so the menu hangs from
            // its bottom edge and opens upward and to the right.
            .anchor(Corner::BottomLeft)
            .overlay_closable(true)
            // The library otherwise wraps the content in its own padded, filled,
            // rounded box, so the menu would carry two borders and two radii —
            // visibly a grey frame around a white card in the light appearance.
            // §7 draws one card, and this change draws it.
            .appearance(false)
            // One path serves every dismissal — Escape, an outside click under
            // `overlay_closable`, and an entry that navigates away — because
            // dismissal is dismissal and focus should land in the same place.
            //
            // `on_open_change` rather than a `DismissEvent` subscription: the
            // popover builds its own `PopoverState` privately, so there is no
            // handle to subscribe to, and this hook already carries the `Window`
            // that focusing needs. Not `Popover::track_focus`, which would hold
            // focus on the trigger while the menu is open and stop Escape
            // reaching the popover's key context at all.
            .on_open_change({
                let this = this.clone();
                move |open, window, cx| {
                    let open = *open;
                    this.update(cx, |menu, cx| {
                        if open {
                            // Give up the focus target before the menu takes
                            // focus, so the next Escape has somewhere to land.
                            menu.focus_returning = false;
                        } else {
                            menu.token_open = false;
                            menu.focus_returning = true;
                        }
                        cx.notify();
                    });

                    if !open {
                        window.focus(&focus);
                    }
                }
            })
            .trigger(
                Avatar::new("account-avatar")
                    // Focus lands here, so the avatar owns the handle rather
                    // than a wrapper: what the requirement names is the avatar.
                    // Focus lands here, so the avatar owns the handle rather
                    // than a wrapper: what the requirement names is the avatar.
                    .when(self.focus_returning, |this| {
                        this.track_focus(&self.avatar_focus)
                    })
                    // No Plus ring: §7 draws no Plus indicator, and the rail
                    // avatar dropped its own in `app-shell-redesign`. Plus
                    // surfaces on Настройки, where there is room to name it.
                    .when_some(
                        session_vm.read(cx).account_initials(),
                        |this, initials: String| this.initials(initials),
                    ),
            )
            // Every read below happens *inside* this closure. Read outside it,
            // the value would be captured when the trigger rendered and would go
            // stale the moment the setting changed with the menu open.
            .content(move |_, _window, cx| {
                let tokens = theme::tokens(cx);
                let session = SessionVm::global(cx).read(cx).session().clone();
                let theme_mode = ThemeVm::global(cx).read(cx).mode();
                let signed_in = session.is_authenticated();

                v_flex()
                    .w(MENU_WIDTH)
                    .rounded(theme::RADIUS_L)
                    .bg(tokens.bg_surface)
                    .border_1()
                    .border_color(tokens.border_hairline)
                    // GPUI has no backdrop filter, so the separation from the
                    // shell is the hairline and the radius and nothing else.
                    .overflow_hidden()
                    .child(header(&session, &this, &token_input, token_open, &tokens))
                    .child(
                        group(&tokens)
                            .when(signed_in, |this| {
                                let app_vm = app_vm.clone();
                                this.child(
                                    entry("menu-profile", AppIcon::User, PROFILE, None, &tokens)
                                        .on_click(move |_, _, cx| {
                                            app_vm.update(cx, |app, cx| {
                                                app.navigate(Route::Settings, cx);
                                            });
                                        }),
                                )
                            })
                            .child({
                                let app_vm = app_vm.clone();
                                entry(
                                    "menu-language",
                                    AppIcon::Globe,
                                    LANGUAGE,
                                    Some(LANGUAGE_VALUE.into()),
                                    &tokens,
                                )
                                .on_click(move |_, _, cx| {
                                    app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                                })
                            })
                            .child({
                                let app_vm = app_vm.clone();
                                entry(
                                    "menu-appearance",
                                    AppIcon::SunMoon,
                                    APPEARANCE,
                                    Some(theme_mode.label_neuter().into()),
                                    &tokens,
                                )
                                .on_click(move |_, _, cx| {
                                    app_vm.update(cx, |app, cx| app.navigate(Route::Settings, cx));
                                })
                            }),
                    )
                    // No account, no sign-out, and so no second group. Drawn
                    // without it the anonymous menu ends on the Оформление row.
                    .when(signed_in, |this| {
                        this.child(
                            group(&tokens).child(
                                entry("menu-sign-out", AppIcon::LogOut, SIGN_OUT, None, &tokens)
                                    .on_click(move |_, _, cx| {
                                        SessionVm::global(cx)
                                            .update(cx, |session, cx| session.sign_out(cx));
                                    }),
                            ),
                        )
                    })
            })
    }
}

/// The header slot: the identity §7 draws, or one of the four states it does not.
///
/// Not "the identity block" but a slot, because the design draws one session
/// state and the app has four — and the specs guarantee behaviour in three of
/// them. All four occupy the same `padding 14` box.
fn header(
    session: &Session,
    menu: &Entity<AccountMenu>,
    token_input: &Entity<InputState>,
    token_open: bool,
    tokens: &theme::Tokens,
) -> AnyElement {
    let slot = v_flex().w_full().p(HEADER_PAD).gap(theme::SPACE_XS);

    match session {
        Session::Authenticated(account) => {
            let Identity { name, login } = account.identity();

            h_flex()
                .w_full()
                .p(HEADER_PAD)
                .gap(ENTRY_GAP)
                .items_center()
                .child(
                    Avatar::new("menu-portrait")
                        .size(HEADER_AVATAR)
                        .initials_scale(theme::TEXT_INITIALS_M)
                        .when_some(account.initials(), |this, initials| this.initials(initials)),
                )
                .child(
                    v_flex()
                        // Without this a long login widens the popover past the
                        // 248 px the design gives it: 36 px of portrait and
                        // 14 px padding leave 184 px for the text.
                        .min_w_0()
                        .flex_1()
                        .gap(IDENTITY_GAP)
                        .child(
                            div()
                                .type_scale(theme::TEXT_BODY_STRONG)
                                .text_color(tokens.text_primary)
                                .child(name),
                        )
                        .when_some(login, |this, login| {
                            this.child(
                                div()
                                    .type_scale(theme::TEXT_MICRO)
                                    .text_color(tokens.text_tertiary)
                                    .child(login),
                            )
                        }),
                )
                .into_any_element()
        }

        Session::Anonymous | Session::Failed(_) => {
            let failure = session.failure();

            slot.child(
                div()
                    .type_scale(theme::TEXT_BODY_STRONG)
                    .text_color(tokens.text_primary)
                    .child(SIGN_IN_PROMPT),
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
                    .w_full()
                    .items_center()
                    .justify_center()
                    .py(theme::SPACE_XS)
                    .rounded(theme::RADIUS_S)
                    .bg(tokens.accent)
                    .cursor_pointer()
                    .type_scale(theme::TEXT_BODY_STRONG)
                    // `accent` is theme-independent, so the ink on it must be
                    // too: the active `text_primary` resolves to #F2F0EC in dark
                    // and gives about 1.5:1 on the yellow.
                    .text_color(theme::Tokens::light().text_primary)
                    .hover(|this| this.opacity(0.9))
                    .child(if failure.is_some() {
                        crate::copy::RETRY
                    } else {
                        SIGN_IN
                    })
                    .on_click(move |_, _, cx| {
                        SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
                    }),
            )
            // Behind a disclosure because it is the *fallback*: device flow is
            // the primary path, and a masked secret field sitting under the
            // primary button reads as two competing ways to sign in.
            .child(
                div()
                    .id("menu-token-disclosure")
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_tertiary)
                    .cursor_pointer()
                    .hover(|this| this.text_color(tokens.text_secondary))
                    .child(TOKEN_DISCLOSURE)
                    .on_click({
                        let menu = menu.clone();
                        move |_, _, cx| {
                            menu.update(cx, |menu, cx| menu.toggle_token(cx));
                        }
                    }),
            )
            .when(token_open, |this| {
                this.child(
                    v_flex()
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
                                .child(TOKEN_SUBMIT)
                                .on_click({
                                    let menu = menu.clone();
                                    move |_, _, cx| {
                                        menu.update(cx, |menu, cx| menu.submit_token(cx));
                                    }
                                }),
                        ),
                )
            })
            .into_any_element()
        }

        Session::Authenticating(progress) => slot
            .child(
                div()
                    .type_scale(theme::TEXT_BODY_STRONG)
                    .text_color(tokens.text_primary)
                    .child(SIGNING_IN),
            )
            .child(match progress {
                SignIn::Starting => div()
                    .type_scale(theme::TEXT_SMALL)
                    .text_color(tokens.text_secondary)
                    .child(CONTACTING)
                    .into_any_element(),

                SignIn::AwaitingConfirmation {
                    user_code,
                    verification_url,
                } => v_flex()
                    .w_full()
                    .gap(theme::SPACE_XS)
                    .child(
                        div()
                            .type_scale(theme::TEXT_SMALL)
                            .text_color(tokens.text_secondary)
                            .child(CONFIRM_PROMPT),
                    )
                    .child(
                        // Wraps rather than widening the popover. It is here to
                        // be read and typed, and sign-in opens it in the browser
                        // anyway.
                        div()
                            .w_full()
                            .min_w_0()
                            .type_scale(theme::TEXT_MICRO)
                            .text_color(tokens.text_tertiary)
                            .child(verification_url.clone()),
                    )
                    .child(
                        div()
                            .px(theme::SPACE_XS)
                            .py(theme::SPACE_XS)
                            .rounded(theme::RADIUS_S)
                            .bg(tokens.hover_overlay)
                            .type_scale(theme::TEXT_BODY_STRONG)
                            .text_color(tokens.text_primary)
                            .child(user_code.clone()),
                    )
                    .into_any_element(),
            })
            .into_any_element(),
    }
}

/// One group of entries (§7): padded, with a hairline above it.
fn group(tokens: &theme::Tokens) -> gpui::Div {
    v_flex()
        .w_full()
        .p(GROUP_PAD)
        .border_t_1()
        .border_color(tokens.divider)
}

/// One activatable entry, with an optional trailing value (§7).
fn entry(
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
        .gap(ENTRY_GAP)
        .p(theme::SPACE_XS)
        .rounded(theme::RADIUS_S)
        .cursor_pointer()
        .hover(|this| this.bg(tokens.hover_overlay))
        .child(
            // Every svg sets its own text colour: GPUI tints an svg with the
            // colour computed on the element itself and inherits nothing, so an
            // svg without one paints nothing at all.
            svg()
                .path(icon.path())
                .size(ICON_SIZE)
                .flex_none()
                .text_color(tokens.text_secondary),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .type_scale(theme::TEXT_BODY)
                .text_color(tokens.text_primary)
                .child(label.into()),
        )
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

/// Every string this popover renders, for a test that asserts they are Russian.
#[cfg(test)]
pub(crate) const COPY: &[&str] = &[
    PROFILE,
    LANGUAGE,
    APPEARANCE,
    SIGN_OUT,
    LANGUAGE_VALUE,
    SIGN_IN_PROMPT,
    SIGN_IN,
    TOKEN_DISCLOSURE,
    TOKEN_PLACEHOLDER,
    TOKEN_SUBMIT,
    SIGNING_IN,
    CONTACTING,
    CONFIRM_PROMPT,
];
