mod track_menu;
pub use track_menu::{MenuState, TrackMenuContext, dislikeable, track_menu_items};

mod entity_menu;
pub use entity_menu::{EntityMenuActions, entity_menu_items};

/// What an entity card's controls reach, wired once for every surface that
/// draws one.
mod entity_card;
pub(crate) use entity_card::{EntityCardWiring, MenuHost};

#[cfg(test)]
pub(crate) fn track_menu_copy() -> &'static [&'static str] {
    track_menu::COPY
}

mod page;
pub use page::{crumb_page, route_page, windowed_crumb_page};

mod home;
pub use home::Home;

mod collection;
pub use collection::Collection;

/// The `Артисты` tab's body. Private to `views`: the route is the only caller,
/// and it reaches it through the one dispatch point in `collection.rs`.
mod collection_artists;
#[cfg(test)]
pub(crate) fn collection_copy() -> &'static [&'static str] {
    collection::COPY
}

/// The `Альбомы` tab's body. Its own file so the tab changes that filled
/// Collection's placeholders did not all edit one.
mod collection_albums;
#[cfg(test)]
pub(crate) use collection_albums::columns_at as albums_columns_at;
#[cfg(test)]
pub(crate) fn collection_albums_copy() -> &'static [&'static str] {
    collection_albums::COPY
}

/// The `Плейлисты` tab's body, for the same reason.
mod collection_playlists;
pub use collection_playlists::CollectionPlaylists;
#[cfg(test)]
pub(crate) fn collection_playlists_copy() -> &'static [&'static str] {
    collection_playlists::COPY
}

mod liked;
pub use liked::Liked;
#[cfg(test)]
pub(crate) fn liked_copy() -> &'static [&'static str] {
    liked::COPY
}

mod playlist;
pub use playlist::Playlist;
#[cfg(test)]
pub(crate) fn playlist_copy() -> &'static [&'static str] {
    playlist::COPY
}

mod search;
pub use search::Search;
#[cfg(test)]
pub(crate) use search::provisional_detail;

/// Which body form the Search route takes in a given state, for the test that
/// pins *exactly one scroller per state*. Exported rather than inlined into the
/// test so `render` and the assertion read the same decision.
#[cfg(test)]
pub(crate) use search::{BodyForm, body_form};
#[cfg(test)]
pub(crate) fn search_copy() -> &'static [&'static str] {
    search::COPY
}

mod settings;
pub use settings::Settings;
#[cfg(test)]
pub(crate) use settings::{AccountAction, QualityControl, account_row, quality_control};
