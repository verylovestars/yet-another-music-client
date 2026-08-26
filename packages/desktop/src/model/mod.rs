//! Plain domain types, free of any UI framework.
//!
//! Nothing in this module may import `gpui` or `gpui_component`. That rule is
//! what makes the types here constructible in an ordinary `cargo test` with no
//! `App`, `Window` or `Context` — see the tests beside each type.

mod collection;
mod home;
mod play_state;
mod playback;
mod plural;
mod repeat;
mod route;
mod search;
mod session;
mod theme;

pub use collection::CollectionSection;
pub use home::{DESIGNED_CARDS, DESIGNED_ROWS, ShelfState, WaveState};
pub use play_state::PlayState;
pub use playback::PlaybackNotice;
pub use repeat::RepeatMode;
pub use route::Route;
pub use search::{SearchState, is_query};
pub use session::{Account, Session, SignIn};
pub use theme::{Appearance, ThemeMode};
