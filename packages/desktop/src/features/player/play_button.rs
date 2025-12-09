use dioxus::prelude::*;
use ui::{gravity_ui::Play, IconButton};

#[component]
pub fn PlayButton() -> Element {
    rsx! {
        IconButton {
            icon_data: Play
        }
    }
}
