use yandex_music::model::landing::{BlockEntity, EntityData};

/// One entity from the landing feed, reduced to what a shelf card renders.
///
/// Keeps the vendor's models out of every other package: `Playlist` alone has
/// twenty-odd fields, four of which are untagged enums.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfEntry {
    pub id: String,
    pub title: String,
    /// Optional because `Playlist::description` is. A landing card may genuinely
    /// have no second line.
    pub subtitle: Option<String>,
    /// The service's size-templated cover path, carried unresolved. It holds a
    /// literal `%%` that has to have a size substituted before it is fetchable,
    /// and nothing in this workspace loads remote images yet.
    pub cover_uri: Option<String>,
}

impl ShelfEntry {
    /// Reduce a landing entity, or `None` when it is not a shape a card can
    /// render.
    ///
    /// Returning `None` rather than an error is deliberate: `EntityData` is an
    /// untagged enum, so one unexpected entity must skip rather than empty the
    /// whole shelf.
    pub(crate) fn from_entity(entity: &BlockEntity) -> Option<Self> {
        let playlist = match &entity.data {
            EntityData::PersonalPlaylist(personal) => personal.data.as_ref()?,
            EntityData::Playlist(playlist) => playlist,
            _ => return None,
        };

        Some(Self {
            id: entity.id.clone(),
            title: playlist.title.clone(),
            subtitle: playlist
                .description
                .as_ref()
                .filter(|description| !description.trim().is_empty())
                .cloned(),
            // A mosaic cover leaves `uri` empty and puts four paths in
            // `items_uri`; the first of those is as good a single cover as any.
            cover_uri: playlist
                .cover
                .uri
                .clone()
                .or_else(|| playlist.cover.items_uri.first().cloned()),
        })
    }
}
