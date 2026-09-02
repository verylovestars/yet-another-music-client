//! This crate contains all shared UI for the workspace.

mod assets;
pub use assets::Assets;

pub mod theme;
pub use theme::*;

mod styled;
pub use styled::{FlexExt, TypeScaleExt};

mod icon;
pub use icon::AppIcon;

mod avatar;
pub use avatar::Avatar;

mod bordered_button;
pub use bordered_button::BorderedButton;

mod filter_chip;
pub use filter_chip::FilterChip;

mod navbar;
pub use navbar::{NavRailItem, Navbar};

mod icon_button;
pub use icon_button::IconButton;

mod filter_field;
pub use filter_field::{FILTER_HEIGHT, FILTER_PLACEHOLDER, FilterField};

mod page;
pub use page::*;

mod scroll;
pub use scroll::{AxisLockedScroll, ScrollAxis, VerticalOnly, gesture_axis};

mod pill_button;
pub use pill_button::{PillButton, PillVariant};

mod empty_state;
pub use empty_state::EmptyState;

mod skeleton;
pub use skeleton::{
    SKELETON_ROWS, Skeleton, SkeletonArtistRow, SkeletonCards, SkeletonList, pulse,
};

mod spinner;
pub use spinner::{LoadingLine, SPINNER_SIZE, SPINNER_SIZE_SMALL, Spinner};

mod search_field;
pub use search_field::{SEARCH_PLACEHOLDER, SearchField, shortcut_hint};

mod shelf_card;
pub use shelf_card::ShelfCard;

mod create_card;
pub use create_card::CreateCard;

mod context_menu;
pub use context_menu::{ContextMenu, ContextMenuItem, MENU_WIDTH};

mod artist_card;
pub use artist_card::{ARTIST_CARD_COVER, ARTIST_CARD_HEIGHT, ARTIST_CARD_WIDTH, ArtistCard};

mod track_row;
pub use track_row::{
    DURATION_SLOT as TRACK_DURATION_SLOT, ROW_HEIGHT as TRACK_ROW_HEIGHT, TrackRow,
    TrailingControl, format_duration,
};

/// The marking a surface carries when it stands in for content that does not
/// exist yet.
///
/// The design draws no badge for this, so the form is chosen here: supporting
/// copy in the tertiary text colour, the same treatment the app's other
/// provisional surfaces already use. It has to be visible — three of the
/// designed shelf subtitles are first-person claims about the user's listening,
/// and rendering those unmarked to someone with no listening history is a lie
/// the UI tells about itself — and it must not read as a failure, because
/// nothing is broken.
pub const PROVISIONAL_NOTE: &str = "Пример данных";
