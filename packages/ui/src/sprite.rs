use dioxus::prelude::*;

const SPRITE: Asset = asset!("/assets/sprite.svg");

#[derive(PartialEq, Clone)]
pub enum SpriteKind {
    MusicLogo,
    PlayFilled,
    PauseFilled,
    PreviousXxs,
    NextXxs,
}

const SPRITE_KINDS: &[&str] = &[
    "musicLogo",
    "play_filled_l",
    "pause_filled_l",
    "previous_xxs",
    "next_xxs",
];

#[derive(Props, PartialEq, Clone)]
pub struct SpriteProps {
    kind: SpriteKind,

    #[props(extends = GlobalAttributes)]
    attributes: Vec<Attribute>,
}

#[component]
pub fn Sprite(props: SpriteProps) -> Element {
    let sprite_path = SPRITE.to_string();

    rsx! {
        svg {
            ..props.attributes,
            use {
                href: sprite_path + "#" + SPRITE_KINDS[props.kind as usize],
            }
        }
    }
}
