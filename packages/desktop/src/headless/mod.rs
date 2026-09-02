//! Headless tests for app behavior that needs a real GPUI window.
//!
//! Suite remains private and test-only through `main.rs`'s `#[cfg(test)]` gate.

mod collection;
mod home;
mod library;
mod liked;
mod likes;
mod player;
mod playlists;
mod reactivity;
mod search;
mod session;
mod settings;
mod support;
mod theme;
mod track_rows;
