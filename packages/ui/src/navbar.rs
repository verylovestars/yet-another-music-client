use dioxus::prelude::*;

use crate::Avatar;

const NAVBAR_CSS: Asset = asset!("/assets/styling/navbar.css");
const SPRITE: Asset = asset!("/assets/sprite.svg");


#[component]
pub fn Navbar(children: Element) -> Element {

    let sprite_path = SPRITE.to_string();

    rsx! {
        document::Link { rel: "stylesheet", href: NAVBAR_CSS }

        aside {
            id: "navbar",

            div {
                class: "logo-container",

                div {
                    class: "mini-logo",

                    svg {
                        width: "2.5rem",
                        height: "2.5rem",

                        use {
                            href: sprite_path + "#musicLogo",

                        }
                    }
                }
            }
            
            div {
                class: "scrollable-container",

                div {
                    class: "scrollable-content",

                    div {
                        class: "navbar-links",
    
                        {children}
                    }
                }
            }

            div {
                class: "navbar-footer",

                Avatar {
                    is_plus: true,
                    src: "",
                    width: "2.25rem",
                    height: "2.25rem"
                }
            }
        }
    }
}
