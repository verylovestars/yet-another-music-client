use dioxus::desktop::{tao::platform::macos::WindowBuilderExtMacOS, Config, WindowBuilder};
use dioxus::prelude::*;

use ui::{Navbar, NavbarLink};
use views::{Collection, Home};

mod views;

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
enum Route {
    #[layout(AppLayout)]
    #[route("/")]
    Home {},
    #[route("/collection")]
    Collection {},
}

const MAIN_CSS: Asset = asset!("/assets/main.css");

fn main() {
    dioxus::LaunchBuilder::new()
        .with_cfg(desktop! {
            Config::new().with_window(
                WindowBuilder::new()
                    .with_title_hidden(true)
                    .with_titlebar_transparent(true)
                    .with_movable_by_window_background(true)
                    .with_fullsize_content_view(true)

            )
        })
        .launch(App);
}

#[component]
fn App() -> Element {
    // Build cool things ✌️

    rsx! {
        // Global app resources
        document::Link { rel: "stylesheet", href: MAIN_CSS }

        Router::<Route> {}
    }
}

/// A desktop-specific Router around the shared `Navbar` component
/// which allows us to use the desktop-specific `Route` enum.
#[component]
fn AppLayout() -> Element {
    rsx! {
        div {
            id: "app-layout",

            Navbar {
                NavbarLink {
                    to: Route::Home {},
                    icon_data: ui::gravity_ui::MusicNote,
                    caption: "",
                }
                NavbarLink {
                    to: Route::Collection {},
                    icon_data: ui::gravity_ui::Heart,
                    caption: "",
                }
            }

            div {
                id: "route-outlet",

                Outlet::<Route> {}

            }

            div {
                id: "player",
                grid_area: "player-bar",

                div {
                    id: "player-bar",
                    height: "var(--player-bar-height)",

                    div {
                        id: "player-bar-inner",
                    }
                }
            }
        }
    }
}

//y0__xDv-6GdBxje-AYg29auuRU2fzg1Vx1clGKqid8gEjnhvfbodw
