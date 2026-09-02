## 1. `packages/ymapi` — the artist cover slot

- [x] 1.1 Add `CoverSize::Artist` to `packages/ymapi/src/cover.rs:38-60` resolving to `"200x200"`,
      with a doc comment naming its slot — the 88 px circle, 176 device px at 2× — and recording
      that it shares a wire size, and therefore a cache key, with `CoverSize::Bar` on purpose
      (`design.md` Decision 7). Verify by extending the existing `(size, str)` table test at
      `cover.rs:212-214` and `cover.rs:346`, and `cargo test -p ymapi`.

## 2. `packages/ui` — the card, the scale and the skeleton

- [ ] 2.1 Add `theme::TEXT_SMALL_MEDIUM = TypeScale::new(12., FontWeight::MEDIUM, 1.35)` beside
      `TEXT_SMALL_STRONG`/`TEXT_SMALL` (`theme.rs:107-109`). Verify `cargo test -p ui` and that the
      ramp test covering the scales still passes.
- [x] 2.2 Add `packages/ui/src/artist_card.rs`: `ArtistCard` as a `RenderOnce` taking an
      `ElementId`, a name and `cover(Option<impl Into<SharedString>>)` — and **no** `on_activate`,
      no cursor and no hover (`design.md` Decision 5). Draw a `v_flex` 142 wide, `items_center`,
      `gap SPACE_S`: an 88 × 88 box at radius 44 filled `cover_placeholder` with `overflow_hidden()`
      and, when a URL is present, `img(url).size_full().rounded(px(44.)).object_fit(ObjectFit::Cover)`;
      then the name column at an **absolute** `.w(142.)` — not `w_full()` — with `.truncate()`,
      `TEXT_SMALL_MEDIUM`, `text_primary`, centred. Both traps are recorded at `shelf_card.rs:127-240`
      and in Decision 6. Export from `lib.rs`. Verify `cargo test -p ui` and `cargo clippy -p ui`.
      **If `collection-overview-tab` has already added this file, reuse it unchanged** and only
      confirm it matches this shape.
- [x] 2.3 Publish the card's metrics from `artist_card.rs` — `ARTIST_CARD_WIDTH = 142`,
      `ARTIST_CARD_COVER = 88`, `ARTIST_CARD_HEIGHT = 115` — and add a test pinning the height to
      `cover + SPACE_S + 17`, where 17 is the next whole pixel over `TEXT_SMALL_MEDIUM`'s 12 × 1.35.
      A windowed list is told its item heights in advance, so this constant and the rendered card
      must not be able to disagree. Verify `cargo test -p ui`.
- [x] 2.4 Add `SkeletonArtistRow { id, columns }` to `packages/ui/src/skeleton.rs`: one `h_flex` at
      `gap SPACE_L` of `columns` cells, each a `v_flex gap SPACE_S` holding
      `Skeleton::block(88, 88, px(44.))` over `Skeleton::bar(..., BAR_TITLE)`, the whole row under a
      single `pulse` so the blocks cannot fall out of phase. Replace the "deliberately not built"
      comment at `skeleton.rs:180-192` with the note that this grid is §12.3's first legitimate
      caller. Export from `lib.rs`. Verify `cargo test -p ui`.

## 3. `packages/desktop` — the grid's geometry

- [x] 3.1 Add `SHELL_CHROME_WIDTH` to `packages/desktop/src/main.rs` beside the shell layout that
      produces it (`main.rs:368-382`), with a test recomputing it as
      `SPACE_XS + NAVBAR_WIDTH + SPACE_S + SPACE_S` and asserting `1100 - SHELL_CHROME_WIDTH == 1001`,
      the design's Content Card width. Verify `cargo test -p desktop`.
- [x] 3.2 Add `packages/desktop/src/model/grid.rs`, framework-free: `columns(available, card, gap) ->
      usize` as `((available + SPACE_L) / (ARTIST_CARD_WIDTH + SPACE_L)).floor().max(1)`, and a
      `rows(ids, columns)` partition preserving order. Verify by unit tests with no `App`/`Window`/
      `Context`: 959 → 6 (the designed window), the 760 minimum window's body width → 3, a width
      under one card → 1, and a partition of 13 ids into 6 columns giving rows of 6/6/1 with every
      id present exactly once and none duplicated. Export from `model/mod.rs`.
- [x] 3.3 Make `CollectionTab::Artists` non-provisional in `model/collection.rs`: `is_implemented`
      and `requires_account` true for it, `provisional_subtitle` `None`. Update the three tests at
      `model/collection.rs:86-110` that assert only `Tracks` is implemented and that every unimplemented
      tab names itself. Verify `cargo test -p desktop`.

## 4. `packages/desktop` — the tab body

- [x] 4.1 Give `Collection` a `LibraryVm` handle (constructed in `main.rs` where the view is built)
      and a third `VirtualListScrollHandle` for the grid; add the new handle to `reset_scroll`
      (`views/collection.rs:324-335`) so it stays the only place any offset is written. Verify
      `cargo check -p desktop`.
- [x] 4.2 Call `LibraryVm::ensure_loaded` when `Артисты` becomes the selected tab, and on arrival at
      the route while it is selected. Verify by a headless test over the `LibraryBackend` that
      selecting the tab twice issues one snapshot request, not two.
- [x] 4.3 Add `packages/desktop/src/views/artists_grid.rs` holding the four non-grid states, each a
      fixed amount of content and none of them windowed: the anonymous invitation
      (`"Войдите, чтобы увидеть свою коллекцию"` + `"Войти"` → `SessionVm::sign_in`), the
      `SkeletonArtistRow` at the grid's own column count, the `AppIcon::CloudOff` `EmptyState`
      (`"Не удалось загрузить исполнителей"`, `CONNECTION_HINT`, `PillButton::primary` labelled
      `RETRY` → `LibraryVm::retry` + `reset_scroll`), and the `AppIcon::Artist` `EmptyState`
      (`"В коллекции пока нет исполнителей"` / `"Отмечайте исполнителей сердечком, чтобы они
      появились здесь"`, no action). Verify each state renders in the headless harness and that no
      snapshot or artist request is issued while anonymous.
- [x] 4.4 Add the loaded grid in the same module: `v_virtual_list` inside `windowed_route_page`, the
      sizes from `ItemSizes::get(&[ARTIST_CARD_HEIGHT], rows - 1, ARTIST_CARD_HEIGHT + SPACE_L, &[])`,
      each item an `h_flex gap SPACE_L items_start` of `ArtistCard`s applying `SPACE_L` as top
      padding for every row after the first, with `.px(BODY_PADDING_X).pb(BODY_PADDING_BOTTOM)` and
      `.track_scroll(..)` on the list. Cells are built from the snapshot's ids so a card whose
      summary has not landed keeps its place with the placeholder circle and an empty name. Verify
      one scrolling surface — one wheel notch moves the grid once.
- [x] 4.5 Change `Collection::render`'s `_window` to `window` (`collection.rs:339`), derive the body
      width as `window.viewport_size().width - SHELL_CHROME_WIDTH - 2 * BODY_PADDING_X`, and route
      the `Артисты` tab to the windowed grid or to one of the four states from `body`
      (`collection.rs:779`). Leave `render`'s `has_rows` guard hardcoding `CollectionTab::Tracks`
      (`collection.rs:353-362`) exactly as it is — a second implemented tab must not inherit the
      track list's toolbar or filter field. Verify `cargo clippy -p desktop` with no unused-variable
      or non-exhaustive-match warnings.
- [x] 4.6 Add a headless test that the built-row count stays bounded as the artist count grows, in
      the shape `collection.rs:396-399`'s `#[cfg(test)] built_rows` counter already uses: a
      collection several times larger builds the same number of rows in a frame.
- [x] 4.7 Add the new Russian copy to the view's `#[cfg(test)] COPY` list (`collection.rs:895-910`) so
      the existing copy-inventory test covers it. Verify `cargo test -p desktop`.

## 5. Verification

- [x] 5.1 `cargo clippy --workspace --all-targets` clean and `cargo test --workspace` green.
- [ ] 5.2 Run the app signed in with liked artists: `Артисты` shows the grid, six across at the
      1100 px window, names under round covers, and the cards do not change the cursor or respond to
      hover or click.
- [ ] 5.3 Resize from 1100 to the 760 minimum and back: the column count changes with the width, no
      card is clipped at the right edge, and no artist is dropped or duplicated across the
      re-partition.
- [ ] 5.4 Scroll a long grid from the first row to the last: every row appears, none skipped or
      duplicated, the scrollbar's extent matches the whole grid, and an artist summary or a cover
      landing mid-scroll does not move the offset.
- [ ] 5.5 Force a failure (airplane mode) and confirm the failure state, that `"Повторить"` returns
      the body to the skeleton row and the grid to the top, and that the tab row and the other tabs
      stay usable throughout.
- [ ] 5.6 Sign out with `Артисты` showing: the invitation replaces the grid on the same frame with
      no card from the previous account left on screen; sign back in and the grid fills without a
      re-navigation.
- [ ] 5.7 Confirm nothing renders `"Раздел ещё не готов"` for `Артисты` in any session state.

## 6. Deviations

Recorded so the next change reads the code rather than the plan. The merge base
is `74d6472`, which is `collection-overview-tab` merged into
`feat-updated-collection`.

- **§1.1 and §2.2 were already done by `collection-overview-tab`.** Its own
  deviations say so: `CoverSize::Artist` and `packages/ui/src/artist_card.rs`
  both landed with the Overview's shelf, in exactly the shape this change
  describes — no `on_activate`, no cursor, no hover, an 88 px circle in a 142 px
  card. Both are reused unchanged. What §1.1 still asked for and did not have is
  the table entry: `CoverSize::Artist` is now in `every_size_substitutes_its_own_dimensions`
  and in the ignored network probe beside it.

- **§2.1 is not done: `theme::TEXT_SMALL_MEDIUM` was not added.**
  `collection-overview-tab` reached the opposite conclusion first and wrote it
  into the card — `.type_scale(theme::TEXT_SMALL).font_weight(FontWeight::MEDIUM)`,
  with a comment citing its own decision 9 — so the name is already painted at
  12/500 and adding the scale now would leave one landed call site not using it.
  The requirement is about the *rendering*, and the rendering is the design's;
  the shared `theme.rs` is also a file the two sibling tab changes may touch, so
  a scale with no caller was not worth the merge. A later change that wants the
  ramp entry can add it and repoint the one call site.

- **`packages/desktop/src/model/grid.rs` imports `gpui::Pixels`, which is the
  module tree's first `gpui` import.** `model/mod.rs` says nothing there may
  import `gpui`, and the rule's purpose — constructible in an ordinary
  `cargo test` with no `App`, `Window` or `Context` — is kept: `Pixels` is a
  `Copy` newtype over `f32` with no runtime behind it, and every test in the
  file builds one directly. Taking `f32` instead would only move the conversion
  to every call site and let a caller pass a number that is not a length. The
  module doc now records the exception. The signature is
  `columns(available: Pixels, card: Pixels, gap: Pixels) -> usize` and
  `rows<T: Clone>(items: &[T], columns: usize) -> Vec<Vec<T>>`, which is the
  shape the `Альбомы` and `Плейлисты` tabs were told to expect, so a sibling
  writing the same file writes the same file.

- **The body module is `views/collection_artists.rs`, not `views/artists_grid.rs`.**
  Named for the tab so the three sibling tab bodies sort together, and registered
  in `views/mod.rs` as a private `mod` — the route is its only caller.

- **`windowed_route_page` was not re-added.** §4.4 and `collection-overview-tab`'s
  §5.1 both expect the first tab change to re-add the title-only twin it deleted,
  but Collection does not use those helpers at all: its header carries the tab
  row, so it builds `PageContainer` / `PageHeader` / `PageContent` itself, as
  `views/page.rs` already records for Search. The framing form is
  `PageContent::framed`, called directly — which is exactly what
  `windowed_route_page` would have delegated to. Re-adding it would have been a
  helper with no caller.

- **`Collection` already held a `LibraryVm`** (§4.1): the Overview's shelves read
  it. What this change adds is the grid's own `VirtualListScrollHandle`, its
  `ItemSizes` memo and the `#[cfg(test)]` built-row counter, plus the new handle
  in `reset_scroll` — still the only place any offset is written.

- **`ensure_loaded` is called for every account-bound tab, not for `Артисты`
  alone.** `Collection::select_tab` asks whenever `tab.requires_account()`. The
  command is idempotent, so this is not a second request; making it general
  means the two unbuilt tabs inherit the behaviour when they gain an
  implementation instead of each re-deriving it.

- **The retry is `Collection::retry_library`,** a named method that runs
  `LibraryVm::retry` and `reset_scroll` together. The Overview's shelf retry now
  calls it too, so the two failure states cannot drift apart on whether a reload
  returns the body to the top.

- **The sign-in invitation is a shared builder, `collection::sign_in_invitation`.**
  The spec requires the `Артисты` tab to draw *the same* invitation the route
  draws for its other account-bound content, and two copies would be two places
  for that to stop being true. `body`'s anonymous branch now calls it.

- **The skeleton threshold is one summary, not all of them.** §4.3's loading
  state is "the snapshot has loaded and the artist hydration has not finished for
  any id", which the spec's own scenario reads as *no* summary arrived. So ids
  with zero summaries draw the skeleton row, and the **first** summary to land
  turns the body into the grid — with every other cell holding its place until
  its own answer arrives, which is the scenario about a card whose summary has
  not come. `design.md`'s "cells hold their place from the moment the ids land"
  is what happens from that first summary onward.

- **Three headless assertions are on state and on commands rather than on
  painted bounds.** Neither `PillButton` nor `BorderedButton` carries a
  `debug_selector`, so `"Повторить"` and `"Войти"` have no bounds a test can
  click; adding one to either is an API change to a `ui` widget that the two
  sibling changes are also drawing. The retry is exercised through
  `Collection::retry_library` — the method the button's handler calls — and the
  anonymous body is asserted on the absence of account-bound content plus the
  copy inventory. `VisualTestContext::debug_bounds` also accumulates across
  frames, so absence is checkable only in a window that has never drawn the
  element, which is why the anonymous test opens its own.

- **§4.6's bounded-row test needs both collections to overflow the window.** The
  headless viewport is 1920 × 1080, which is eleven columns and roughly eight
  rows; the counts are 200 and 1000 artists, because a collection that *fits*
  builds every row it has and would report growth that is not a windowing
  failure.

- **§5.2–§5.7 could not be verified.** This change was implemented under an
  instruction not to launch the GUI. Everything checkable headlessly is checked
  — the four states, the retry, the session transitions, the bounded row count,
  the offset surviving hydration, the column count at 1100 and at 760 — but the
  manual passes those tasks name remain outstanding.

- **Merge note (`collection-albums-tab` reconciliation).** The two changes each added
  `model/grid.rs`, `SHELL_CHROME_WIDTH` and a card skeleton. `collection-albums-tab`'s grid shape
  won — `f32` in place of `Pixels`, which keeps `model/` free of `gpui` without a single exception,
  and a `row` slice in place of a `Vec<Vec<T>>` partition, which a windowed list must not
  materialise — and `Артисты`'s `columns`/`rows` are now thin adapters over it, converting at the
  view boundary. This change's `SHELL_CHROME_WIDTH` won: 99, recomputed from the four shell tokens
  and pinned by the design's 1001 px Content Card. The content card's border and the body's
  horizontal inset that the other change had folded into its own 143 are subtracted on top of it by
  `body_content_width`, which both tabs call, so both derive 957 at 1100 and 617 at 760.

## Merge note (main)

Merging `main` into this branch: `Артисты` was main's one deliberately unimplemented tab, so
`CollectionTab::is_implemented` and `CollectionTab::provisional_subtitle` — and the placeholder body
and the three tests that pinned them — are dropped. Nothing this change added was superseded; the
requirement they encoded ("an unimplemented tab is never presented as an empty collection") is gone
because there is no unimplemented tab left, which is what
`no_tab_is_provisional_and_selecting_any_of_them_loads_the_collection` now asserts.
