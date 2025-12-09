use crate::icons::{Icon, IconData};
use dioxus::prelude::*;
use dioxus::router::navigation::NavigationTarget;

#[derive(Props, PartialEq, Clone)]
pub struct NavbarLinkProps {
    #[props(into)]
    to: NavigationTarget,
    #[props(into)]
    icon_data: IconData,
    caption: String,
}

const LINK_CSS: Asset = asset!("/assets/styling/link.css");

#[component]
pub fn NavbarLink(props: NavbarLinkProps) -> Element {
    rsx! {
        document::Link { rel: "stylesheet", href: LINK_CSS }

        Link {
            to: props.to,
            class: "navbar-link",
            active_class: "active",

            Icon {
                data: props.icon_data,
                size: "1.5rem",
                color: "currentColor",
            }

            {props.caption}
        }
    }
}
