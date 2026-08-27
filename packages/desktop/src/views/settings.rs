use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, App, Context, ElementId, Entity, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, Pixels, Render, RenderOnce, ScrollHandle, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px, rgb, svg,
};
use gpui_component::{IconNamed as _, h_flex, v_flex};
use ui::{AppIcon, BorderedButton, TypeScaleExt as _, theme};

use super::route_page;
use crate::features::SearchBar;
use crate::model::ThemeMode;
use crate::viewmodel::{PlayerVm, PreferencesVm, SessionVm, ThemeVm};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Настройки";

/// Group titles, in the order the design lists them (§6).
const GROUP_ACCOUNT: &str = "Аккаунт";
const GROUP_APPEARANCE: &str = "Внешний вид";
const GROUP_PLAYBACK: &str = "Воспроизведение";

/// Аккаунт copy. `"Выйти"` is the design's (§6); the guest variant and the two
/// Plus lines are this change's, tabulated in its `design.md`.
const SIGN_OUT: &str = "Выйти";
const SIGN_IN: &str = "Войти";
const GUEST: &str = "Гость";
/// No number, deliberately. §8's guest pill reads `"Гостям доступно 30 секунд
/// трека"`, but that 30 is derived from the loaded track's reported preview
/// duration — `guest-mode` requires it and forbids hard-coding it. This screen
/// has no track, so it has no duration to report and states the restriction
/// without one rather than repeating a number that is right for one track.
const GUEST_PREVIEW: &str = "Гостям доступен только фрагмент трека";
const PLUS_ACTIVE: &str = "Плюс активен";
const PLUS_INACTIVE: &str = "Плюс не подключён";
const NOT_PERSISTED_PRIMARY: &str = "Сессия не сохранена";
const NOT_PERSISTED_SECONDARY: &str =
    "Связка ключей недоступна, поэтому после перезапуска придётся войти снова";

/// Внешний вид copy (§6). The language row's Secondary line is this change's.
const THEME_PRIMARY: &str = "Тема оформления";
const THEME_SECONDARY: &str = "GPUI перерисовывает окно целиком при смене";
const LANGUAGE_PRIMARY: &str = "Язык интерфейса";
const LANGUAGE_VALUE: &str = "Русский";
const LANGUAGE_SECONDARY: &str = "Интерфейс доступен только на русском";

/// Воспроизведение copy (§6). The disclosure line is this change's.
const QUALITY_PRIMARY: &str = "Высокое качество звука";
const QUALITY_SECONDARY: &str = "320 kbps, требует Плюс";
const CROSSFADE_PRIMARY: &str = "Плавный переход между треками";
const BACKGROUND_PRIMARY: &str = "Продолжать в фоне";
const BACKGROUND_SECONDARY: &str = "Окно можно закрыть, воспроизведение не прервётся";
const PLAYBACK_DISCLOSURE: &str =
    "Настройки записываются и начнут действовать, когда появится воспроизведение";

// --- Geometry the design gives that no token names (§6) -------------------

/// Row horizontal padding. The vertical 14 is `space-m`; 16 is not a token.
const ROW_PX: Pixels = px(16.);
/// Gap between a group's title and its body, and inside the language select.
const GAP_8: Pixels = px(8.);
/// Gap inside a row's label block.
const LABEL_GAP: Pixels = px(2.);
/// The account avatar on this screen, 36×36.
const AVATAR_SIZE: Pixels = px(36.);
/// The segmented control: gap 6, each segment padding [7,12]. The 7 is
/// `space-xs`; 6 and 12 are not tokens.
const SEGMENT_GAP: Pixels = px(6.);
const SEGMENT_PX: Pixels = px(12.);
/// The toggle: a 38×22 track at radius 11 holding a 16×16 knob at radius 8.
/// Only the knob's radius is a token, and it is written as one below.
const TOGGLE_WIDTH: Pixels = px(38.);
const TOGGLE_HEIGHT: Pixels = px(22.);
const TOGGLE_RADIUS: Pixels = px(11.);
const KNOB_SIZE: Pixels = px(16.);
/// The knob is `#FFFFFF` in both themes. It sits on `accent`, which is
/// theme-independent, so its own colour has to be too — the design lists it as a
/// literal rather than a token for exactly that reason.
const KNOB_FILL: u32 = 0xFFFFFF;
/// The language select's chevron, 14, and its horizontal padding, 12.
const CHEVRON_SIZE: Pixels = px(14.);
const SELECT_PX: Pixels = px(12.);

/// App-level settings: three groups of rows on a `bg-sunken` card (§6).
///
/// Built from `v_flex`, `h_flex` and design tokens, so the page measures itself
/// from its content. Nothing here carries a height chosen to make a layout work.
pub struct Settings {
    search: SearchBar,
    /// Render-local: a scroll position belongs to this instance of the view.
    scroll_handle: ScrollHandle,
}

impl Settings {
    pub fn new(player: Entity<PlayerVm>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            search: SearchBar::new(player, window, cx),
            scroll_handle: ScrollHandle::new(),
        }
    }

    /// Move keyboard focus into this route's search field.
    pub fn focus_search(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.search.focus(window, cx);
    }
}

impl Render for Settings {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        route_page(
            "settings-body",
            TITLE,
            &self.search,
            &self.scroll_handle,
            cx,
            |cx| {
                // Three reads, three subscriptions. Signing out, picking a theme
                // or flipping a toggle notifies its ViewModel and repaints this
                // page — no observation is registered and nothing is cached.
                let session = SessionVm::global(cx);
                let session = session.read(cx);
                let account = account_row(session);
                let quality = quality_control(session, PreferencesVm::global(cx).read(cx));
                let persisted_notice = session.is_authenticated() && !session.is_persisted();

                let mode = ThemeVm::global(cx).read(cx).mode();
                let preferences = PreferencesVm::global(cx).read(cx).preferences();

                vec![
                    account_group(account, persisted_notice, cx),
                    appearance_group(mode, cx),
                    playback_group(
                        quality,
                        preferences.crossfade,
                        preferences.background_playback,
                        cx,
                    ),
                ]
            },
        )
    }
}

// --- Аккаунт ---------------------------------------------------------------

/// What the account row's right-hand button does. Two session states, two
/// actions, and no third possibility to fall through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccountAction {
    SignIn,
    SignOut,
}

/// The account row, derived from the session.
///
/// A value rather than an element, because there is no pixel or snapshot
/// testing: a headless test asserts what the row *says* by calling
/// [`account_row`], which is the same call `render` makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AccountRow {
    pub primary: String,
    pub secondary: &'static str,
    /// `Some` once there is an account to draw initials for; the bundled
    /// placeholder image otherwise.
    pub initials: Option<String>,
    pub action: AccountAction,
}

/// Derive the account row from the session.
///
/// The Secondary line states `has_plus` and nothing more. `AccountSummary`
/// carries no expiry field, so the design's drawn `"Плюс активен до 14 марта"`
/// would have to fabricate the date — and a fabricated date on a paid
/// subscription is the one thing a user will act on.
pub(crate) fn account_row(session: &SessionVm) -> AccountRow {
    if !session.is_authenticated() {
        return AccountRow {
            primary: GUEST.to_string(),
            secondary: GUEST_PREVIEW,
            initials: None,
            action: AccountAction::SignIn,
        };
    }

    AccountRow {
        // The service can leave both the display name and the login empty, and
        // there is nothing else in the summary to name the account with.
        primary: session.account_label().unwrap_or(GROUP_ACCOUNT).to_string(),
        secondary: if session.has_plus() {
            PLUS_ACTIVE
        } else {
            PLUS_INACTIVE
        },
        initials: session.account_initials(),
        action: AccountAction::SignOut,
    }
}

fn account_group(row: AccountRow, persisted_notice: bool, cx: &App) -> AnyElement {
    let action = row.action;

    let mut rows = vec![
        Row::new()
            .leading(avatar(row.initials.as_deref(), cx))
            .primary(row.primary)
            .secondary(row.secondary)
            .control(
                BorderedButton::new(
                    match action {
                        AccountAction::SignIn => "settings-sign-in",
                        AccountAction::SignOut => "settings-sign-out",
                    },
                    match action {
                        AccountAction::SignIn => SIGN_IN,
                        AccountAction::SignOut => SIGN_OUT,
                    },
                )
                .on_click(move |_, _, cx| {
                    // Intent, forwarded. The view assigns to no ViewModel field
                    // and notifies on no ViewModel's behalf.
                    SessionVm::global(cx).update(cx, |session, cx| match action {
                        AccountAction::SignIn => session.sign_in(cx),
                        AccountAction::SignOut => session.sign_out(cx),
                    });
                }),
            ),
    ];

    // The fact today's English status line carried third: a session the keychain
    // would not take is still a session, and the user has to be told it will not
    // come back. Absent entirely when the token was stored.
    if persisted_notice {
        rows.push(
            Row::new()
                .primary(NOT_PERSISTED_PRIMARY)
                .secondary(NOT_PERSISTED_SECONDARY),
        );
    }

    group(GROUP_ACCOUNT, rows, cx)
}

/// The 36×36 account portrait (§6): initials on a `logo` circle, or the bundled
/// placeholder.
///
/// Built here rather than with `ui::Avatar`, which fixes its initials at the
/// rail's 12/600 (§2). This screen's are 13/600.
fn avatar(initials: Option<&str>, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);

    match initials.filter(|initials| !initials.is_empty()) {
        Some(initials) => h_flex()
            .flex_none()
            .size(AVATAR_SIZE)
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(tokens.logo)
            .type_scale(theme::TEXT_INITIALS_M)
            // `logo` is theme-independent, so the ink on it must be too: the
            // active `text_primary` is near-white in dark and would vanish.
            .text_color(theme::Tokens::light().text_primary)
            .child(initials.to_string())
            .into_any_element(),

        None => img("images/default-avatar.webp")
            .flex_none()
            .size(AVATAR_SIZE)
            .rounded_full()
            .bg(tokens.cover_placeholder)
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
    }
}

// --- Внешний вид -----------------------------------------------------------

fn appearance_group(mode: ThemeMode, cx: &App) -> AnyElement {
    group(
        GROUP_APPEARANCE,
        vec![
            Row::new()
                .primary(THEME_PRIMARY)
                .secondary(THEME_SECONDARY)
                .control(Segmented::new(mode).on_select(|mode, _, cx| {
                    // One intent, two named commands: `ThemeVm` owns the live
                    // theme and the palette it publishes, and the preference
                    // store owns the file the next launch reads. Neither knows
                    // about the other, and there is exactly one file.
                    ThemeVm::global(cx).update(cx, |theme, cx| theme.set_mode(mode, cx));
                    PreferencesVm::global(cx)
                        .update(cx, |preferences, cx| preferences.set_theme_mode(mode, cx));
                })),
            Row::new()
                .primary(LANGUAGE_PRIMARY)
                .secondary(LANGUAGE_SECONDARY)
                // Inert on purpose: the app ships no message catalogue, so
                // `"Русский"` is a statement of what the app is rather than a
                // selection among alternatives. No click handler and no element
                // id, so there is nothing for an activation to reach.
                .control(select_display(LANGUAGE_VALUE, cx)),
        ],
        cx,
    )
}

// --- Воспроизведение -------------------------------------------------------

/// What the `"Высокое качество звука"` row shows on its right.
///
/// The row names Plus as its own precondition, and the two ways of not holding
/// Plus have different resolutions — so they get different controls rather than
/// one disabled one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum QualityControl {
    /// Anonymous. Signing in *is* the resolution, so the route is offered and
    /// the stored preference is neither read nor written.
    SignIn,
    /// Authenticated without Plus. Signing in is not the resolution and this app
    /// cannot buy Plus, so the toggle draws off and does not respond. The stored
    /// value is untouched and still applies if the account later holds Plus.
    Locked,
    /// With Plus: the stored preference, and activation sets it.
    Settable(bool),
}

/// Derive the quality row's control from the session and the stored value.
///
/// Re-derived on every render, so a session change alone puts the row into its
/// new form with no navigation and no restart.
pub(crate) fn quality_control(session: &SessionVm, preferences: &PreferencesVm) -> QualityControl {
    if !session.is_authenticated() {
        return QualityControl::SignIn;
    }

    if !session.has_plus() {
        return QualityControl::Locked;
    }

    QualityControl::Settable(preferences.preferences().high_quality)
}

fn playback_group(
    quality: QualityControl,
    crossfade: bool,
    background: bool,
    cx: &App,
) -> AnyElement {
    let quality_control: AnyElement = match quality {
        QualityControl::SignIn => BorderedButton::new("settings-quality-sign-in", SIGN_IN)
            .on_click(|_, _, cx| {
                SessionVm::global(cx).update(cx, |session, cx| session.sign_in(cx));
            })
            .into_any_element(),

        QualityControl::Locked => Toggle::new("settings-quality", false).into_any_element(),

        QualityControl::Settable(on) => Toggle::new("settings-quality", on)
            .on_change(|on, _, cx| {
                PreferencesVm::global(cx)
                    .update(cx, |preferences, cx| preferences.set_high_quality(on, cx));
            })
            .into_any_element(),
    };

    group(
        GROUP_PLAYBACK,
        vec![
            Row::new()
                .primary(QUALITY_PRIMARY)
                .secondary(QUALITY_SECONDARY)
                .control(quality_control),
            Row::new().primary(CROSSFADE_PRIMARY).control(
                Toggle::new("settings-crossfade", crossfade).on_change(|on, _, cx| {
                    PreferencesVm::global(cx)
                        .update(cx, |preferences, cx| preferences.set_crossfade(on, cx));
                }),
            ),
            Row::new()
                .primary(BACKGROUND_PRIMARY)
                .secondary(BACKGROUND_SECONDARY)
                .control(
                    Toggle::new("settings-background", background).on_change(|on, _, cx| {
                        PreferencesVm::global(cx).update(cx, |preferences, cx| {
                            preferences.set_background_playback(on, cx)
                        });
                    }),
                ),
            // SOURCE: the change that adds audio decode and output must delete
            // this row. It exists only because two of the secondary lines above
            // are promises about playback that nothing can keep yet; once they
            // can be kept, the disclosure is false.
            //
            // Information, not a failure: a Secondary line in `text-tertiary`,
            // the same treatment as every other supporting line on the screen,
            // with no icon, no warning colour and no control.
            Row::new().secondary(PLAYBACK_DISCLOSURE),
        ],
        cx,
    )
}

// --- Primitives ------------------------------------------------------------

/// A titled card of rows (§6).
///
/// Applies the 1 px top `divider` to every row after the first, so no call site
/// can put a line on the group body's top edge or forget one between two rows.
fn group(title: &'static str, rows: Vec<Row>, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);

    v_flex()
        .w_full()
        .gap(GAP_8)
        .child(
            div()
                .type_scale(theme::TEXT_BODY_STRONG)
                .text_color(tokens.text_secondary)
                .child(title),
        )
        .child(
            v_flex()
                .w_full()
                .rounded(theme::RADIUS_L)
                .bg(tokens.bg_sunken)
                .overflow_hidden()
                .children(
                    rows.into_iter()
                        .enumerate()
                        .map(|(index, row)| row.divider(index > 0)),
                ),
        )
        .into_any_element()
}

/// One row of a group body (§6): a label block on the left, at most one control
/// on the right.
#[derive(IntoElement)]
struct Row {
    /// Absent on the disclosure row, which is a Secondary line and nothing else.
    primary: Option<SharedString>,
    secondary: Option<SharedString>,
    leading: Option<AnyElement>,
    control: Option<AnyElement>,
    /// Set by [`group`] on every row after the first, and settable nowhere else.
    divider: bool,
}

impl Row {
    fn new() -> Self {
        Self {
            primary: None,
            secondary: None,
            leading: None,
            control: None,
            divider: false,
        }
    }

    fn primary(mut self, primary: impl Into<SharedString>) -> Self {
        self.primary = Some(primary.into());
        self
    }

    fn secondary(mut self, secondary: impl Into<SharedString>) -> Self {
        self.secondary = Some(secondary.into());
        self
    }

    fn leading(mut self, leading: impl IntoElement) -> Self {
        self.leading = Some(leading.into_any_element());
        self
    }

    fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    fn divider(mut self, divider: bool) -> Self {
        self.divider = divider;
        self
    }
}

impl RenderOnce for Row {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);

        h_flex()
            .w_full()
            .gap(theme::SPACE_L)
            .px(ROW_PX)
            .py(theme::SPACE_M)
            .items_center()
            .justify_between()
            // A border rather than a separate 1 px child: a border occupies
            // layout space either way, and this keeps the line the row's own
            // property instead of something a group body has to interleave.
            .when(self.divider, |this| {
                this.border_t_1().border_color(tokens.divider)
            })
            .child(
                h_flex()
                    // The side that yields. Without this a long display name
                    // pushes the row's control out instead of ellipsising.
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    // The only avatar-to-identity gap the design gives (§7).
                    .gap(theme::SPACE_S)
                    .children(self.leading)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(LABEL_GAP)
                            .children(self.primary.map(|primary| {
                                div()
                                    .w_full()
                                    .truncate()
                                    .type_scale(theme::TEXT_BODY_MEDIUM)
                                    .text_color(tokens.text_primary)
                                    .child(primary)
                            }))
                            .children(self.secondary.map(|secondary| {
                                div()
                                    .w_full()
                                    .type_scale(theme::TEXT_SMALL)
                                    .text_color(tokens.text_tertiary)
                                    .child(secondary)
                            })),
                    ),
            )
            .children(self.control)
    }
}

type SelectHandler = Rc<dyn Fn(ThemeMode, &mut Window, &mut App)>;

/// The three-way theme control (§6).
#[derive(IntoElement)]
struct Segmented {
    selected: ThemeMode,
    on_select: Option<SelectHandler>,
}

impl Segmented {
    fn new(selected: ThemeMode) -> Self {
        Self {
            selected,
            on_select: None,
        }
    }

    fn on_select(mut self, handler: impl Fn(ThemeMode, &mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Segmented {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let selected = self.selected;

        h_flex()
            .flex_none()
            .items_center()
            .gap(SEGMENT_GAP)
            .children(ThemeMode::ALL.iter().copied().map(|mode| {
                let active = mode == selected;
                let handler = self.on_select.clone();

                h_flex()
                    // Derived from the mode, not from the loop index, so the
                    // element state follows the segment it belongs to.
                    .id(ElementId::Name(SharedString::from(mode.id())))
                    .flex_none()
                    .items_center()
                    .px(SEGMENT_PX)
                    .py(theme::SPACE_XS)
                    .rounded(theme::RADIUS_M)
                    .cursor_pointer()
                    .map(|this| {
                        if active {
                            this.bg(tokens.accent)
                                .type_scale(theme::TEXT_SMALL_STRONG)
                                // `accent` is theme-independent, so the ink on
                                // it must be too: the active `text_primary` is
                                // near-white in dark and gives about 1.5:1 on
                                // the yellow. The design makes the same call
                                // for the play glyph (§9).
                                .text_color(theme::Tokens::light().text_primary)
                        } else {
                            this.bg(tokens.bg_surface)
                                .border_1()
                                .border_color(tokens.border_hairline)
                                .type_scale(theme::TEXT_SMALL)
                                .text_color(tokens.text_primary)
                                .hover(|this| this.bg(tokens.hover_overlay))
                        }
                    })
                    .child(mode.label())
                    .when_some(handler, |this, handler| {
                        this.on_click(move |_, window, cx| handler(mode, window, cx))
                    })
            }))
    }
}

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// The design's 38×22 toggle (§6).
///
/// Hand-built rather than `gpui_component::switch::Switch`, which is 36×20, reads
/// the widget library's own palette instead of our tokens, and runs a 150 ms
/// animation of the knob — and §9 is explicit that the app has hover and active
/// states only. The knob here is *placed* at one edge of its track or the other;
/// it never travels between them.
#[derive(IntoElement)]
struct Toggle {
    id: ElementId,
    on: bool,
    /// `None` renders the toggle inert: no click handler and no pointer. That is
    /// the gated `"Высокое качество звука"` row, which must leave the stored
    /// preference exactly as it found it.
    on_change: Option<ToggleHandler>,
}

impl Toggle {
    fn new(id: impl Into<ElementId>, on: bool) -> Self {
        Self {
            id: id.into(),
            on,
            on_change: None,
        }
    }

    fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let tokens = theme::tokens(cx);
        let on = self.on;

        h_flex()
            .id(self.id)
            .flex_none()
            .w(TOGGLE_WIDTH)
            .h(TOGGLE_HEIGHT)
            .items_center()
            .rounded(TOGGLE_RADIUS)
            .bg(if on { tokens.accent } else { tokens.toggle_off })
            .map(|this| {
                if on {
                    this.justify_end()
                } else {
                    this.justify_start()
                }
            })
            // The knob's inset from the track's edge: (22 - 16) / 2, so the
            // 16 px knob is centred in the 22 px track on both axes.
            .px(px((f32::from(TOGGLE_HEIGHT) - f32::from(KNOB_SIZE)) / 2.))
            .child(
                div()
                    .flex_none()
                    .size(KNOB_SIZE)
                    .rounded(theme::RADIUS_M)
                    .bg(rgb(KNOB_FILL)),
            )
            .when_some(self.on_change, |this, handler| {
                this.cursor_pointer()
                    .on_click(move |_, window, cx| handler(!on, window, cx))
            })
    }
}

/// The design's select (§6), as a display only.
///
/// Takes no id and no handler, because the one row that uses it has nothing to
/// open: a menu offering exactly one choice is theatre, and it would have to
/// render through the `Root` overlay layer, which this page otherwise needs not
/// at all.
fn select_display(value: &'static str, cx: &App) -> AnyElement {
    let tokens = theme::tokens(cx);

    h_flex()
        .flex_none()
        .items_center()
        .gap(GAP_8)
        .px(SELECT_PX)
        .py(GAP_8)
        .rounded(theme::RADIUS_M)
        .bg(tokens.bg_surface)
        .border_1()
        .border_color(tokens.border_hairline)
        .type_scale(theme::TEXT_BODY)
        .text_color(tokens.text_primary)
        .child(value)
        .child(
            // The colour goes on the `svg` itself: GPUI rasterises it to an
            // alpha mask tinted by the colour computed on that element, inherits
            // nothing, and paints nothing at all without one.
            svg()
                .path(AppIcon::ChevronDown.path())
                .size(CHEVRON_SIZE)
                .flex_none()
                .text_color(tokens.text_tertiary),
        )
        .into_any_element()
}
