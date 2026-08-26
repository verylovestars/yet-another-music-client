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

mod navbar;
pub use navbar::{NavRailItem, Navbar};

mod icon_button;
pub use icon_button::IconButton;

mod page;
pub use page::*;

mod search_field;
pub use search_field::{SEARCH_PLACEHOLDER, SearchField};

mod track_row;
pub use track_row::{TrackRow, format_duration};
