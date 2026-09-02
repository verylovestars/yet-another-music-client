use serde::Deserialize;

use crate::envelope::{Envelope, non_blank};
use crate::error::ApiError;
use crate::recent::ContextRef;

/// One entity from the landing feed, reduced to what a shelf card renders.
///
/// Keeps the vendor's models out of every other package: the landing playlist
/// alone has twenty-five fields, and the four this needs are all that a card
/// draws.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfEntry {
    pub id: String,
    /// Optional on the wire, required here: an entity with no title is not a
    /// card, so it is skipped rather than drawn blank.
    pub title: String,
    /// Optional because the service's `description` is. A landing card may
    /// genuinely have no second line.
    pub subtitle: Option<String>,
    /// The service's size-templated cover path, carried unresolved.
    ///
    /// Not fetchable as it stands: it holds the service's size template and no
    /// scheme. [`crate::cover_url`] is the one resolver — the size belongs to the
    /// slot that draws the card, not to the entity, and the same entity is drawn
    /// at more than one size, so resolving it here would pick the wrong one.
    pub cover_uri: Option<String>,
    /// Which playlist or album this card stands for, when the response says.
    ///
    /// **Not [`Self::id`].** That is the landing block's own entity id —
    /// `"kDIOy9a8"` in `fixtures/landing3_personal_playlists.json` — which
    /// addresses a landing card and nothing in the music API. The identity a
    /// route is built from is the `uid`/`kind` pair beside the title, which this
    /// crate parsed past until now.
    ///
    /// `Option` because the block is not promised to hold only shapes this app
    /// has a route for, and an entry that resolved none must keep drawing rather
    /// than be dropped: the shelf's length is the service's answer, and silently
    /// shortening it would be a worse lie than a card that opens nothing.
    pub context: Option<ContextRef>,
}

/// Choose one fetchable cover path out of what the service offered, or `None`.
///
/// Two shapes arrive here and both have to be handled by the same rule. A `pic`
/// cover names a single `uri`. A `mosaic` cover — which is what a generated
/// playlist such as `Плейлист дня` carries — names no `uri` and puts four paths
/// in `items_uri`; the first of those is as good a single cover as any, because
/// this app draws one square and has no four-up mosaic to draw.
///
/// The rule is "first value that is not blank", not "first value that is
/// present". This distinction is the whole function: the service expresses
/// "absent" both by omitting `uri` and by sending `""`, and `Option::or_else`
/// only fires on the former. A chain written as
/// `cover.uri.clone().or_else(|| cover.items_uri.first().cloned())` therefore
/// short-circuits on `Some("")` and throws away a populated `items_uri` — which
/// is a silently missing cover, not an error anyone would see. `items_uri`
/// entries get the same treatment for the same reason; a `Vec<String>` can hold
/// a blank just as easily.
///
/// This mirrors the emptiness test [`crate::cover_url`] already applies to the
/// value it is handed (`cover.rs:95-98`), so a blank never travels further than
/// the step that can recognise it.
pub(crate) fn choose_cover(cover: &WireCover) -> Option<String> {
    cover
        .uri
        .iter()
        .chain(cover.items_uri.iter())
        .map(|candidate| candidate.trim())
        .find(|candidate| !candidate.is_empty())
        .map(str::to_owned)
}

// --- The wire model ---------------------------------------------------------
//
// `landing3` is deserialised here rather than through
// `yandex_music::YandexMusicClient::get_landing`, because that call cannot
// succeed against the live service. Two independent required-field mismatches in
// `yandex-music` 0.7.0, both reproduced against a real account with
// `client::tests::probe_what_the_landing_feed_names_as_a_cover`:
//
// 1. `LandingBlock::data` is `Option<BlockData>`, and `BlockData` is
//    `#[serde(untagged)]` over two *unit* variants
//    (`yandex-music-0.7.0/src/model/landing/mod.rs:39, 42-47`). An untagged unit
//    variant deserialises from `null` and nothing else, while the service sends
//    `"data": {"isWizardPassed": true}` for the `personal-playlists` block. The
//    failure is `data did not match any variant of untagged enum BlockData`.
// 2. With that field removed from the picture, `Playlist::playlist_uuid` is a
//    required `String` with no `#[serde(default)]`
//    (`yandex-music-0.7.0/src/model/playlist/mod.rs:18`), and a landing personal
//    playlist carries no `playlistUuid` key at all. The failure is
//    `missing field 'playlistUuid'`.
//
// Either one fails the whole `Landing`, so `shelf_entries` returned `Err` on
// every call and Home fell back to its designed cards — which is why Home was the
// one surface with no artwork while every other surface drew covers.
//
// The archived `home-feed` design already recorded the shape of the first hazard
// ("`BlockData` is worse — two untagged *unit* variants … Do not build on
// `BlockData`", `openspec/changes/archive/2026-08-26-home-feed/design.md:170`)
// and mitigated it by reading only the first `EntityData` arm. That mitigation
// could not work: `BlockData` sits on `LandingBlock`, so *any* block deserialises
// through it whether its entities are touched or not.
//
// *Alternative considered — `get_landing_block` instead.* Rejected: it accepts
// only `new-playlists`, `new-releases`, `chart` and `podcasts`
// (`yandex-music-0.7.0/src/model/landing/landing_item.rs:33-38`), so it cannot
// ask for personal playlists at all; `new_playlists` yields bare ids needing a
// second round trip, and `chart` is an `Option<Playlist>`, which walks straight
// back into hazard 2.
//
// *Alternative considered — patching or forking `yandex-music`.* Rejected: a fork
// is a new package in the graph and a permanent maintenance debt for two fields,
// and the workspace rule is that vendor shape lives in this crate. This is the
// same judgement `wave_tracks` already made when it routed around `Rotor`'s
// non-`Option` fields by choosing a payload that carries none of them
// (`client.rs:361-368`) — the difference is only that landing offers no such
// payload, so the model is written here instead of chosen.
//
// Every field below is optional and defaulted, and the reduction skips what it
// cannot read. That is the property the vendor's model lacks: one unexpected
// entity must skip rather than empty the whole shelf. Nothing here is
// `#[serde(untagged)]` — the vendor's two failures are both untagged-enum or
// required-field failures, and repeating either would be repeating the defect.

/// A `landing3` body inside the shared `{ result, error }` envelope
/// ([`Envelope`], which owns the error-wins and missing-result rules for every
/// endpoint in this crate).
///
/// Public, with its payload private, so the captured-body regression guard can
/// drive a real response through [`LandingResponse::into_entries`]. That guard
/// cannot live in this crate: deserialising a fixture needs a JSON parser, and
/// `serde_json` is not a dependency here — the request path reads bodies through
/// `reqwest::Response::json`, and declaring `serde_json` even as a dev-dependency
/// adds a line to `Cargo.lock`, which this change is required not to touch. So
/// the guard lives in `packages/desktop`, which already depends on it
/// (`desktop/Cargo.toml:20`), while the fixture itself stays here in
/// `ymapi/fixtures/` next to the model it pins. The fields stay private, so the
/// type is opaque outside this crate except through `into_entries`.
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct LandingResponse(Envelope<LandingResult>);

#[derive(Debug, Deserialize)]
struct LandingResult {
    #[serde(default)]
    blocks: Vec<LandingBlock>,
}

/// One landing block. Its `data` is deliberately not modelled — nothing a card
/// draws is in there, and it is the field that broke the vendor's model.
#[derive(Debug, Deserialize)]
struct LandingBlock {
    #[serde(default)]
    entities: Vec<LandingEntity>,
}

#[derive(Debug, Deserialize)]
struct LandingEntity {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    data: Option<PersonalPlaylistEntity>,
}

/// The `personal-playlist` wrapper the `personal-playlists` block puts around
/// each playlist. `data` is absent for a playlist the service has not finished
/// generating, which is an ordinary state and not an error.
#[derive(Debug, Deserialize)]
struct PersonalPlaylistEntity {
    #[serde(default)]
    data: Option<LandingPlaylist>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LandingPlaylist {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    cover: Option<WireCover>,
    /// The owner's user id, half of a playlist's identity.
    ///
    /// Present beside `title` on every entity in
    /// `fixtures/landing3_personal_playlists.json`, and optional here for the
    /// same reason every other field is: one entity this cannot read skips
    /// rather than empties the shelf.
    #[serde(default)]
    uid: Option<u64>,
    /// The playlist's kind, the other half.
    #[serde(default)]
    kind: Option<u64>,
}

/// A cover as the service states it, before [`choose_cover`] picks one path out
/// of it.
///
/// Shared rather than per-endpoint: the landing feed, a liked playlist and an
/// own playlist all send this same two-shape object, and three copies of one
/// `pic`-or-`mosaic` rule is three places for the blank-`uri` bug to come back.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireCover {
    #[serde(default)]
    pub(crate) uri: Option<String>,
    #[serde(default)]
    pub(crate) items_uri: Vec<String>,
}

impl LandingResponse {
    /// Reduce the answer to what the shelf draws, or the failure it reported.
    ///
    /// An `error` in the envelope wins over a `result`, and is converted through
    /// the vendor's own [`ClientError`] so the `session-expired` and
    /// `not-authorized` mappings stay written exactly once, in
    /// `From<ClientError> for ApiError` (`error.rs:63-81`). Rebuilding that match
    /// here would be a second place to update when the service renames an error.
    pub fn into_entries(self) -> Result<Vec<ShelfEntry>, ApiError> {
        let result = self.0.into_result("the landing feed")?;

        Ok(result
            .blocks
            .iter()
            .flat_map(|block| &block.entities)
            .filter_map(ShelfEntry::from_entity)
            .collect())
    }
}

impl ShelfEntry {
    /// Reduce one landing entity, or `None` when it is not a shape a card can
    /// render.
    ///
    /// Returning `None` rather than an error is deliberate, and it is the reason
    /// every wire field above is optional: the `personal-playlists` block is not
    /// promised to hold only personal playlists, and one entity this cannot read
    /// must skip rather than empty the whole shelf.
    fn from_entity(entity: &LandingEntity) -> Option<Self> {
        let playlist = entity.data.as_ref()?.data.as_ref()?;

        // Both are required to draw a card at all: the id keys the element and
        // the title is the card's own label. A blank title is treated as no
        // title — a card captioned with whitespace is worse than one card fewer.
        let id = non_blank(entity.id.as_deref())?;
        let title = non_blank(playlist.title.as_deref())?;

        Some(Self {
            id,
            title,
            subtitle: non_blank(playlist.description.as_deref()),
            cover_uri: playlist.cover.as_ref().and_then(choose_cover),
            // Both halves or neither: a `ContextRef::Playlist` with one of them
            // guessed would address someone else's playlist, which is worse than
            // a card that opens nothing.
            context: playlist
                .uid
                .zip(playlist.kind)
                .map(|(uid, kind)| ContextRef::Playlist { uid, kind }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape a `pic` cover arrives in: one templated path in `uri`.
    #[test]
    fn a_named_uri_is_chosen() {
        let cover = WireCover {
            uri: Some("avatars.yandex.net/a/%%".to_string()),
            items_uri: vec!["avatars.yandex.net/b/%%".to_string()],
        };

        assert_eq!(
            choose_cover(&cover).as_deref(),
            Some("avatars.yandex.net/a/%%")
        );
    }

    /// The shape a `mosaic` cover arrives in: no `uri`, four paths in
    /// `items_uri`.
    #[test]
    fn a_mosaic_falls_back_to_its_first_item() {
        let cover = WireCover {
            uri: None,
            items_uri: vec![
                "avatars.yandex.net/one/%%".to_string(),
                "avatars.yandex.net/two/%%".to_string(),
            ],
        };

        assert_eq!(
            choose_cover(&cover).as_deref(),
            Some("avatars.yandex.net/one/%%")
        );
    }

    /// The case `Option::or_else` gets wrong. `Some("")` is the service saying
    /// "no single cover", not "here is a cover", so it must not short-circuit the
    /// `items_uri` fallback.
    #[test]
    fn a_blank_uri_does_not_shadow_the_items() {
        let cover = WireCover {
            uri: Some(String::new()),
            items_uri: vec!["avatars.yandex.net/one/%%".to_string()],
        };

        assert_eq!(
            choose_cover(&cover).as_deref(),
            Some("avatars.yandex.net/one/%%"),
            "a blank uri swallowed the mosaic fallback"
        );
    }

    /// Whitespace is as blank as an empty string; a path with a newline in it is
    /// not fetchable either way.
    #[test]
    fn a_whitespace_uri_does_not_shadow_the_items() {
        let cover = WireCover {
            uri: Some("  \n".to_string()),
            items_uri: vec!["  ".to_string(), "avatars.yandex.net/two/%%".to_string()],
        };

        assert_eq!(
            choose_cover(&cover).as_deref(),
            Some("avatars.yandex.net/two/%%")
        );
    }

    /// Both blank still yields nothing, so the card draws its own fill and no
    /// request is issued for an address that does not exist.
    #[test]
    fn a_cover_with_nothing_in_it_resolves_to_nothing() {
        let cover = WireCover {
            uri: Some("   ".to_string()),
            items_uri: vec![String::new()],
        };

        assert_eq!(choose_cover(&cover), None);
    }

    #[test]
    fn an_absent_cover_resolves_to_nothing() {
        assert_eq!(choose_cover(&WireCover::default()), None);
    }

    // --- The reduction ------------------------------------------------------
    //
    // These drive the wire structs directly. The captured body above covers the
    // shapes the service was observed to send; these cover the shapes it is
    // permitted to send and no capture happened to contain — a mosaic cover, a
    // playlist that is not ready yet, an error envelope — which is exactly the
    // set that must skip an entity rather than empty the shelf.

    fn playlist(title: &str, description: Option<&str>, cover: Option<WireCover>) -> LandingEntity {
        identified(
            title,
            description,
            cover,
            Some(692_529_388),
            Some(186_618_111),
        )
    }

    /// The same entity with its identity stated explicitly, so a test can say
    /// "this half is missing" without every other test restating both halves.
    fn identified(
        title: &str,
        description: Option<&str>,
        cover: Option<WireCover>,
        uid: Option<u64>,
        kind: Option<u64>,
    ) -> LandingEntity {
        LandingEntity {
            id: Some("kDIOy9a8".to_string()),
            data: Some(PersonalPlaylistEntity {
                data: Some(LandingPlaylist {
                    title: Some(title.to_string()),
                    description: description.map(str::to_owned),
                    cover,
                    uid,
                    kind,
                }),
            }),
        }
    }

    fn feed(entities: Vec<LandingEntity>) -> LandingResponse {
        LandingResponse(Envelope::for_test(
            Some(LandingResult {
                blocks: vec![LandingBlock { entities }],
            }),
            None,
        ))
    }

    #[test]
    fn an_entity_reduces_to_a_card() {
        let entries = feed(vec![playlist(
            "Премьера",
            Some("Только новинки"),
            Some(WireCover {
                uri: Some("avatars.yandex.net/a/%%".to_string()),
                items_uri: Vec::new(),
            }),
        )])
        .into_entries()
        .expect("a result envelope is not an error");

        assert_eq!(
            entries,
            vec![ShelfEntry {
                id: "kDIOy9a8".to_string(),
                title: "Премьера".to_string(),
                subtitle: Some("Только новинки".to_string()),
                cover_uri: Some("avatars.yandex.net/a/%%".to_string()),
                context: Some(ContextRef::Playlist {
                    uid: 692_529_388,
                    kind: 186_618_111,
                }),
            }]
        );
    }

    /// The identity is the `uid`/`kind` pair, and it is **not** the landing
    /// entity id beside it. The two were conflated for as long as this crate
    /// parsed only one of them, and `"kDIOy9a8"` addresses nothing in the music
    /// API — a card built from it would open a request that cannot succeed.
    #[test]
    fn the_identity_is_the_pair_and_not_the_landing_id() {
        let entries = feed(vec![playlist("Премьера", None, None)])
            .into_entries()
            .expect("not an error");

        assert_eq!(entries[0].id, "kDIOy9a8");
        assert_eq!(
            entries[0].context,
            Some(ContextRef::Playlist {
                uid: 692_529_388,
                kind: 186_618_111,
            })
        );
    }

    /// Half an identity is not an identity. A `kind` with someone else's `uid`
    /// filled in — or with a zero — addresses a real playlist that is not this
    /// one, so the card carries nothing and opens nothing.
    #[test]
    fn half_an_identity_resolves_to_none() {
        for (uid, kind) in [
            (Some(692_529_388), None),
            (None, Some(186_618_111)),
            (None, None),
        ] {
            let entries = feed(vec![identified("Премьера", None, None, uid, kind)])
                .into_entries()
                .expect("not an error");

            assert_eq!(
                entries.len(),
                1,
                "an unidentified entity was dropped instead of drawn"
            );
            assert_eq!(entries[0].context, None);
            assert_eq!(entries[0].title, "Премьера");
        }
    }

    /// A personal playlist the service has not finished generating carries no
    /// inner `data`. That is an ordinary state, so it skips one card rather than
    /// failing the shelf.
    #[test]
    fn an_entity_with_no_playlist_is_skipped() {
        let entries = feed(vec![
            LandingEntity {
                id: Some("not-ready".to_string()),
                data: Some(PersonalPlaylistEntity { data: None }),
            },
            playlist("Дежавю", None, None),
        ])
        .into_entries()
        .expect("not an error");

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].title, "Дежавю");
    }

    /// A blank description is no second line, not a blank second line: an empty
    /// text node under the title changes the card's height.
    #[test]
    fn a_blank_description_is_no_subtitle() {
        let entries = feed(vec![playlist("Премьера", Some("   "), None)])
            .into_entries()
            .expect("not an error");

        assert_eq!(entries[0].subtitle, None);
    }

    /// A card with no title has nothing to label it, so it is one card fewer
    /// rather than one blank card.
    #[test]
    fn an_untitled_entity_is_skipped() {
        let entries = feed(vec![playlist("  ", None, None)])
            .into_entries()
            .expect("not an error");

        assert!(entries.is_empty());
    }

    /// The envelope's `error` wins over its `result`, and reaches the caller
    /// through the one mapping that knows the service's error names.
    #[test]
    fn a_reported_error_is_not_an_empty_shelf() {
        let response = LandingResponse(Envelope::for_test(
            None,
            Some(yandex_music::error::YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        ));

        assert!(matches!(response.into_entries(), Err(ApiError::Expired)));
    }

    /// Neither a result nor an error is not "no cards": guessing emptiness would
    /// silently replace the user's shelf with the designed one.
    #[test]
    fn an_envelope_with_nothing_in_it_is_a_service_error() {
        let response = LandingResponse(Envelope::for_test(None, None));

        assert!(matches!(response.into_entries(), Err(ApiError::Service(_))));
    }
}
