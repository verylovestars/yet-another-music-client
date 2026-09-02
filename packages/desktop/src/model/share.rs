//! The web addresses this app hands to the clipboard.
//!
//! Composition only — no request is issued from here and none of these
//! addresses is ever fetched. The point of keeping it in the model layer is
//! that a URL's *shape* is worth pinning with a plain `#[test]`, with no `App`,
//! `Window` or `Context` in the way.

/// The public address of an account's liked tracks, or `None` for a login that
/// is not one.
///
/// `https://music.yandex.ru/users/{login}/playlists/3`.
///
/// Two constants of the service are baked in here.
///
/// The path segment is the **login**, not the uid. The API path for the same
/// playlist takes the uid (`packages/ymapi/src/client.rs`), which is why the
/// two look interchangeable and are not: the web address Yandex Music itself
/// publishes for a user is keyed by login. The login is also the only one
/// reachable — the uid is private to the client's `Auth` enum and reaches no
/// view — so this is both the correct segment and the only one that could be
/// written without widening the API boundary for a string that would then be
/// the wrong string.
///
/// The kind is the constant `3`. Every account's liked-tracks playlist is kind
/// 3; it is not a value this app can look up, and there is no request that
/// would tell it anything different.
///
/// A blank login answers `None` rather than composing `users//playlists/3`,
/// which is not a link. `AccountSummary` documents that the service returns
/// `""` for an account that never named itself, so this is a shape that
/// actually occurs, and the caller's answer to it is to draw no menu item at
/// all.
pub fn liked_playlist_url(login: &str) -> Option<String> {
    let login = login.trim();
    if login.is_empty() {
        return None;
    }

    Some(format!("https://music.yandex.ru/users/{login}/playlists/3"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_composes_the_liked_playlists_public_address() {
        assert_eq!(
            liked_playlist_url("ada"),
            Some("https://music.yandex.ru/users/ada/playlists/3".to_string())
        );
    }

    /// The login arrives from a service response, so it is trimmed here rather
    /// than at every call site.
    #[test]
    fn surrounding_whitespace_is_not_part_of_the_address() {
        assert_eq!(
            liked_playlist_url("  ada@ya.ru\n"),
            Some("https://music.yandex.ru/users/ada@ya.ru/playlists/3".to_string())
        );
    }

    /// `users//playlists/3` is not a link, so there is no address to copy and
    /// the caller draws no item.
    #[test]
    fn a_blank_login_has_no_address() {
        assert_eq!(liked_playlist_url(""), None);
        assert_eq!(liked_playlist_url("   \t "), None);
    }
}
