mod player;
pub use player::Player;
#[cfg(test)]
pub(crate) use player::{EMPTY_ARTIST, EMPTY_TITLE, QUEUE_EMPTY, QUEUE_TITLE};

mod favorites;
pub use favorites::Favorites;

mod account;
pub use account::{AccountMenu, appearance_options, language_options};

mod search;
pub use search::SearchBar;
