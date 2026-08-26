use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, ScrollHandle, SharedString, Styled,
    Window, div, px,
};
use gpui_component::setting::{
    SettingField, SettingGroup, SettingItem, SettingPage, Settings as SettingsSurface,
};
use ui::{TypeScaleExt as _, theme};

use super::route_page;
use crate::features::{SearchBar, appearance_options, language_options};
use crate::viewmodel::{PlayerVm, SessionVm, ThemeVm};

/// The page title, verbatim from the design (§3).
const TITLE: &str = "Настройки";

/// Height the settings widget lays itself out in. It sizes its sidebar and its
/// content pane against this, so an automatic height leaves both collapsed.
const SETTINGS_HEIGHT: gpui::Pixels = px(460.);

/// App-level settings.
///
/// Both pickers here are stubs: they open, they list their options, and they
/// apply nothing. The setters are empty on purpose rather than absent, so the
/// shape the wiring will take is visible.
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
                // Reading the session subscribes this page to it, so signing in or out
                // updates the account group without re-navigating.
                let session = SessionVm::global(cx);
                let session = session.read(cx);
                let signed_in = session.is_authenticated();
                let persisted = session.is_persisted();
                let account_label = session.account_label().map(str::to_string);

                // The mode actually in effect, so the stub does not display a mode the
                // app has not resolved. Reading it is not wiring the setter — the
                // callback below still applies nothing.
                let theme_mode = ThemeVm::global(cx).read(cx).mode();

                vec![
                // The settings widget lays its sidebar and content out against
                // its own height. Inside a scroll container that height is auto,
                // which collapses everything below the first group heading, so it
                // gets an explicit one.
                div().w_full().h(SETTINGS_HEIGHT).child(
                    SettingsSurface::new("settings")
                        .page(
                            SettingPage::new("General")
                                .group(
                                    SettingGroup::new()
                                        .title("Appearance")
                                        .description("Not applied yet. This picker is a placeholder.")
                                        .item(
                                            SettingItem::new(
                                                "Theme",
                                                SettingField::dropdown(
                                                    appearance_options(),
                                                    move |_| SharedString::from(theme_mode.id()),
                                                    // Deliberately does not call
                                                    // `ThemeVm::set_mode`.
                                                    |_, _| {},
                                                ),
                                            )
                                            .description("Choosing a theme does not change the app yet."),
                                        ),
                                )
                                .group(
                                    SettingGroup::new()
                                        .title("Language")
                                        .description("Not applied yet. This picker is a placeholder.")
                                        .item(
                                            SettingItem::new(
                                                "Language",
                                                SettingField::dropdown(
                                                    language_options(),
                                                    |_| SharedString::from("en"),
                                                    // Deliberately does not call
                                                    // `gpui_component::set_locale`.
                                                    |_, _| {},
                                                ),
                                            )
                                            .description("Choosing a language does not change the app yet."),
                                        ),
                                )
                                .group(
                                    SettingGroup::new().title("Account").item(
                                        SettingItem::render(move |_, _, cx| {
                                            let tokens = theme::tokens(cx);
                                            let status = match (signed_in, persisted) {
                                                (false, _) => "Not signed in.".to_string(),
                                                (true, true) => format!(
                                                    "Signed in as {}. This session is saved to the system keychain.",
                                                    account_label.clone().unwrap_or_else(|| "your account".to_string())
                                                ),
                                                // A keychain that would not take
                                                // the token costs the next launch,
                                                // not this session — say so plainly.
                                                (true, false) => format!(
                                                    "Signed in as {}. The system keychain is unavailable, so this session will not be restored after a restart.",
                                                    account_label.clone().unwrap_or_else(|| "your account".to_string())
                                                ),
                                            };

                                            div()
                                                .type_scale(theme::TEXT_SMALL)
                                                .text_color(tokens.text_secondary)
                                                .child(status)
                                        }),
                                    ),
                                ),
                        ),
                )
                .into_any_element(),
            ]
            },
        )
    }
}
