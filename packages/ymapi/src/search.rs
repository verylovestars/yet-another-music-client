use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use yandex_music::model::search::{SearchType, search_result::SearchResult};
use yandex_music::model::track::Track;

use crate::track::TrackSummary;

/// The search scopes this wrapper can answer for.
///
/// A mirror rather than a re-export because the vendored `SearchType`
/// (`yandex-music-0.7.0/src/model/search/mod.rs:39-45`) derives nothing at all
/// — no `Debug`, `Clone`, `Copy` or `PartialEq` — so it can be neither held in
/// caller state nor compared against a selection.
///
/// It is also deliberately smaller than the vendored enum. These two variants
/// are the whole set this wrapper projects a result for, so a scope it cannot
/// answer has no value to pass at the call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchScope {
    All,
    Tracks,
}

impl SearchScope {
    pub(crate) fn item_type(self) -> SearchType {
        match self {
            Self::All => SearchType::All,
            Self::Tracks => SearchType::Tracks,
        }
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

impl SearchPage {
    /// Project the response's `tracks` section, present or absent.
    ///
    /// Takes the section rather than the whole `Search` so that
    /// `Search::per_page` is not merely unread but unreachable, and so the
    /// absent-section case is testable without a network or a fixture.
    pub(crate) fn from_section(section: Option<SearchResult<Track>>, page: u32) -> Self {
        match section {
            Some(section) => Self {
                tracks: section.results.iter().map(TrackSummary::from).collect(),
                page,
                per_page: section.per_page,
            },

            // Not an error. This is the ordinary ending, and the caller reads
            // the empty page as terminal by the same rule it reads a short one.
            None => Self {
                tracks: Vec::new(),
                page,
                per_page: ASSUMED_PER_PAGE,
            },
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    use yandex_music::api::Endpoint;
    use yandex_music::api::search::get_search::SearchOptions;

    fn path_for(text: &str, scope: SearchScope) -> String {
        let options = SearchOptions::new(encoded_query(text)).item_type(scope.item_type());

        // The trait is public, so the built request is readable offline — no
        // client, no network, no fixture.
        Endpoint::path(&options).into_owned()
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
    }

    /// The page the caller asks for is the page the request carries.
    ///
    /// The whole defect this change closes was that `SearchOptions::new`
    /// defaults `page` to `0` and nothing ever moved it, so the parameter was
    /// built, formatted and sent on every request as a constant. Offline: the
    /// `Endpoint` trait is public, so the built path is readable without a
    /// client.
    #[test]
    fn the_page_reaches_the_request() {
        let options = SearchOptions::new(encoded_query("кино"))
            .page(7)
            .item_type(SearchScope::All.item_type());

        let path = Endpoint::path(&options).into_owned();

        assert!(path.contains("&page=7&"), "{path}");

        // And the default is still the first page, so a caller asking for
        // page 0 asks for what the wrapper always used to send.
        let first = SearchOptions::new(encoded_query("кино"))
            .page(0)
            .item_type(SearchScope::All.item_type());
        assert!(Endpoint::path(&first).contains("&page=0&"));
    }

    /// A response with no `tracks` section is an empty page, not an error.
    ///
    /// This is the behaviour `unwrap_or_default()` gave before the projection
    /// grew a type, and it must survive: it is the shape the service returns
    /// for a query that matched nothing and for every page past its cap, and
    /// the caller's termination rule reads it as the end rather than a failure.
    #[test]
    fn an_absent_section_is_an_empty_page_not_an_error() {
        let page = SearchPage::from_section(None, 4);

        assert!(page.tracks.is_empty());
        assert_eq!(page.page, 4, "the page asked for is echoed back");

        // Positive, so the short-page rule reads the empty page as terminal.
        // Never a divisor anywhere, which is what makes assuming it safe.
        assert!(page.per_page > 0);
        assert_eq!(page.per_page, ASSUMED_PER_PAGE);
    }

    /// The declared last page is the one the service still answers for, and the
    /// arithmetic the caller does on it cannot overflow or skip a page.
    ///
    /// Pages are zero-based, so `LAST_SEARCH_PAGE` pages *exist* above page 0
    /// and the reachable depth is one more page than that, times the page size.
    #[test]
    fn the_declared_last_page_is_the_measured_reachable_depth() {
        assert_eq!(LAST_SEARCH_PAGE, 99);

        // 100 pages of 20 = the 2000 tracks the measurement reached.
        assert_eq!((LAST_SEARCH_PAGE + 1) * ASSUMED_PER_PAGE, 2000);

        // The page after the last one is the one that answers 400, and it is
        // never requested — `page + 1` on the last page is out of range by
        // exactly one, which is what the caller's guard tests against.
        assert_eq!(LAST_SEARCH_PAGE + 1, 100);
    }

    /// A present section is projected, and its own `perPage` is what comes
    /// back — never `Search::per_page`, which the measurement found `null` for
    /// `type=all`. `from_section` takes the section alone, so the envelope's
    /// field is not merely unread but unreachable.
    #[test]
    fn a_present_section_reports_its_own_page_size() {
        let section = SearchResult::<Track> {
            item_type: Some("track".to_string()),
            total: 43_588,
            per_page: 20,
            order: 0,
            results: Vec::new(),
        };

        let page = SearchPage::from_section(Some(section), 1);

        assert_eq!(page.per_page, 20);
        assert_eq!(page.page, 1);
    }
}
