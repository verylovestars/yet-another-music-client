use gpui::{
    AppContext, Application, Bounds, Context, Entity, InteractiveElement, IntoElement,
    ParentElement, Render, Styled, Window, WindowBounds, WindowOptions, div, px, size,
};
use gpui_component::{Root, TitleBar, h_flex, v_flex};

use ui::{AppIcon, Assets, NavLink, Navbar, theme};

use features::Player;
use views::{Collection, Home};

mod features;

mod views;

/// The screens reachable from the navbar. Replaces the Dioxus `Route` enum: GPUI
/// has no router, so the active screen is just a field on [`AppLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Home,
    Collection,
}

fn main() {
    let app = Application::new().with_assets(Assets);

    app.run(|cx| {
        gpui_component::init(cx);
        cx.activate(true);

        let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
        let options = WindowOptions {
            titlebar: Some(TitleBar::title_bar_options()),
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(760.), px(520.))),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            window.set_window_title("Music");
            let layout = cx.new(|cx| AppLayout::new(cx));
            cx.new(|cx| Root::new(layout, window, cx))
        })
        .expect("failed to open window");
    });
}

/// The shell shared by every route: navbar rail, route outlet, player bar.
struct AppLayout {
    route: Route,
    home: Entity<Home>,
    collection: Entity<Collection>,
    player: Entity<Player>,
}

impl AppLayout {
    fn new(cx: &mut Context<Self>) -> Self {
        Self {
            route: Route::Home,
            home: cx.new(|_| Home),
            collection: cx.new(|_| Collection::new()),
            player: cx.new(|_| Player::new()),
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if self.route != route {
            self.route = route;
            cx.notify();
        }
    }

    fn navbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Navbar::new()
            .child(
                NavLink::new("home", AppIcon::MusicNote)
                    .active(self.route == Route::Home)
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Route::Home, cx))),
            )
            .child(
                NavLink::new("collection", AppIcon::Heart)
                    .active(self.route == Route::Collection)
                    .on_click(cx.listener(|this, _, _, cx| this.navigate(Route::Collection, cx))),
            )
    }

    fn route_outlet(&self) -> impl IntoElement {
        let view = match self.route {
            Route::Home => self.home.clone().into_any_element(),
            Route::Collection => self.collection.clone().into_any_element(),
        };

        div()
            .id("route-outlet")
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(theme::content_background())
            .border_1()
            .border_color(theme::outline_disabled())
            .rounded(theme::RADIUS_XL)
            .child(view)
    }
}

impl Render for AppLayout {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .gap(theme::SPACE_M)
            .pt(theme::SPACE_M)
            .pb(theme::SPACE_M)
            .pl(theme::SPACE_XS)
            .pr(theme::SPACE_M)
            .bg(theme::background())
            .font_family(theme::FONT_FAMILY)
            .text_size(theme::FONT_SIZE_BASE)
            .text_color(theme::text_primary())
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .gap(theme::SPACE_M)
                    .child(self.navbar(cx))
                    .child(self.route_outlet()),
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
