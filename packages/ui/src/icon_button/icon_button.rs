use dioxus::prelude::*;

use crate::{icons::IconData, Icon};

#[derive(Props, Clone, PartialEq)]
pub struct IconButtonProps {
    #[props(extends = GlobalAttributes)]
    attributes: Vec<Attribute>,

    icon_data: IconData,
}

#[component]
pub fn IconButton(props: IconButtonProps) -> Element {
    rsx! {
            button {
                class: "icon-button",
                ..props.attributes,

                span {
                    class: "icon",
                    Icon {
                        data: props.icon_data
                    }
                }


            }
    }
}
