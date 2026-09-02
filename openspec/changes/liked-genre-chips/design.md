## Context

`liked-tracks-screen` moves the liked library — `LibraryState`, the batch hydration, the text
filter, the `visible` memo — out of `CollectionVm` (`packages/desktop/src/viewmodel/collection_vm.rs:25-65,133-165,223-300`)
into `LikedVm`, and draws the design's Filter Row with an empty chip slot. This change fills the slot.

The data is already in hand, unread. A `tracks` batch answer names each track's albums inline, and
each album carries `genre: Option<String>` (`yandex-music-0.7.0/src/model/album/mod.rs:39`). The
reduction keeps the first album's id for `Перейти к альбому` (`packages/ymapi/src/track.rs:56-60`)
and discards the rest. The only thing not in hand is the Russian name of an id, which `GET /genres`
provides for the whole catalogue in one response (`api/common/get_genres.rs:22-24`,
`model/common/genre.rs:9-27`).

What the vendor gives, verbatim:

| Source | Field | Shape |
|---|---|---|
| `model/album/mod.rs:39` | `Album::genre` | `Option<String>`, a service id: `rusrap`, `electronics`, `pop` |
| `model/track/mod.rs` (via `Track::albums`) | `albums` | `Vec<Album>`, first is the canonical release (`track.rs:33-35`) |
| `model/common/genre.rs:9-27` | `Genre` | `id`, `title`, `titles: HashMap<lang, GenreTitle>`, `sub_genres: Vec<Genre>`, plus required `weight`, `composer_top`, `images`, `show_in_menu` |
| `model/info/icon.rs:6-7` | `Icon` (in `Genre::radio_icon`) | `background_color: String`, `image_url: String`, both required |

## Goals / Non-Goals

**Goals.** A chip row that names the genres actually in the user's liked tracks, in Russian, and
narrows the list when tapped — combined with the text filter, local, no request per track, one
catalogue request per process. Every piece of it unit-testable without a window.

**Non-Goals.** Mood chips (`Бодрое`, `Грустное`) — no source, decided. A genre screen or a
"show all genres" overflow. Genre on the Collection tabs, on Search or on the Playlist screen.
Persisting the selection to disk. Localising titles to a language other than what the service
answers with. Re-fetching the catalogue on a timer.

## Decisions

### 1. The genre rides on `TrackSummary`, from the first album

`TrackSummary` gains `genre: Option<String>`, filled by the same `albums.first()` the `album_id`
already comes from (`track.rs:56-60`; `detail.rs:303`). A row's genre and a row's album are then
the same album's, which is the only pairing that makes `Перейти к альбому` and the chip agree.

*Alternative rejected — a side map `album_id → genre` on the ViewModel.* It would have to be
populated from the same response, so it saves no request; it would need `AlbumSummary` hydration
from `collection-sync-library` to fill for tracks whose album the summary dropped; and the model's
pure filter would take a map argument it has no business knowing about. One field on the row keeps
`filtered` a function of rows.

*Alternative rejected — every album's genre, `Vec<String>`.* A track on a compilation and on its
own release would then carry two genres and be counted under both, and `album_id` — deliberately
the first (`track.rs:33-35`) — would disagree with half of them. Same rule for both fields.

The field is additive but not free: `TrackSummary` has no `Default` and eighteen struct literals
across `headless.rs`, four model test modules, two views and `home_vm.rs` construct it
(proposal, Impact). Each gains `genre: None`; the compiler lists every one, so none can be missed
silently. No `Default` is added — a defaulted `id` or `title` is exactly the invalid row the type
exists to refuse.

### 2. `GET /genres` through a hand-written wire model, flattened

`YMApi::genres()` reads `{ "result": [ …Genre… ] }` through the crate's existing
`fetch::<T>(url)` envelope path (`client.rs:492-517`) into a private
`WireGenre { id: Option<String>, title: Option<String>, sub_genres: Vec<WireGenre> }` with every
field `#[serde(default)]` and nothing `#[serde(untagged)]` — the rule `shelf.rs:60-110` and
`detail.rs` established and the reason it holds here: the vendor's `Genre` requires `weight`,
`composer_top`, `images` and `show_in_menu` (`genre.rs:9-16`), and `radio_icon: Option<Icon>`
unwraps to an `Icon` whose two `String`s are required (`icon.rs:6-7`). One genre with an icon
missing `backgroundColor` fails the whole `Vec<Genre>`, and the chip row with it.

The tree is flattened depth-first into `Vec<GenreTitle { id, title }>`: an album's `genre` is a leaf
id (`rusrap`) at least as often as a root (`rap`), and only the leaf's title is right for it. The
`title` field is used, not `titles[lang]`: `title` is what the service localises for this client,
and choosing a language ourselves would be a decision with no setting behind it. Entries missing
`id` or `title` are skipped, never defaulted to the id.

No `require_account()`: the catalogue is not addressed by a uid. The client's bearer is sent if
present, as on every request through `http()` (`client.rs:558-566`).

### 3. The catalogue is cached on the ViewModel, not on `YMApi`

The brief says "cached once per session". A cache inside `YMApi` would be no cache at all:
`LiveLikes` builds a fresh `YMApi::authenticated(&token)` per call (`likes_vm.rs:39-60`) and the
hydration task does the same (`collection_vm.rs:251`). So `LikedVm` owns
`GenreTitles { Idle, Loading, Loaded(Rc<HashMap<String, String>>), Failed }`, requests it from its
first `ensure_loaded`, and keeps `Loaded` for the life of the entity — across `clear()`, because the
catalogue is not account-bound and does not change when the account does. `Failed` is retried on
the next load; nothing else retries it, and nothing reports it: the screen without chips is a
complete screen (spec, "The catalogue fails").

The request goes through the backend trait `liked-tracks-screen` gives `LikedVm`
(`LikedBackend`, the `LikesBackend` shape at `likes_vm.rs:27-35`) as
`fn genres(&self) -> GenresFuture`, so the headless suite answers it from a fixture and can
answer it late, early, or with `Err`.

### 4. The chip set is a pure function, memoised beside `visible`

`model/genre.rs`:

```rust
pub struct GenreChip { pub id: String, pub title: String, pub count: usize }
pub const GENRE_CHIP_CAP: usize = 4;

pub fn genre_chips(
    rows: &[TrackSummary],
    titles: &HashMap<String, String>,
    selected: Option<&str>,
    cap: usize,
) -> Vec<GenreChip>
```

Count per `genre` over **all hydrated rows** in one pass, keep only ids `titles` names, sort by
count descending then by first-appearance index, truncate to `cap`; if `selected` has rows but is
not in the truncated set, it replaces the last entry. The `"Всё"` chip is the view's, not the
model's — it is a label for `None`, not a genre.

All hydrated rows, not the text-filtered subset: the chips are a stable index of the library, and
a row that reorders itself under the pointer as the user types is the row nobody can aim at.

`LikedVm` recomputes `genre_chips` in the same `set_library` that recomputes `visible`
(`collection_vm.rs:133-137` is the shape) and in `select_genre`, never in `render` — the
Collection view builds rows inside `render` every frame of every scroll, and this list is thousands
long. With the cap a count rather than a measurement, the memo is deterministic and the test can
state the exact row.

*Alternative rejected — cap by measured width.* GPUI lays out after `render` returns; a chip's
width is not known while the row is being built, so "what fits" would need a second frame and a
stateful measurement round-trip for a difference of one chip. The design draws four; four is the
cap; the row is `min_w_0().overflow_hidden()` behind `flex_none` chips so a pathological title
clips inside the row rather than pushing the Filter Row past the content card.

### 5. One filter function, two arguments, AND

`LibraryState::filtered(&self, query: &str, genre: Option<&str>)` replaces the one-argument form
(`library.rs:144-162`). Fast path unchanged: blank query **and** `None` genre hands back the
library's own handles (`library.rs:150-152`; the pointer-identity test at `library.rs:399-415` is
extended to require both). Otherwise one pass, `row_matches(row, folded) && genre.is_none_or(|g| row.genre.as_deref() == Some(g))`.

AND rather than OR because the field and the chips sit in one row over one list: a user who has
narrowed to `Русский рэп` and types `хмур` is asking a question about the rap rows, not widening
to every `хмур` in the library.

The selected genre resets to `None` in `set_library` when the new library has no hydrated row with
it — an unlike of the last such row, a different account's library — because an invisible filter on
an empty-looking list is the "your library is empty" lie `LibraryState`'s four variants exist to
prevent (`library.rs:6-11`). Reset there and not in `render`: a redraw requested during the draw
phase is discarded (`AGENTS.md`, silent failure 4), and a ViewModel field written from a view is the
layering rule broken.

### 6. `FilterChip` gains a tone; it does not gain a second geometry

The design's Liked chips are `surface-raise` under `text-primary` when active
(`Jl2FO`, Genre Chips), where Search's are `accent` under the light palette's `text_primary`
(`filter_chip.rs:94-103`; `openspec/specs/search/spec.md:251`). Same height, same radius within a
pixel, same idle state, same hover rule. So `FilterChip::raised()` sets one flag that `Appearance::resolve`
reads for the active fill and label colour, and nothing else moves: the Search row calls neither
and renders byte-for-byte as before, which the existing `filter_chip.rs` tests continue to assert
and a new one pins for the raised tone (active fill `surface_raise`, label `text_primary`, both
palettes; idle identical to the accent tone's idle).

The design's `padding [7,13], radius 15` versus the widget's `[0,14], radius 14` is a one-pixel
difference on a 28 px chip; the widget's doc comment (`filter_chip.rs:14-21`) already refuses a
parameter per pixel, and the Search spec pins the widget's numbers. One chip widget, two tones.

*Alternative rejected — a `GenreChip` widget.* Two chips that differ by one token would be the
"one widget covering both would need a parameter for every difference" argument inverted: here
there is exactly one difference.

### 7. Geometry inside the windowed list's header item

`liked-tracks-screen` sizes the windowed list's item 0 from declared heights the way
`views/collection.rs:141-153` does, and its Filter Row is `h 34` (`Jl2FO`, Filter Row). The chip
row is 28 tall and `items_center` inside that 34, so it adds **no** height to the header item and
the sibling's `header_height` is unchanged. The chips are placed after the field with gap
`theme::SPACE_M` (14; the design's `space-m`) and among themselves with `theme::SPACE_XS` (7; the
design's `space-xs`). Chip element ids are the genre ids (`ElementId` from `SharedString`) prefixed
`genre-`, with `genre-all` for `"Всё"` — stable across frames, unique across the row, and never a
title, which two ids could share.

### 8. Selecting a chip resets the scroll, like typing does

The Collection view resets the windowed list's offset in the field's `Change` subscription
(`views/collection.rs:180-190`) because the list about to render is a different list. A chip click
is the same event and takes the same path: the view calls `vm.select_genre(..)` and then
`reset_scroll()`. A hydration batch does not reset it, for the reason already recorded there.

### GPUI constraints that shaped this

- **No measurement before layout** → the cap is a count (Decision 4).
- **A redraw requested during draw is discarded** → the genre reset lives in `set_library`, not
  `render` (Decision 5).
- **Interactive elements need a stable `.id(..)`** → ids are genre ids, not titles (Decision 7).
- **No z-index, no sticky** → the row scrolls away with the header item, as the field does; nothing
  is pinned.
- **`svg()` alpha-mask tinting** → not exercised; the chips draw no glyph.

## Risks / Trade-offs

- [The album's genre is coarse — a compilation's `pop` tags a rap track] → It is the service's own
  classification and the only one there is; the chip narrows, the field refines. Not corrected
  client-side.
- [`GET /genres` returns the whole catalogue, roughly a hundred entries with images and titles per
  language] → Once per process; reduced to `id → title` on arrival; the wire model reads three
  fields and ignores the rest.
- [The service could answer titles in another language] → The client sends no `Accept-Language`
  (`client.rs:586-596`); the service defaults to Russian for this client id. If that ever changes,
  the chips change with it and nothing breaks.
- [A pending change adds a `TrackSummary` literal after this lands] → A compile error naming the
  site; add `genre: None`. Recorded in the proposal's Impact.
- [Four chips hide a fifth genre the user wanted] → The field still finds every track; the cap is
  the design's, and the selected genre is pinned so nothing active can hide.
- [The catalogue arrives after the first batch] → `set_library` and the titles' arrival both
  recompute the memo, so the row appears at whichever lands second; until then the field alone is
  drawn, which is a valid state of the screen, not a flicker of a wrong one.

## Migration Plan

Additive. Apply after `liked-tracks-screen`. Rollback is removing the chip row and the two
arguments; the `genre` field can stay on `TrackSummary` unread.

## Open Questions

- Whether `GET /genres` answers HTTP 200 without a bearer. Assumed yes (it is not user-addressed);
  the guard is omitted either way and a 4xx surfaces as `Failed`, which draws nothing. Task 1.4
  records the live probe.
