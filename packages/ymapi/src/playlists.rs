//! Creating a playlist: the one write in this crate that is not a like.
//!
//! `POST users/{uid}/playlists/create` answers with a playlist that was made a
//! moment ago, and that is exactly the answer the vendor's
//! [`Playlist`](yandex_music::model::playlist::Playlist) cannot read: it
//! requires `playlistUuid`, `cover`, `created`, `modified`, `ogImage`,
//! `revision` and `snapshot`, none of them `Option`
//! (`model/playlist/mod.rs:18-52`), and a playlist with no tracks has no cover
//! and no `ogImage` to give. One dropped key would fail the whole response, and
//! the card the user just asked for would never appear.
//!
//! So the response is read through a wire model in which **every** field is
//! optional, exactly as `detail.rs` already does for the two detail bodies and
//! for the same recorded reason. Nothing here is `#[serde(untagged)]`: the point
//! is to make an absent key survivable, not to guess at a shape.

use serde::Deserialize;

use crate::envelope::{Envelope, non_blank};
use crate::library::PlaylistSummary;
use crate::recent::ContextRef;

/// The answer to `POST users/{uid}/playlists/create`.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub(crate) struct CreatedPlaylistResponse(Envelope<CreatedPlaylist>);

impl CreatedPlaylistResponse {
    /// The card the service just made, or the failure it reported.
    ///
    /// A playlist whose owner or kind cannot be read is a **failure** rather than
    /// a skipped entry, which is where this parts company with the list
    /// reductions: those drop one card out of many, while this one has exactly
    /// one card to answer with and a card that cannot be opened is not it.
    pub(crate) fn into_summary(self) -> Result<PlaylistSummary, crate::ApiError> {
        let created = self.0.into_result("creating a playlist")?;

        created.into_summary().ok_or_else(|| {
            crate::ApiError::Service(
                "creating a playlist answered without an owner, a kind or a title".to_string(),
            )
        })
    }
}

/// Every field optional, including the two that identify the playlist: the
/// reduction decides what an unusable answer is, not `serde`.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CreatedPlaylist {
    #[serde(default)]
    uid: Option<u64>,
    /// Widened from the vendor's `u32`, because [`ContextRef::Playlist`] carries
    /// a `u64` and the route value is what this becomes.
    #[serde(default)]
    kind: Option<u64>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    owner: Option<WireOwner>,
    #[serde(default)]
    cover: Option<WireCover>,
    #[serde(default)]
    track_count: Option<u64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireOwner {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    login: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WireCover {
    #[serde(default)]
    uri: Option<String>,
}

impl CreatedPlaylist {
    fn into_summary(self) -> Option<PlaylistSummary> {
        let owner = self.owner.unwrap_or_default();

        Some(PlaylistSummary {
            context: ContextRef::Playlist {
                uid: self.uid?,
                kind: self.kind?,
            },
            title: non_blank(self.title.as_deref())?,
            cover_uri: non_blank(self.cover.unwrap_or_default().uri.as_deref()),
            owner_name: non_blank(owner.name.as_deref())
                .or_else(|| non_blank(owner.display_name.as_deref()))
                .or_else(|| non_blank(owner.login.as_deref())),
            track_count: self.track_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ApiError;

    /// The captured answer to a real `playlists/create`, trimmed but otherwise
    /// as the service wrote it.
    const LIVE_CREATED: &str = include_str!("../fixtures/playlist_created.json");

    #[test]
    fn the_captured_creation_reduces_to_a_card() {
        let response: CreatedPlaylistResponse =
            serde_json::from_str(LIVE_CREATED).expect("the fixture is JSON");

        let summary = response.into_summary().expect("the fixture is a card");

        assert!(matches!(summary.context, ContextRef::Playlist { .. }));
        assert_eq!(summary.title, "Вечер");
        assert_eq!(summary.track_count, Some(0));
    }

    /// The shape every newly created playlist actually has: no cover, no
    /// description, no tracks. The absent fields must be absent rather than
    /// fatal.
    #[test]
    fn a_playlist_with_no_cover_and_no_tracks_still_decodes() {
        let response: CreatedPlaylistResponse = serde_json::from_str(
            r#"{"result":{"uid":1,"kind":1010,"title":"Вечер","owner":{"login":"ada"}}}"#,
        )
        .expect("an answer missing every optional key is still JSON this reads");

        let summary = response.into_summary().expect("it is a card");

        assert_eq!(summary.cover_uri, None);
        assert_eq!(summary.track_count, None);
        assert_eq!(summary.owner_name.as_deref(), Some("ada"));
    }

    /// A card that cannot be opened is not a card. Unlike the list reductions,
    /// which drop one entry of many, this has one answer to give.
    #[test]
    fn an_answer_with_no_kind_is_a_failure_rather_than_an_unopenable_card() {
        let response: CreatedPlaylistResponse =
            serde_json::from_str(r#"{"result":{"uid":1,"title":"Вечер"}}"#)
                .expect("the body is JSON");

        assert!(matches!(response.into_summary(), Err(ApiError::Service(_))));
    }

    /// The envelope's error still wins, so an expired session reaches the caller
    /// as `Expired` rather than as a decoding complaint.
    #[test]
    fn a_reported_error_is_the_failure() {
        let response: CreatedPlaylistResponse =
            serde_json::from_str(r#"{"error":{"name":"session-expired"}}"#)
                .expect("the body is JSON");

        assert!(matches!(response.into_summary(), Err(ApiError::Expired)));
    }

    /// An owner named only by a blank string falls through to the login, the
    /// same rule the list reduction follows.
    #[test]
    fn a_blank_owner_name_falls_through_to_the_login() {
        let response: CreatedPlaylistResponse = serde_json::from_str(
            r#"{"result":{"uid":1,"kind":2,"title":"Вечер","owner":{"name":"  ","login":"ada"}}}"#,
        )
        .expect("the body is JSON");

        assert_eq!(
            response
                .into_summary()
                .expect("it is a card")
                .owner_name
                .as_deref(),
            Some("ada")
        );
    }
}
