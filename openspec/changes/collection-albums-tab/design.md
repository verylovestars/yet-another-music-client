## Context

`Альбомы` is one of the three tabs Collection shipped as placeholders. Its body is
`"Раздел ещё не готов"` over `"Альбомы появятся позже"`, chosen because `yandex-music` 0.7.0 exposes
no liked-albums endpoint and the only route to one — `collection/sync` for the ids, then a fan-out —
had no wrapper (`packages/desktop/src/model/collection.rs:35-44`, rendered at
`packages/desktop/src/views/collection.rs:777-790`).

`collection-sync-library` removes that reason. It publishes `liked_album_ids` from the snapshot and
hydrates them into `AlbumSummary { context: ContextRef::Album { id }, title, artists, cover_uri }`
through `LibraryVm`, whose state is `LibrarySnapshotState` plus a `HydrationState<AlbumSummary>`. The
destination already exists as well: `Route::Context(ContextRef::Album { id })`
(`packages/desktop/src/model/route.rs:29`) opens the album screen, and Home's recent rail already
wires exactly this activation in five lines (`packages/desktop/src/views/home.rs:518-527`).

So this change writes no networking and no new route. What it has to decide is a *grid* — the first
one in the app. Every list the app windows today is a stack of full-width rows of one fixed height
(`packages/desktop/src/windowed.rs`), and a grid is not that.

Constraints that shape the rest of this document:

- **GPUI has no z-index, no `position: sticky`, no backdrop filter and no CSS grid.** A grid is rows
  of `h_flex`, and the columns exist only because the code put a known number of cards in each row.
- **`v_virtual_list` is told each item's height and lays the item out at it**
  (`packages/desktop/src/windowed.rs:26-47`). An item whose real height differs corrupts the scroll
  extent silently, so a row's height must be text-independent — the `render-performance` requirement
  "A row entering a windowed list has a declared, text-independent height".
- **There is no measured-layout callback to read the body's width from.** GPUI resolves width during
  layout, after the frame's element tree has been built; the item count is an input to building it.
- **`ShelfCard` is the widget, and Home is its other caller.** Its cover square is `self.width`, its
  text column is stated absolutely for a reason recorded at `packages/ui/src/shelf_card.rs:198-246`
  (a `w_full()` there collapses to one glyph once a cover loads), and nothing here may disturb that.

## Goals / Non-Goals

**Goals:**

- The `Альбомы` tab renders the account's liked albums as `ShelfCard`s, in snapshot order, and
  opening one navigates to its album screen.
- The grid is windowed by row, at a column count that follows the window width, with a per-row height
  that no album title can change.
- Loading, failure, emptiness and anonymity are four distinct renderings built from the shared
  `ui::Skeleton` / `ui::EmptyState` vocabulary, never from the provisional placeholder.
- Home's shelves are byte-for-byte unchanged by the additions this makes to `ShelfCard`.

**Non-Goals:**

- Any request. Every byte this tab draws comes from `LibraryVm`; `packages/ymapi` is untouched.
- Playing an album, or a `"Слушать всё"` for the tab. The album screen owns playing an album.
- Liking or unliking an album — no wrapped endpoint exists, and `playlist-screen` already records
  that a control is drawn exactly when the app can perform it.
- The tabs' move into `PageHeader`, and the removal of `Треки`. Both are `collection-overview-tab`'s.
- A responsive card *width*. The card is 128 wide at every window size; only the column count moves.

## Decisions

### 1. The windowed item is a row of cards, not a card

`v_virtual_list` windows a one-dimensional sequence of items. The alternative — windowing individual
cards and letting a wrapping flex container arrange them — cannot work here: the list derives its item
count and its scroll extent from the size vector it is given, and a wrapping container's item→line
assignment is decided during layout, which is after that vector has been read. Making the row the item
puts the two-dimensional part of the problem in code we control and leaves the list doing what it does
well.

The cost is that the column count must be known *before* the list is built, which Decision 2 answers.
The benefit is that everything else falls out: `ItemSizes::get(&[header], rows, row_height, &[])` is
reused unchanged (`packages/desktop/src/windowed.rs:62-91`), the header item is the same toolbar item
the `Треки` body already puts at index 0, and the memo keys on the row count and the row height, both
of which are plain values.

### 2. The column count is derived from the viewport and the shell's declared chrome

The width available to the body is the window width minus everything between it and the body: the
shell's own padding, the nav rail, the gap beside it, the content card's inset and the scroll area's
`BODY_PADDING_X` (`packages/ui/src/page.rs:32`). Those are constants in `main.rs` and `page.rs`, but
today they are constants *scattered*, so the grid would have to re-derive a number by reading five
files. This change states them once, as one `SHELL_CHROME_WIDTH` in `main.rs`, and the grid subtracts it
from `window.viewport_size().width`.

Alternatives rejected:

- *Measure the body and re-render.* GPUI offers the measured bounds only after layout; using them
  would mean rendering one frame at the wrong column count and notifying from a layout callback,
  which is mutation during render and forbidden by `app-state`.
- *A fixed six columns.* The window is resizable down to 760 × 520 (`main.rs:72`); six 128-wide cards
  need 873 px of body, so the sixth would be clipped at the right edge in any narrow window.

The arithmetic itself — `columns(available, card, gap) = max(1, (available + gap) / (card + gap))`
and `rows(count, columns)` — goes in `packages/desktop/src/model/grid.rs` as pure functions with unit
tests and no `App`, `Window` or `Context`. At the designed 1100 × 720 they yield six columns, matching
what `Screen - Collection` draws.

### 3. `ShelfCard` gains a declared height and a single-line mode; Home is untouched

A windowed row must declare its height, so `ShelfCard` must be able to state it. The height is a pure
function of the width the caller passed: the cover square (`width`), `SPACE_S`, the title's line
height at `TEXT_BODY_STRONG`, the 2 px gap between the lines and the subtitle's line height at
`TEXT_SMALL` — every one of them already a constant in `packages/ui/src/theme.rs`, and
`TypeScale::line_height_px` (`theme.rs:83`) already the way to turn a scale into pixels. So
`ShelfCard::height(width, has_subtitle) -> Pixels` is arithmetic over values the widget already owns,
and a test asserts it against that geometry rather than against a magic number.

That height is only true if the text cannot wrap, which today it can. Rather than change the widget
for everybody, `single_line()` is opt-in: it sets `truncate()` on both text lines, exactly as
`ui::TrackRow` does for the same reason (`packages/ui/src/track_row.rs:595-603`, and the note at
`track_row.rs:72`). Home does not call it and is unchanged; the grid calls it and gets a height it can
declare. Making it the default would be the tidier API and the wrong change: it would alter Home's
rendering in a change whose spec says nothing about Home.

A card with no artists line has a different height from one with it, which would break the row. The
grid therefore always passes `has_subtitle = true` for its row height and lets a card without artists
leave the second line blank — the row's height is the tallest card's, and every card in the tab is
declared at that height.

### 4. The four non-grid states are the shared vocabulary, not new widgets

Failure, emptiness and anonymity are `ui::EmptyState` (`packages/ui/src/empty_state.rs:39-65`) with
the `cloud-off`, `album` and existing sign-in renderings; the connection hint is
`copy::CONNECTION_HINT` (`packages/desktop/src/copy.rs:14`), already shared. Loading is the shelf
skeleton that `packages/ui/src/skeleton.rs:180-188` deliberately did *not* build, with the reason
written into the source: Home's spec forbids a skeleton-only shelf, so the component would have had no
caller. This tab is the caller that was missing, so `SkeletonCards` is added there — square blocks
over a title bar and a subtitle bar, wrapped in the existing `pulse` — and that comment is replaced
rather than left contradicting the code.

None of the four is windowed. Each is a fixed amount of content, so each stays in the route's ordinary
scrolling column, which is the same split the `Треки` body already makes at
`packages/desktop/src/views/collection.rs:440-445`.

### 5. Activation is navigation and nothing else

`.on_activate` sets `Route::Context(ContextRef::Album { id })` through `AppVm::navigate`, copying
Home's rail (`packages/desktop/src/views/home.rs:518-527`) including its comment's reasoning: the card
stands for an album, and the screen it opens is where playing one is decided. The id comes from the
snapshot rather than from the summary, so a card whose metadata has not landed is still activatable —
the id is the whole of the route.

`Route::Context` is not a rail destination (`model/route.rs:40-47`), so `AppVm` records Collection as
the origin and the rail keeps lighting `Коллекция`. Nothing in this change touches that.

### 6. `select_tab` ensures the library; the tab does not load on render

`CollectionVm::select_tab` (`viewmodel/collection_vm.rs:142`) gains one call: when the selected tab
reads the library, ask `LibraryVm::ensure_loaded`. `ensure_loaded` is idempotent by
`collection-sync-library`'s contract, so re-selecting the tab issues nothing. The alternative —
loading from the view's `render` — is mutation during render, which `app-state` forbids outright.

## Risks / Trade-offs

- **The column count is derived, not measured, so a wrong `SHELL_CHROME_WIDTH` clips a card.** → The
  constant lives beside the elements it describes in `main.rs`, is asserted by a test against the
  padding values those elements actually use, and the grid clamps to at least one column so a bad
  value degrades to a narrow grid rather than to a panic. A visual check at 1100 × 720 and at the
  760 px minimum is a task.
- **A declared row height that drifts from the card's real height corrupts the scroll extent
  silently.** → The height is a function on the widget, not a constant in the view, and the test
  ties it to the theme values it is built from, so a change to `SPACE_S` or to a type scale fails the
  build rather than the scrollbar.
- **`single_line()` is a second rendering mode for a shared widget.** → It is opt-in, it is one
  `truncate()` per line, and the two callers are named in the widget's own tests. The alternative,
  a separate `AlbumCard`, would duplicate the cover-crop reasoning recorded at
  `shelf_card.rs:133-196` — the expensive part of the widget.
- **This change and `collection-artists-tab` both need a card grid.** → They agree on the model-layer
  helper (`model/grid.rs`) and differ only in card width and card widget; whichever lands second
  reuses the helper rather than adding a second one. Neither depends on the other.
- **`collection-overview-tab` may land before or after this.** → It changes the tab *set* and moves
  the tabs into `PageHeader`; this change touches neither. `Альбомы` exists in both tab sets, so this
  applies against either.
- **A very large collection makes the first frame's `AlbumSummary` fan-out long.** → The hydration and
  its batching belong to `collection-sync-library`; this tab renders whatever has arrived and keeps
  the cells in place for what has not.

## Open Questions

- Does the account's liked-album count ever reach a size where one row of skeleton is misleading about
  how much is coming? The design draws no count for the tab and the spec adds none; if it becomes a
  question, it is a `collection-overview-tab`-style header concern rather than a change to the grid.
