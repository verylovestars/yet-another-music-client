mod player_view;
pub use player_view::Player;
#[cfg(test)]
pub(crate) use player_view::{
    EMPTY_ARTIST, EMPTY_TITLE, LikeControl, OutputSlot, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE,
    like_control, output_slot,
};
