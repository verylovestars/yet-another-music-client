mod player;
pub use player::Player;
#[cfg(test)]
pub(crate) use player::{
    EMPTY_ARTIST, EMPTY_TITLE, LikeControl, OutputSlot, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE,
    like_control, output_slot,
};

mod account;
pub use account::AccountMenu;

/// Every string the account popover renders, for a test that asserts they are
/// Russian.
#[cfg(test)]
pub(crate) fn account_menu_copy() -> &'static [&'static str] {
    account::ACCOUNT_MENU_COPY
}
