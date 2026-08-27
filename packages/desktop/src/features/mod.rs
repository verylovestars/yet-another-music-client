mod player;
pub use player::Player;
#[cfg(test)]
pub(crate) use player::{EMPTY_ARTIST, EMPTY_TITLE, QUEUE_EMPTY, QUEUE_TITLE};

mod account;
pub use account::AccountMenu;

mod search;
pub use search::SearchBar;

/// Every string the account popover renders, for a test that asserts they are
/// Russian.
#[cfg(test)]
pub(crate) fn account_menu_copy() -> &'static [&'static str] {
    account::ACCOUNT_MENU_COPY
}
