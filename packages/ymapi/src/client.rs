use std::collections::HashMap;

use yandex_music::YandexMusicClient;
use yandex_music::api::album::get_albums::GetAlbumsOptions;
use yandex_music::api::artist::get_artist::GetArtistOptions;
use yandex_music::api::collection::sync::{CollectionSyncOption, CollectionSyncOptions};
use yandex_music::api::playlist::get_all_playlists::GetAllPlaylistsOptions;
use yandex_music::api::playlist::get_playlists::GetPlaylistsOptions;
use yandex_music::api::rotor::get_station_tracks::GetStationTracksOptions;
use yandex_music::api::track::add_disliked_tracks::AddDislikedTracksOptions;
use yandex_music::api::track::add_liked_tracks::AddLikedTracksOptions;
use yandex_music::api::track::get_disliked_tracks::GetDislikedTracksOptions;
use yandex_music::api::track::get_download_info::GetDownloadInfoOptions;
use yandex_music::api::track::get_file_info::GetFileInfoOptions;
use yandex_music::api::track::get_liked_tracks::GetLikedTracksOptions;
use yandex_music::api::track::get_track::GetTrackOptions;
use yandex_music::api::track::get_tracks::GetTracksOptions;
use yandex_music::api::track::remove_disliked_tracks::RemoveDislikedTracksOptions;
use yandex_music::api::track::remove_liked_tracks::RemoveLikedTracksOptions;
use yandex_music::model::info::download_info::TrackDownloadInfo;
use yandex_music::model::landing::LandingType;
use yandex_music::model::track::Track;

use crate::account::AccountSummary;
use crate::capability::{PlaybackLimit, playback_limit};
use crate::detail::{AlbumResponse, ContextDetail, PlaylistResponse};
use crate::envelope::Envelope;
use crate::error::ApiError;
use crate::genre::{GenreTitle, GenresResponse};
use crate::library::{
    AlbumSummary, ArtistSummary, CollectionSnapshot, PlaylistRef, PlaylistSummary,
};
use crate::playlists::CreatedPlaylistResponse;
use crate::recent::{ContextRef, RecentContext, RecentResponse};
use crate::runtime::run;
use crate::search::{SearchPage, SearchResponse, SearchScope};
use crate::shelf::{LandingResponse, ShelfEntry};
use crate::stream::{Activation, StreamQuality, StreamSource, decodable_codecs, is_decodable};
use crate::token::AccessToken;
use crate::track::TrackSummary;
use crate::wave::{WaveBatch, WaveFeedback};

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

/// The address of one of the four entity-like endpoints.
///
/// Pure, and split out from the two methods that call it, because the address is
/// the only part of these requests that can be checked without a network: the
/// service answers `{"result": {...}}` on success and there is nothing else to
/// assert about a call whose whole effect is remote.
///
/// `add-multiple` / `remove-multiple` rather than the singular `add?album-id=`
/// and `albums/{id}/remove` forms the vendored crate models
/// (`yandex-music-0.7.0/src/api/album/add_liked_album.rs:24-27`,
/// `.../remove_liked_album.rs:21-27`). Two reasons, and the first is
/// disqualifying: the vendor types the album id and the playlist kind as `u32`,
/// while every id this crate carries is `u64` — wrapping them would truncate a
/// real identity into a different, real one. The second is that the multiple
/// form is the same shape `like_track` already goes through
/// (`.../track/add_liked_tracks.rs:33-40`), a POST with one form field whose
/// value is a comma-joined list, so this crate keeps one mental model for likes
/// rather than two.
fn likes_path(account: u64, noun: &str, liked: bool) -> String {
    let verb = if liked { "add" } else { "remove" };

    format!(
        "{}users/{account}/likes/{noun}/{verb}-multiple",
        yandex_music::API_PATH
    )
}

/// How a playlist is named in a `playlist-ids` value.
///
/// `{uid}:{kind}` — the same colon-joined pair the service writes in
/// `contextItem` and that [`ContextRef::parse`] reads back
/// (`recent.rs:37-44`), so the identity has one spelling across this crate. The
/// vendored singular endpoint spells it with a hyphen inside a *path segment*
/// (`.../playlist/remove_liked_playlist.rs:31-35`); that is a different
/// endpoint's grammar and is deliberately not copied here.
fn playlist_like_id(uid: u64, kind: u64) -> String {
    format!("{uid}:{kind}")
}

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
    /// Kept for the callers that want only the verdict. The work is
    /// [`resolve_capability`]'s, which [`YMApi::activation`] also uses, so the
    /// rule exists once.
    pub async fn playback_limit(&self, track_id: &str) -> Result<PlaybackLimit, ApiError> {
        let client = self.detached();
        let id = track_id.to_string();

        run(async move {
            resolve_capability(&client, &id)
                .await
                .map(|(_, limit, _)| limit)
        })
        .await?
    }

    /// Everything one activation needs: the metadata, the limit, and a playable
    /// stream.
    ///
    /// One pass. Asking separately meant `get_track` twice and
    /// `get_account_status` twice for a single click, because `track` and
    /// `playback_limit` each fetched what the other had already seen. The
    /// download-info answer is used both for preview detection and as the
    /// fallback URL rather than being thrown away.
    ///
    /// No stream is requested at all for an unavailable track: there is nothing
    /// to play, and asking anyway would be a request whose answer is discarded.
    pub async fn activation(
        &self,
        track_id: &str,
        quality: StreamQuality,
    ) -> Result<Activation, ApiError> {
        let client = self.detached();
        let http = self.inner.inner.clone();
        let id = track_id.to_string();

        run(async move {
            let (track, limit, offered) = resolve_capability(&client, &id).await?;

            let stream = if matches!(limit, PlaybackLimit::Unavailable) {
                None
            } else {
                // A resolution failure is not a metadata failure: the caller
                // still gets the track and the limit, and renders the fault for
                // the missing stream.
                resolve_stream(&client, &http, &id, quality, offered.as_deref())
                    .await
                    .ok()
            };

            Ok(Activation {
                track: TrackSummary::from(&track),
                limit,
                stream,
            })
        })
        .await?
    }

    /// A playable stream for a track, with no capability check.
    ///
    /// [`YMApi::activation`] is what a click should call — it establishes the
    /// limit that bounds playback in the same pass. This exists for the case
    /// where the limit is already known and only the URL is missing, and for the
    /// live tests that probe what the service actually serves.
    pub async fn stream_source(
        &self,
        track_id: &str,
        quality: StreamQuality,
    ) -> Result<StreamSource, ApiError> {
        let client = self.detached();
        let http = self.inner.inner.clone();
        let id = track_id.to_string();

        run(async move { resolve_stream(&client, &http, &id, quality, None).await }).await?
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
    ///
    /// `scope` carries two variants where the vendored `SearchType` reaches
    /// five, because the other three are a way to fail a working track search.
    /// Reading the `albums`, `artists` or `playlists` branches of a response
    /// means deserialising `Playlist`, which has ten non-`Option` fields
    /// (`yandex-music-0.7.0/src/model/playlist/mod.rs:18-52`), and
    /// `BestResult`, whose hand-written `Deserialize` hard-errors on an
    /// unrecognised `type` (`.../model/search/best_result.rs:58`) — either
    /// fails the whole `Search` response, not just the branch nobody asked
    /// for. No album, artist or podcast route exists for such a result to open
    /// into either, so the projection below stays tracks-only.
    ///
    /// The text is percent-encoded here because this is the only layer that
    /// knows a URL is involved; callers deal in strings a human typed.
    ///
    /// **The page is the caller's.** `SearchOptions::new` defaults it to `0`
    /// (`yandex-music-0.7.0/src/api/search/get_search.rs:17-31`) and this
    /// wrapper used to leave it there, which is why the application could only
    /// ever see the first twenty tracks of any result set. It is a parameter
    /// now, and both wired scopes page identically — `type=all` and
    /// `type=track` returned the same track ids for pages 0, 1 and 2 when it
    /// was measured — so one code path serves both.
    ///
    /// **`per_page` comes back from the section, not from the envelope.**
    /// `Search::per_page` (`.../model/search/mod.rs:19-36`) was `null` for
    /// `type=all` and populated only for `type=track`; the per-section
    /// `SearchResult<Track>::per_page` was `20` in both, and is present
    /// whenever the section is.
    ///
    /// **`total` is not returned at all**, though the section carries it. It
    /// bounds nothing the caller can reach — the service omits the `tracks`
    /// section from page 100 onwards whatever `total` claims — and it is not
    /// stable between two requests for the same query. [`SearchPage`] records
    /// the measurement in full.
    /// One page of search results for a scope this wrapper can project.
    ///
    /// Issues and decodes its own request rather than going through
    /// `yandex_music`'s `search()`. Two properties of the vendored crate made
    /// that unavoidable once albums and playlists were wanted: `BestResult` has
    /// a hand-written `Deserialize` that hard-errors on an unrecognised `type`,
    /// and `Playlist` has ten non-`Option` fields — either can fail the *whole*
    /// response and turn a working track search into a failed one. The wire
    /// types in `search.rs` are all-optional and skip what they cannot read,
    /// which is what makes widening safe.
    ///
    /// No account guard: search succeeds anonymously.
    pub async fn search(
        &self,
        text: &str,
        scope: SearchScope,
        page: u32,
    ) -> Result<SearchPage, ApiError> {
        let url = format!(
            "{}{}",
            yandex_music::API_PATH,
            crate::search::search_path(text, scope, page)
        );

        self.fetch::<SearchResponse>(url)
            .await?
            .into_page(scope, page)
    }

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

    /// The ids of the account's disliked tracks.
    ///
    /// The mirror image of [`YMApi::liked_track_ids`]: same two guards, same
    /// detached client, the other endpoint, and the same `Library` shape read
    /// back. The service's order is preserved so a caller can restore one id at
    /// the index it held.
    pub async fn disliked_track_ids(&self) -> Result<Vec<String>, ApiError> {
        self.require_account()?;

        let Auth::Account { uid: Some(uid) } = self.auth else {
            // Authenticated, but account status has not been read yet, so the
            // uid these endpoints are addressed by is unknown.
            return Err(ApiError::RequiresAccount);
        };

        let client = self.detached();

        run(async move {
            let library = client
                .get_disliked_tracks(&GetDislikedTracksOptions::new(uid))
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

    /// Add a track to the account's liked tracks.
    ///
    /// The mirror image of [`YMApi::unlike_track`]: same guards, same detached
    /// client, the other endpoint. The revision the service returns is
    /// discarded — nothing in this app tracks library revisions.
    pub async fn like_track(&self, track_id: &str) -> Result<(), ApiError> {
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
                .add_liked_tracks(&AddLikedTracksOptions::new(uid, [track_id]))
                .await
                .map_err(ApiError::from)?;

            Ok(())
        })
        .await?
    }

    /// Remove a track from the account's liked tracks.
    ///
    /// The mirror image of [`YMApi::like_track`]. The revision the service
    /// returns is discarded — nothing in this app tracks library revisions.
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

    /// Record a dislike for a track.
    ///
    /// The mirror image of [`YMApi::like_track`] against the dislikes family:
    /// same guards, same detached client. The service drops the like when a
    /// dislike is added; the revision it returns is discarded, because nothing
    /// in this app tracks library revisions.
    pub async fn dislike_track(&self, track_id: &str) -> Result<(), ApiError> {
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
                .add_disliked_tracks(&AddDislikedTracksOptions::new(uid, [track_id]))
                .await
                .map_err(ApiError::from)?;

            Ok(())
        })
        .await?
    }

    /// Remove a dislike from a track.
    ///
    /// The mirror image of [`YMApi::dislike_track`]. Its address is
    /// `dislikes/tracks/remove` — the vendor's transcription of the service,
    /// asymmetric with every `-multiple` sibling in this family and pinned by
    /// `the_dislike_calls_build_the_documented_paths`.
    pub async fn undislike_track(&self, track_id: &str) -> Result<(), ApiError> {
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
                .remove_disliked_tracks(&RemoveDislikedTracksOptions::new(uid, [track_id]))
                .await
                .map_err(ApiError::from)?;

            Ok(())
        })
        .await?
    }

    /// The account's collection — liked artists, liked albums, liked playlists
    /// and the recency of its liked tracks — in one request.
    ///
    /// `POST collection/sync` with the four sections named and
    /// `allValuesRequired: true`: no revision is sent and the whole collection
    /// comes back, because a revision-based delta means persisting revisions and
    /// reconciling against a list this app does not keep between runs.
    ///
    /// The clips section is deliberately not requested — nothing in this app
    /// draws a clip — and the liked-tracks section is requested for its newest
    /// timestamp alone. Measured on 2026-09-02: that section was 118 707 of the
    /// answer's 121 870 bytes, one entry per liked track. It is the price of the
    /// `"Обновлён …"` line, and if it ever stops being worth paying, the section
    /// can be dropped and the line omitted, which the screen already handles.
    ///
    /// Account-bound and refused here rather than by the service, exactly as
    /// [`YMApi::liked_track_ids`] is — though unlike the library endpoints this
    /// one is not addressed by uid, so a bound account is enough and read
    /// account status is not required.
    pub async fn collection_snapshot(&self) -> Result<CollectionSnapshot, ApiError> {
        self.require_account()?;

        let client = self.detached();

        run(async move {
            let every_value = || CollectionSyncOption::new().all_values_required(true);

            let collection = client
                .collection_sync(
                    &CollectionSyncOptions::new()
                        .liked_albums(every_value())
                        .liked_artists(every_value())
                        .liked_playlists(every_value())
                        .liked_tracks(every_value()),
                )
                .await
                .map_err(ApiError::from)?;

            Ok(CollectionSnapshot::from_collection(collection))
        })
        .await?
    }

    /// Metadata for a set of artist ids, in the order they were asked for.
    ///
    /// **One request per id**, because the vendored crate exposes no batch form
    /// for artists — `artists/{id}` is the only shape there is. They are issued
    /// together inside a single [`run`] rather than one after another: a chunk
    /// of eight sequential round trips at ~100 ms each is most of a second per
    /// eight cards, and the caller chunks precisely so the grid fills as answers
    /// land. `tokio::spawn` plus awaited handles, so no `futures` crate is added
    /// for a `join_all`.
    ///
    /// An id whose request failed, or whose answer the reduction cannot read,
    /// yields no entry rather than failing the chunk — one gap costs one card.
    pub async fn artists(&self, ids: &[u64]) -> Result<Vec<ArtistSummary>, ApiError> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let requested = ids.to_vec();
        // The connection pool rather than one client: each spawned request needs
        // a client of its own, and cloning the pool reuses connections instead of
        // opening one per artist.
        let http = self.http();

        run(async move {
            let mut pending = Vec::with_capacity(requested.len());

            for id in &requested {
                let client = YandexMusicClient::from_client(http.clone());
                let id = *id;

                pending.push(tokio::spawn(async move {
                    let info = client
                        .get_artist(&GetArtistOptions::new(id.to_string()))
                        .await
                        .ok()?;

                    ArtistSummary::from_artist(&info.artist)
                }));
            }

            let mut answered: HashMap<u64, ArtistSummary> = HashMap::new();
            for handle in pending {
                // A panicked join is one missing card, exactly as a refused
                // request is.
                if let Ok(Some(summary)) = handle.await {
                    answered.insert(summary.id, summary);
                }
            }

            // The requested order wins, for the reason `ordered_by_request`
            // states: answers arrive in whatever order the network settles them.
            Ok(requested
                .iter()
                .filter_map(|id| answered.remove(id))
                .collect())
        })
        .await?
    }

    /// Metadata for a batch of album ids, in the order they were asked for.
    ///
    /// One request for the batch — the crate does expose a batch form here, a
    /// `POST albums` carrying a comma-joined `album-ids` form field rather than
    /// the query string the shape of the URL suggests.
    ///
    /// That form takes `u32` while `collection/sync` answers `u64`, so the
    /// conversion is checked and an id that does not fit is skipped. Real album
    /// ids are far below the boundary; the check is there so the failure mode is
    /// a missing card rather than the wrong one.
    pub async fn albums(&self, ids: &[u64]) -> Result<Vec<AlbumSummary>, ApiError> {
        // Checked, never truncated. An id that does not fit is dropped here and
        // is simply never asked about.
        let requested: Vec<u32> = ids
            .iter()
            .filter_map(|id| u32::try_from(*id).ok())
            .collect();

        if requested.is_empty() {
            return Ok(Vec::new());
        }

        let client = self.detached();

        run(async move {
            let answered = client
                .get_albums(&GetAlbumsOptions::new(requested.clone()))
                .await
                .map_err(ApiError::from)?;

            let mut by_id: HashMap<u32, AlbumSummary> = answered
                .iter()
                .filter_map(|album| Some((album.id?, AlbumSummary::from_album(album)?)))
                .collect();

            Ok(requested.iter().filter_map(|id| by_id.remove(id)).collect())
        })
        .await?
    }

    /// The playlists this account owns, in the order the service lists them.
    ///
    /// Addressed by uid, so it carries the same two guards
    /// [`YMApi::liked_track_ids`] does: anonymous is refused, and so is an
    /// authenticated client that has not read account status and therefore does
    /// not know the uid the endpoint is addressed by.
    ///
    /// Probed on 2026-09-02: eleven playlists, kinds `102` and `1000..=1009`.
    /// The `Мне нравится` pseudo-playlist (kind 3) was **not** among them, so a
    /// surface drawing this list beside a Liked card does not have to filter it
    /// out.
    ///
    /// A playlist the reduction cannot read is skipped rather than failing the
    /// list.
    pub async fn own_playlists(&self) -> Result<Vec<PlaylistSummary>, ApiError> {
        self.require_account()?;

        let Auth::Account { uid: Some(uid) } = self.auth else {
            // Authenticated, but account status has not been read yet, so the
            // uid this endpoint is addressed by is unknown.
            return Err(ApiError::RequiresAccount);
        };

        let client = self.detached();

        run(async move {
            let answered = client
                .get_all_playlists(&GetAllPlaylistsOptions::new(uid))
                .await
                .map_err(ApiError::from)?;

            Ok(answered
                .iter()
                .filter_map(PlaylistSummary::from_playlist)
                .collect())
        })
        .await?
    }

    /// Metadata for a set of liked playlist refs, in the order they were asked
    /// for.
    ///
    /// The endpoint takes **one owner and many kinds**, while liked refs span
    /// many owners, so the refs are grouped by `uid` and one request goes out per
    /// distinct owner. The union is re-ordered back into the requested ref order
    /// afterwards, the same rule [`YMApi::tracks`] applies to its batches.
    ///
    /// Account-bound but not uid-addressed by *this* account: the uid in the path
    /// is the playlist's owner, which the ref states, so a client that has not
    /// read account status can still issue it.
    ///
    /// An owner whose request failed costs that owner's playlists and nothing
    /// else, and a playlist the reduction cannot read is skipped.
    ///
    /// Defined here rather than in `collection-playlists-tab`, which is the only
    /// surface that draws them, so that change consumes an interface instead of
    /// widening one.
    pub async fn liked_playlists(
        &self,
        refs: &[PlaylistRef],
    ) -> Result<Vec<PlaylistSummary>, ApiError> {
        if refs.is_empty() {
            return Ok(Vec::new());
        }

        self.require_account()?;

        let requested: Vec<ContextRef> = refs.iter().copied().map(ContextRef::from).collect();

        // Grouped rather than one request per ref: an account that likes eight
        // playlists by one editor is one request, not eight.
        let mut by_owner: Vec<(u64, Vec<u32>)> = Vec::new();
        for reference in refs {
            // A kind the endpoint's type cannot carry is skipped, never
            // truncated — the same rule the album batch follows.
            let Ok(kind) = u32::try_from(reference.kind) else {
                continue;
            };

            match by_owner.iter_mut().find(|(uid, _)| *uid == reference.uid) {
                Some((_, kinds)) => kinds.push(kind),
                None => by_owner.push((reference.uid, vec![kind])),
            }
        }

        let client = self.detached();

        run(async move {
            let mut by_context: HashMap<ContextRef, PlaylistSummary> = HashMap::new();

            for (uid, kinds) in by_owner {
                let Ok(answered) = client
                    .get_playlists(&GetPlaylistsOptions::new(uid).kinds(kinds))
                    .await
                else {
                    // One owner's request failing must not empty the tab.
                    continue;
                };

                for summary in answered.iter().filter_map(PlaylistSummary::from_playlist) {
                    by_context.insert(summary.context, summary);
                }
            }

            Ok(requested
                .iter()
                .filter_map(|context| by_context.remove(context))
                .collect())
        })
        .await?
    }

    /// Create a playlist for the signed-in account, and answer with the card it
    /// becomes.
    ///
    /// **One request, and no second one to read the result back**: the creation
    /// response already carries the owner, kind, title and cover that a card
    /// draws, so re-listing the account's playlists afterwards would be a round
    /// trip for data already in hand.
    ///
    /// `visibility=public` is fixed here because the app draws no control for it
    /// and a value it sends is a promise it makes. Public is the service's own
    /// default, so a playlist created here behaves like a playlist created in any
    /// other client on the same account — and the share link this app copies for
    /// a playlist would 404 for its recipient if it quietly made private ones.
    ///
    /// Addressed by the account's own uid, which the client learns only from
    /// account status, so a client that has not asked is refused before a request
    /// goes out rather than after.
    ///
    /// Written against `self.post_form` rather than
    /// [`YandexMusicClient::create_playlist`] for the reason `playlists.rs`
    /// records: the vendor's `Playlist` requires seven fields a playlist created
    /// a moment ago does not have. The path and the form the vendor's
    /// `CreatePlaylistOptions` builds (`api/playlist/create_playlist.rs:35-42`)
    /// are reproduced exactly; only the *reading* of the answer differs.
    pub async fn create_playlist(&self, title: &str) -> Result<PlaylistSummary, ApiError> {
        self.require_account()?;

        let Auth::Account { uid: Some(uid) } = self.auth else {
            // Authenticated, but account status has not been read yet, so the
            // uid this endpoint is addressed by is unknown. No request reaches
            // the network.
            return Err(ApiError::RequiresAccount);
        };

        let title = title.trim();
        if title.is_empty() {
            // A title the caller has not finished typing is not a request to
            // make. Refused here as well as in the dialog, so the rule holds for
            // every caller.
            return Err(ApiError::Service("a playlist needs a title".to_string()));
        }

        let url = format!("{}users/{uid}/playlists/create", yandex_music::API_PATH);
        let form = [
            ("title", title.to_string()),
            ("visibility", "public".to_string()),
        ];

        self.post_form::<CreatedPlaylistResponse>(url, &form)
            .await?
            .into_summary()
    }

    /// Like or unlike an album, in one call for both directions.
    ///
    /// One method with a `liked` flag rather than an `add`/`remove` pair,
    /// because every caller reaches here from a toggle that already holds the
    /// answer: two methods would put an `if` at each call site whose branches
    /// differ by one word, and that is the `if` that gets inverted.
    ///
    /// Guarded exactly as [`YMApi::like_track`] is: refused while anonymous, and
    /// refused again while authenticated but before account status has been read,
    /// since the endpoint is addressed by the account's own uid and that uid is
    /// only learned from [`YMApi::account`]. Issuing the request to find out
    /// would spend a round trip to be told what this already knows.
    ///
    /// `&mut self` mirrors [`YMApi::account`]: a caller has to have called that
    /// first for the uid to exist at all, so it already holds the client
    /// mutably, and taking it here keeps a like from being issued through a
    /// shared handle whose uid nobody established.
    ///
    /// The service's answer is discarded. It carries a library revision and
    /// nothing in this app tracks revisions — the same decision `like_track`
    /// made.
    pub async fn set_album_liked(&mut self, id: u64, liked: bool) -> Result<(), ApiError> {
        self.require_account()?;
        let account = self.account_uid()?;

        self.post_form::<Envelope<serde::de::IgnoredAny>>(
            likes_path(account, "albums", liked),
            &[("album-ids", id.to_string())],
        )
        .await?
        .into_result("the like")
        .map(|_| ())
    }

    /// Like or unlike a playlist, in one call for both directions.
    ///
    /// `uid` is the playlist **owner's**, taken straight off
    /// [`ContextRef::Playlist`]; the account's own uid is the one in the path and
    /// never leaves this crate. The two are different numbers for every saved
    /// playlist and identical for every own one, which is precisely why the
    /// distinction has to be made here rather than by a caller holding one `uid`
    /// and hoping.
    ///
    /// Same guards, same discarded revision, and the same reason for a `liked`
    /// flag as [`YMApi::set_album_liked`].
    pub async fn set_playlist_liked(
        &mut self,
        uid: u64,
        kind: u64,
        liked: bool,
    ) -> Result<(), ApiError> {
        self.require_account()?;
        let account = self.account_uid()?;

        self.post_form::<Envelope<serde::de::IgnoredAny>>(
            likes_path(account, "playlists", liked),
            &[("playlist-ids", playlist_like_id(uid, kind))],
        )
        .await?
        .into_result("the like")
        .map(|_| ())
    }

    /// The personal-playlist entities behind the landing feed, reduced to what a
    /// shelf card renders.
    ///
    /// Account-bound: `landing3` answers HTTP 400 for a token-less client, which
    /// is why Home has no anonymous shelf.
    ///
    /// `personal-playlists` rather than `new-releases` or `chart` because it is
    /// the block that means what "Собрано для вас" means. The block name comes
    /// from the vendor's own [`LandingType`] so the wire vocabulary is not copied
    /// into this crate; note that its spelling omits the hyphen
    /// (`yandex-music-0.7.0/src/model/landing/mod.rs:89`) and the service answers
    /// to both forms, verified by
    /// `tests::probe_what_the_landing_feed_names_as_a_cover`.
    ///
    /// This is the one endpoint that does **not** go through
    /// `YandexMusicClient::get_landing`. That call cannot succeed against the live
    /// service — two required-field mismatches in `yandex-music` 0.7.0 reject the
    /// real body, and either one fails the whole `Landing`. The reasoning, the
    /// exact failures and the alternatives rejected are written down once, beside
    /// the model that replaces it, in `shelf.rs`. The endpoint's path and base URL
    /// are still the vendor's, so nothing about the address is duplicated here.
    ///
    /// An entity the model cannot read is skipped rather than failing the call —
    /// one unexpected shape must not empty the shelf.
    pub async fn shelf_entries(&self) -> Result<Vec<ShelfEntry>, ApiError> {
        self.require_account()?;

        let url = format!(
            "{}landing3?blocks={}",
            yandex_music::API_PATH,
            LandingType::PersonalPlaylists
        );

        self.fetch::<LandingResponse>(url).await?.into_entries()
    }

    /// The account's recently played albums and playlists, newest first.
    ///
    /// `play_contexts` is the block that means what `"Недавно прослушанное"`
    /// means: the service answers with the *contexts* the account opened — an
    /// album or a playlist per entity — rather than with individual tracks, which
    /// it exposes no history of at all. Probed against the live service on
    /// 2026-08-29: HTTP 200, one `play-contexts` block, eight entities of mixed
    /// kind.
    ///
    /// Account-bound, and refused here rather than by the service: the same
    /// request without a token answers HTTP 400, so an anonymous call would spend
    /// a round trip to learn what `require_account` already knows.
    ///
    /// Deserialised by this crate rather than through
    /// `YandexMusicClient::get_landing`, for the reasons written down once in
    /// `shelf.rs`. An entity the model cannot read is skipped rather than failing
    /// the call.
    pub async fn recent_contexts(&self) -> Result<Vec<RecentContext>, ApiError> {
        self.require_account()?;

        let url = format!(
            "{}landing3?blocks={}",
            yandex_music::API_PATH,
            LandingType::PlayContexts
        );

        self.fetch::<RecentResponse>(url).await?.into_contexts()
    }

    /// One playlist or album, with its tracks.
    ///
    /// **No account guard, deliberately.** Both endpoints answer HTTP 200 without
    /// a token (probed 2026-08-29), and `guest-mode` requires a surface that can
    /// be reached anonymously to be reached anonymously. A `require_account` here
    /// would gate a screen the service does not gate.
    ///
    /// One round trip in both cases: the playlist body carries every track inline
    /// — 162 of them in 486 KB for the playlist probed — and the album body
    /// carries its volumes, so nothing pages and no second request resolves the
    /// list.
    /// The uid the library endpoints are addressed by, learned from account
    /// status and never published.
    ///
    /// Authenticated but unread status is a real state — [`Self::account`] is
    /// what fills it — and it is not the same thing as being anonymous, so it
    /// answers `RequiresAccount` rather than panicking. Same guard
    /// [`Self::liked_track_ids`] carries inline; lifted here because three calls
    /// now need it.
    fn account_uid(&self) -> Result<u64, ApiError> {
        match self.auth {
            Auth::Account { uid: Some(uid) } => Ok(uid),
            _ => Err(ApiError::RequiresAccount),
        }
    }

    pub async fn context_detail(&self, context: ContextRef) -> Result<ContextDetail, ApiError> {
        match context {
            ContextRef::Playlist { uid, kind } => {
                let url = format!("{}users/{uid}/playlists/{kind}", yandex_music::API_PATH);
                self.fetch::<PlaylistResponse>(url)
                    .await?
                    .into_detail(context)
            }
            ContextRef::Album { id } => {
                let url = format!("{}albums/{id}/with-tracks", yandex_music::API_PATH);
                self.fetch::<AlbumResponse>(url).await?.into_detail(context)
            }
        }
    }

    /// The service's whole genre catalogue, flattened to `(id, title)` pairs.
    ///
    /// **No account guard, deliberately.** The catalogue is not addressed by a
    /// uid — it is the same list for every listener — so a `require_account`
    /// here would gate a chip row the service does not gate. The client's bearer
    /// is still sent when there is one, as on every request through
    /// [`Self::http`].
    ///
    /// **Probed anonymously on 2026-09-02:** `GET /genres` with no bearer
    /// answered HTTP 200 with 36 top-level genres (`all` → `Микс`, `pop` →
    /// `Поп`, …). The signed-in status is not separately recorded; the same
    /// unaddressed catalogue is expected. The shape read is the vendor's own
    /// (`yandex-music-0.7.0/src/api/common/get_genres.rs:22`,
    /// `model/common/genre.rs:9-27`) and is pinned by
    /// `packages/ymapi/fixtures/genres.json`. A 4xx either way reaches the caller
    /// as an ordinary failure, and the Liked screen answers that by drawing no
    /// chip row — so a wrong guess about the guard costs a chip row, never a
    /// broken screen.
    ///
    /// Read through this crate's own wire model rather than
    /// `YandexMusicClient::get_genres`: see [`crate::GenresResponse`] for the
    /// required fields that would otherwise fail the whole list.
    pub async fn genres(&self) -> Result<Vec<GenreTitle>, ApiError> {
        let url = format!("{}genres", yandex_music::API_PATH);

        self.fetch::<GenresResponse>(url).await?.into_titles()
    }

    /// `GET` one URL and decode the `{ result, error }` envelope in its body.
    ///
    /// The three endpoints this crate models itself all need the same two rules,
    /// so they are written once here.
    ///
    /// The status is captured *before* the body is consumed but consulted only
    /// after decoding fails: the envelope carries the service's own error, so a
    /// 4xx whose body says `session-expired` must reach the caller as `Expired`
    /// rather than as an HTTP status. A failing status is the best thing left to
    /// report only when the body will not parse at all.
    async fn fetch<T>(&self, url: String) -> Result<T, ApiError>
    where
        T: serde::de::DeserializeOwned + Send + 'static,
    {
        let http = self.http();

        run(async move {
            let response = http.get(url).send().await?;
            let status = response.status();

            match response.json::<T>().await {
                Ok(body) => Ok(body),
                Err(_) if !status.is_success() => Err(ApiError::Service(status.to_string())),
                Err(error) => Err(ApiError::from(error)),
            }
        })
        .await?
    }

    /// `POST` one URL with a form body and decode the `{ result, error }`
    /// envelope in its answer.
    ///
    /// The form sibling of [`Self::fetch`], with the same status-after-body rule
    /// and for the same reason: the service reports an unusable token in the
    /// envelope rather than as an HTTP status, so a 4xx whose body says
    /// `session-expired` must reach the caller as `Expired`. A failing status is
    /// the best thing left to report only when the body will not parse at all.
    ///
    /// A form rather than JSON because that is what the endpoints this serves
    /// take — the vendor's own options build `with_form_data`
    /// (`api/playlist/create_playlist.rs:38-42`), and the like endpoints take a
    /// single `album-ids` / `playlist-ids` field.
    ///
    /// The fields arrive as a slice and the answer as a type parameter, because
    /// the two callers differ in both and neither difference is worth a second
    /// copy of the status-after-body rule: a playlist is created with two fields
    /// and its answer is read, a like is issued with one field and its answer —
    /// a library revision nothing here tracks — is discarded by asking for
    /// [`serde::de::IgnoredAny`].
    async fn post_form<T>(
        &self,
        url: String,
        form: &[(&'static str, String)],
    ) -> Result<T, ApiError>
    where
        T: serde::de::DeserializeOwned + Send + 'static,
    {
        let http = self.http();
        let form = form.to_vec();

        run(async move {
            let response = http.post(url).form(&form).send().await?;
            let status = response.status();

            match response.json::<T>().await {
                Ok(body) => Ok(body),
                Err(_) if !status.is_success() => Err(ApiError::Service(status.to_string())),
                Err(error) => Err(ApiError::from(error)),
            }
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
        Ok(self.wave_batch(None).await?.tracks)
    }

    /// One batch of "Моя волна", continuing after `after` when given.
    ///
    /// `after` is the id of the last track the listener already has. The rotor
    /// uses it to pick what follows, which is how the wave keeps going without
    /// repeating the batch it just played.
    pub async fn wave_batch(&self, after: Option<String>) -> Result<WaveBatch, ApiError> {
        self.require_account()?;

        let client = self.detached();

        run(async move {
            let mut options = GetStationTracksOptions::new(MY_WAVE_STATION).settings2(true);
            if let Some(after) = after {
                options = options.queue(after);
            }

            let station = client
                .get_station_tracks(&options)
                .await
                .map_err(ApiError::from)?;

            Ok(WaveBatch {
                batch_id: station.batch_id,
                tracks: station
                    .sequence
                    .iter()
                    .map(|item| TrackSummary::from(&item.track))
                    .collect(),
            })
        })
        .await?
    }

    /// Tell the rotor what happened in "Моя волна".
    ///
    /// Posted by hand rather than through `send_station_feedback`: in
    /// `yandex-music` 0.7.0 that call addresses `rotor/session/{id}/feedback`,
    /// the session API, not the station the wave plays from.
    pub async fn wave_feedback(&self, feedback: WaveFeedback) -> Result<(), ApiError> {
        self.require_account()?;

        let mut url = format!(
            "{}rotor/station/{MY_WAVE_STATION}/feedback",
            yandex_music::API_PATH
        );
        if let Some(batch_id) = feedback.batch_id() {
            url.push_str("?batch-id=");
            url.push_str(batch_id);
        }
        let body = feedback.body(chrono::Utc::now());
        let http = self.http();

        run(async move {
            let response = http.post(url).json(&body).send().await?;
            let status = response.status();
            if status.is_success() {
                Ok(())
            } else {
                Err(ApiError::Service(status.to_string()))
            }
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

    /// The same pool, without the vendor's request/response machinery around it.
    ///
    /// Used by the one endpoint this crate has to deserialise itself. The client
    /// carries the `Authorization` and `X-Yandex-Music-Client` headers the vendor
    /// builder installed (`yandex-music-0.7.0/src/client/builder.rs:54-66`), so a
    /// request issued through it is authenticated and identified exactly as every
    /// other request is — a second client built here would have to re-derive both
    /// and would open a second connection pool.
    fn http(&self) -> reqwest::Client {
        self.inner.inner.clone()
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
///
/// `pub(crate)` so `cover.rs` builds its own process-wide client from the same
/// identification: the cover host wants the same `X-Yandex-Music-Client` and no
/// bearer token at all, and duplicating the header there would be a second place
/// to change when the vendor's client id moves.
pub(crate) fn client_headers() -> reqwest::header::HeaderMap {
    use reqwest::header::{HeaderMap, HeaderValue};

    let mut headers = HeaderMap::new();
    headers.insert(
        "X-Yandex-Music-Client",
        HeaderValue::from_static(yandex_music::DEFAULT_CLIENT_ID),
    );

    headers
}

/// Read what the session may do with a track, and hand back everything the
/// answer was derived from.
///
/// Returns the track, the limit, and the download-info list when the service
/// gave one — the caller may still want the list for a stream URL, and asking
/// for it twice per activation is a request nobody needs.
async fn resolve_capability(
    client: &YandexMusicClient,
    track_id: &str,
) -> Result<(Track, PlaybackLimit, Option<Vec<TrackDownloadInfo>>), ApiError> {
    // Status is best-effort: a session whose tier we cannot read is treated as
    // untiered, which errs towards showing a constraint rather than towards
    // promising full playback.
    let status = client.get_account_status().await.ok();
    let tracks = client.get_track(&GetTrackOptions::new(track_id)).await?;

    let track = tracks
        .into_iter()
        .next()
        .ok_or_else(|| ApiError::Service(format!("no track with id {track_id}")))?;

    let metadata_limit = playback_limit(&track, status.as_ref());

    // A failure here must not be read as permission: keep the metadata verdict
    // rather than upgrading it to Full.
    let Ok(offered) = client
        .get_download_info(&GetDownloadInfoOptions::new(track_id))
        .await
    else {
        return Ok((track, metadata_limit, None));
    };

    // Every stream being a preview is what marks the track restricted; one full
    // stream means the full track is on offer.
    let is_preview = !offered.is_empty() && offered.iter().all(|stream| stream.preview);
    let limit = metadata_limit.refined_by_stream(is_preview, track.preview_duration);

    Ok((track, limit, Some(offered)))
}

/// Resolve a URL the decoder can read.
///
/// File-info first: one request, a URL that is already direct, and explicit
/// control over quality and codec. Download-info second: two requests and MP3
/// only, but it answers for tracks and sessions the newer endpoint refuses. The
/// `offered` list is passed in when a caller already has it, so the fallback
/// costs one request rather than two.
async fn resolve_stream(
    client: &YandexMusicClient,
    http: &reqwest::Client,
    track_id: &str,
    quality: StreamQuality,
    offered: Option<&[TrackDownloadInfo]>,
) -> Result<StreamSource, ApiError> {
    let options = GetFileInfoOptions::new(track_id)
        .quality(quality.to_vendor())
        .codecs(decodable_codecs());

    if let Ok(info) = client.get_file_info(&options).await
        && !info.url.is_empty()
    {
        return Ok(StreamSource {
            url: info.url,
            codec: info.codec,
            bitrate_kbps: info.bitrate,
            byte_len: info.size,
            // This endpoint carries no preview field. The limit is the answer.
            is_preview: None,
        });
    }

    let fetched;
    let offered = match offered {
        Some(offered) => offered,
        None => {
            fetched = client
                .get_download_info(&GetDownloadInfoOptions::new(track_id))
                .await?;
            &fetched
        }
    };

    // Only what this build can decode. A FLAC stream would resolve, download and
    // then fail in the decoder, which is a worse failure than not choosing it.
    let decodable: Vec<_> = offered
        .iter()
        .filter(|stream| is_decodable(&stream.codec))
        .collect();

    let chosen = quality
        .choose(decodable)
        .ok_or_else(|| ApiError::Service(format!("no playable stream for track {track_id}")))?;

    let url = chosen.get_direct_link(http).await?;

    Ok(StreamSource {
        url,
        codec: chosen.codec.clone(),
        bitrate_kbps: chosen.bitrate_in_kbps,
        // The signed MP3 URL states its length in the response headers, which
        // the reader reads for itself; this endpoint does not state it here.
        byte_len: None,
        is_preview: Some(chosen.preview),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the service answers for the account's library, before any model is
    /// written for it.
    ///
    /// The archived reasoning that deferred Collection's `Альбомы` and
    /// `Плейлисты` tabs
    /// (`openspec/changes/archive/2026-08-26-collection-library/design.md:12`)
    /// recorded `collection_sync`'s types from the vendored crate, not from a
    /// response this repository has ever decoded. This is the experiment that
    /// closes that gap, kept in the tree for the same reason
    /// [`probe_what_the_service_offers`] is: the next person to doubt the shape
    /// should re-run it rather than guess.
    ///
    /// **Read-only.** Every request is a GET.
    ///
    /// It prints a *shape*, not a body: field names, kinds, and the first
    /// element of each array. A real library printed verbatim is a person's
    /// whole listening history in a terminal, and the model needs the keys.
    ///
    /// `cargo test -p ymapi probe_what_the_library_endpoints_answer -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the network and a token in the keychain"]
    async fn probe_what_the_library_endpoints_answer() {
        let Ok(Some(token)) = crate::storage::TokenStore::load() else {
            println!("skipped: no token in the keychain");
            return;
        };

        let mut api = YMApi::authenticated(&token).expect("a token builds a client");
        // The uid is learned the way every account-bound call learns it, rather
        // than typed in: the plan's premise is that it never leaves this crate.
        if let Err(error) = api.account().await {
            println!("skipped: account status failed: {error}");
            return;
        }
        let Auth::Account { uid: Some(uid) } = api.auth else {
            println!("skipped: account status answered no uid");
            return;
        };

        let candidates = [
            (
                "liked albums (rich)",
                format!("users/{uid}/likes/albums?rich=true"),
            ),
            ("liked albums", format!("users/{uid}/likes/albums")),
            ("liked playlists", format!("users/{uid}/likes/playlists")),
            ("own playlists", format!("users/{uid}/playlists/list")),
            ("collection sync", "collection/sync".to_string()),
            (
                "search: album",
                "search/?text=aigel&page=0&type=album&nocorrect=false".to_string(),
            ),
            (
                "search: playlist",
                "search/?text=aigel&page=0&type=playlist&nocorrect=false".to_string(),
            ),
        ];

        for (name, path) in candidates {
            let url = format!("{}{path}", yandex_music::API_PATH);

            println!("\n=== {name} — {path} ===");
            match api.fetch::<serde_json::Value>(url).await {
                Ok(body) => println!("{}", outline(&body, 0, 5)),
                Err(error) => println!("failed: {error}"),
            }
        }
    }

    /// A shape summary of a JSON value: keys, kinds, and the first element of
    /// each array. Used only by the probe above.
    #[cfg(test)]
    fn outline(value: &serde_json::Value, depth: usize, max_depth: usize) -> String {
        let pad = "  ".repeat(depth);

        match value {
            serde_json::Value::Object(map) => {
                if depth >= max_depth {
                    return format!(
                        "{{{} keys: {:?}}}",
                        map.len(),
                        map.keys().collect::<Vec<_>>()
                    );
                }

                std::iter::once(String::new())
                    .chain(map.iter().map(|(key, value)| {
                        format!("{pad}{key}: {}", outline(value, depth + 1, max_depth))
                    }))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            serde_json::Value::Array(items) => match items.first() {
                None => "[] (empty)".to_string(),
                Some(first) => format!(
                    "[{} items], first: {}",
                    items.len(),
                    outline(first, depth + 1, max_depth)
                ),
            },
            serde_json::Value::String(text) => format!("string (len {})", text.len()),
            serde_json::Value::Number(number) => format!("number ({number})"),
            serde_json::Value::Bool(value) => format!("bool ({value})"),
            serde_json::Value::Null => "null".to_string(),
        }
    }

    /// What the service actually offers, per quality tier.
    ///
    /// Kept in the tree because the mapping in [`StreamQuality::to_vendor`] was
    /// chosen from this output rather than from documentation — there is none —
    /// and the next person to doubt it should be able to re-run the experiment
    /// instead of guessing.
    ///
    /// `cargo test -p ymapi probe_what_the_service_offers -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the network and a token in the keychain"]
    async fn probe_what_the_service_offers() {
        use yandex_music::model::info::file_info::Quality;

        let Ok(Some(token)) = crate::storage::TokenStore::load() else {
            println!("skipped: no token in the keychain");
            return;
        };
        let api = YMApi::authenticated(&token).expect("a token builds a client");
        let client = api.detached();

        for quality in [Quality::Low, Quality::Normal, Quality::Lossless] {
            let options = GetFileInfoOptions::new("20599729")
                .quality(quality)
                .codecs(decodable_codecs());

            match client.get_file_info(&options).await {
                Ok(info) => println!(
                    "{quality:?}: codec={} bitrate={} size={:?} transport={}",
                    info.codec, info.bitrate, info.size, info.transport
                ),
                Err(error) => println!("{quality:?}: {error}"),
            }
        }

        match client
            .get_download_info(&GetDownloadInfoOptions::new("20599729"))
            .await
        {
            Ok(offered) => {
                for stream in offered {
                    println!(
                        "download-info: codec={} bitrate={} preview={}",
                        stream.codec, stream.bitrate_in_kbps, stream.preview
                    );
                }
            }
            Err(error) => println!("download-info: {error}"),
        }
    }

    /// What the landing feed actually answers, and what this crate makes of it.
    ///
    /// Written to settle why Home drew no artwork while Collection, search and the
    /// player bar all drew covers. It reports three things that a grey square
    /// cannot distinguish between, in one run:
    ///
    /// 1. Whether the vendor's `Landing` model can deserialise the live body at
    ///    all. It cannot, on two independent counts — see `shelf.rs` — and this is
    ///    the line that proves it rather than asserting it.
    /// 2. What [`shelf_entries`](YMApi::shelf_entries) yields through the model
    ///    this crate owns: one line per entity with its id, title and *raw*
    ///    `cover_uri`, so `None`, `Some("")` and a real path are three visibly
    ///    different outcomes.
    /// 3. Whether each resolved `400x400` URL actually serves. A URL that resolves
    ///    and then 404s looks identical on screen to one that was never built.
    ///
    /// Lives here rather than in `shelf.rs` because both the vendor comparison and
    /// the wrapper it is being compared against are reachable from this module.
    ///
    /// `cargo test -p ymapi probe_what_the_landing_feed_names_as_a_cover -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the network and a token in the keychain"]
    async fn probe_what_the_landing_feed_names_as_a_cover() {
        use crate::cover::{CoverSize, cover_url, fetch_cover};
        // Only this probe still names the vendor's landing request; the wrapper it
        // replaced no longer does, so the import is scoped here rather than left
        // at the top of a module that does not use it.
        use yandex_music::api::landing::get_landing::GetLandingOptions;

        let Ok(Some(token)) = crate::storage::TokenStore::load() else {
            println!("skipped: no token in the keychain");
            return;
        };
        let api = YMApi::authenticated(&token).expect("a token builds a client");

        // The call this change replaced, still issued so its failure stays on the
        // record. `Debug` on the vendor's error prints only the outermost layer,
        // so the serde message is pulled out of the source chain by hand.
        match api
            .detached()
            .get_landing(&GetLandingOptions::new([LandingType::PersonalPlaylists]))
            .await
        {
            Ok(landing) => println!("vendor Landing -> ok, {} blocks", landing.blocks.len()),
            Err(error) => {
                print!("vendor Landing -> {error}");
                let mut source = std::error::Error::source(&error);
                while let Some(inner) = source {
                    print!(" | {inner}");
                    source = inner.source();
                }
                println!();
            }
        }

        let entries = match api.shelf_entries().await {
            Ok(entries) => entries,
            Err(error) => {
                println!("shelf_entries -> {error}");
                return;
            }
        };
        println!("shelf_entries -> {} entries", entries.len());

        for entry in &entries {
            // `{:?}` on the `Option`, not `unwrap_or_default`: the whole point is
            // to see `Some("")` as something other than `None`.
            println!(
                "  {} {:?} subtitle={:?} cover_uri={:?}",
                entry.id, entry.title, entry.subtitle, entry.cover_uri
            );

            let Some(uri) = entry.cover_uri.as_deref() else {
                println!("    no cover named");
                continue;
            };
            let Some(url) = cover_url(uri, CoverSize::Card) else {
                println!("    {uri:?} resolves to nothing");
                continue;
            };

            match fetch_cover(url.clone()).await {
                Ok(bytes) => println!(
                    "    {url} -> {} bytes, leading {:02X?}",
                    bytes.len(),
                    &bytes[..bytes.len().min(4)]
                ),
                Err(error) => println!("    {url} -> {error}"),
            }
        }
    }

    /// What the four collection endpoints actually answer, and whether the
    /// vendor's models can read them.
    ///
    /// Written before anything was built on top of them, for the reason
    /// `collection-sync-library`'s design states: the vendor's collection and
    /// playlist models have required fields, and one absent field fails a whole
    /// answer rather than one entry — the class of defect that already forced
    /// hand-written models in `shelf.rs`, `recent.rs` and `detail.rs`.
    ///
    /// Reports, per endpoint: the HTTP status, the body's byte size, and
    /// whether the vendor's model deserialises it. The bodies are written to
    /// `packages/ymapi/fixtures/probe_*.json` so the pinned fixtures beside
    /// `library.rs` can be trimmed out of a real answer rather than invented.
    ///
    /// `cargo test -p ymapi probe_what_the_collection_endpoints_answer -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the network and a token in the keychain"]
    async fn probe_what_the_collection_endpoints_answer() {
        use serde_json::{Value, json};
        use yandex_music::model::collection::Collection;

        let Ok(Some(token)) = crate::storage::TokenStore::load() else {
            println!("skipped: no token in the keychain");
            return;
        };
        let mut api = YMApi::authenticated(&token).expect("a token builds a client");
        api.account().await.expect("account status");
        let Auth::Account { uid: Some(uid) } = api.auth else {
            println!("skipped: the account status named no uid");
            return;
        };

        let http = api.http();
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures");

        /// `GET` or `POST` one URL, report it, and keep the body.
        async fn capture(request: reqwest::RequestBuilder, name: &str, dir: &str) -> Option<Value> {
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) => {
                    println!("{name}: request failed: {error}");
                    return None;
                }
            };
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            println!("{name}: status={status} bytes={}", body.len());

            std::fs::write(format!("{dir}/probe_{name}.json"), &body).ok();

            match serde_json::from_str::<Value>(&body) {
                Ok(value) => Some(value),
                Err(error) => {
                    println!("{name}: body is not JSON: {error}");
                    None
                }
            }
        }

        // 1. The sync itself, with the four sections this app wants.
        let sync = capture(
            http.post(format!("{}collection/sync", yandex_music::API_PATH))
                .json(&json!({
                    "likedAlbums": { "allValuesRequired": true },
                    "likedArtists": { "allValuesRequired": true },
                    "likedPlaylists": { "allValuesRequired": true },
                    "likedTracks": { "allValuesRequired": true },
                })),
            "collection_sync",
            dir,
        )
        .await;

        let mut artist_id = None;
        let mut album_ids: Vec<u64> = Vec::new();
        let mut liked_playlists: Vec<(u64, Vec<u64>)> = Vec::new();

        if let Some(mut sync) = sync {
            let sections = sync["result"]["values"].take();
            println!(
                "collection_sync: sections answered = {:?}",
                sections
                    .as_object()
                    .map(|map| map.keys().cloned().collect::<Vec<_>>())
            );

            for (name, section) in sections.as_object().into_iter().flatten() {
                println!(
                    "  {name}: {} bytes",
                    serde_json::to_string(section).map(|s| s.len()).unwrap_or(0)
                );
            }

            artist_id = sections["likedArtists"]["values"]["liked"]
                .as_array()
                .and_then(|liked| liked.first())
                .and_then(|entry| entry["artistId"].as_u64());
            album_ids = sections["likedAlbums"]["values"]["liked"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|entry| entry["albumId"].as_u64())
                .take(3)
                .collect();

            for entry in sections["likedPlaylists"]["values"]["liked"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let (Some(uid), Some(kind)) = (
                    entry["compositeData"]["uid"].as_u64(),
                    entry["compositeData"]["kind"].as_u64(),
                ) else {
                    continue;
                };

                match liked_playlists.iter_mut().find(|(owner, _)| *owner == uid) {
                    Some((_, kinds)) => kinds.push(kind),
                    None => liked_playlists.push((uid, vec![kind])),
                }
            }

            // The question the whole fallback hinges on.
            match serde_json::from_value::<Collection>(sections) {
                Ok(collection) => println!(
                    "collection_sync: vendor Collection -> ok; artists={:?} albums={:?} \
                     playlists={:?} tracks={:?}",
                    collection.liked_artists.map(|c| c.liked.len()),
                    collection.liked_albums.map(|c| c.liked.len()),
                    collection.liked_playlists.map(|c| c.liked.len()),
                    collection.liked_tracks.map(|c| c.liked.len()),
                ),
                Err(error) => println!("collection_sync: vendor Collection -> {error}"),
            }
        }

        // 2. One artist, the only form the crate exposes.
        if let Some(id) = artist_id {
            let body = capture(
                http.get(format!("{}artists/{id}", yandex_music::API_PATH)),
                "artist",
                dir,
            )
            .await;

            if let Some(mut body) = body {
                match serde_json::from_value::<yandex_music::model::artist::ArtistInfo>(
                    body["result"].take(),
                ) {
                    Ok(info) => println!("artist: vendor ArtistInfo -> ok, {:?}", info.artist.name),
                    Err(error) => println!("artist: vendor ArtistInfo -> {error}"),
                }
            }
        } else {
            println!("artist: skipped, the sync named no liked artist");
        }

        // 3. The batch album form: a POST with form data, not a query string.
        if !album_ids.is_empty() {
            let ids = album_ids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");

            let body = capture(
                http.post(format!("{}albums", yandex_music::API_PATH))
                    .form(&[("album-ids", ids)]),
                "albums",
                dir,
            )
            .await;

            if let Some(mut body) = body {
                match serde_json::from_value::<Vec<yandex_music::model::album::Album>>(
                    body["result"].take(),
                ) {
                    Ok(albums) => println!("albums: vendor Vec<Album> -> ok, {}", albums.len()),
                    Err(error) => println!("albums: vendor Vec<Album> -> {error}"),
                }
            }
        } else {
            println!("albums: skipped, the sync named no liked album");
        }

        // 4. The playlists this account has *liked*, which belong to other
        //    owners: one request per owner, many kinds each.
        for (uid, kinds) in &liked_playlists {
            let kinds = kinds
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");

            capture(
                http.get(format!(
                    "{}users/{uid}/playlists?kinds={kinds}&mixed=false\
                     &withTracks=false&richTracks=false",
                    yandex_music::API_PATH
                )),
                &format!("liked_playlists_{uid}"),
                dir,
            )
            .await;
        }

        // 5. The account's own playlists.
        let body = capture(
            http.get(format!(
                "{}users/{uid}/playlists/list",
                yandex_music::API_PATH
            )),
            "own_playlists",
            dir,
        )
        .await;

        if let Some(mut body) = body {
            match serde_json::from_value::<Vec<yandex_music::model::playlist::Playlist>>(
                body["result"].take(),
            ) {
                Ok(playlists) => println!(
                    "own_playlists: vendor Vec<Playlist> -> ok, {} — kinds {:?}",
                    playlists.len(),
                    playlists.iter().map(|p| p.kind).collect::<Vec<_>>()
                ),
                Err(error) => println!("own_playlists: vendor Vec<Playlist> -> {error}"),
            }
        }
    }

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
        assert!(matches!(
            api.like_track("42").await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.recent_contexts().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.collection_snapshot().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.own_playlists().await,
            Err(ApiError::RequiresAccount)
        ));
        // The one write that is not a like. Refused before the network for the
        // same reason as every read above, and one step earlier than they are:
        // creating something on the wrong account is not recoverable by a retry.
        assert!(matches!(
            api.create_playlist("Вечер").await,
            Err(ApiError::RequiresAccount)
        ));
    }

    /// Creation is addressed by the account's own uid, so a client that has not
    /// read account status is refused before a request goes out — never after
    /// one has already made a playlist somewhere.
    #[tokio::test]
    async fn creating_a_playlist_needs_read_account_status() {
        let api = YMApi::authenticated(&AccessToken::new("a-token")).expect("token accepted");

        assert!(matches!(
            api.create_playlist("Вечер").await,
            Err(ApiError::RequiresAccount)
        ));
    }

    /// A uid-addressed endpoint is refused by a client that is authenticated but
    /// has not read account status, because the uid it is addressed by is not
    /// known yet. `collection/sync` is *not* uid-addressed, so the same client
    /// may issue it — which is the whole reason the two guards are separate.
    #[tokio::test]
    async fn a_uid_addressed_request_needs_read_account_status() {
        let api = YMApi::authenticated(&AccessToken::new("a-token")).expect("token accepted");

        assert!(matches!(
            api.own_playlists().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(
            api.require_account().is_ok(),
            "collection/sync is account-bound but not uid-addressed"
        );
    }

    /// The entity likes are addressed by the account's uid, which only
    /// [`YMApi::account`] can supply. Authenticated-but-unread is a real state
    /// and it is not the same as anonymous, so it is refused here rather than
    /// spending a round trip on a URL with no uid in it.
    #[tokio::test]
    async fn an_entity_like_is_refused_until_the_account_uid_is_known() {
        let mut api = YMApi::authenticated(&AccessToken::new("a-token")).expect("token accepted");

        assert!(api.require_account().is_ok(), "the token is accepted");
        assert!(matches!(
            api.set_album_liked(9_018_708, true).await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            api.set_playlist_liked(692_529_388, 1_042, false).await,
            Err(ApiError::RequiresAccount)
        ));
    }

    /// The documented addresses, pinned. Nothing else about these calls can be
    /// observed without the service, and a `remove` that reached `add` would
    /// like an album the user just asked to unlike.
    #[test]
    fn the_like_calls_build_the_documented_paths() {
        assert_eq!(
            likes_path(1, "albums", true),
            format!(
                "{}users/1/likes/albums/add-multiple",
                yandex_music::API_PATH
            )
        );
        assert_eq!(
            likes_path(1, "albums", false),
            format!(
                "{}users/1/likes/albums/remove-multiple",
                yandex_music::API_PATH
            )
        );
        assert_eq!(
            likes_path(1, "playlists", true),
            format!(
                "{}users/1/likes/playlists/add-multiple",
                yandex_music::API_PATH
            )
        );
        assert_eq!(
            likes_path(1, "playlists", false),
            format!(
                "{}users/1/likes/playlists/remove-multiple",
                yandex_music::API_PATH
            )
        );
    }

    /// The dislike addresses, read off the vendored endpoint types rather than
    /// off a constant this crate spells for itself, so a crate update that moved
    /// either address fails here rather than in production.
    ///
    /// The removal is `dislikes/tracks/remove` — **no** `-multiple`, where every
    /// sibling in this family carries one. That asymmetry is the vendor's
    /// transcription of the service and the whole point of this test.
    #[test]
    fn the_dislike_calls_build_the_documented_paths() {
        use yandex_music::api::Endpoint;

        assert_eq!(
            AddDislikedTracksOptions::new(1, ["2"]).path(),
            "users/1/dislikes/tracks/add-multiple"
        );
        assert_eq!(
            RemoveDislikedTracksOptions::new(1, ["2"]).path(),
            "users/1/dislikes/tracks/remove"
        );
        assert_eq!(
            GetDislikedTracksOptions::new(1).path(),
            "users/1/dislikes/tracks"
        );
    }

    /// The dislike endpoints are addressed by the account's uid, which only
    /// [`YMApi::account`] can supply. Anonymous and authenticated-but-unread are
    /// two different states and both are refused before a round trip is spent.
    #[tokio::test]
    async fn a_dislike_is_refused_until_the_account_uid_is_known() {
        let anonymous = YMApi::anonymous().expect("built");

        assert!(matches!(
            anonymous.disliked_track_ids().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            anonymous.dislike_track("2").await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            anonymous.undislike_track("2").await,
            Err(ApiError::RequiresAccount)
        ));

        let unread = YMApi::authenticated(&AccessToken::new("a-token")).expect("token accepted");

        assert!(unread.require_account().is_ok(), "the token is accepted");
        assert!(matches!(
            unread.disliked_track_ids().await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            unread.dislike_track("2").await,
            Err(ApiError::RequiresAccount)
        ));
        assert!(matches!(
            unread.undislike_track("2").await,
            Err(ApiError::RequiresAccount)
        ));
    }

    /// The colon form the rest of this crate reads identities in. A hyphen here
    /// — the spelling the vendored *singular* endpoint uses in its path — would
    /// address nothing.
    #[test]
    fn a_playlist_is_named_to_the_like_endpoint_by_owner_and_kind() {
        assert_eq!(playlist_like_id(692_529_388, 1_042), "692529388:1042");
    }

    /// An empty batch is answered without touching the network.
    #[tokio::test]
    async fn an_empty_batch_asks_nothing() {
        let api = YMApi::anonymous().expect("built");

        assert_eq!(api.tracks(&[]).await.expect("no request"), Vec::new());
        assert_eq!(api.artists(&[]).await.expect("no request"), Vec::new());
        assert_eq!(api.albums(&[]).await.expect("no request"), Vec::new());
        // Every id out of the batch endpoint's range is the same as no ids at
        // all: they are skipped, not truncated, so nothing is asked about.
        assert_eq!(
            api.albums(&[u64::from(u32::MAX) + 1])
                .await
                .expect("no request"),
            Vec::new()
        );
    }

    fn summary(id: &str) -> TrackSummary {
        TrackSummary {
            id: id.to_string(),
            title: format!("track {id}"),
            artists: String::new(),
            cover_uri: None,
            duration: None,
            album_id: None,
            genre: None,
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
