## Why

`Артисты` is the one Collection tab the redesign keeps that still renders `"Раздел ещё не готов"`
(`packages/desktop/src/views/collection.rs:788-797`, gated by `CollectionTab::is_implemented`,
`packages/desktop/src/model/collection.rs:42-44`). The placeholder was honest when it was written:
`yandex-music` 0.7.0 has no liked-artists endpoint, only `collection/sync` returning bare ids and a
per-id `artists/{id}` with no batch form (`model/collection.rs:37-40`). `collection-sync-library`
removes that reason — `LibraryVm` now owns the account's liked artist ids and hydrates each one into
an `ArtistSummary { id, name, cover_uri }`. The design draws the tab's content as the same artist
card the Overview shelf uses (`Screen - Collection`, `WkRkf`: 142-wide column, 88 px round cover,
name 12/500), and this change puts that grid on the tab.

## What Changes

- **The `Артисты` tab body becomes a grid of the account's liked artists**, one `ArtistCard` per
  liked id in the snapshot's order, laid out in wrapping rows of 142-wide cards at `space-l` gaps.
  The grid reads `LibraryVm` and issues no request of its own.
- **The grid is windowed by row.** Its length is a service response, so `render-performance`
  requires it; each windowed item is one row of cards and the column count is a pure function of the
  width available, computed in the model layer and memoised through `ItemSizes`.
- **Four non-grid states use the shared components**: a skeleton row of round covers while the
  snapshot or hydration is in flight, the `cloud-off` empty state with `"Повторить"` on failure, the
  `artist` empty state for an account that has liked no artist, and the same sign-in invitation the
  route already draws for its other account-bound content while anonymous.
- **Artist cards are inert, by construction and on purpose.** There is no artist screen: `Route` has
  no artist variant (`packages/desktop/src/model/route.rs:8`) and `ContextRef` is `Playlist | Album`
  only (`packages/ymapi/src/recent.rs:15-21`). A card that opened nothing would be a promise the app
  cannot keep, so `ArtistCard` carries no activation API at all — no cursor, no hover, no handler —
  until a future `artist-screen` change gives it somewhere to go.
- **`CollectionTab::Artists` stops being provisional**: `is_implemented` and `requires_account`
  become true for it, and its `provisional_subtitle` becomes `None`, so the route's existing
  `"Раздел ещё не готов"` branch no longer reaches this tab.
- Two small `ui` additions the card needs and nothing had yet: `theme::TEXT_SMALL_MEDIUM` (12/500 —
  the ramp has 12/400 and 12/600, `packages/ui/src/theme.rs:107-109`, and neither is the design's
  weight) and a `CoverSize::Artist` slot in `ymapi` for a 176-device-px round cover.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `collection-library`: the `Артисты` tab gains a body — grid, windowing, four states, inert cards
  — as ADDED requirements. The existing `An unimplemented tab is never presented as an empty
  collection` requirement is not modified here to avoid a conflicting delta with
  `collection-overview-tab`, which rewrites the tab set; once both land, its `Артисты` clause is
  superseded by this change's requirements and the archiving step drops that tab from it.

## Impact

- `packages/desktop`: `views/collection.rs` (the `Артисты` body, both framings), a new
  `views/artists_grid.rs` if the body outgrows the file, `model/collection.rs` (`Artists` implemented
  and account-bound), a new `model/grid.rs` (column count and row partition, framework-free),
  `main.rs` (a declared shell chrome width, pinned by test).
- `packages/ui`: new `artist_card.rs` (`ArtistCard`, or reused if `collection-overview-tab` already
  added it in this exact shape), `skeleton.rs` (`SkeletonArtistRow`), `theme.rs`
  (`TEXT_SMALL_MEDIUM`), `lib.rs` exports.
- `packages/ymapi`: `cover.rs` (`CoverSize::Artist`).
- Depends on `collection-sync-library` (`LibraryVm`, `CollectionSnapshot::liked_artist_ids`,
  `ArtistSummary`) and is applied after `collection-overview-tab`, which owns where the tab row
  lives; this change touches only the body beneath it.
