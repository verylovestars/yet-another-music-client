## Why

The `.pen` gained `Board - Loaders & Empty States` (`v22SB`), transcribed as
`design/ym-app-design.md` §12: three loading forms — a track-list skeleton, a
loading-more footer with a spinner, a shelf skeleton — and one empty-state form with three
specimens (no results, nothing liked, load failed).

The app already has the *state machines* the board draws for. `LibraryState`
(`packages/desktop/src/model/library.rs:13`) has four variants specifically so that
"failed" and "empty" cannot be the same value; `SearchState` (`model/search.rs:14`) has
six; `MoreState`, `DetailState`, `ShelfState` and `RecentState` all separate loading from
failure from emptiness. What it does not have is a *rendering* for them. Every one of those
states currently draws a line of grey text:

- `views/search.rs:373-378` — `SearchState::Pending` is the string `"Ищем…"`, and nothing else.
- `views/search.rs:644-651` — `MoreState::Loading` is the string `"Загружаем ещё"` in a 55 px footer.
- `views/collection.rs:705-711` — `LibraryState::Loading` is the string `"Загружаем треки"`.
- `views/collection.rs:739` and `search.rs:388-390` — empty is `two_lines`/`notice`, two stacked strings.
- `views/home.rs:357-360, 473-476` — a loading shelf is a status line above the placeholder cards.
- `views/playlist.rs:207-212` — a loading playlist is a notice line under the hero.

So three distinct outcomes — *nothing is here yet*, *nothing is here at all*, *we could not
find out* — are rendered in the same visual register, distinguished only by which sentence
is printed. That is exactly the confusion the state enums were shaped to prevent, reintroduced
one layer up in the view.

Each of those renderings is also written out longhand at its call site, so there are already
two near-identical local helpers (`search.rs:1086 notice`, `collection.rs:756 two_lines`)
that differ in the detail line's colour for no stated reason.

## What Changes

**Five reusable components are added to `packages/ui`**, which is where every widget more
than one route draws already lives:

- **`Skeleton`** — one bar or box in `cover-placeholder`, pulsing. The primitive the other two
  skeletons are built from, and the only place the animation is written.
- **`SkeletonList`** — *n* rows in `TrackRow`'s own metrics (`ROW_HEIGHT` 54, padding-x 10,
  gap 14, 40 px cover at `radius-s`, a bar in the reserved `DURATION_SLOT`), with §12.1's
  four-width cycle so the block reads as text rather than as stripes.
- **`Spinner`** and **`LoadingLine`** — §12.2's rotating `accent` arc, and the arc beside a
  12/normal label, which is the footer and the shelf hint both.
- **`EmptyState`** — §12.4's centred halo/title/detail/actions column, with zero, one or two
  **`PillButton`** actions.

**`PillButton` is a second button geometry, not a replacement.** `BorderedButton`'s doc
comment currently claims to be "the only secondary-button geometry the design gives"
(`bordered_button.rs:17-19`); §12.4 gives a second one, and the comment is corrected rather
than the shape being forced.

**One type row is added to the scale**: `TEXT_STATE_TITLE`, 14/600 — the empty-state title,
which §1's scale does not carry and which all three specimens draw. Per the design-system
requirement that a value the design does not name is a gap to be raised rather than a local
constant, this is a token because the design *does* now name it.

**Three icons are added**: `search-x`, `cloud-off` and `loader-arc`, hand-authored in
`tools/icons/extract.py` in the existing gravity-ui style (16×16, one filled evenodd path),
because GPUI tints an alpha mask and a stroked outline paints nothing.

**Four surfaces adopt them**, replacing the text lines listed above — Search (pending, empty,
failed, loading-more footer), Collection (loading, empty, failed), Playlist (loading, empty,
failed), Home (the shelf and recent in-flight hints, which gain the spinner and keep their
words). The Russian copy already beside each surface is kept verbatim; only the form changes.
Where a state previously offered a retry through a `BorderedButton`, the retry becomes the
empty state's primary action and keeps its handler. One string moves rather than being
written twice: the failure detail `"Проверьте подключение и попробуйте ещё раз"` is now
`copy::CONNECTION_HINT`, since Search, Collection and Playlist all draw it.

**§12.3's shelf skeleton is deliberately not built.** Home is the app's only card shelf, and
`home-feed`'s own requirement forbids exactly that rendering — "Home SHALL NOT render an
empty, blank or skeleton-only screen while it waits for data"
(`openspec/specs/home-feed/spec.md:8`) — because Home has six designed cards to draw while it
waits, and drawing them beats drawing their outline. Home's in-flight *hint* still adopts
§12.3's spinner. The skeleton shelf itself would have no caller, and a component with no
caller rots; the form stays recorded in §12.3 and in a comment where it would be built.

**What does not change**: no state enum gains, loses or merges a variant; no fetch, retry or
debounce behaviour moves; the windowed lists keep their declared item heights, and the
loading-more footer keeps `FOOTER_HEIGHT` because the list is told its size in advance.

## Impact

- `packages/ui` — new `skeleton.rs`, `spinner.rs`, `empty_state.rs`, `pill_button.rs`; `theme.rs`
  gains one type row; `icon.rs` gains three variants; three new files under `assets/icons`.
- `packages/desktop` — `views/search.rs`, `views/collection.rs`, `views/playlist.rs`,
  `views/home.rs` swap their status-line bodies for the components.
- `tools/icons/extract.py` — three `INLINE_ICONS` entries.
- `design/ym-app-design.md` — §12 (already written) and the §10 inventory count.
- No `packages/ymapi` change, no model change, no viewmodel change.
