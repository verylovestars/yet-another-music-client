use std::collections::HashMap;

use yandex_music::YandexMusicClient;
use yandex_music::api::landing::get_landing::GetLandingOptions;
use yandex_music::api::rotor::get_station_tracks::GetStationTracksOptions;
use yandex_music::api::search::get_search::SearchOptions;
use yandex_music::api::track::get_download_info::GetDownloadInfoOptions;
use yandex_music::api::track::get_liked_tracks::GetLikedTracksOptions;
use yandex_music::api::track::get_track::GetTrackOptions;
use yandex_music::api::track::get_tracks::GetTracksOptions;
use yandex_music::api::track::remove_liked_tracks::RemoveLikedTracksOptions;
use yandex_music::model::landing::LandingType;

use crate::account::AccountSummary;
use crate::capability::{PlaybackLimit, playback_limit};
use crate::error::ApiError;
use crate::runtime::run;
use crate::shelf::ShelfEntry;
use crate::token::AccessToken;
use crate::track::TrackSummary;

/// Re-sort a batch answer into the order the ids were asked for, dropping ids
/// the service did not answer for.
///
/// Pure, so the ordering rule is testable without a request. The service does
/// not promise an order and may answer for fewer ids than were asked about, so a
/// caller that zipped positionally would mislabel every row after the first gap.
fn ordered_by_request(requested: &[String], answered: Vec<TrackSummary>) -> Vec<TrackSummary> {
    let mut by_id: HashMap<String, TrackSummary> = answered
        .into_iter()
        .map(|track| (track.id.clone(), track))
        .collect();

    requested.iter().filter_map(|id| by_id.remove(id)).collect()
}

/// The well-known station id for "Моя волна".
const MY_WAVE_STATION: &str = "user:onyourwave";

/// Whether a request may carry an account.
#[derive(Clone, Copy)]
enum Auth {
    Anonymous,
    /// The uid the token belongs to, learned from account status. The library
    /// endpoints are addressed by user id, so nothing account-bound can be
    /// requested until this is known.
    Account {
        uid: Option<u64>,
    },
}

/// The workspace's entry point to Yandex Music.
///
/// Wraps `yandex-music` so nothing else in the workspace imports the vendor's
/// types: when an endpoint changes shape, exactly one crate changes.
///
/// Every method here dispatches its request onto this crate's own tokio runtime
/// and awaits the answer through a channel, so the futures are safe to await on
/// GPUI's executor. Callers never see that.
///
/// The whole API is unofficial and undocumented. Nothing here should be written
/// as though there were a stability contract.
pub struct YMApi {
    inner: YandexMusicClient,
    auth: Auth,
}

impl YMApi {
    /// A client with no token.
    ///
    /// Built from a bare `reqwest::Client` rather than through the token builder
    /// so no empty `Authorization` header is sent at all.
    pub fn anonymous() -> Result<Self, ApiError> {
        let http = reqwest::Client::builder()
            .default_headers(client_headers())
            .build()?;

        Ok(Self {
            inner: YandexMusicClient::from_client(http),
            auth: Auth::Anonymous,
        })
    }

    /// A client carrying a token. The token is not validated here — call
    /// [`YMApi::account`] for that.
    pub fn authenticated(token: &AccessToken) -> Result<Self, ApiError> {
        let inner = YandexMusicClient::builder(token.expose())
            .build()
            .map_err(ApiError::from)?;

        Ok(Self {
            inner,
            auth: Auth::Account { uid: None },
        })
    }

    pub fn is_authenticated(&self) -> bool {
        matches!(self.auth, Auth::Account { .. })
    }

    /// Refuse a request that needs an account bound to the session.
    ///
    /// Called at the top of every account-bound method, so such a request is
    /// never issued while anonymous rather than issued and rejected. `landing3`
    /// answers HTTP 400 without a bound account, and a 400 surfaced to the user
    /// reads as a bug in this app rather than as "you are not signed in".
    pub fn require_account(&self) -> Result<(), ApiError> {
        if self.is_authenticated() {
            Ok(())
        } else {
            Err(ApiError::RequiresAccount)
        }
    }

    /// Fetch account status.
    ///
    /// Succeeds without a token — an anonymous caller gets the permissions a
    /// token-less client is granted — so this doubles as token validation: an
    /// authenticated client whose token was rejected fails here.
    pub async fn account(&mut self) -> Result<AccountSummary, ApiError> {
        let client = self.detached();
        let status = run(async move { client.get_account_status().await }).await??;

        if let Auth::Account { uid } = &mut self.auth {
            *uid = status.account.uid;
        }

        Ok(AccountSummary::from(&status))
    }

    /// What this session may do with a track, read from response fields.
    ///
    /// Two requests, because the two answers come from different places: the
    /// track metadata states the account-tier restriction, and the stream
    /// response states what was actually handed over. The stream wins.
    pub async fn playback_limit(&self, track_id: &str) -> Result<PlaybackLimit, ApiError> {
        let client = self.detached();
        let id = track_id.to_string();

        run(async move {
            // Status is best-effort: a session whose tier we cannot read is
            // treated as untiered, which errs towards showing a constraint
            // rather than towards promising full playback.
            let status = client.get_account_status().await.ok();
            let tracks = client.get_track(&GetTrackOptions::new(&id)).await?;

            let track = tracks
                .first()
                .ok_or_else(|| ApiError::Service(format!("no track with id {id}")))?;

            let limit = playback_limit(track, status.as_ref());

            // A failure here must not be read as permission: keep the metadata
            // verdict rather than upgrading it to Full.
            let Ok(streams) = client
                .get_download_info(&GetDownloadInfoOptions::new(&id))
                .await
            else {
                return Ok(limit);
            };

            // Every stream being a preview is what marks the track restricted;
            // one full stream means the full track is on offer.
            let is_preview = !streams.is_empty() && streams.iter().all(|stream| stream.preview);

            Ok(limit.refined_by_stream(is_preview, track.preview_duration))
        })
        .await?
    }

    pub async fn track(&self, track_id: &str) -> Result<TrackSummary, ApiError> {
        let client = self.detached();
        let id = track_id.to_string();

        run(async move {
            let tracks = client.get_track(&GetTrackOptions::new(&id)).await?;

            tracks
                .first()
                .map(TrackSummary::from)
                .ok_or_else(|| ApiError::Service(format!("no track with id {id}")))
        })
        .await?
    }

    /// Search. Succeeds without a token, so it is the anonymous content path.
    pub async fn search(&self, text: &str) -> Result<Vec<TrackSummary>, ApiError> {
        let client = self.detached();
        let text = text.to_string();

        run(async move {
            let results = client.search(&SearchOptions::new(text)).await?;

            Ok(results
                .tracks
                .map(|tracks| tracks.results.iter().map(TrackSummary::from).collect())
                .unwrap_or_default())
        })
        .await?
    }

    /// The ids of the user's liked tracks. Account-bound.
    pub async fn liked_track_ids(&self) -> Result<Vec<String>, ApiError> {
        self.require_account()?;

        let Auth::Account { uid: Some(uid) } = self.auth else {
            // Authenticated, but account status has not been read yet, so the
            // uid these endpoints are addressed by is unknown.
            return Err(ApiError::RequiresAccount);
        };

        let client = self.detached();

        run(async move {
            let library = client
                .get_liked_tracks(&GetLikedTracksOptions::new(uid))
                .await?;

            Ok(library.tracks.into_iter().map(|track| track.id).collect())
        })
        .await?
    }

    /// Metadata for a batch of track ids, in the order they were asked for.
    ///
    /// One request per batch instead of one per track: a library of hundreds
    /// would otherwise be hundreds of round trips. The service may answer for
    /// fewer ids than were asked about, and it does not promise an order, so the
    /// result is re-sorted here and unanswered ids are dropped — a caller that
    /// zipped requests against responses positionally would otherwise mislabel
    /// every row after the first gap.
    pub async fn tracks(&self, track_ids: &[String]) -> Result<Vec<TrackSummary>, ApiError> {
        if track_ids.is_empty() {
            return Ok(Vec::new());
        }

        let requested = track_ids.to_vec();
        let client = self.detached();

        run(async move {
            let answered = client
                .get_tracks(&GetTracksOptions::new(requested.clone()))
                .await
                .map_err(ApiError::from)?;

            Ok(ordered_by_request(
                &requested,
                answered.iter().map(TrackSummary::from).collect(),
            ))
        })
        .await?
    }

    /// Remove a track from the account's liked tracks.
    ///
    /// The only mutation this crate wraps. `add_liked_tracks` stays unwrapped
    /// until a surface exists that can reach it: every row in the collection is
    /// by construction already liked, so the only transition reachable from
    /// there is removal.
    ///
    /// The revision the service returns is discarded — nothing in this app
    /// tracks library revisions.
    pub async fn unlike_track(&self, track_id: &str) -> Result<(), ApiError> {
        self.require_account()?;

        let Auth::Account { uid: Some(uid) } = self.auth else {
            // Authenticated, but account status has not been read yet, so the
            // uid these endpoints are addressed by is unknown.
            return Err(ApiError::RequiresAccount);
        };

        let track_id = track_id.to_string();
        let client = self.detached();

        run(async move {
            client
                .remove_liked_tracks(&RemoveLikedTracksOptions::new(uid, [track_id]))
                .await
                .map_err(ApiError::from)?;

            Ok(())
        })
        .await?
    }

    /// The personal-playlist entities behind the landing feed, reduced to what a
    /// shelf card renders.
    ///
    /// Account-bound: `landing3` answers HTTP 400 for a token-less client, which
    /// is why Home has no anonymous shelf.
    ///
    /// `PersonalPlaylists` rather than `NewReleases` or `Chart` for two reasons:
    /// it is the block that means what "Собрано для вас" means, and
    /// `EntityData::PersonalPlaylist` is the *first* arm of an untagged enum, so
    /// it is the one arm no earlier arm can shadow. An entity this cannot reduce
    /// is skipped rather than failing the whole call — one unexpected shape must
    /// not empty the shelf.
    pub async fn shelf_entries(&self) -> Result<Vec<ShelfEntry>, ApiError> {
        self.require_account()?;

        let client = self.detached();

        run(async move {
            let landing = client
                .get_landing(&GetLandingOptions::new([LandingType::PersonalPlaylists]))
                .await
                .map_err(ApiError::from)?;

            Ok(landing
                .blocks
                .iter()
                .flat_map(|block| &block.entities)
                .filter_map(ShelfEntry::from_entity)
                .collect())
        })
        .await?
    }

    /// Tracks from "Моя волна".
    ///
    /// `get_station_tracks` rather than any of the three station-listing calls:
    /// those all return `Rotor`, whose `ad_params`, `settings`, `settings2`,
    /// `rup_title` and `rup_description` are not `Option` in `yandex-music`
    /// 0.7.0, so a response omitting any one of them fails to deserialise and the
    /// wave never starts. `StationTracks` carries none of those landmines, and it
    /// is the only rotor payload on this path that returns tracks at all.
    pub async fn wave_tracks(&self) -> Result<Vec<TrackSummary>, ApiError> {
        self.require_account()?;

        let client = self.detached();

        run(async move {
            let station = client
                .get_station_tracks(&GetStationTracksOptions::new(MY_WAVE_STATION).settings2(true))
                .await
                .map_err(ApiError::from)?;

            Ok(station
                .sequence
                .iter()
                .map(|item| TrackSummary::from(&item.track))
                .collect())
        })
        .await?
    }

    /// A client that can be moved onto the network runtime.
    ///
    /// `reqwest::Client` is a handle to a shared connection pool, so cloning it
    /// reuses connections rather than opening a second pool.
    fn detached(&self) -> YandexMusicClient {
        YandexMusicClient::from_client(self.inner.inner.clone())
    }
}

impl std::fmt::Debug for YMApi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The inner client holds the Authorization header, so it is never
        // formatted — only whether an account is bound.
        f.debug_struct("YMApi")
            .field("authenticated", &self.is_authenticated())
            .finish()
    }
}

/// The client identification header the service expects, without any
/// `Authorization`.
fn client_headers() -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue};

    let mut headers = HeaderMap::new();
    headers.insert(
        "X-Yandex-Music-Client",
        HeaderValue::from_static(yandex_music::DEFAULT_CLIENT_ID),
    );

    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_anonymous_client_refuses_account_bound_requests() {
        let api = YMApi::anonymous().expect("a client with no token is always constructible");

        assert!(!api.is_authenticated());
        assert!(matches!(
            api.require_account(),
            Err(ApiError::RequiresAccount)
        ));
    }

    #[test]
    fn an_authenticated_client_permits_account_bound_requests() {
        let api = YMApi::authenticated(&AccessToken::new("a-token")).expect("token accepted");

        assert!(api.is_authenticated());
        assert!(api.require_account().is_ok());
    }

    #[test]
    fn the_client_debug_does_not_leak_the_token() {
        let api = YMApi::authenticated(&AccessToken::new("y0_AgAAAABsecret")).expect("built");

        let rendered = format!("{api:?}");

        assert!(!rendered.contains("y0_AgAAAABsecret"));
        assert!(rendered.contains("authenticated: true"));
    }

    /// An account-bound request must be refused before it is issued, not after.
    #[tokio::test]
    async fn account_bound_requests_are_refused_without_reaching_the_network() {
        let api = YMApi::anonymous().expect("built");

        assert!(matches!(
            api.liked_track_ids().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.shelf_entries().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.wave_tracks().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.unlike_track("42").await,
            Err(ApiError::RequiresAccount)
        ));
    }

    /// An empty batch is answered without touching the network.
    #[tokio::test]
    async fn an_empty_batch_asks_nothing() {
        let api = YMApi::anonymous().expect("built");

        assert_eq!(api.tracks(&[]).await.expect("no request"), Vec::new());
    }

    fn summary(id: &str) -> TrackSummary {
        TrackSummary {
            id: id.to_string(),
            title: format!("track {id}"),
            artists: String::new(),
            cover_uri: None,
            duration: None,
        }
    }

    /// The service does not promise an order, and may answer for fewer ids than
    /// were asked about. Both are handled by the requested order winning and
    /// unanswered ids being dropped.
    #[test]
    fn tracks_are_returned_in_the_requested_order() {
        let requested: Vec<String> = ["10", "20", "30", "40"]
            .iter()
            .map(ToString::to_string)
            .collect();

        // Shuffled, and missing "30" entirely.
        let answered = vec![summary("40"), summary("10"), summary("20")];

        let ordered = ordered_by_request(&requested, answered);

        assert_eq!(
            ordered.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["10", "20", "40"],
            "the batch was not re-sorted into the requested order"
        );
    }

    /// A duplicate id is answered once: the second occurrence has nothing left
    /// to take, which is better than cloning a row the service sent once.
    #[test]
    fn a_repeated_id_is_not_duplicated() {
        let requested: Vec<String> = ["10", "10"].iter().map(ToString::to_string).collect();

        let ordered = ordered_by_request(&requested, vec![summary("10")]);

        assert_eq!(ordered.len(), 1);
    }
}
