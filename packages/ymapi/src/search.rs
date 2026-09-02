use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;

use crate::detail::WireTrack;
use crate::envelope::Envelope;
use crate::error::ApiError;
use crate::library::{LibraryEntry, WireSearchAlbum, WireSearchPlaylist};
use crate::track::TrackSummary;

/// The search scopes this wrapper can answer for.
///
/// A mirror rather than a re-export because the vendored `SearchType`
/// (`yandex-music-0.7.0/src/model/search/mod.rs:39-45`) derives nothing at all
/// — no `Debug`, `Clone`, `Copy` or `PartialEq` — so it can be neither held in
/// caller state nor compared against a selection.
///
/// It is also deliberately smaller than the vendored enum: these variants are
/// the whole set this wrapper projects a result for, so a scope it cannot answer
/// has no value to pass at the call site. That is what keeps the chip row
/// honest — an unwired chip is not expressible at this boundary.
///
/// `Playlists` has no counterpart in the vendored enum at all, which was the
/// recorded reason `"Плейлисты"` could never be wired. That reason described the
/// *crate*: the service answers `type=playlist` with a full
/// `result.playlists.results` array, verified by
/// `client::tests::probe_what_the_library_endpoints_answer`. Since this wrapper
/// now builds and decodes the request itself, the vendored enum no longer
/// bounds what can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Tracks,
    Albums,
    Playlists,
}

impl SearchScope {
    /// The value the service's `type` parameter takes. Singular, which is the
    /// service's spelling and not this enum's.
    pub(crate) fn item_type(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Tracks => "track",
            Self::Albums => "album",
            Self::Playlists => "playlist",
        }
    }

    /// Whether this scope answers entities rather than tracks.
    #[must_use]
    pub fn is_entities(self) -> bool {
        matches!(self, Self::Albums | Self::Playlists)
    }
}

/// One page of track results, and enough to know whether there is another.
///
/// `Vec<TrackSummary>` cannot express "is there more", and something has to: a
/// bare vector makes a truncated result set indistinguishable from a complete
/// one, which is the defect this type exists to close.
///
/// **`total` is deliberately absent**, though `SearchResult<T>` carries it
/// (`yandex-music-0.7.0/src/model/search/search_result.rs:5-12`). Measured
/// anonymously on 2026-08-28: the service stops returning a `tracks` section
/// after page 99 whatever `total` says — 2000 reachable against 43,588 claimed
/// for `кино` — and three requests for that one query inside a minute answered
/// 43,588, 43,460 and 43,152. It is neither a bound on what can be reached nor
/// stable between two requests, so a caller given it could only compute a false
/// page count or draw a false "20 of 43,588". A field nobody may trust is worse
/// than no field.
///
/// What replaces it is the short page: a page carrying fewer than [`Self::per_page`]
/// tracks is the last one. That single rule covers the natural end of a small
/// result set, a query that matched nothing, and the service's own hard cap —
/// so no page number is hardcoded here and the wrapper stays correct if the cap
/// moves.
#[derive(Debug, Clone)]
pub struct SearchPage {
    pub tracks: Vec<TrackSummary>,
    /// Albums or playlists, for the scopes that answer them. A scope answers one
    /// or the other and never both, so exactly one of these is ever non-empty —
    /// which is a property the caller may rely on and this type does not need a
    /// third variant to state.
    pub entities: Vec<LibraryEntry>,
    /// The page that was asked for, echoed back so a caller that issued several
    /// knows which one this is.
    pub page: u32,
    /// The page size the *section* reported, never the one `Search::per_page`
    /// reports. The measurement found the top-level field `null` for
    /// `type=all` and populated only for `type=track`; the per-section field is
    /// present whenever the section is, so reading it is total.
    pub per_page: u32,
}

/// The last page the search endpoint will answer for. Zero-based, so pages
/// `0..=99` exist and 100 does not.
///
/// **The bound is the service's, and the service states it.** Measured
/// anonymously on 2026-08-28 and re-measured before this constant was added:
/// `text=кино&type=track` returns 20 tracks at page 98 and 20 at page 99, and
/// page 100 answers **HTTP 400** with
/// `{"error":{"name":"validate","message":"100 must be less than 100"}}` — the
/// same on `type=all`, and the same at page 101. Reachable depth is therefore
/// 2000 tracks whatever `total` claims, which for `кино` was 43,588.
///
/// This exists because the short-page rule alone cannot see it. A query with
/// more than 2000 matches returns a *full* page at 99, which that rule correctly
/// reads as "not terminal" — so without this the next extension would issue page
/// 100 and get the 400, and the user who scrolled to the end of a popular query
/// would be shown a failure and a retry control that could never succeed. The
/// one case paging most has to get right is reaching the end.
///
/// **Stated, never sniffed.** The rule deliberately does not match on the error
/// text: `ApiError::Service` carries vendor prose that can be reworded without
/// notice, and a paging rule resting on a substring is worse than a constant
/// whose provenance is written down.
///
/// **The trade-off, honestly.** If the service ever raises its cap, the app
/// under-fetches past 2000 tracks — an acceptable loss against a guaranteed
/// error at the end of every large result set. If it ever lowers it, the
/// short-page rule still terminates correctly, because a page past a lower cap
/// comes back empty and 0 is shorter than `per_page`. So this is a floor on
/// correctness rather than a load-bearing assumption, and it is a second
/// terminal condition beside the short page rather than an exception to it.
pub const LAST_SEARCH_PAGE: u32 = 99;

/// The page size assumed when the service returns no `tracks` section at all.
///
/// An absent section carries no `perPage` to read, and it is the shape the
/// service produces for a query that matched nothing and for every page past
/// its cap. Any positive value does the same work here, because the page it
/// describes is empty and `0 < per_page` is what makes it terminal — the value
/// is never a divisor and never reaches the request. 20 is what every observed
/// section reported.
const ASSUMED_PER_PAGE: u32 = 20;

/// The search response, modelled here rather than taken from `yandex_music`.
///
/// The vendored client cannot be asked for the album or playlist sections
/// safely: its `BestResult` has a hand-written `Deserialize` that hard-errors on
/// an unrecognised `type`, and its `Playlist` has ten non-`Option` fields, so
/// either can fail the *whole* response and turn a working track search into a
/// failed one (`client.rs`'s note on the same subject). Every field here is
/// optional and every unreadable item is skipped, which is what makes widening
/// the wrapper safe rather than merely possible.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct SearchResponse(Envelope<SearchResult>);

#[derive(Debug, Deserialize)]
struct SearchResult {
    #[serde(default)]
    tracks: Option<Section<WireTrack>>,
    #[serde(default)]
    albums: Option<Section<WireSearchAlbum>>,
    #[serde(default)]
    playlists: Option<Section<WireSearchPlaylist>>,
}

/// One typed section of a search response.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Section<T> {
    #[serde(default)]
    per_page: Option<u32>,
    // `default` on a `Vec<T>` would require `T: Default` through the derive's
    // bound inference, and a wire type has no meaningful default. The whole
    // section is already `Option`, so an absent `results` is the same case as an
    // absent section and does not need a second escape hatch.
    results: Vec<T>,
}

impl SearchResponse {
    /// Project the section the asked-for scope answers.
    ///
    /// `All` reads the tracks section, because that is the only section the app
    /// renders for it — widening `Всё` into a mixed result list is a design
    /// question this change does not answer.
    pub fn into_page(self, scope: SearchScope, page: u32) -> Result<SearchPage, ApiError> {
        let result = self.0.into_result("the search")?;

        let (tracks, entities, per_page) = match scope {
            SearchScope::All | SearchScope::Tracks => {
                let section = result.tracks;
                let per_page = section.as_ref().and_then(|section| section.per_page);

                (
                    section
                        .map(|section| {
                            section
                                .results
                                .iter()
                                .filter_map(WireTrack::reduce)
                                .collect()
                        })
                        .unwrap_or_default(),
                    Vec::new(),
                    per_page,
                )
            }
            SearchScope::Albums => {
                let section = result.albums;
                let per_page = section.as_ref().and_then(|section| section.per_page);

                (
                    Vec::new(),
                    section
                        .map(|section| {
                            section
                                .results
                                .iter()
                                .filter_map(WireSearchAlbum::reduce)
                                .collect()
                        })
                        .unwrap_or_default(),
                    per_page,
                )
            }
            SearchScope::Playlists => {
                let section = result.playlists;
                let per_page = section.as_ref().and_then(|section| section.per_page);

                (
                    Vec::new(),
                    section
                        .map(|section| {
                            section
                                .results
                                .iter()
                                .filter_map(WireSearchPlaylist::reduce)
                                .collect()
                        })
                        .unwrap_or_default(),
                    per_page,
                )
            }
        };

        Ok(SearchPage {
            tracks,
            entities,
            page,
            // An absent section carries no `perPage` to read, and it is the
            // shape the service produces for a query that matched nothing and
            // for every page past its cap. Any positive value does the same work
            // here, because the page it describes is empty and `0 < per_page` is
            // what makes it terminal.
            per_page: per_page.unwrap_or(ASSUMED_PER_PAGE),
        })
    }
}

impl SearchPage {
    /// How many results this page carried, whichever kind it holds.
    ///
    /// The termination rule is "a page carrying fewer than `per_page` results is
    /// the last one", and it is the same rule for tracks and for entities — so
    /// it is asked once here rather than branched on at the call site.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tracks.len() + self.entities.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Everything outside the URL unreserved set, so `&`, `#`, `=`, `+`, `%` and
/// space are all escaped.
const QUERY: AsciiSet = NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

/// Escape a human-typed query for the one place it is interpolated raw.
///
/// `SearchOptions::path` builds `search/?text={}&page={}&type={}&nocorrect={}`
/// by `format!` (`yandex-music-0.7.0/src/api/search/get_search.rs:46-50`), so
/// an unescaped `&` injects a parameter the caller did not choose and a `#`
/// starts a fragment that drops the three that follow. `utf8_percent_encode`
/// escapes every non-ASCII byte too, so a Cyrillic query leaves as ASCII.
pub(crate) fn encoded_query(text: &str) -> String {
    utf8_percent_encode(text, &QUERY).to_string()
}

/// The request path, built here rather than by the vendored `SearchOptions`.
///
/// `nocorrect=false` keeps the service's spelling correction on, which is what
/// the vendored builder defaulted to and what a search field is expected to do.
///
/// Built as a function so the whole request is assertable offline — no client,
/// no network, no fixture — which is how the escaping requirement
/// (`openspec/specs/search/spec.md`) is proved.
pub(crate) fn search_path(text: &str, scope: SearchScope, page: u32) -> String {
    format!(
        "search/?text={}&page={page}&type={}&nocorrect=false",
        encoded_query(text),
        scope.item_type()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The request the wrapper builds, readable offline — no client, no network,
    /// no fixture.
    ///
    /// These four tests previously read the path out of the vendored
    /// `SearchOptions` through the public `Endpoint` trait. The wrapper now
    /// builds the path itself (`design.md` decision 8b), so the *mechanism* they
    /// assert through has changed while every property they assert is
    /// unchanged: the same escaping, the same separator count, the same scope
    /// and the same page.
    fn path_for(text: &str, scope: SearchScope) -> String {
        search_path(text, scope, 0)
    }

    #[test]
    fn the_query_is_escaped_before_it_reaches_the_path() {
        let path = path_for("drum & bass #1 хмурый", SearchScope::All);

        // Exactly the three separators the endpoint declares — before `page`,
        // `type` and `nocorrect` — so a query cannot inject a fourth parameter.
        assert_eq!(path.matches('&').count(), 3, "{path}");

        // The Cyrillic went out percent-encoded rather than as raw UTF-8.
        assert!(path.is_ascii(), "{path}");

        // A bare `#` would start a fragment and drop `page`, `type` and
        // `nocorrect` entirely.
        assert!(!path.contains('#'), "{path}");
    }

    #[test]
    fn the_scope_reaches_the_request() {
        assert!(path_for("кино", SearchScope::All).contains("&type=all&"));
        assert!(path_for("кино", SearchScope::Tracks).contains("&type=track&"));
        assert!(path_for("кино", SearchScope::Albums).contains("&type=album&"));
        assert!(path_for("кино", SearchScope::Playlists).contains("&type=playlist&"));
    }

    /// The page the caller asks for is the page the request carries.
    ///
    /// The defect this originally closed was that `SearchOptions::new` defaults
    /// `page` to `0` and nothing ever moved it, so the parameter was built,
    /// formatted and sent on every request as a constant.
    #[test]
    fn the_page_reaches_the_request() {
        let path = search_path("кино", SearchScope::All, 7);
        assert!(path.contains("&page=7&"), "{path}");

        let first = search_path("кино", SearchScope::All, 0);
        assert!(first.contains("&page=0&"), "{first}");
    }

    fn response(body: &str) -> SearchResponse {
        serde_json::from_str(body).expect("the wire model must accept this body")
    }

    /// A response with no section for the asked-for scope is an empty page, not
    /// an error. It is the shape the service returns for a query that matched
    /// nothing and for every page past its cap, and the caller's termination
    /// rule reads it as the end rather than a failure.
    #[test]
    fn an_absent_section_is_an_empty_page_not_an_error() {
        let page = response(r#"{"result":{}}"#)
            .into_page(SearchScope::Tracks, 4)
            .expect("an absent section is not an error");

        assert!(page.tracks.is_empty());
        assert!(page.entities.is_empty());
        assert!(page.is_empty());
        assert_eq!(page.page, 4, "the page asked for is echoed back");

        // Positive, so the short-page rule reads the empty page as terminal.
        // Never a divisor anywhere, which is what makes assuming it safe.
        assert!(page.per_page > 0);
        assert_eq!(page.per_page, ASSUMED_PER_PAGE);
    }

    /// A present section reports its own `perPage`, never the envelope's, which
    /// the original measurement found `null` for `type=all`.
    #[test]
    fn a_present_section_reports_its_own_page_size() {
        let page = response(
            r#"{"result":{"perPage":99,"tracks":{"perPage":20,"total":43588,"results":[
                {"id":"364729","title":"Хмурый","durationMs":180000,
                 "artists":[{"name":"Aigel"}],"albums":[{"id":9018708}]}
            ]}}}"#,
        )
        .into_page(SearchScope::Tracks, 1)
        .expect("a present section is not an error");

        assert_eq!(page.per_page, 20, "the envelope's page size was read");
        assert_eq!(page.page, 1);
        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].id, "364729");
        assert_eq!(page.tracks[0].artists, "Aigel");
    }

    /// One unreadable row is one row fewer, never a failed search. This is the
    /// property that makes issuing our own request safer than asking the
    /// vendored client, whose `BestResult` fails the whole response instead.
    #[test]
    fn one_unreadable_row_does_not_fail_the_page() {
        let page = response(
            r#"{"result":{"tracks":{"perPage":20,"results":[
                {"title":"Без id"},
                {"id":"1","title":"Читается","artists":[{"name":"Aigel"}]}
            ]}}}"#,
        )
        .into_page(SearchScope::Tracks, 0)
        .expect("an unreadable row is not an error");

        assert_eq!(page.tracks.len(), 1);
        assert_eq!(page.tracks[0].title, "Читается");
    }

    /// Albums and playlists reduce to the same `LibraryEntry` the Collection
    /// tabs draw, so a search result card and a library card are the same card.
    #[test]
    fn an_album_scope_answers_entities_and_no_tracks() {
        let page = response(
            r#"{"result":{"albums":{"perPage":10,"results":[
                {"id":12747464,"title":"Пыль","coverUri":"avatars.yandex.net/a/%%",
                 "artists":[{"name":"Aigel"}]}
            ]}}}"#,
        )
        .into_page(SearchScope::Albums, 0)
        .expect("not an error");

        assert!(page.tracks.is_empty(), "an album scope answered tracks");
        assert_eq!(page.entities.len(), 1);
        assert_eq!(
            page.entities[0].context,
            crate::ContextRef::Album { id: 12_747_464 }
        );
        assert_eq!(page.entities[0].subtitle.as_deref(), Some("Aigel"));
        assert_eq!(page.per_page, 10);
    }

    #[test]
    fn a_playlist_scope_answers_entities_and_no_tracks() {
        let page = response(
            r#"{"result":{"playlists":{"perPage":10,"results":[
                {"uid":457553308,"kind":5097198,"title":"Аигел и другие","trackCount":20,
                 "cover":{"uri":"avatars.yandex.net/p/%%"}}
            ]}}}"#,
        )
        .into_page(SearchScope::Playlists, 0)
        .expect("not an error");

        assert!(page.tracks.is_empty());
        assert_eq!(
            page.entities[0].context,
            crate::ContextRef::Playlist {
                uid: 457_553_308,
                kind: 5_097_198,
            }
        );
        assert_eq!(page.entities[0].subtitle.as_deref(), Some("20 треков"));
    }

    /// A scope reads only its own section, so a response carrying more than one
    /// cannot leak the wrong kind into a page.
    #[test]
    fn a_scope_reads_only_its_own_section() {
        let body = r#"{"result":{
            "tracks":{"perPage":20,"results":[{"id":"1","title":"Трек"}]},
            "albums":{"perPage":10,"results":[{"id":2,"title":"Альбом"}]}
        }}"#;

        let tracks = response(body).into_page(SearchScope::Tracks, 0).unwrap();
        assert_eq!(tracks.tracks.len(), 1);
        assert!(tracks.entities.is_empty());

        let albums = response(body).into_page(SearchScope::Albums, 0).unwrap();
        assert!(albums.tracks.is_empty());
        assert_eq!(albums.entities.len(), 1);
    }

    /// The declared last page is the one the service still answers for.
    #[test]
    fn the_declared_last_page_is_the_measured_reachable_depth() {
        assert_eq!(LAST_SEARCH_PAGE, 99);

        // 100 pages of 20 = the 2000 tracks the measurement reached.
        assert_eq!((LAST_SEARCH_PAGE + 1) * ASSUMED_PER_PAGE, 2000);

        // The page after the last one is the one that answers 400, and it is
        // never requested.
        assert_eq!(LAST_SEARCH_PAGE + 1, 100);
    }

    /// The envelope's error wins over its result, so a session that expired
    /// mid-search is a failure rather than an empty result set.
    #[test]
    fn a_reported_error_is_not_an_empty_result_set() {
        let response = SearchResponse(Envelope::for_test(
            None,
            Some(yandex_music::error::YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        ));

        assert!(matches!(
            response.into_page(SearchScope::Tracks, 0),
            Err(ApiError::Expired)
        ));
    }
}
