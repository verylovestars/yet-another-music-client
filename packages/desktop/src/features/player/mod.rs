mod player_view;
pub use player_view::Player;
#[cfg(test)]
pub(crate) use player_view::{
    EMPTY_ARTIST, EMPTY_TITLE, LikeControl, QUEUE_EMPTY, QUEUE_LOADING, QUEUE_TITLE,
    dislike_control, like_control, secondary_line, seek_preview,
};
