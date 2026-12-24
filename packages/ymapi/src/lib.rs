//! The workspace's Yandex Music client.
//!
//! Wraps `yandex-music` so that no other package imports the vendor's types.
//! The API is unofficial and undocumented — when an endpoint changes shape,
//! exactly one crate has to change, and that is this one.
//!
//! ```no_run
//! # async fn example() -> Result<(), ymapi::ApiError> {
//! use ymapi::{Config, DeviceFlow, TokenSource, YMApi};
//!
//! // Anonymous: no token, no sign-in wall.
//! let api = YMApi::anonymous()?;
//! assert!(!api.is_authenticated());
//!
//! // Sign in without ever handling the account password.
//! let flow = DeviceFlow::new(Config::from_env()?);
//! let grant = flow.begin().await?;
//! println!("Open {} and enter {}", grant.verification_url, grant.user_code);
//! # Ok(())
//! # }
//! ```

mod account;
mod auth;
mod capability;
mod client;
mod config;
mod cover;
mod detail;
mod envelope;
mod error;
mod genre;
mod library;
mod playlists;
mod recent;
mod runtime;
mod search;
mod share;
mod shelf;
mod storage;
mod stream;
mod token;
mod track;
mod wave;

pub use account::AccountSummary;
pub use auth::{DeviceFlow, DeviceGrant, GrantStatus, TokenSource};
pub use capability::PlaybackLimit;
pub use client::YMApi;
pub use config::{Config, DEFAULT_DEVICE_NAME};
pub use cover::{CoverSize, cover_url, fetch_cover};
pub use detail::{AlbumResponse, ContextDetail, ContextKind, PlaylistResponse};
pub use error::{ApiError, AuthFailure};
pub use genre::{GenreTitle, GenresResponse};
pub use library::{
    AlbumSummary, ArtistSummary, CollectionSnapshot, LibraryEntry, PlaylistRef, PlaylistSummary,
};
pub use recent::{ContextRef, RecentContext, RecentResponse};
pub use runtime::run;
pub use search::{LAST_SEARCH_PAGE, SearchPage, SearchScope};
pub use share::{liked_playlist_url, share_url};
pub use shelf::{LandingResponse, ShelfEntry};
pub use storage::{StorageError, TokenStore};
pub use stream::{Activation, StreamQuality, StreamSource};
pub use token::AccessToken;
pub use track::TrackSummary;
pub use wave::{WaveBatch, WaveFeedback};
