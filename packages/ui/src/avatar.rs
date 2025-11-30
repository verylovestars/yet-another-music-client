use dioxus::prelude::*;

#[derive(Props, PartialEq, Clone)]
pub struct AvatarProps {
    src: String,

    alt: Option<String>,

    #[props(default)]
    is_plus: bool,

    #[props(extends = GlobalAttributes, extends = div)]
    attributes: Vec<Attribute>,
}
const AVATAR_CSS: Asset = asset!("/assets/styling/avatar.css");
const PLUS_SVG: Asset = asset!("/assets/plus.svg");
const DEFAULT_AVATAR: Asset = asset!("/assets/default-avatar.webp");

#[component]
pub fn Avatar(props: AvatarProps) -> Element {
    let plus_svg_path = PLUS_SVG.to_string();

    rsx! {
        document::Link { rel: "stylesheet", href: AVATAR_CSS }

        style {
            if props.is_plus {
                ".avatar.plus::after {{ background-image: url({plus_svg_path}); }}"
            }
        }

        div {
            class: "avatar",
            class: if props.is_plus { "plus" },
            ..props.attributes,
            img {
                src: if props.src.is_empty() { DEFAULT_AVATAR.to_string() } else { props.src },
                alt: props.alt,
            }


        }
    }
}
