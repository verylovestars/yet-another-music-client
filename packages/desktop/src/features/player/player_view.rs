use dioxus::prelude::*;
use ui::{Sprite, SpriteKind};

const PLAYER_CSS: Asset = asset!("./player.css");

#[derive(PartialEq, Clone)]
enum PlayState {
    Paused,
    Playing,
}

#[component]
pub fn Player() -> Element {
    let mut play_state = use_signal(|| PlayState::Paused);

    let toggle_play_state = move |_| {
        let new_state = match play_state() {
            PlayState::Paused => PlayState::Playing,
            PlayState::Playing => PlayState::Paused,
        };
        play_state.set(new_state);
    };

    rsx! {
        document::Link { rel: "stylesheet", href: PLAYER_CSS }

        div {
            id: "player",

            div {
                class: "info",

                div {
                    class: "cover-container",

                    img {
                        src: "https://via.placeholder.com/150",
                    }

                    div {
                        class: "description",

                        div {
                            class: "title",

                            "Title"
                        }

                        div {
                            class: "artist",
                            "Artist"
                        }
                    }
                }
            }

            div {
                class: "controls",

                div {
                    class: "main-controls",

                    button {
                        class: "button xxs",

                        Sprite {
                            kind: SpriteKind::PreviousXxs
                        }
                    }

                    button {
                        class: "button play-pause-button",
                        onclick: toggle_play_state,

                        Sprite {
                            kind: if play_state() == PlayState::Paused {
                                SpriteKind::PlayFilled
                            } else {
                                SpriteKind::PauseFilled
                            },
                        }
                    }

                    button {
                        class: "button xxs",

                        Sprite {
                            kind: SpriteKind::NextXxs
                        }
                    }
                }
            }

            div {
                class: "meta"
            }
        }

    }
}
