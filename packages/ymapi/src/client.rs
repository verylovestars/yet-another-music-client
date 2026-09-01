use std::collections::HashMap;

use yandex_music::YandexMusicClient;
use yandex_music::api::rotor::get_station_tracks::GetStationTracksOptions;
use yandex_music::api::track::add_liked_tracks::AddLikedTracksOptions;
use yandex_music::api::track::get_download_info::GetDownloadInfoOptions;
use yandex_music::api::track::get_file_info::GetFileInfoOptions;
use yandex_music::api::track::get_liked_tracks::GetLikedTracksOptions;
use yandex_music::api::track::get_track::GetTrackOptions;
use yandex_music::api::track::get_tracks::GetTracksOptions;
use yandex_music::api::track::remove_liked_tracks::RemoveLikedTracksOptions;
use yandex_music::model::info::download_info::TrackDownloadInfo;
use yandex_music::model::landing::LandingType;
use yandex_music::model::track::Track;

use crate::account::AccountSummary;
use crate::capability::{PlaybackLimit, playback_limit};
use crate::detail::{AlbumResponse, ContextDetail, PlaylistResponse};
use crate::envelope::Envelope;
use crate::error::ApiError;
use crate::library::{
    LibraryEntry, LikedAlbumsResponse, LikedPlaylistsResponse, OwnPlaylistsResponse,
};
use crate::recent::{ContextRef, RecentContext, RecentResponse};
use crate::runtime::run;
use crate::search::{SearchPage, SearchResponse, SearchScope};
use crate::shelf::{LandingResponse, ShelfEntry};
use crate::stream::{Activation, StreamQuality, StreamSource, decodable_codecs, is_decodable};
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

/// The account's own playlists, then the saved ones it does not already hold.
///
/// Pure and free-standing so the rule can be tested without two responses: the
/// method it came out of cannot be reached without a network, and this is the
/// one place where an entry's `owned` answer can be lost.
///
/// The own list wins a collision, and that direction is the whole point. A
/// playlist can appear in both responses — the account's own playlists are also
/// likeable, and the service does not filter its own back out — and the saved
/// copy of such an entry carries `owned: false`. Extending `own` and dropping
/// the duplicate keeps the truthful answer; deduplicating the other way round
/// would silently demote the account's own playlist to someone else's, which is
/// the one mistake `owned` exists to prevent.
///
/// Own first is also the order the tab renders in, which the design asks for:
/// «Мои плейлисты» before what was saved from elsewhere.
fn merge_playlists(own: Vec<LibraryEntry>, saved: Vec<LibraryEntry>) -> Vec<LibraryEntry> {
    let mine: std::collections::HashSet<ContextRef> =
        own.iter().map(|entry| entry.context).collect();

    let mut entries = own;
    entries.extend(
        saved
            .into_iter()
            .filter(|entry| !mine.contains(&entry.context)),
    );

    entries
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

        self.post_form(
            likes_path(account, "albums", liked),
            [("album-ids", id.to_string())],
        )
        .await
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

        self.post_form(
            likes_path(account, "playlists", liked),
            [("playlist-ids", playlist_like_id(uid, kind))],
        )
        .await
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
    /// The albums the account has liked, ready to draw.
    ///
    /// One request. `?rich=true` is the whole reason: without it this same
    /// endpoint answers `[{id, timestamp}]` and every card would need a second
    /// fetch — which is the shape the archived `collection-library` design read
    /// off the vendored crate and concluded the tab was not worth building
    /// (`openspec/changes/archive/2026-08-26-collection-library/design.md:12`).
    /// Verified against the live service by
    /// [`tests::probe_what_the_library_endpoints_answer`].
    ///
    /// Service order, with the per-entry `timestamp` reduced away: the design
    /// draws no sort control, and the liked-tracks list takes the same line.
    pub async fn liked_albums(&self) -> Result<Vec<LibraryEntry>, ApiError> {
        self.require_account()?;
        let uid = self.account_uid()?;

        let url = format!(
            "{}users/{uid}/likes/albums?rich=true",
            yandex_music::API_PATH
        );

        self.fetch::<LikedAlbumsResponse>(url).await?.into_entries()
    }

    /// The account's playlists: its own first, then the ones it saved from other
    /// people, with a playlist in both lists appearing once.
    ///
    /// Two requests, and the second is a product decision rather than a
    /// technical one. `playlists/list` answers what the design calls
    /// «Мои плейлисты»; a user who *saved* someone else's playlist still expects
    /// to find it under `Плейлисты`, so both are the tab.
    ///
    /// Either failing fails the tab. A half-list presented as a whole one is the
    /// failure this refuses to have: it says nothing is missing.
    pub async fn playlists(&self) -> Result<Vec<LibraryEntry>, ApiError> {
        self.require_account()?;
        let uid = self.account_uid()?;

        let own = self
            .fetch::<OwnPlaylistsResponse>(format!(
                "{}users/{uid}/playlists/list",
                yandex_music::API_PATH
            ))
            .await?
            .into_entries()?;

        let (liked, total) = self
            .fetch::<LikedPlaylistsResponse>(format!(
                "{}users/{uid}/likes/playlists",
                yandex_music::API_PATH
            ))
            .await?
            .into_entries()?;

        // Whether this endpoint paginates could not be settled by the probe: the
        // account it ran against has one liked playlist, so `total: 1` is
        // consistent with both answers. A library rendered short would say
        // nothing is missing, so a disagreement is at least made visible rather
        // than swallowed.
        if let Some(total) = total
            && total as usize > liked.len()
        {
            eprintln!(
                "ymapi: the service reports {total} liked playlists and sent {};                  users/{{uid}}/likes/playlists appears to paginate",
                liked.len()
            );
        }

        Ok(merge_playlists(own, liked))
    }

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

    /// `POST` one form-encoded field and read only whether it worked.
    ///
    /// The vendor's own `request_unit` does exactly this
    /// (`yandex-music-0.7.0/src/client/request.rs:180-230`) but is `pub(crate)`
    /// to it, and its [`Endpoint`](yandex_music::api::Endpoint) trait cannot be
    /// dispatched from outside the crate, so the four bytes of plumbing are
    /// repeated here rather than the endpoint being reached some other way.
    ///
    /// The body is decoded through [`Envelope`] for the same reason
    /// [`Self::fetch`] does: the service reports an unusable token as
    /// `{"error": {"name": "session-expired"}}` in a body that may accompany any
    /// status, so a write that only looked at the status would surface an expired
    /// session as a generic failure with a retry that can never succeed. The
    /// payload is thrown away — these endpoints answer a revision number and
    /// nothing here tracks revisions — but its *presence* still distinguishes a
    /// success from a 200 carrying an error.
    async fn post_form(
        &self,
        url: String,
        form: [(&'static str, String); 1],
    ) -> Result<(), ApiError> {
        let http = self.http();

        run(async move {
            let response = http.post(url).form(&form).send().await?;
            let status = response.status();

            match response.json::<Envelope<serde::de::IgnoredAny>>().await {
                Ok(envelope) => envelope.into_result("the like").map(|_| ()),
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

    /// Write the two library bodies to `fixtures/` so the decode above can be
    /// pinned by a test that reads what the service actually sent.
    ///
    /// Separate from the shape probe because it writes files and captures real
    /// values, and the two should not be run by accident together. The bodies
    /// are trimmed and redacted before they are committed — see the fixtures
    /// themselves.
    ///
    /// `cargo test -p ymapi capture_the_library_bodies -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "writes fixture files; needs the network and a token"]
    async fn capture_the_library_bodies() {
        let Ok(Some(token)) = crate::storage::TokenStore::load() else {
            println!("skipped: no token in the keychain");
            return;
        };

        let mut api = YMApi::authenticated(&token).expect("a token builds a client");
        if api.account().await.is_err() {
            println!("skipped: account status failed");
            return;
        }
        let Auth::Account { uid: Some(uid) } = api.auth else {
            println!("skipped: no uid");
            return;
        };

        for (name, path) in [
            (
                "liked_albums",
                format!("users/{uid}/likes/albums?rich=true"),
            ),
            ("liked_playlists", format!("users/{uid}/likes/playlists")),
            ("own_playlists", format!("users/{uid}/playlists/list")),
        ] {
            let url = format!("{}{path}", yandex_music::API_PATH);

            match api.fetch::<serde_json::Value>(url).await {
                Ok(body) => {
                    let out = format!("/tmp/{name}.json");
                    std::fs::write(&out, serde_json::to_string_pretty(&body).unwrap())
                        .expect("writes");
                    println!("wrote {out}");
                }
                Err(error) => println!("{name}: failed: {error}"),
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

    /// The colon form the rest of this crate reads identities in. A hyphen here
    /// — the spelling the vendored *singular* endpoint uses in its path — would
    /// address nothing.
    #[test]
    fn a_playlist_is_named_to_the_like_endpoint_by_owner_and_kind() {
        assert_eq!(playlist_like_id(692_529_388, 1_042), "692529388:1042");
    }

    fn entry(uid: u64, kind: u64, owned: bool) -> LibraryEntry {
        LibraryEntry {
            context: ContextRef::Playlist { uid, kind },
            title: format!("плейлист {kind}"),
            subtitle: None,
            cover_uri: None,
            owned,
        }
    }

    /// A playlist the account owns is also likeable, so it can arrive in both
    /// responses — with `owned: false` on the saved copy. The own answer has to
    /// win, because the other direction quietly turns the account's own playlist
    /// into someone else's.
    #[test]
    fn the_dedup_keeps_the_owned_answer() {
        let merged = merge_playlists(
            vec![entry(1, 10, true)],
            vec![entry(1, 10, false), entry(2, 20, false)],
        );

        assert_eq!(merged.len(), 2, "the shared playlist appears once");
        assert!(merged[0].owned, "the own-playlists answer survived");
        assert_eq!(merged[1].context, ContextRef::Playlist { uid: 2, kind: 20 });
        assert!(!merged[1].owned, "a saved playlist is not owned");
    }

    /// Own first is the order the tab renders in, and it is decided here rather
    /// than by whichever response happened to be awaited first.
    #[test]
    fn the_account_s_own_playlists_come_first() {
        let merged = merge_playlists(vec![entry(1, 10, true)], vec![entry(2, 20, false)]);

        assert_eq!(merged[0].context, ContextRef::Playlist { uid: 1, kind: 10 });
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
            album_id: None,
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
