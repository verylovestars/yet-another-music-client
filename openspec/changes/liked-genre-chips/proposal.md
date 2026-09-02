## Why

`liked-tracks-screen` draws the design's `Screen - Liked` (`Jl2FO`) with its Filter Row — the
`"Поиск в любимых треках"` field and, beside it, a chip row it deliberately leaves as an empty slot.
The design fills that slot with `Всё`, `Электроника`, `Бодрое`, `Рэп и хип-хоп`, `Грустное`. Two of
those are moods and have no source anywhere in the service, so they are dropped (product decision).
The other two are genres, and genres do have a source: every album on a track carries a `genre` id
(`yandex-music-0.7.0/src/model/album/mod.rs:39`, `pub genre: Option<String>`), and `GET /genres`
(`api/common/get_genres.rs:22`) names every id in Russian (`model/common/genre.rs:13`,
`Genre::title`).

Nothing downstream can use that today. `ymapi`'s reduction reads the first album for its id only
(`packages/ymapi/src/track.rs:56-60`, and again `detail.rs:303`) and drops the genre on the floor,
so a liked library of 1370 hydrated rows knows the album of every track and the genre of none.

## What Changes

- **`ymapi`: `TrackSummary` gains `genre: Option<String>`** — the first album's `genre` id, chosen
  by the same rule `album_id` already uses (the first album is the canonical release,
  `track.rs:33-35`). Set in both reductions: `From<&Track>` and `detail.rs`'s `WireTrack::reduce`.
  Additive; every struct-literal site in the workspace gains `genre: None`.
- **`ymapi`: `YMApi::genres()`** → `Vec<GenreTitle { id: String, title: String }>`, the genre
  tree of `GET /genres` **flattened** through `subGenres` — an album's `genre` is as often a leaf
  (`rusrap`) as a root (`rap`) — read through a hand-written, fully optional wire model for the
  reason `shelf.rs:60-110` and `detail.rs` already record. No account guard.
- **`desktop` model: `LibraryState::filtered` takes a genre as well as a query** and applies the two
  as AND. A pure `model/genre.rs` derives the chip set from hydrated rows and titles: count
  descending, capped, `Всё` first.
- **`desktop` ViewModel: `LikedVm` gains `genre: Option<String>`**, the command `select_genre`, the
  memo `genre_chips()`, and a genre-titles state requested **once per process** and retained.
- **`desktop` view: the chip row** fills the Filter Row slot `liked-tracks-screen` left empty,
  built from the existing `ui::FilterChip` (`packages/ui/src/filter_chip.rs`) with one new tone —
  the design's active chip is `surface-raise` under `text-primary`, not Search's `accent`.
- **Not implemented, on purpose:** `Бодрое` and `Грустное`. No endpoint reports a mood, and a chip
  that filters nothing is a control that lies.

## Capabilities

### New Capabilities

_None._ The capability this change extends is `liked-screen`, which the sibling change
`liked-tracks-screen` creates. This change applies after it and only adds requirements.

### Modified Capabilities

- `liked-screen`: **ADDED** requirements only — the genre id on every reduced track, the genre
  catalogue request, the chip row's anatomy and derivation, the genre filter's semantics and its
  combination with the text filter, and the rule that no mood chip is drawn. Nothing
  `liked-tracks-screen` states is modified or removed; its filter field, hero, list and states are
  taken as given and referenced by the names the shared brief fixes (`LikedVm`, `Route::Liked`,
  the Filter Row).

No existing spec governs `TrackSummary`'s field set — `player-bar` (`openspec/specs/player-bar/spec.md:37,50,195`)
reads its title, artists and duration and says nothing about its shape — so the added field is
specified here, under `liked-screen`, as the requirement on the wrapper that this screen depends on.

## Impact

- **`packages/ymapi`**: `track.rs` (field + `From<&Track>`), `detail.rs` (`WireAlbum` gains
  `genre`, `WireTrack::reduce`), new `genre.rs` (wire model, flattening, `GenreTitle`),
  `client.rs` (`genres()` through the existing `fetch::<T>` envelope path, `client.rs:492-517`),
  `lib.rs` (export), `fixtures/genres.json`. Test fixtures at `client.rs:918` gain the field.
- **`packages/desktop`**: `model/library.rs` (`filtered(query, genre)`), new `model/genre.rs`,
  `viewmodel/liked_vm.rs` (genre state, command, memo, titles request), the Liked route view's
  Filter Row, `headless.rs` (backend stub for genres; every `TrackSummary` literal gains
  `genre: None` — `headless.rs:218,674-698,1685,1703,2379,3276,5455,7553-7601`,
  `model/{home.rs:352-366, library.rs:336,566, search.rs:229,246, playlist.rs:91}`,
  `views/{track_menu.rs:295, search.rs:616}`, `viewmodel/home_vm.rs:157`).
- **`packages/ui`**: `filter_chip.rs` (`FilterChip::raised()` tone; the Search row is untouched).
- **Depends on** `liked-tracks-screen` (item 3 of the change graph) for `Route::Liked`, `LikedVm`
  and the Filter Row slot. Independent of `collection-sync-library`, `player-shuffle` and
  `liked-more-menu`.
- **Merge hazard, not a conflict:** the field addition touches every `TrackSummary` literal, so any
  pending change that adds a new literal (`audio-playback`, `paginate-search-results`,
  `render-performance` all mention the type) must add `genre: None` when it lands after this one.
  The compiler reports each site; none is silent.
- **No new request per track.** The genre rides on the `tracks` batch response the screen already
  issues; the only new request is `GET /genres`, once.
