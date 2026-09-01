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
}
