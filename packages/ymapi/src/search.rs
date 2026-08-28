use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use yandex_music::model::search::SearchType;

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
}
