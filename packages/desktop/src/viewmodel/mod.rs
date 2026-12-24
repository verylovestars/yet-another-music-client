//! Observable application state and the commands that mutate it.
//!
//! A ViewModel is a GPUI entity that does **not** implement `Render`. That one
//! line is the whole boundary: `Render` is what makes an entity a view, so its
//! absence is what makes an entity a ViewModel, and it is checkable by eye.
//!
//! Views hold `Entity<Vm>` and read it inside `render`. Reading an entity during
//! `render` registers it as a dependency of the window, so a later `cx.notify()`
//! on the ViewModel re-renders the reading view with no observation registered
//! anywhere. Writing `cx.observe(&vm, |_, _, cx| cx.notify())` next to a view
//! that already reads `vm` in `render` is dead code.
//!
//! Mutation flows one way. A view calls a named command; the command mutates and
//! calls `cx.notify()` in the same method. Views never assign to these fields.

mod app_vm;
mod collection_vm;
mod home_vm;
mod liked_vm;
// The published interface of `collection-sync-library`, which ships no view: the
// four tabs and two shelves that read it arrive in the sibling changes. Under
// `test` every item below is exercised, so the allowance covers the shipped
// binary only and a genuinely dead item still shows up in the suite's build.
#[cfg_attr(not(test), allow(dead_code))]
mod library_vm;
mod likes_vm;
mod player_vm;
mod playlist_create_vm;
mod playlist_vm;
mod preferences_vm;
mod search_history_vm;
mod search_vm;
mod session_vm;
mod theme_vm;
mod wave_vm;
pub use app_vm::{AppVm, RouteChanged};
#[cfg(test)]
pub(crate) use collection_vm::ENTITY_UNLIKE_FAILED;
/// The seam the headless suite implements. Production only ever needs
/// [`LiveEntities`], so naming the trait outside tests would be noise.
#[cfg(test)]
pub(crate) use collection_vm::EntityBackend;
/// One wording for one event, wherever it happens: Collection's cards and the
/// playlist hero both copy an address, and two strings would drift apart.
pub(crate) use collection_vm::LINK_COPIED;
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use collection_vm::PLAY_FAILED;
pub use collection_vm::{CollectionVm, LiveEntities};
pub use home_vm::HomeVm;
/// The seam the headless suite implements. Production only ever needs
/// [`LiveLibrary`], so naming the trait outside tests would be noise.
#[cfg(test)]
pub(crate) use library_vm::{ARTIST_CHUNK, LibraryBackend};
#[cfg_attr(not(test), allow(unused_imports))]
pub use library_vm::{LibraryChanged, LibraryPart, LibraryVm, LiveLibrary};
#[cfg(test)]
pub(crate) use liked_vm::{GenresBackend, UNLIKE_FAILED};
pub use liked_vm::{LikedVm, LiveGenres};
/// The seam the headless suite implements. Production only ever needs
/// [`LiveLikes`], so naming the trait outside tests would be noise.
#[cfg(test)]
pub(crate) use likes_vm::LikesBackend;
/// The dislike's two announcements have no shipped subscriber yet — the views
/// that care read the set in `render`, which is its own subscription — so under
/// `test` alone are they named here.
#[cfg(test)]
pub use likes_vm::{DislikeChanged, DislikeRefused};
pub use likes_vm::{LikeChanged, LikeRefused, LikesVm, LiveLikes};
pub use player_vm::{LiveBackend, PlaybackEvent, PlayerVm};
/// The seam the headless suite implements. Production only ever needs
/// [`LiveBackend`], so naming the trait outside tests would be noise.
#[cfg(test)]
pub(crate) use player_vm::{PlayerBackend, QUEUE_PAGE};
/// The failure line, read by the surface that draws it and by the copy audit.
#[cfg_attr(not(test), allow(unused_imports))]
pub use playlist_create_vm::CREATE_FAILED;
#[cfg(test)]
pub(crate) use playlist_create_vm::PlaylistCreateBackend;
pub use playlist_create_vm::{LivePlaylistCreate, PlaylistCreateVm};
pub use playlist_vm::PlaylistVm;
pub use preferences_vm::PreferencesVm;
pub use search_history_vm::SearchHistoryVm;
pub use search_vm::{SearchBackend, SearchVm};
pub use session_vm::SessionVm;
pub use theme_vm::ThemeVm;
#[cfg(test)]
pub(crate) use wave_vm::WaveBackend;
pub use wave_vm::{LiveWave, WaveVm};
