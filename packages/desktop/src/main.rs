// Release builds on Windows open no console window behind the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, AppContext, Application, Bounds, Context, Entity, FocusHandle, Global, InteractiveElement,
    IntoElement, KeyBinding, ParentElement, Render, Styled, Subscription, Window, WindowBounds,
    WindowOptions, actions, div, px, size,
};
use gpui_component::{Root, TitleBar, h_flex, v_flex};
use rodio_http_player::{AudioEngine, RodioEngine};

use ui::{AppIcon, Assets, NavRailItem, Navbar, TypeScaleExt as _, theme};

use cover::{CoverCache, LiveCoverSource};

use features::{AccountMenu, Player};
use model::{AfterLastWindow, Appearance, PreferencesStore, Route, after_last_window};
use viewmodel::{
    AppVm, CollectionVm, LibraryVm, LikedVm, LikesVm, LiveBackend, LiveEntities, LiveGenres,
    LiveLibrary, LiveLikes, LivePlaylistCreate, LiveWave, PlayerVm, PlaylistCreateVm,
    PreferencesVm, RouteChanged, SessionVm, ThemeVm, WaveVm,
};
use views::{Collection, Home, Liked, Playlist, Search, Settings};

mod copy;
mod cover;
mod features;
#[cfg(test)]
mod headless;
mod model;
mod viewmodel;
mod views;
mod windowed;

/// The key context the shell dispatches its own chords in.
const KEY_CONTEXT: &str = "Music";

actions!(
    music,
    [
        /// Open the Search route and focus its field.
        OpenSearch
    ]
);

fn main() {
    let app = Application::new().with_assets(Assets);

    // A Dock click on a running app with no window. GPUI fires this only when
    // no window is visible, so a windowed app is untouched. The ViewModels are
    // still in the global, so the new window shows what is playing.
    app.on_reopen(|cx| {
        if cx.windows().is_empty() {
            open_main_window(cx);
        }
    });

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

        // `gpui-component-0.5.1` installs no binding on any `-k` chord in any
        // context, so nothing shadows this inside `Input` the way its own
        // `Search` action shadowed the `cmd-f` this replaces.
        cx.bind_keys([
            KeyBinding::new("cmd-k", OpenSearch, Some(KEY_CONTEXT)),
            KeyBinding::new("ctrl-k", OpenSearch, Some(KEY_CONTEXT)),
        ]);

        // Before the window, and once: the graph outlives every window so the
        // sound can, and a second window must find the same graph.
        let services = services(cx);
        cx.set_global(services);

        open_main_window(cx);
    });
}

/// The ViewModel graph, built once per process and held by the `App`.
///
/// Held here rather than by the window's root view so that closing the window
/// does not drop the player and, with it, the engine and the sound. Six of
/// these were already reachable through their own globals; the four that were
/// not — the app, the collection, the player and the liked library — died with
/// `AppLayout`, which is why "close the window" used to mean "stop the music
/// and keep a silent process in the Dock".
struct Services {
    app: Entity<AppVm>,
    collection: Entity<CollectionVm>,
    player: Entity<PlayerVm>,
    liked: Entity<LikedVm>,
    theme: Entity<ThemeVm>,
    library: Entity<LibraryVm>,
    /// Quits a windowless process when the sound stops. Retained: dropping
    /// the subscription silently stops delivery.
    _player_watch: Subscription,
    /// Asks the close rule when the last window goes. Retained for the same
    /// reason.
    _window_watch: Subscription,
}

impl Global for Services {}

/// Build the graph. Called once, before the first window.
fn services(cx: &mut App) -> Services {
    let app = cx.new(|_| AppVm::new());
    let collection = cx.new(|_| CollectionVm::new(Rc::new(LiveEntities)));
    // One engine per run, injected rather than global: it is not observable
    // state, and a global would be reachable from surfaces that have no
    // business making sound. The output device is not opened here — the
    // engine opens it when the first track is activated, so a machine with
    // no working audio still starts, renders and navigates.
    let engine: Arc<dyn AudioEngine> = Arc::new(RodioEngine::new());
    let player = cx.new(|_| PlayerVm::new(engine, Rc::new(LiveBackend)));
    // One liked library for the whole app. Collection no longer holds it:
    // the `Треки` tab is gone, and the Overview's card reads the liked
    // *ids* from `LikesVm` and previews six of them itself.
    let liked = cx.new(|_| LikedVm::new(player.clone(), Rc::new(LiveGenres)));
    let session = cx.new(|_| SessionVm::new());

    // Read before the window paints, so the stored mode is in effect on the
    // first frame rather than one repaint later.
    let preferences = cx.new(|_| PreferencesVm::new(PreferencesStore::new()));
    PreferencesVm::set_global(preferences.clone(), cx);
    let stored_mode = preferences.read(cx).preferences().theme_mode;

    // There is no window yet to ask, so the system appearance starts as a
    // guess; `AppLayout::new` corrects it from the window before the first
    // frame, through the same command the appearance observer uses.
    let theme = cx.new(|cx| ThemeVm::new(Appearance::Light, cx));
    // Through the command, not by construction: `ThemeVm` owns the mode and
    // the palette it resolves to, and this is the same call the Settings
    // segmented control makes. A stored `Системная` is already the starting
    // mode, so the command returns without publishing anything.
    theme.update(cx, |theme, cx| theme.set_mode(stored_mode, cx));
    ThemeVm::set_global(theme.clone(), cx);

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
    player.update(cx, |player, cx| player.watch_session(cx));

    // The one answer to "is this track id liked", read by Collection's
    // rows, the search results and the player bar. A global for the same
    // reason the session is one: three unrelated surfaces need it and none
    // of them owns it. Installed before the watch is armed, because the
    // watch reads the session global and loads through this entity.
    let likes = cx.new(|_| LikesVm::new(Rc::new(LiveLikes)));
    LikesVm::set_global(likes.clone(), cx);
    likes.update(cx, |likes, cx| likes.watch_session(cx));

    // The one answer to "what is in this account's collection", read by
    // every Collection tab and the Overview shelves. A global beside the
    // liked set and for the same reason, and armed the same way: the watch
    // reads the session global, so it is installed after it.
    let library = cx.new(|_| LibraryVm::new(Rc::new(LiveLibrary)));
    LibraryVm::set_global(library.clone(), cx);
    library.update(cx, |library, cx| library.watch_session(cx));

    // Creating a playlist. A global because two surfaces reach the command —
    // the `Плейлисты` grid's Create card and, when
    // `collection-overview-tab` places one, the Overview's shelf — and
    // neither owns the other. It writes through `LibraryVm`'s global, so it
    // is installed after it.
    let playlist_create = cx.new(|_| PlaylistCreateVm::new(Rc::new(LivePlaylistCreate)));
    PlaylistCreateVm::set_global(playlist_create.clone(), cx);
    playlist_create.update(cx, |create, cx| create.watch_session(cx));

    // "Моя волна" outlives Home: it keeps refilling the queue and reporting
    // to the rotor on any page, so it is rooted beside the player it drives.
    let wave = cx.new(|_| WaveVm::new(player.clone(), Rc::new(LiveWave)));
    WaveVm::set_global(wave.clone(), cx);
    wave.update(cx, |wave, cx| wave.watch_player(cx));

    // Both watches ask the same rule. The player one fires on every notify,
    // which is cheap and covers the queue ending, a fault and a sign-out;
    // the window one is the moment the rule was written for.
    let player_watch = cx.observe(&player, |_, cx| settle_windowless(cx));
    let window_watch = cx.on_window_closed(settle_windowless);

    Services {
        app,
        collection,
        player,
        liked,
        theme,
        library,
        _player_watch: player_watch,
        _window_watch: window_watch,
    }
}

/// Quit, or keep the process for the sound, once no window is open.
///
/// A no-op while a window exists. The decision itself is
/// [`model::after_last_window`], a pure rule of the `"Продолжать в фоне"`
/// preference and the player's state; this only reads the two and acts.
fn settle_windowless(cx: &mut App) {
    if !cx.windows().is_empty() {
        return;
    }

    // `try_global`: the player watch is armed inside `services`, a moment
    // before the global exists, and a notify in that gap must not panic.
    let Some(player) = cx
        .try_global::<Services>()
        .map(|services| services.player.clone())
    else {
        return;
    };
    let play_state = player.read(cx).play_state();
    let background = PreferencesVm::global(cx)
        .read(cx)
        .preferences()
        .background_playback;

    if after_last_window(background, play_state) == AfterLastWindow::Quit {
        cx.quit();
    }
}

/// Open the one window, on the graph the global holds.
///
/// Shared by launch and by a Dock reopen, so a reopened window is built the
/// way the first one was.
fn open_main_window(cx: &mut App) {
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
}

/// The shell shared by every route: navbar rail, route outlet, player bar.
///
/// Owns the root ViewModel graph. Views are constructed with the ViewModels they
/// render, so no view reaches sideways for state it does not own.
struct AppLayout {
    app: Entity<AppVm>,
    account: Entity<AccountMenu>,
    home: Entity<Home>,
    /// One view for every playlist and album there is: it is told which entity
    /// to show on arrival, so navigating between two of them reuses this rather
    /// than leaking an entity per visit.
    playlist: Entity<Playlist>,
    collection: Entity<Collection>,
    /// The account's liked tracks. Built once, like every other route's view.
    ///
    /// It renders from the **one** `LikedVm` the shell builds, and it is now the
    /// only surface that does: `collection-overview-tab` removed the interim tab
    /// that shared it. Two instances would hydrate the same ids twice and
    /// disagree after an unlike, which is why the handle is still shell-owned.
    liked: Entity<Liked>,
    search: Entity<Search>,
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
    /// The shell's own focus, and the reason `cmd-k` fires at all.
    ///
    /// GPUI resolves a key binding along the path from the focused element to
    /// the root, so a context declared on an element that is not on that path
    /// is never consulted. With nothing focused the path does not reach
    /// [`KEY_CONTEXT`] — which is what made the binding dead on Home,
    /// Collection and Settings, none of which contains a focusable element.
    /// Tracking focus here puts the shell on the path in every state.
    focus_handle: FocusHandle,
    /// Retained: dropping the handle silently stops delivery, and the app would
    /// then stay light on a system that had gone dark.
    _appearance: Subscription,
    /// Retained for the same reason: this is what moves focus into the search
    /// field on arrival, for every navigation path there is.
    _route: Subscription,
}

impl AppLayout {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Views only. The ViewModels were built before any window and live in
        // the global, so a second window — after a close with the music kept —
        // renders the same state the first one did.
        let services = cx.global::<Services>();
        let app_vm = services.app.clone();
        let collection_vm = services.collection.clone();
        let player_vm = services.player.clone();
        let liked_vm = services.liked.clone();
        let theme = services.theme.clone();
        let library = services.library.clone();

        // Resolved from the window before the first frame, so a dark system
        // never gets one light frame first. The same command the observer
        // below forwards to, because it is the same event: the app has just
        // learnt what the system looks like.
        theme.update(cx, |theme, cx| {
            theme.system_appearance_changed(window.appearance(), cx)
        });

        // The observation runs whatever the mode is, so the ViewModel always
        // holds a current system appearance and a later switch to Системная
        // resolves correctly. The view derives nothing; it forwards to a command.
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            let appearance = window.appearance();
            this.theme.update(cx, |theme, cx| {
                theme.system_appearance_changed(appearance, cx)
            });
        });

        // One cache per run, injected rather than global, for the same reason
        // the audio engine is: it is not observable state, and a global would
        // make it reachable from surfaces that have no business fetching
        // anything. The disk directory is pruned behind the first frame by the
        // constructor, so launch pays nothing for it.
        let covers = CoverCache::new(Arc::new(LiveCoverSource), cx);

        // Focus on arrival, driven by the route change itself rather than by one
        // caller's path. `AppLayout::navigate` is not the only way the route
        // moves — the account menu's rows call `AppVm::navigate` directly
        // (`features/account/account_menu.rs:213`, `:228`, `:241`) — so hanging
        // the focus off the shell's method would quietly miss them and anything
        // written later. `subscribe_in` is the window-carrying form, which is
        // what makes a focus request legal here: this runs while an event is
        // being handled, never during the draw phase, where it would be
        // discarded.
        let route_changed = cx.subscribe_in(
            &app_vm,
            window,
            |this, _, RouteChanged(route), window, cx| {
                // Arrival is what loads the entity: the view is built once, so
                // there is no constructor to do it, and starting the fetch from
                // `render` would request a redraw during the draw phase.
                if let Route::Context(context) = *route {
                    this.playlist
                        .update(cx, |playlist, cx| playlist.open(context, window, cx));
                }

                // The Liked route carries no identity, so arrival is all there
                // is to tell the screen. The load is idempotent about the ids —
                // `LikesVm::ensure_loaded` answers a second arrival from the set
                // it already holds — and the field is cleared with it, so a
                // query left over from a previous visit does not hide most of
                // the library.
                if *route == Route::Liked {
                    this.liked.update(cx, |liked, cx| liked.arrive(window, cx));
                }

                if *route == Route::Search {
                    this.search
                        .update(cx, |search, cx| search.focus(window, cx));
                } else {
                    // Leaving Search unmounts the field, and GPUI drops the
                    // focus of an element it did not render. Taking it back on
                    // the shell keeps `KEY_CONTEXT` on the dispatch path, which
                    // is what lets `cmd-k` fire from a route with nothing
                    // focusable on it.
                    window.focus(&this.focus_handle);
                }
            },
        );

        // Owned before the first frame, so the binding works on launch rather
        // than only after the user has clicked something.
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);

        Self {
            account: cx.new(|cx| AccountMenu::new(app_vm.clone(), window, cx)),
            home: cx.new(|cx| Home::new(app_vm.clone(), player_vm.clone(), cx)),
            playlist: cx.new(|cx| Playlist::new(app_vm.clone(), player_vm.clone(), window, cx)),
            collection: cx.new(|cx| {
                Collection::new(
                    collection_vm,
                    library.clone(),
                    player_vm.clone(),
                    app_vm.clone(),
                    cx,
                )
            }),
            liked: cx.new(|cx| Liked::new(liked_vm, player_vm.clone(), app_vm.clone(), window, cx)),
            search: cx.new(|cx| Search::new(app_vm.clone(), player_vm.clone(), window, cx)),
            settings: cx.new(|_| Settings::new()),
            player: cx.new(|cx| Player::new(player_vm, app_vm.clone(), cx)),
            app: app_vm,
            theme,
            covers,
            focus_handle,
            _appearance: appearance,
            _route: route_changed,
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.app.update(cx, |app, cx| app.navigate(route, cx));
    }

    /// Dispatched from the shell rather than from the page, because an action
    /// travels from the focused element up to the root: bound here it fires
    /// wherever focus happens to be.
    fn open_search(&mut self, _: &OpenSearch, _window: &mut Window, cx: &mut Context<Self>) {
        self.navigate(Route::Search, cx);
    }

    /// `route` here is the rail's route, not necessarily the showing one: while a
    /// playlist shows, the rail lights the destination it was opened from, which
    /// is also where its back control goes.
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
            Route::Search => self.search.clone().into_any_element(),
            Route::Collection => self.collection.clone().into_any_element(),
            Route::Settings => self.settings.clone().into_any_element(),
            Route::Context(_) => self.playlist.clone().into_any_element(),
            Route::Liked => self.liked.clone().into_any_element(),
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
///
/// Total over `Route` rather than over the rail's four, because a route is one
/// type: a non-rail route is never drawn as a pill, so it has no id of its own
/// and answers with the destination it was reached from — which is the same
/// answer `AppVm::rail_route` gives and the only one that keeps exactly one pill
/// lit.
fn navbar_id(route: Route) -> &'static str {
    match route {
        Route::Home | Route::Context(_) | Route::Liked => "home",
        Route::Search => "search",
        Route::Collection => "collection",
        Route::Settings => "settings",
    }
}

/// The design's rail glyphs (§2).
fn navbar_icon(route: Route) -> AppIcon {
    match route {
        Route::Home | Route::Context(_) | Route::Liked => AppIcon::House,
        Route::Search => AppIcon::Search,
        Route::Collection => AppIcon::Heart,
        Route::Settings => AppIcon::Settings,
    }
}

/// The content card's hairline border, one pixel on each side.
///
/// `border_1()` is stated in [`AppLayout::route_outlet`] as a call rather than
/// as a number, so the number lives here beside the width that sums it.
const OUTLET_BORDER: gpui::Pixels = px(1.);

/// Everything the shell puts to the left and the right of a route's content
/// card, added up: the left inset, the nav rail, the gap after it and the right
/// inset.
///
/// **Declared, not measured.** A grid that windows its rows must know its
/// column count *before* the element tree exists, and GPUI resolves layout only
/// after `render` returns — so a windowed body derives the width available to
/// it as the viewport's width minus this, minus the content card's border and
/// the scroll area's own inset ([`body_content_width`]). A `canvas` or a
/// deferred measurement would give the true width one frame late, and the first
/// frame after every resize would lay out at the previous column count and
/// visibly reflow.
///
/// The risk a declared constant carries is drifting out of step with the layout
/// it describes, so [`the_declared_chrome_is_the_shell_it_describes`] recomputes
/// it from the four tokens the shell actually applies. Moving one of them
/// without moving this fails a test rather than clipping a card off the right
/// edge.
///
/// [`the_declared_chrome_is_the_shell_it_describes`]: tests::the_declared_chrome_is_the_shell_it_describes
pub const SHELL_CHROME_WIDTH: gpui::Pixels = px(99.);

/// The width a route body's *content box* has inside a window `viewport` wide:
/// the shell's chrome, and then the content card's own hairline border and the
/// body's horizontal inset on top of it.
///
/// One function rather than a second constant, and one function rather than a
/// subtraction per tab: every Collection grid derives its column count from
/// this, and two tabs computing a different width for the same window would
/// draw two different grids side by side. Every term is drawn by an element in
/// this file or in `packages/ui/src/page.rs`, and the test below sums the same
/// constants, so moving one fails the build rather than clipping a card.
///
/// | value | drawn by |
/// | ----- | -------- |
/// |  99 | [`SHELL_CHROME_WIDTH`] — the shell's insets, the rail and its gap |
/// |   1 | the content card's `border_1()`, left |
/// |  21 | `PageContent`'s `px(BODY_PADDING_X)`, left |
/// |  21 | `PageContent`'s `px(BODY_PADDING_X)`, right |
/// |   1 | the content card's `border_1()`, right |
#[must_use]
pub fn body_content_width(viewport: gpui::Pixels) -> gpui::Pixels {
    viewport - SHELL_CHROME_WIDTH - OUTLET_BORDER * 2. - ui::BODY_PADDING_X * 2.
}

impl Render for AppLayout {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Reading `AppVm` here subscribes this view to it; `AppVm::navigate`
        // notifies and the shell redraws. The borrow ends on this line because
        // `Route` is `Copy`.
        let (route, rail_route) = {
            let app = self.app.read(cx);
            (app.route(), app.rail_route())
        };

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
            // Focus and the key context on the same element: a binding is only
            // consulted if its context sits on the path from the focused
            // element to the root, so declaring one without the other leaves
            // `cmd-k` dead whenever nothing inside the shell has focus.
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(Self::open_search))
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
                    .child(self.navbar(rail_route, cx))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The one number a windowed body cannot measure for itself, recomputed
    /// from the four the shell applies — and checked against the design's own
    /// Content Card, which `Screen - Collection` draws at 1001 in a 1100 px
    /// window.
    #[test]
    fn the_declared_chrome_is_the_shell_it_describes() {
        assert_eq!(
            SHELL_CHROME_WIDTH,
            // `.pl(SPACE_XS)`, the rail, `.gap(SPACE_S)` between the rail and
            // the outlet, and `.pr(SPACE_S)` — every one of them applied in
            // `AppLayout::render` above.
            theme::SPACE_XS + theme::NAVBAR_WIDTH + theme::SPACE_S + theme::SPACE_S,
            "a shell token moved without moving the declared chrome width"
        );

        assert_eq!(
            px(1100.) - SHELL_CHROME_WIDTH,
            px(1001.),
            "the designed window no longer produces the design's Content Card"
        );
    }

    /// The body's own content box, recomputed from the constants the elements
    /// between the content card's edge and the body's text actually draw — and
    /// checked at the two window widths every grid claim in this repo is made
    /// about.
    #[test]
    fn the_body_content_width_is_the_sum_of_what_draws_it() {
        for viewport in [px(760.), px(1100.), px(2400.)] {
            assert_eq!(
                body_content_width(viewport),
                viewport - SHELL_CHROME_WIDTH - OUTLET_BORDER * 2. - ui::BODY_PADDING_X * 2.,
                "at {viewport:?}"
            );
        }

        assert_eq!(body_content_width(px(1100.)), px(957.));
        assert_eq!(body_content_width(px(760.)), px(617.));
    }
}
