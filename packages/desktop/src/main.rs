use std::rc::Rc;
use std::sync::Arc;

use audio::{AudioEngine, RodioEngine};
use gpui::{
    AppContext, Application, Bounds, Context, Entity, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, Render, Styled, Subscription, Window, WindowAppearance, WindowBounds,
    WindowOptions, actions, div, px, size,
};
use gpui_component::{Root, TitleBar, h_flex, v_flex};

use ui::{AppIcon, Assets, NavRailItem, Navbar, TypeScaleExt as _, theme};

use cover::{CoverCache, LiveCoverSource};

use features::{AccountMenu, Player};
use model::{Appearance, PreferencesStore, Route};
use viewmodel::{AppVm, CollectionVm, LiveBackend, PlayerVm, PreferencesVm, SessionVm, ThemeVm};
use views::{Collection, Home, Settings};

mod copy;
mod cover;
mod features;
#[cfg(test)]
mod headless;
mod model;
mod viewmodel;
mod views;

/// The key context the shell dispatches its own chords in.
const KEY_CONTEXT: &str = "Music";

actions!(
    music,
    [
        /// Move keyboard focus into the showing route's search field.
        FocusSearch
    ]
);

fn main() {
    let app = Application::new().with_assets(Assets);

    app.run(|cx| {
        gpui_component::init(cx);
        cx.activate(true);

        // The design is set in Inter and the app ships it, because GPUI
        // substitutes a missing family silently: an unreported failure here and
        // a wrong design look identical on screen.
        let fonts = Assets::fonts().expect("the bundled fonts are embedded");
        cx.text_system()
            .add_fonts(fonts)
            .expect("the bundled fonts loaded");

        // `gpui_component::input` binds the same chords to its own `Search`
        // action inside the `Input` context, which sees them first once focus is
        // already in a field — which is the only time this binding is not
        // wanted anyway.
        cx.bind_keys([
            KeyBinding::new("cmd-f", FocusSearch, Some(KEY_CONTEXT)),
            KeyBinding::new("ctrl-f", FocusSearch, Some(KEY_CONTEXT)),
        ]);

        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
        let options = WindowOptions {
            titlebar: Some(TitleBar::title_bar_options()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(760.), px(520.))),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            window.set_window_title("Music");
            let layout = cx.new(|cx| AppLayout::new(window, cx));
            cx.new(|cx| Root::new(layout, window, cx))
        })
        .expect("failed to open window");
    });
}

/// The shell shared by every route: navbar rail, route outlet, player bar.
///
/// Owns the root ViewModel graph. Views are constructed with the ViewModels they
/// render, so no view reaches sideways for state it does not own.
struct AppLayout {
    app: Entity<AppVm>,
    account: Entity<AccountMenu>,
    home: Entity<Home>,
    collection: Entity<Collection>,
    settings: Entity<Settings>,
    player: Entity<Player>,
    theme: Entity<ThemeVm>,
    /// The cover art cache, mounted on the shell's root so every `img()`
    /// anywhere beneath it resolves through the same bounded store.
    ///
    /// **Not a ViewModel.** It is held here because the shell is what mounts it,
    /// not because the shell observes it: nothing reads it in `render`, it is
    /// not a global, and no view is subscribed to it. See `cover/mod.rs` for why
    /// that is what makes mutating it during a frame legal.
    covers: Entity<CoverCache>,
    /// Retained: dropping the handle silently stops delivery, and the app would
    /// then stay light on a system that had gone dark.
    _appearance: Subscription,
}

impl AppLayout {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let app_vm = cx.new(|_| AppVm::new());
        let collection_vm = cx.new(|_| CollectionVm::new());
        // One engine per run, injected rather than global: it is not observable
        // state, and a global would be reachable from surfaces that have no
        // business making sound. The output device is not opened here — the
        // engine opens it when the first track is activated, so a machine with
        // no working audio still starts, renders and navigates.
        let engine: Arc<dyn AudioEngine> = Arc::new(RodioEngine::new());
        let player_vm = cx.new(|_| PlayerVm::new(engine, Rc::new(LiveBackend)));
        let session = cx.new(|_| SessionVm::new());

        // Read before the window paints, so the stored mode is in effect on the
        // first frame rather than one repaint later.
        let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::new()));
        PreferencesVm::set_global(preferences.clone(), cx);
        let stored_mode = preferences.read(cx).preferences().theme_mode;

        // Resolved from the window before the first frame, so a dark system
        // never gets one light frame first.
        let system = appearance_of(window.appearance());
        let theme = cx.new(|cx| ThemeVm::new(system, cx));
        // Through the command, not by construction: `ThemeVm` owns the mode and
        // the palette it resolves to, and this is the same call the Settings
        // segmented control makes. A stored `Системная` is already the starting
        // mode, so the command returns without publishing anything.
        theme.update(cx, |theme, cx| theme.set_mode(stored_mode, cx));
        ThemeVm::set_global(theme.clone(), cx);

        // The observation runs whatever the mode is, so the ViewModel always
        // holds a current system appearance and a later switch to Системная
        // resolves correctly. The view derives nothing; it forwards to a command.
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            let appearance = window.appearance();
            this.theme.update(cx, |theme, cx| {
                theme.system_appearance_changed(appearance, cx)
            });
        });

        // Long-lived and read by four unrelated surfaces, so it is discoverable
        // through a global that *wraps* the entity. Globals are not
        // auto-tracked; entities are, so the wrapping is what keeps a read in
        // `render` working as a subscription.
        SessionVm::set_global(session.clone(), cx);

        // The app opens anonymous and paints immediately. Restoring a stored
        // token happens behind the first frame and never blocks it.
        session.update(cx, |session, cx| session.restore(cx));

        // After the global is installed, because the watch reads it. Signing out
        // stops the sound; an anonymous session is still allowed to play the
        // previews the service grants it.
        player_vm.update(cx, |player, cx| player.watch_session(cx));

        // One cache per run, injected rather than global, for the same reason
        // the audio engine is: it is not observable state, and a global would
        // make it reachable from surfaces that have no business fetching
        // anything. The disk directory is pruned behind the first frame by the
        // constructor, so launch pays nothing for it.
        let covers = CoverCache::new(Arc::new(LiveCoverSource), cx);

        Self {
            account: cx.new(|cx| AccountMenu::new(app_vm.clone(), window, cx)),
            home: cx.new(|cx| Home::new(player_vm.clone(), window, cx)),
            collection: cx.new(|cx| Collection::new(collection_vm, player_vm.clone(), window, cx)),
            settings: cx.new(|cx| Settings::new(player_vm.clone(), window, cx)),
            player: cx.new(|_| Player::new(player_vm)),
            app: app_vm,
            theme,
            covers,
            _appearance: appearance,
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.navigate(route, cx));
    }

    /// Dispatched from the shell rather than from the page, because an action
    /// travels from the focused element up to the root: bound here it fires
    /// wherever focus happens to be.
    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
        match self.app.read(cx).route() {
            Route::Home => self
                .home
                .update(cx, |view, cx| view.focus_search(window, cx)),
            Route::Collection => self
                .collection
                .update(cx, |view, cx| view.focus_search(window, cx)),
            Route::Settings => self
                .settings
                .update(cx, |view, cx| view.focus_search(window, cx)),
        }
    }

    fn navbar(&self, route: Route, cx: &mut Context<Self>) -> impl IntoElement {
        // Navigation is never gated on the session: every destination is
        // reachable anonymously.
        Navbar::new()
            .children(Route::IN_NAVBAR.iter().copied().map(|destination| {
                NavRailItem::new(navbar_id(destination), navbar_icon(destination))
                    .active(route == destination)
                    .on_click(cx.listener(move |this, _, _, cx| this.navigate(destination, cx)))
            }))
            .account(self.account.clone())
    }

    fn route_outlet(&self, route: Route, tokens: &theme::Tokens) -> impl IntoElement {
        let view = match route {
            Route::Home => self.home.clone().into_any_element(),
            Route::Collection => self.collection.clone().into_any_element(),
            Route::Settings => self.settings.clone().into_any_element(),
        };

        div()
            .id("route-outlet")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(tokens.bg_surface)
            .border_1()
            .border_color(tokens.border_hairline)
            .rounded(theme::RADIUS_XL)
            .child(view)
    }
}

/// The stable element id for a navbar destination.
fn navbar_id(route: Route) -> &'static str {
    match route {
        Route::Home => "home",
        Route::Collection => "collection",
        Route::Settings => "settings",
    }
}

/// The design's rail glyphs (§2).
fn navbar_icon(route: Route) -> AppIcon {
    match route {
        Route::Home => AppIcon::House,
        Route::Collection => AppIcon::Heart,
        Route::Settings => AppIcon::Settings,
    }
}

impl Render for AppLayout {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading `AppVm` here subscribes this view to it; `AppVm::navigate`
        // notifies and the shell redraws. The borrow ends on this line because
        // `Route` is `Copy`.
        let route = self.app.read(cx).route();

        // Reading `ThemeVm` is what makes a mode change repaint the window: the
        // resolved palette that `packages/ui` widgets read is a global, and a
        // global is not auto-tracked. The entity drives the repaint; the global
        // carries the value.
        let tokens = self.theme.read(cx).tokens();

        v_flex()
            // The one cover-cache mount in the app. Every `img()` anywhere
            // beneath the shell — every route, the player bar, every popover —
            // resolves through it, so no call site carries cache knowledge and a
            // future view inherits covers for free
            // (`gpui-0.2.2/src/elements/img.rs:305-311`).
            //
            // This is a clone of a handle, not a read: it registers no
            // subscription and the cache stays outside the observable graph.
            .image_cache(self.covers.clone())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::focus_search))
            .size_full()
            .gap(theme::SPACE_S)
            .pt(theme::SPACE_S)
            .pb(theme::SPACE_S)
            .pl(theme::SPACE_XS)
            .pr(theme::SPACE_S)
            .bg(tokens.bg_shell)
            .font_family(theme::FONT_FAMILY)
            .type_scale(theme::TEXT_BODY)
            .text_color(tokens.text_primary)
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap(theme::SPACE_S)
                    .child(self.navbar(route, cx))
                    .child(self.route_outlet(route, &tokens)),
            )
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .h(theme::PLAYER_BAR_HEIGHT)
                    .child(self.player.clone()),
            )
    }
}

/// The plain appearance behind a window appearance. The vibrancy variants
/// describe a translucent material this app does not use.
fn appearance_of(appearance: WindowAppearance) -> Appearance {
    match appearance {
        WindowAppearance::Light | WindowAppearance::VibrantLight => Appearance::Light,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => Appearance::Dark,
    }
}
