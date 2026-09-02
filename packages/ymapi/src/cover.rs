use std::sync::OnceLock;

use crate::client::client_headers;
use crate::error::ApiError;
use crate::runtime::run;

/// The literal the service leaves in a cover path where a `WxH` belongs.
///
/// Written down exactly once in the workspace. `ShelfEntry::cover_uri` and
/// `TrackSummary::cover_uri` carry the path unresolved, and every other package
/// asks [`cover_url`] rather than knowing this string — a second copy would be a
/// second thing to change when the service changes the shape of its addresses.
const SIZE_TEMPLATE: &str = "%%";

/// The scheme the resolver prepends when the service's path carries none.
///
/// The cover host answers on TLS and the app has no plaintext fallback, so this
/// is a constant rather than a parameter.
const SCHEME: &str = "https://";

/// The cover sizes this app asks the service for, one per slot that draws a
/// cover.
///
/// The service offers named sizes as a `WxH` substituted into the path, so the
/// resolved URL — and therefore the cache key — differs per size with no extra
/// bookkeeping. Each variant names the smallest offered size that covers its
/// slot at 2× density, because asking for a larger one costs bytes over the wire
/// and, worse, quadratic decoded memory: a `400x400` RGBA bitmap is 640 KB where
/// a `100x100` is 40 KB.
///
/// One size for every slot was considered and rejected in both directions: a
/// single small size is visibly soft on a 158 px card, and a single large size
/// costs 16× the bytes and 16× the resident memory for a 40 px row. Deriving the
/// size from the window's scale factor was also rejected — it would make the
/// cache key depend on which display the window is on, and this app has no 1×
/// target worth optimising for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSize {
    /// The 40 px square `ui::TrackRow` draws — 80 device px at 2×.
    ///
    /// Serves Collection's track rows and the search results, which use the same
    /// widget. `100x100` is the smallest size the service names that still
    /// covers 80 device px.
    Row,

    /// The 52 px square the player bar draws — 104 device px at 2×.
    ///
    /// 104 device px is over `100x100`, so the next named size up is the one that
    /// does not upscale. One cover is resident per activation here, so the extra
    /// bytes are not worth economising.
    Bar,

    /// The round portrait `ui::ArtistCard` draws — 88 px on the Collection
    /// Overview's shelf, so 176 device px at 2×.
    ///
    /// `200x200` is the smallest named size that covers it. It shares that
    /// string with [`Self::Bar`] and is still its own variant: the two name
    /// different slots that happen to land in the same bucket today, and folding
    /// them together would make a change to either one silently move the other.
    Artist,

    /// The square `ui::ShelfCard` draws — 140 px on Home and 158 px by default,
    /// so 280–316 device px at 2×.
    ///
    /// `400x400` is the smallest named size that covers 316 device px. Home draws
    /// six of these, which is 3.8 MB decoded — the largest single-frame working
    /// set in the app, and still an order of magnitude under the cache's budget.
    Card,
}

impl CoverSize {
    /// The size in the service's own `WxH` form, ready to substitute for the
    /// template.
    ///
    /// Private: the `WxH` strings are undocumented vendor shape, and the only
    /// legitimate consumer is [`cover_url`] in this module.
    fn as_str(self) -> &'static str {
        match self {
            Self::Row => "100x100",
            Self::Bar | Self::Artist => "200x200",
            Self::Card => "400x400",
        }
    }
}

/// Resolve the service's size-templated cover path into a fetchable URL, or
/// `None` when the value cannot become one.
///
/// The service hands over a bare `avatars.yandex.net/get-music-content/…/%%`:
/// no scheme, and a literal template where the size belongs. This is the only
/// place in the workspace that substitutes it or prepends a scheme.
///
/// `None` rather than a broken URL is deliberate. An absent or blank cover path
/// is an ordinary thing for the landing feed to return, and the caller's answer
/// to it is to draw its designed placeholder — not to issue a request that will
/// fail and then be recorded as a failure.
///
/// A value that carries no template is returned as-is with the scheme prepended,
/// because some entities give an already-sized path and rejecting it would lose
/// a cover we can draw. A value that already carries a scheme keeps it, so an
/// absolute URL passes through unharmed rather than becoming
/// `https://https://…`.
pub fn cover_url(cover_uri: &str, size: CoverSize) -> Option<String> {
    let path = cover_uri.trim();
    if path.is_empty() {
        return None;
    }

    // Every occurrence, not the first: a mosaic path can name the template more
    // than once, and one unsubstituted `%%` left behind is a 404.
    let resolved = path.replace(SIZE_TEMPLATE, size.as_str());

    Some(if has_scheme(&resolved) {
        resolved
    } else {
        format!("{SCHEME}{resolved}")
    })
}

/// Whether the value already names a scheme, so one must not be prepended.
///
/// Checks for `://` with no `/` before it rather than matching `http://` and
/// `https://` by name: the test is about the value's shape, and a path segment
/// containing a colon must not be mistaken for a scheme.
fn has_scheme(value: &str) -> bool {
    value
        .split_once("://")
        .is_some_and(|(scheme, _)| !scheme.is_empty() && !scheme.contains('/'))
}

/// The client every cover request shares.
///
/// One `reqwest::Client` is one connection pool, and a pool per request would
/// re-handshake TLS for every cover on a scrolled screen. The cover host is
/// public and needs no bearer token, so this client is built from
/// [`client_headers`] — the same client identification the Music API expects,
/// with no `Authorization` — and is therefore safe to share process-wide across
/// sign-ins and sign-outs. It deliberately does not reuse `YMApi`'s client:
/// that one is bound to a session and is dropped when the session ends, while
/// covers are drawn before anyone signs in.
///
/// `OnceLock` rather than `LazyLock`, which would otherwise be preferred for a
/// static whose initializer is fixed: building a client can fail, and the
/// failure has to reach the caller as an [`ApiError::Configuration`] rather than
/// be flattened into a panic or a stored non-`Clone` error. This is the same
/// shape `runtime()` uses for the same reason (`runtime.rs:15-34`).
static COVER_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

fn cover_client() -> Result<&'static reqwest::Client, ApiError> {
    if let Some(client) = COVER_CLIENT.get() {
        return Ok(client);
    }

    let client = reqwest::Client::builder()
        .default_headers(client_headers())
        .build()
        .map_err(|error| {
            ApiError::Configuration(format!("the cover client could not be built: {error}"))
        })?;

    Ok(COVER_CLIENT.get_or_init(|| client))
}

/// Fetch a cover's encoded bytes.
///
/// Returns what the host sent, undecoded: the caller decides whether to write it
/// to disk, decode it, or both. Storing encoded bytes is the whole point — a
/// `400x400` RGBA bitmap is 640 KB where its JPEG is perhaps 30 KB.
///
/// The request runs on this crate's own tokio runtime through [`run`], because
/// `reqwest` needs a tokio reactor in scope and GPUI's executor is not one
/// (`runtime.rs:9-14`). The returned future is a channel receiver, so a GPUI
/// background task can await it directly.
///
/// Every failure is a value and nothing here panics or unwraps. A non-2xx status
/// is an [`ApiError::Service`] carrying the status, an unreachable host is an
/// [`ApiError::Network`], and a client that cannot be built at all is an
/// [`ApiError::Configuration`] — the same classification `runtime()` gives a
/// runtime that cannot be started, since both are "this process cannot make
/// requests", not "this request failed".
pub async fn fetch_cover(url: String) -> Result<Vec<u8>, ApiError> {
    let client = cover_client()?;

    run(async move {
        let response = client.get(&url).send().await?;

        // Checked before the body is read: the cover host answers a missing
        // cover with an HTML error page, which would otherwise reach the decoder
        // as "unrecognised bytes" and lose the status that explains why.
        let status = response.status();
        if !status.is_success() {
            return Err(ApiError::Service(format!(
                "the cover request answered {status}"
            )));
        }

        Ok(response.bytes().await?.into())
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The service's own shape: no scheme, template at the end.
    const TEMPLATED: &str = "avatars.yandex.net/get-music-content/1/2/3/%%";

    #[test]
    fn a_templated_path_gains_a_scheme_and_a_size() {
        assert_eq!(
            cover_url(TEMPLATED, CoverSize::Row).as_deref(),
            Some("https://avatars.yandex.net/get-music-content/1/2/3/100x100")
        );
    }

    /// Each slot's size reaches the URL in the service's own `WxH` form.
    #[test]
    fn every_size_substitutes_its_own_dimensions() {
        for (size, expected) in [
            (CoverSize::Row, "100x100"),
            (CoverSize::Bar, "200x200"),
            // The 88 px circle, 176 device px at 2×. It shares a wire size —
            // and therefore a cache key — with `Bar` on purpose: the two name
            // different slots that land in the same bucket today.
            (CoverSize::Artist, "200x200"),
            (CoverSize::Card, "400x400"),
        ] {
            let url = cover_url(TEMPLATED, size).expect("a templated path resolves");

            assert!(
                url.ends_with(expected),
                "{size:?} resolved to {url}, which does not end with {expected}"
            );
            assert!(
                !url.contains(SIZE_TEMPLATE),
                "{size:?} left the template unsubstituted in {url}"
            );
        }
    }

    /// Some entities hand over an already-sized path. Losing it would lose a
    /// cover we can draw.
    #[test]
    fn a_path_with_no_template_is_left_alone() {
        assert_eq!(
            cover_url(
                "avatars.yandex.net/get-music-content/1/2/3/200x200",
                CoverSize::Card
            )
            .as_deref(),
            Some("https://avatars.yandex.net/get-music-content/1/2/3/200x200")
        );
    }

    /// A template named more than once must be substituted everywhere; one
    /// survivor is a 404.
    #[test]
    fn every_occurrence_of_the_template_is_substituted() {
        let url = cover_url("host/%%/thumb/%%", CoverSize::Row).expect("resolves");

        assert_eq!(url, "https://host/100x100/thumb/100x100");
    }

    #[test]
    fn an_empty_path_resolves_to_nothing() {
        assert_eq!(cover_url("", CoverSize::Row), None);
    }

    #[test]
    fn a_whitespace_only_path_resolves_to_nothing() {
        assert_eq!(cover_url("   \t\n ", CoverSize::Card), None);
    }

    #[test]
    fn an_https_value_keeps_its_own_scheme() {
        assert_eq!(
            cover_url(
                "https://avatars.yandex.net/get-music-content/1/2/3/%%",
                CoverSize::Bar
            )
            .as_deref(),
            Some("https://avatars.yandex.net/get-music-content/1/2/3/200x200")
        );
    }

    /// Prepending to a value that already names a scheme would produce
    /// `https://http://…`, which resolves to nothing at all.
    #[test]
    fn an_http_value_keeps_its_own_scheme() {
        assert_eq!(
            cover_url(
                "http://avatars.yandex.net/get-music-content/1/2/3/%%",
                CoverSize::Row
            )
            .as_deref(),
            Some("http://avatars.yandex.net/get-music-content/1/2/3/100x100")
        );
    }

    /// Surrounding whitespace is the service's, not the user's, and a URL with a
    /// trailing newline is not fetchable.
    #[test]
    fn surrounding_whitespace_is_trimmed_before_resolution() {
        assert_eq!(
            cover_url("  host/%%\n", CoverSize::Row).as_deref(),
            Some("https://host/100x100")
        );
    }

    /// A colon inside a path segment is not a scheme.
    #[test]
    fn a_colon_in_a_path_segment_does_not_read_as_a_scheme() {
        assert_eq!(
            cover_url("host/get-music-content/a:b/%%", CoverSize::Row).as_deref(),
            Some("https://host/get-music-content/a:b/100x100")
        );
    }

    /// The pool is process-wide, so a scrolled screen re-handshakes nothing.
    #[test]
    fn the_cover_client_is_created_once_and_reused() {
        let first = cover_client().expect("built") as *const reqwest::Client;
        let second = cover_client().expect("reused") as *const reqwest::Client;

        assert_eq!(first, second);
    }

    /// What the cover host actually serves, end to end: resolve a real templated
    /// path from the service, fetch it at every named size, and report what came
    /// back.
    ///
    /// Kept in the tree for the same reason as
    /// `client::tests::probe_what_the_service_offers`: the `WxH` size names and
    /// the host's behaviour are undocumented, so the next person to doubt
    /// [`CoverSize::as_str`] should be able to re-run the experiment rather than
    /// guess. Ignored by default because it needs the network — search is the
    /// anonymous content path, so it needs no token.
    ///
    /// `cargo test -p ymapi probe_what_the_cover_host_serves -- --ignored --nocapture`
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn probe_what_the_cover_host_serves() {
        let api = crate::client::YMApi::anonymous().expect("a client with no token always builds");

        // The first page: this probe wants any track with artwork, not a
        // particular one.
        let Ok(page) = api.search("Кино", crate::search::SearchScope::All, 0).await else {
            println!("skipped: the search did not answer");
            return;
        };
        let Some(cover_uri) = page.tracks.iter().find_map(|track| track.cover_uri.clone()) else {
            println!("skipped: no track in the answer named a cover");
            return;
        };

        println!("template: {cover_uri}");

        for size in [
            CoverSize::Row,
            CoverSize::Bar,
            CoverSize::Artist,
            CoverSize::Card,
        ] {
            let url = cover_url(&cover_uri, size).expect("a service path resolves");

            match fetch_cover(url.clone()).await {
                Ok(bytes) => println!(
                    "{size:?} {url} -> {} bytes, leading {:02X?}",
                    bytes.len(),
                    &bytes[..bytes.len().min(4)]
                ),
                Err(error) => println!("{size:?} {url} -> {error}"),
            }
        }

        // A 404 is a value, not a panic: the host answers a missing cover with an
        // error page, and that has to arrive as `Service` carrying the status
        // rather than reach a decoder as unrecognised bytes.
        let missing = cover_url(
            "avatars.yandex.net/get-music-content/0/0/0/%%",
            CoverSize::Row,
        )
        .expect("resolves");
        println!("missing -> {:?}", fetch_cover(missing).await.err());
    }
}
