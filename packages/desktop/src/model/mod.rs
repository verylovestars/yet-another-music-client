//! Plain domain types, free of any UI framework.
//!
//! Nothing in this module may import `gpui` or `gpui_component`. That rule is
//! what makes the types here constructible in an ordinary `cargo test` with no
//! `App`, `Window` or `Context` — see the tests beside each type.
//!
//! [`grid`] is the one exception, and it takes `gpui::Pixels` alone: a `Copy`
//! newtype over `f32` with no runtime behind it. The property the rule exists
//! for — a plain `cargo test` with no `App`, `Window` or `Context` — is what
//! its own tests demonstrate.

mod collection;
mod crossfade;
mod duration;
mod entity_play;
mod genre;
mod grid;
mod home;
mod library;
mod liked_card;
// The published interface of `collection-sync-library`, which ships no view: the
// four tabs and two shelves that read it arrive in the sibling changes. Under
// `test` every item below is exercised, so the allowance covers the shipped
// binary only and a genuinely dead item still shows up in the suite's build.
#[cfg_attr(not(test), allow(dead_code))]
mod library_snapshot;
mod play_state;
mod playback;
mod playlist;
mod playlist_grid;
mod plural;
mod preferences;
mod queue;
mod repeat;
mod route;
mod search;
mod search_history;
mod search_scope;
mod session;
mod shuffle;
mod theme;
mod track_count;
mod track_id_set;
mod wave;
mod window_policy;

pub use collection::CollectionTab;
pub use crossfade::{CROSSFADE, crossfade_due};
pub use duration::{duration_line, liked_total};
pub use entity_play::EntityPlay;
pub use genre::{GENRE_CHIP_CAP, GenreChip, genre_chips};
/// The card grid's arithmetic. Shared by every Collection tab that draws one,
/// so the four of them cannot disagree about where a row ends.
pub use grid::{columns as grid_columns, row as grid_row, rows as grid_rows};
pub use home::{DESIGNED_CARDS, DESIGNED_ROWS, RecentState, ShelfState, WaveState};
pub use library::{LibraryState, RemovedTrack};
pub use library_snapshot::{Hydrated, HydrationState, LibrarySnapshotState};
pub use liked_card::{LikedCardLayout, LikedCardTitle, liked_card_layout};
pub use play_state::PlayState;
pub use playback::PlaybackFault;
pub use playlist::{DetailState, matching};
pub use playlist_grid::{PlaylistCell, ProvisionalId, account_uid, cells};
pub use preferences::{Preferences, PreferencesStore};
pub use queue::Queue;
pub use repeat::RepeatMode;
pub use route::Route;
pub use search::{MoreState, SearchEntity, SearchState, is_query};
/// The two kind labels a history row renders. Re-exported only for the copy
/// audit, which lists every Russian string the Search view draws; the view
/// itself reads them through [`SearchHistoryEntry::subtitle`].
#[cfg(test)]
pub use search_history::{QUERY_SUBTITLE, TRACK_SUBTITLE};
pub use search_history::{SearchHistory, SearchHistoryEntry, SearchHistoryStore};
pub use search_scope::SearchScope;
pub use session::{Account, Identity, Session, SignIn};
pub use shuffle::{seed_from_clock, shuffled};
pub use theme::{Appearance, ThemeMode};
pub use track_count::track_count;
pub use track_id_set::{RemovedId, TrackIdSet};
pub use wave::WaveSession;
pub use window_policy::{AfterLastWindow, after_last_window};
