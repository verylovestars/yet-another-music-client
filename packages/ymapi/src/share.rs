//! The public web address of an album or a playlist.
//!
//! Built rather than fetched. The service exposes no share-link endpoint, and
//! both addresses below are the ones its own web client uses, so the only thing
//! a request could add is a round trip and a failure mode for an action —
//! «Поделиться» — that must not be able to fail.
//!
//! It lives in `ymapi`, beside [`ContextRef`], rather than in the view that
//! copies the string. A URL assembled inside a `render` is a URL nobody can
//! test, and the two forms differ in more than a path segment: an album is
//! addressed by its own id while a playlist is addressed by its owner *and* its
//! per-owner number, which is exactly the kind of detail that gets transposed
//! once and then silently shares the wrong playlist.

use crate::recent::ContextRef;

/// The host every public music address is under. Named once so the two formats
/// below cannot drift apart, and so a move to another domain is one edit.
const WEB_ORIGIN: &str = "https://music.yandex.ru";

/// The address a human can open for this entity.
///
/// Infallible by construction: both variants of [`ContextRef`] carry numbers,
/// so there is nothing to escape and no case in which the answer is unknown. A
/// `Result` here would push a failure branch into every caller for a failure
/// that cannot occur.
///
/// `music.yandex.ru` rather than the `music.yandex.com` alias: the app's
/// interface is Russian, the account region is where the catalogue is licensed,
/// and the `.ru` form is what the service's own share button writes.
#[must_use]
pub fn share_url(context: ContextRef) -> String {
    match context {
        ContextRef::Album { id } => format!("{WEB_ORIGIN}/album/{id}"),
        // The owner's uid, not the account's. A playlist's number is unique only
        // per owner, so `users/{uid}` is part of the identity rather than a
        // personalisation of the link — dropping it would address whatever
        // playlist happens to carry that number under whoever opens it.
        ContextRef::Playlist { uid, kind } => format!("{WEB_ORIGIN}/users/{uid}/playlists/{kind}"),
    }
}

/// The public address of an account's liked tracks, or `None` for a login that
/// is not one.
///
/// `https://music.yandex.ru/users/{login}/playlists/3`.
///
/// Not expressible through [`share_url`], and the difference is the segment.
/// That function addresses a playlist by its owner's **uid**, which is the form
/// every [`ContextRef::Playlist`] carries; the liked-tracks playlist has no
/// `ContextRef` anywhere in the app — it is the liked *set*, not a playlist any
/// screen routes to — and the only identity a caller holds for it is the
/// account's login. The uid is private to this crate's `Auth`, so a login is
/// both the correct segment and the only one a caller could pass.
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
#[must_use]
pub fn liked_playlist_url(login: &str) -> Option<String> {
    let login = login.trim();
    if login.is_empty() {
        return None;
    }

    Some(format!("{WEB_ORIGIN}/users/{login}/playlists/3"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An album is addressed by its own id and nothing else — the form pinned
    /// here because a caller that pasted it into a browser is the only other
    /// check this has.
    #[test]
    fn an_album_shares_as_its_own_address() {
        assert_eq!(
            share_url(ContextRef::Album { id: 9_018_708 }),
            "https://music.yandex.ru/album/9018708"
        );
    }

    /// A playlist's link carries its owner as well as its number. Pinned because
    /// the two are both `u64` and a transposition compiles: it would share a
    /// real playlist that is not the one the user pressed on.
    #[test]
    fn a_playlist_shares_under_its_owner() {
        assert_eq!(
            share_url(ContextRef::Playlist {
                uid: 692_529_388,
                kind: 1_042,
            }),
            "https://music.yandex.ru/users/692529388/playlists/1042"
        );
    }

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

    /// The two forms share one host, which is the reason they share a module.
    #[test]
    fn both_addresses_are_under_one_origin() {
        assert!(share_url(ContextRef::Album { id: 1 }).starts_with(WEB_ORIGIN));
        assert!(
            liked_playlist_url("ada")
                .expect("a login has an address")
                .starts_with(WEB_ORIGIN)
        );
    }
}
