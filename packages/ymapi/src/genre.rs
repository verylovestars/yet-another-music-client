use serde::Deserialize;

use crate::envelope::{Envelope, non_blank};
use crate::error::ApiError;

/// One genre the service names, reduced to the pair a chip needs.
///
/// The `id` is what a track's album carries ([`crate::TrackSummary::genre`]) and
/// the `title` is what the service calls it — Russian for this client id. The
/// app never translates, transliterates or title-cases an id itself: a chip
/// reading `rusrap` is a chip that leaked an implementation detail, and a chip
/// reading a guess is worse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenreTitle {
    pub id: String,
    pub title: String,
}

// A hand-written wire model, for the reason `shelf.rs` and `detail.rs` already
// record: `yandex-music` 0.7.0's `Genre` requires `weight`, `composerTop`,
// `images` and `showInMenu` (`model/common/genre.rs:9-16`), and its optional
// `radioIcon` unwraps to an `Icon` whose `backgroundColor` and `imageUrl` are
// both required (`model/info/icon.rs:6-7`). One genre in a hundred missing any
// one of those fails the *whole* `Vec<Genre>`, and the chip row with it.
//
// Every field below is optional and defaulted, and the reduction skips what it
// cannot read. Nothing is `#[serde(untagged)]` — that is the other half of the
// vendor's failure and repeating it would repeat the defect.

/// A `GET /genres` body inside the shared `{ result, error }` envelope.
///
/// Public with its payload private, exactly as [`crate::LandingResponse`] is and
/// for the same reason: the captured-body regression guard cannot live in this
/// crate, because deserialising a fixture needs `serde_json` and this crate has
/// none — bodies are decoded through `reqwest::Response::json`. The guard lives
/// in `packages/desktop`, which already depends on it, and reaches the reduction
/// only through [`GenresResponse::into_titles`].
#[derive(Debug, Deserialize)]
#[serde(transparent)]
pub struct GenresResponse(Envelope<Vec<WireGenre>>);

impl GenresResponse {
    /// The catalogue flattened to `(id, title)` pairs, or the failure the
    /// service reported.
    pub fn into_titles(self) -> Result<Vec<GenreTitle>, ApiError> {
        Ok(flatten(self.0.into_result("the genre catalogue")?))
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WireGenre {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    title: Option<String>,
    /// The catalogue is a tree, and an album's `genre` names a node at any depth
    /// of it.
    #[serde(default)]
    sub_genres: Vec<WireGenre>,
}

/// Flatten the catalogue tree depth-first, parent before its children.
///
/// Flattened rather than kept as a tree because an album's `genre` is a leaf id
/// (`rusrap`) at least as often as a root one (`rap`), and only the leaf's own
/// title is right for it — resolving `rusrap` to `Рэп и хип-хоп` would name a
/// genre the track is not filed under.
///
/// An entry missing an id or a title is skipped and its children are still
/// walked: one unreadable node costs its own chip, not the catalogue.
fn flatten(genres: Vec<WireGenre>) -> Vec<GenreTitle> {
    let mut titles = Vec::new();
    push_flattened(&genres, &mut titles);
    titles
}

fn push_flattened(genres: &[WireGenre], into: &mut Vec<GenreTitle>) {
    for genre in genres {
        if let (Some(id), Some(title)) = (
            non_blank(genre.id.as_deref()),
            non_blank(genre.title.as_deref()),
        ) {
            into.push(GenreTitle { id, title });
        }

        push_flattened(&genre.sub_genres, into);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire(id: Option<&str>, title: Option<&str>, sub_genres: Vec<WireGenre>) -> WireGenre {
        WireGenre {
            id: id.map(ToString::to_string),
            title: title.map(ToString::to_string),
            sub_genres,
        }
    }

    /// A leaf id is as likely to be what a track carries as its root, so both
    /// have to be answerable.
    #[test]
    fn a_root_and_its_sub_genres_are_all_answered() {
        let flattened = flatten(vec![wire(
            Some("rap"),
            Some("Рэп и хип-хоп"),
            vec![
                wire(Some("rusrap"), Some("Русский рэп"), Vec::new()),
                wire(Some("foreignrap"), Some("Зарубежный рэп"), Vec::new()),
            ],
        )]);

        assert_eq!(
            flattened,
            vec![
                GenreTitle {
                    id: "rap".to_string(),
                    title: "Рэп и хип-хоп".to_string(),
                },
                GenreTitle {
                    id: "rusrap".to_string(),
                    title: "Русский рэп".to_string(),
                },
                GenreTitle {
                    id: "foreignrap".to_string(),
                    title: "Зарубежный рэп".to_string(),
                },
            ]
        );
    }

    /// One unreadable entry must cost its own chip and nothing else — neither
    /// its siblings, nor its children, nor the request.
    #[test]
    fn an_entry_with_no_title_is_skipped_and_its_siblings_kept() {
        let flattened = flatten(vec![
            wire(
                Some("untitled"),
                None,
                vec![wire(Some("child"), Some("Ребёнок"), Vec::new())],
            ),
            wire(None, Some("Без идентификатора"), Vec::new()),
            wire(Some("blank"), Some("   "), Vec::new()),
            wire(Some("pop"), Some("Поп"), Vec::new()),
        ]);

        assert_eq!(
            flattened.iter().map(|entry| &entry.id).collect::<Vec<_>>(),
            vec!["child", "pop"]
        );
    }

    /// The error inside the envelope wins over anything in `result`, through the
    /// one mapping every endpoint in this crate shares.
    #[test]
    fn a_reported_error_fails_the_catalogue() {
        let response = GenresResponse(Envelope::for_test(
            Some(vec![wire(Some("pop"), Some("Поп"), Vec::new())]),
            Some(yandex_music::error::YandexMusicError {
                name: "session-expired".to_string(),
                message: None,
            }),
        ));

        assert!(matches!(response.into_titles(), Err(ApiError::Expired)));
    }
}
