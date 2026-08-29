use serde::Deserialize;

use crate::envelope::{Envelope, non_blank};
use crate::error::ApiError;

/// Which entity a play-history card stands for, and how to ask for it.
///
/// Parsed at this boundary rather than carried on as the service's
/// `contextItem` string. Two reasons, and both are about what happens later: a
/// route value that is `Copy` and comparable can be a variant of `Route`
/// instead of a string re-parsed on every navigation, and a `contextItem` that
/// will not parse becomes one skipped card here rather than a request to a URL
/// built out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ContextRef {
    /// A playlist, addressed by its owner and its per-owner number — the
    /// `"1000000001:3"` form the service writes.
    Playlist { uid: u64, kind: u64 },
    /// An album, addressed by its own id.
    Album { id: u64 },
}

impl ContextRef {
    /// Read one `(context, contextItem)` pair, or `None` when this app does not
    /// render that kind or the identity will not parse.
    ///
    /// `None` rather than an error, because the block is not promised to hold
    /// only albums and playlists: it also carries `artist` and radio contexts
    /// for accounts that played them, and a kind added next year would arrive
    /// with no warning. One unrenderable context must cost one card.
    #[must_use]
    pub fn parse(context: &str, item: &str) -> Option<Self> {
        match context.trim() {
            "album" => Some(Self::Album {
                id: item.trim().parse().ok()?,
            }),
            "playlist" => {
                let (uid, kind) = item.trim().split_once(':')?;
                Some(Self::Playlist {
                    uid: uid.parse().ok()?,
                    kind: kind.parse().ok()?,
                })
            }
            _ => None,
        }
    }

    /// A stable, collision-free key for the element id of the card that draws
    /// it.
    ///
    /// Derived from the identity rather than from the title: two playlists may
    /// share a title, and GPUI keeps element state — hover, and any scroll
    /// offset a future card owns — per id.
    #[must_use]
    pub fn element_key(self) -> String {
        match self {
            Self::Playlist { uid, kind } => format!("playlist-{uid}-{kind}"),
            Self::Album { id } => format!("album-{id}"),
        }
    }
}

/// One entity from the account's play history, reduced to what a card draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentContext {
    pub context: ContextRef,
    /// Required: an entity with no title is not a card, so it is skipped rather
    /// than drawn blank.
    pub title: String,
    /// The card's second line, and what it is depends on the kind — an album's
    /// artists, a playlist's owner. The service states them in different places,
    /// so the choice is made here where the wire shape is still in view.
    pub subtitle: Option<String>,
    /// The service's size-templated cover path, carried unresolved.
    ///
    /// Not fetchable as it stands. [`crate::cover_url`] is the one resolver: the
    /// size belongs to the slot that draws the card, not to the entity.
    pub cover_uri: Option<String>,
}

// --- The wire model ---------------------------------------------------------
//
// `landing3?blocks=play_contexts` is deserialised here rather than through
// `YandexMusicClient::get_landing`, for exactly the reasons written down in
// `shelf.rs`: `LandingBlock::data` is `Option<BlockData>` over two untagged
// *unit* variants, so any block carrying an object there fails the whole
// `Landing`. That hazard belongs to the envelope, not to the block's contents,
// so it applies to this block as surely as to `personalplaylists`.
//
// Every field below is optional and defaulted, and the reduction skips what it
// cannot read. Nothing is `#[serde(untagged)]`.
//
// The body this models was captured from the live service on 2026-08-29 and is
// pinned by `packages/ymapi/fixtures/landing3_play_contexts.json`, which a
// regression test in `packages/desktop` drives end to end.

/// A `play_contexts` body inside the shared `{ result, error }` envelope.
///
/// Public, with its payload private, so the captured-body regression guard can
/// drive a real response through [`RecentResponse::into_contexts`]. That guard
/// cannot live in this crate: deserialising a fixture needs a JSON parser, and
/// `serde_json` is not a dependency here.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct RecentResponse(Envelope<RecentResult>);

#[derive(Debug, Deserialize)]
struct RecentResult {
    #[serde(default)]
    blocks: Vec<RecentBlock>,
}

#[derive(Debug, Deserialize)]
struct RecentBlock {
    #[serde(default)]
    entities: Vec<RecentEntity>,
}

#[derive(Debug, Deserialize)]
struct RecentEntity {
    #[serde(default)]
    data: Option<PlayContext>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlayContext {
    /// `"album"`, `"playlist"`, or a kind this app does not render.
    #[serde(default)]
    context: Option<String>,
    /// `"43481949"` for an album, `"1000000001:3"` for a playlist.
    #[serde(default)]
    context_item: Option<String>,
    #[serde(default)]
    payload: Option<ContextPayload>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ContextPayload {
    #[serde(default)]
    title: Option<String>,
    /// An album's cover: a bare templated path.
    #[serde(default)]
    cover_uri: Option<String>,
    /// A playlist's cover: an object with the path inside it.
    #[serde(default)]
    cover: Option<PayloadCover>,
    #[serde(default)]
    owner: Option<PayloadOwner>,
    #[serde(default)]
    artists: Vec<PayloadArtist>,
}

#[derive(Debug, Default, Deserialize)]
struct PayloadCover {
    #[serde(default)]
    uri: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct PayloadOwner {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct PayloadArtist {
    #[serde(default)]
    name: Option<String>,
}

impl RecentResponse {
    /// Reduce the answer to what the rail draws, or the failure it reported.
    ///
    /// Order is the service's and is preserved: the block arrives newest first,
    /// which is the only ordering the heading `"Недавно прослушанное"` can
    /// honestly claim.
    pub fn into_contexts(self) -> Result<Vec<RecentContext>, ApiError> {
        let result = self.0.into_result("the play-history feed")?;

        Ok(result
            .blocks
            .iter()
            .flat_map(|block| &block.entities)
            .filter_map(RecentContext::from_entity)
            .collect())
    }
}

impl RecentContext {
    /// Reduce one context, or `None` when it is not a shape a card can render.
    fn from_entity(entity: &RecentEntity) -> Option<Self> {
        let played = entity.data.as_ref()?;
        let payload = played.payload.as_ref()?;

        let context = ContextRef::parse(
            played.context.as_deref()?,
            played.context_item.as_deref()?,
        )?;
        // A card captioned with whitespace is worse than one card fewer.
        let title = non_blank(payload.title.as_deref())?;

        Some(Self {
            context,
            title,
            subtitle: payload.subtitle(context),
            cover_uri: payload.cover_path(),
        })
    }
}

impl ContextPayload {
    /// The card's second line, chosen by kind.
    ///
    /// An album is its artists — joined the way `TrackSummary` joins them, so a
    /// two-artist album reads the same here as it does in a track row. A
    /// playlist is its owner, which is the only human name in a playlist
    /// payload. Never both, and never a compound line the design has no slot
    /// for.
    fn subtitle(&self, context: ContextRef) -> Option<String> {
        match context {
            ContextRef::Album { .. } => {
                let artists = self
                    .artists
                    .iter()
                    .filter_map(|artist| non_blank(artist.name.as_deref()))
                    .collect::<Vec<_>>();

                (!artists.is_empty()).then(|| artists.join(", "))
            }
            ContextRef::Playlist { .. } => self
                .owner
                .as_ref()
                .and_then(|owner| non_blank(owner.name.as_deref())),
        }
    }

    /// The one cover path, wherever this kind of payload happens to keep it.
    ///
    /// Tried in both places rather than branched on the kind: the two keys are
    /// disjoint in every body observed, and a payload that grew the other key
    /// would be drawn rather than left blank. The blank test is the point —
    /// the service expresses "no cover" both by omitting the key and by sending
    /// `""`, and only [`non_blank`] catches the second.
    fn cover_path(&self) -> Option<String> {
        non_blank(self.cover_uri.as_deref()).or_else(|| {
            self.cover
                .as_ref()
                .and_then(|cover| non_blank(cover.uri.as_deref()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(context: &str, item: &str, payload: ContextPayload) -> RecentEntity {
        RecentEntity {
            data: Some(PlayContext {
                context: Some(context.to_string()),
                context_item: Some(item.to_string()),
                payload: Some(payload),
            }),
        }
    }

    fn album_payload() -> ContextPayload {
        ContextPayload {
            title: Some("Robotboy".to_string()),
            cover_uri: Some("avatars.yandex.net/get-music-content/a/%%".to_string()),
            artists: vec![PayloadArtist {
                name: Some("Yung Lean".to_string()),
            }],
            ..ContextPayload::default()
        }
    }

    fn playlist_payload() -> ContextPayload {
        ContextPayload {
            title: Some("Авиарежим: плейлист в самолёт".to_string()),
            cover: Some(PayloadCover {
                uri: Some("avatars.yandex.net/get-music-user-playlist/b/%%".to_string()),
            }),
            owner: Some(PayloadOwner {
                name: Some("Музыкальная редакция".to_string()),
            }),
            ..ContextPayload::default()
        }
    }

    fn feed(entities: Vec<RecentEntity>) -> RecentResponse {
        RecentResponse(Envelope::for_test(
            Some(RecentResult {
                blocks: vec![RecentBlock { entities }],
            }),
            None,
        ))
    }

    /// The two forms the service writes, verbatim from the captured body.
    #[test]
    fn the_two_identities_the_service_writes_are_parsed() {
        assert_eq!(
            ContextRef::parse("album", "43481949"),
            Some(ContextRef::Album { id: 43481949 })
        );
        assert_eq!(
            ContextRef::parse("playlist", "1000000001:3"),
            Some(ContextRef::Playlist {
                uid: 1000000001,
                kind: 3
            })
        );
    }

    /// Every rejection is a `None`, never a panic and never a partial id: each
    /// of these would otherwise become a request to an address built out of
    /// garbage.
    #[test]
    fn an_identity_that_will_not_parse_is_no_identity() {
        for (context, item) in [
            ("artist", "4155092"),
            ("radio", "user:onyourwave"),
            ("album", "not-a-number"),
            ("album", ""),
            ("playlist", "1000000001"),
            ("playlist", "1000000001:"),
            ("playlist", ":3"),
            ("playlist", "abc:3"),
        ] {
            assert_eq!(
                ContextRef::parse(context, item),
                None,
                "{context}/{item} must not parse"
            );
        }
    }

    /// Keyed by identity, not by title: two playlists may share a title, and
    /// GPUI keeps element state per id.
    #[test]
    fn element_keys_do_not_collide_across_kinds() {
        assert_eq!(
            ContextRef::Album { id: 3 }.element_key(),
            "album-3".to_string()
        );
        assert_eq!(
            ContextRef::Playlist { uid: 1, kind: 3 }.element_key(),
            "playlist-1-3".to_string()
        );
        assert_ne!(
            ContextRef::Album { id: 13 }.element_key(),
            ContextRef::Playlist { uid: 1, kind: 3 }.element_key()
        );
    }

    /// An album's second line is its artists and its cover is a bare path.
    #[test]
    fn an_album_reduces_to_a_card() {
        let contexts = feed(vec![context("album", "43481949", album_payload())])
            .into_contexts()
            .expect("a result envelope is not an error");

        assert_eq!(
            contexts,
            vec![RecentContext {
                context: ContextRef::Album { id: 43481949 },
                title: "Robotboy".to_string(),
                subtitle: Some("Yung Lean".to_string()),
                cover_uri: Some("avatars.yandex.net/get-music-content/a/%%".to_string()),
            }]
        );
    }

    /// A playlist's second line is its owner and its cover is nested one level
    /// deeper. Getting this backwards draws an owner under an album, which is
    /// wrong in a way that still renders.
    #[test]
    fn a_playlist_reduces_to_a_card() {
        let contexts = feed(vec![context("playlist", "139954184:1632", playlist_payload())])
            .into_contexts()
            .expect("not an error");

        assert_eq!(
            contexts,
            vec![RecentContext {
                context: ContextRef::Playlist {
                    uid: 139954184,
                    kind: 1632
                },
                title: "Авиарежим: плейлист в самолёт".to_string(),
                subtitle: Some("Музыкальная редакция".to_string()),
                cover_uri: Some(
                    "avatars.yandex.net/get-music-user-playlist/b/%%".to_string()
                ),
            }]
        );
    }

    /// Two artists read here the way they read in a track row.
    #[test]
    fn several_artists_join_into_one_line() {
        let payload = ContextPayload {
            artists: vec![
                PayloadArtist {
                    name: Some("телогниет".to_string()),
                },
                PayloadArtist {
                    name: Some("  ".to_string()),
                },
                PayloadArtist {
                    name: Some("never goodbye".to_string()),
                },
            ],
            ..album_payload()
        };

        let contexts = feed(vec![context("album", "43073287", payload)])
            .into_contexts()
            .expect("not an error");

        assert_eq!(
            contexts[0].subtitle.as_deref(),
            Some("телогниет, never goodbye")
        );
    }

    /// The whole reason every field is optional: one context this app cannot
    /// render costs one card and nothing else.
    #[test]
    fn an_unrenderable_context_costs_one_card() {
        let contexts = feed(vec![
            context("artist", "4155092", album_payload()),
            context("album", "not-a-number", album_payload()),
            RecentEntity { data: None },
            context("album", "43481949", album_payload()),
        ])
        .into_contexts()
        .expect("not an error");

        assert_eq!(contexts.len(), 1);
        assert_eq!(contexts[0].context, ContextRef::Album { id: 43481949 });
    }

    #[test]
    fn an_untitled_context_is_skipped() {
        let payload = ContextPayload {
            title: Some("   ".to_string()),
            ..album_payload()
        };

        assert!(
            feed(vec![context("album", "1", payload)])
                .into_contexts()
                .expect("not an error")
                .is_empty()
        );
    }

    /// A card with no cover draws its own fill; it must not carry `Some("")`
    /// into the resolver, which would produce a request for an address that
    /// does not exist.
    #[test]
    fn a_blank_cover_is_no_cover() {
        let payload = ContextPayload {
            cover_uri: Some("  ".to_string()),
            cover: Some(PayloadCover {
                uri: Some(String::new()),
            }),
            ..album_payload()
        };

        let contexts = feed(vec![context("album", "1", payload)])
            .into_contexts()
            .expect("not an error");

        assert_eq!(contexts[0].cover_uri, None);
    }

    /// The error path is the envelope's, so an expired session on Home is an
    /// expired session and not a generic failure with a useless retry.
    #[test]
    fn a_reported_error_is_not_an_empty_rail() {
        let response = RecentResponse(Envelope::for_test(
            None,
            Some(yandex_music::error::YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        ));

        assert!(matches!(response.into_contexts(), Err(ApiError::Expired)));
    }
}
