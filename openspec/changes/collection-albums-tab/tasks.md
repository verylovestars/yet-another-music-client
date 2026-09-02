## 1. The card: height and single-line mode in `packages/ui`

- [x] 1.1 Add `ShelfCard::single_line()` to `packages/ui/src/shelf_card.rs` — a builder flag that puts
      `truncate()` on the title and the subtitle, the same way `track_row.rs:595-603` does. Default
      stays off, so Home's cards are unchanged. `cargo check -p ui`.
- [x] 1.2 Add `ShelfCard::height(width: Pixels, has_subtitle: bool) -> Pixels`, computed from
      `theme::SPACE_S`, `theme::TEXT_BODY_STRONG.line_height_px()`, the 2 px inter-line gap and
      `theme::TEXT_SMALL.line_height_px()` — no literal total.
- [x] 1.3 Unit-test `height` against that geometry (both `has_subtitle` values), and test that
      `single_line()` is off by default. `cargo test -p ui`.
- [x] 1.4 Add `SkeletonCards` to `packages/ui/src/skeleton.rs`: N square cover blocks at a given width
      and gap, each over a title bar and a subtitle bar, wrapped in the existing `pulse`. Replace the
      "deliberately not built" comment at `skeleton.rs:180-188` with the reason it now exists.
      `cargo test -p ui`.
- [x] 1.5 Confirm `AppIcon::Album` and `AppIcon::CloudOff` resolve (`packages/ui/src/icon.rs:95,103`);
      add no icon if both are present.

## 2. The grid arithmetic in the model layer

- [x] 2.1 Add `packages/desktop/src/model/grid.rs` with `columns(available, card, gap) -> usize`
      (never below 1) and `rows(count, columns) -> usize`, plus a row-slicing helper. Framework free:
      no `App`, `Window` or `Context`. Register the module in `model/mod.rs`.
- [x] 2.2 Unit-test it: six columns for the designed body width at card 128 / gap 21; at least one
      column at any width including zero; ids partitioned in order with none dropped or duplicated;
      the last row short rather than padded. `cargo test -p desktop`.
- [x] 2.3 State the shell's fixed horizontal chrome as one `SHELL_CHROME_WIDTH` constant in
      `packages/desktop/src/main.rs`, beside the elements that contribute to it, with a test asserting
      it equals the sum of those padding and rail values.

## 3. `CollectionTab::Albums` stops being provisional

- [x] 3.1 In `packages/desktop/src/model/collection.rs`, make `Albums` report `is_implemented` and
      `requires_account`, and return `None` from `provisional_subtitle`; delete
      `"Альбомы появятся позже"`.
- [x] 3.2 Update the three tests at `model/collection.rs:84-110` so they assert the new answers for
      `Albums` and the unchanged ones for `Playlists` and `Artists`. `cargo test -p desktop`.

## 4. Wiring the library ViewModel into the tab

- [x] 4.1 In `viewmodel/collection_vm.rs`, have `select_tab` (:142) ask `LibraryVm::ensure_loaded`
      when the newly selected tab reads the library. No load from `render`.
- [x] 4.2 Headless test with the `LibraryBackend` fake: selecting `Альбомы` triggers exactly one
      snapshot load, and re-selecting it after it loaded triggers none. `cargo test -p desktop`.

## 5. The Albums body in `views/collection.rs`

- [x] 5.1 Add the loaded body: read `LibraryVm`'s album ids and `HydrationState<AlbumSummary>`, derive
      the column count from `window.viewport_size().width - SHELL_CHROME_WIDTH` through `model::grid`, and
      build a `v_virtual_list` whose items are the toolbar header then one row of cards each — reusing
      `ItemSizes::get` (`windowed.rs:62`) with the row height from `ShelfCard::height`.
- [x] 5.2 Build each card as `ShelfCard::new(...).width(px(128.)).single_line().subtitle(artists)`,
      with the cover through `ymapi::cover_url` at the smallest named size covering 256 device px, and
      a stable id keyed on the album id, not the title.
- [x] 5.3 Join the summary's artists with `", "` through a pure helper in the model layer, returning
      `None` when there is no artist so no empty second line is drawn. Unit-test it.
- [x] 5.4 Wire `.on_activate` to `AppVm::navigate(Route::Context(ContextRef::Album { id }))`, taking
      the id from the snapshot so an unhydrated card still opens. No player call anywhere in this body.
- [x] 5.5 Carry `BODY_PADDING_X` / `BODY_PADDING_BOTTOM` on the list itself, as the `Треки` body does
      at `views/collection.rs:433-435`, so the scrollbar sits at the card's edge.
- [x] 5.6 Add the four non-grid bodies in the non-windowed branch: `SkeletonCards` for loading;
      `EmptyState` with `cloud-off`, `"Не удалось загрузить альбомы"`, `copy::CONNECTION_HINT` and
      `"Повторить"` → `LibraryVm::retry` for failure; `EmptyState` with `album`,
      `"В коллекции пока нет альбомов"` and `"Отмечайте альбомы сердечком, чтобы они появились здесь"`,
      no action, for empty; the route's existing sign-in invitation for anonymous.
- [x] 5.7 *(moot as written — see Deviations. `Треки`, its `has_rows` branch, its filter field and its
      actions cluster all left with `collection-overview-tab`; there is no condition left to extend.
      The equivalent — a tab choosing the windowed form for itself — is the dispatch §5.1 adds.)*
      Extend the `has_rows` branch condition (`views/collection.rs:679-684`) so it names `Треки`
      *or* `Альбомы` with its own source of rows, rather than hardcoding `Tracks`; the filter field and
      the actions cluster stay on `Треки` alone.
- [x] 5.8 Reset the grid's scroll handle from the existing `reset_scroll` (`views/collection.rs:648`)
      and from nowhere else. `cargo clippy --workspace`.

## 6. Tests and verification

- [x] 6.1 Headless view test: a loaded snapshot of N ids renders `rows(N, columns)` row items in the
      window, and the count of built row items does not grow when N is multiplied. Follow the
      `built_rows` pattern at `views/collection.rs:396-400`.
- [x] 6.2 Headless view test: activating a card calls `AppVm::navigate` with
      `Route::Context(ContextRef::Album { id })` and leaves `PlayerVm`'s queue, current track and
      transport untouched.
- [x] 6.3 Headless view tests for the four states, including that `"Раздел ещё не готов"` renders for
      `Альбомы` in no session state, and that an anonymous session issues no request.
- [x] 6.4 Memo test: two frames with the same row count and row height share one size vector by
      `Rc::ptr_eq`; a changed column count builds a new one.
- [x] 6.5 `cargo test --workspace` and `cargo clippy --workspace` clean.
- [ ] 6.6 *(not done — needs the GUI, which this agent was instructed not to launch. The arithmetic
      it would confirm is pinned headlessly: `the_designed_and_minimum_windows_leave_a_usable_body`
      and `the_designed_body_width_holds_six_cards` give six columns at 1100 and four at 760, and
      `a_row_never_overflows_the_width_it_was_given` is the no-clipping claim. The rail is asserted by
      `activating_an_album_card_opens_the_album_and_plays_nothing`. What is genuinely unverified is
      the *appearance*: the scrollbar's extent and the reflow on a live window drag.)*
      Manual run (`cargo run -p desktop`), signed in: `Альбомы` shows six columns at 1100 × 720,
      re-flows without clipping at the 760 px minimum width, scrolls to the last row with a scrollbar
      matching the whole grid, and a card opens its album screen with the rail still on `Коллекция`.
- [ ] 6.7 *(not done — needs the GUI. Covered headlessly by
      `the_albums_tab_has_four_states_and_no_placeholder`, which asserts the invitation renders, that
      no snapshot request is issued while anonymous, and that signing in fills the tab in place with
      no navigation.)*
      Manual run, signed out: the sign-in invitation, no request in the log, and signing in fills
      the tab in place.

## 7. Deviations

Recorded so the two sibling tab changes read the code rather than the plan.

- **`TypeScale::line_height_px()` does not exist; the shipped name is `leading()`.** §1.2 names the
  first. `theme.rs:83` defines `leading()` and `TypeScaleExt::type_scale` hands its exact `Pixels`
  to `.line_height(..)`, so no rounding is involved and `ShelfCard::height` is built from it
  directly.

- **`model/grid.rs` takes `f32`, not `Pixels`, and its row helper *slices* rather than partitioning.**
  The model layer may not import `gpui`, so `Pixels` cannot cross into it; the view converts with
  `f32::from` at the one call site. And the shared helper the three tabs agree on is
  `rows(count, columns) -> usize` plus `row(items, index, columns) -> &[T]`, which is what
  `tasks.md` §2.1 asks for — *not* a `rows(&[T], columns) -> Vec<Vec<T>>`. Materialising every row
  would allocate the whole collection on every frame, which is the cost windowing exists to avoid.
  Exported as `grid_columns` / `grid_rows` / `grid_row`.

- **`SHELL_CHROME_WIDTH` is a literal sum with a test behind it, not `const` arithmetic.** `Pixels`
  has no `const` `Add` and its inner `f32` is private, so the constant cannot be written as the sum
  of `SPACE_XS`, `SPACE_S`, `NAVBAR_WIDTH`, `BODY_PADDING_X` and the card's border.
  `the_shell_chrome_is_the_sum_of_what_draws_it` recomputes it from exactly those constants, which
  is the check §2.3 asks for. It is `143`, leaving 957 at 1100 (six columns) and 617 at 760 (four).

- **`CollectionTab::reads_library()` is new, and derived rather than listed.** §4.1 says "when the
  selected tab reads the library" without naming the predicate. It is
  `is_implemented() && requires_account()`, so the two unbuilt tabs become readers by becoming
  implemented and neither sibling change has to touch `select_tab`.

- **The tab body is `views/collection_albums.rs`, and `views/collection.rs` gains four things, not
  one.** The dispatch is one branch in `render`, as required. Beside it: an `albums: AlbumsGrid`
  field (a windowed list's scroll handle and size memo have to survive a frame), one line in
  `reset_scroll`, a `retry_library` command the body invokes because a sibling module cannot reach
  the view's private fields, and three `#[cfg(test)]` accessors. Each sibling tab is expected to
  add its own field and accessors beside these.

- **The `Треки` tab is gone, so §5.1's "toolbar header" item and §5.7's `has_rows` branch have no
  referent.** `collection-overview-tab` removed the tab, its toolbar, its filter field and its
  actions cluster. The list therefore has *no* leading item: `ItemSizes::get(&[], rows, height, &[])`,
  which is the shape §5.1 describes minus a header that no longer exists. Nothing in the spec's
  requirements asks for one — the actions cluster is stated absent on `Альбомы`.

- **The row gap is folded into the row's declared height, not drawn by the list.** `v_virtual_list`
  positions each item at the running sum of the heights it was given and lays no gap between them,
  so a gap the list drew would be a gap the scroll extent did not know about. Each row item is
  declared at `ShelfCard::height(128, true) + SPACE_L` and draws that gap as its own bottom padding.

- **`PillButton` now carries a `debug_selector` equal to its own id.** `debug_bounds` matches a
  `debug_selector` and never an element id, and every pill in the app lives inside an `EmptyState`,
  which cannot wrap it — so the tab's `"Повторить"` was unclickable from a headless test. One line
  in `packages/ui/src/pill_button.rs`, derived from the id it already has (`ElementId: Display`),
  rather than a test-only builder on a shipped widget. Every existing pill gains a selector; none
  changes appearance.

- **The four state bodies carry `debug_selector`s on their containers**
  (`collection-albums-anonymous` / `-failed` / `-empty` / `-loading`), because `EmptyState` and
  `SkeletonCards` are `RenderOnce` widgets with no id a test can find bounds by, and *which of the
  four is on screen* is the thing the state tests ask. Each card is wrapped in a `flex_none` box
  carrying `album-card-<id>` for the same reason; a `flex_none` box around a `flex_none` card
  resolves to the card's own size and changes no layout.

- **Five existing headless tests were repointed off `Альбомы`.**
  `tab_selection_is_observable_and_notifies` and
  `the_actions_cluster_is_absent_without_playable_rows` used it as a convenient unimplemented tab
  and now use `Артисты`; `unimplemented_tabs_issue_no_request`,
  `unimplemented_tabs_are_not_presented_as_empty` and
  `unimplemented_tabs_do_not_depend_on_the_session` now iterate the two tabs that are still
  provisional. None of them lost a behaviour: what they asserted about `Альбомы` is now
  `the_albums_tab_is_no_longer_provisional`'s.

- **The "work does not grow with N" test reloads one window rather than opening two.** §6.1 asks for
  the count not to grow when N is multiplied. A second window would need a second
  `TestAppContext`, which a test has only one of, so `the_albums_grid_windows_its_rows` reloads the
  same view at 24, 240 and 2400 albums. 240 and 2400 build the identical number of rows, which is
  the claim; 24 is short enough to fit the window whole, so it is asserted only against its own
  row count.

- **`cargo test -p desktop --lib` does not exist.** `desktop` is a binary crate with no library
  target, so the per-package commands in §1–§5 are `cargo test -p desktop` with a filter.

- **The disk filled twice during this change.** The volume holding the repo reached 0 bytes free
  mid-build; the regenerable `target/debug/incremental` caches of the root checkout and of this
  worktree were deleted to finish. `~/dev/dioxus-app/target` still holds ~22 GB and
  three sibling worktrees hold ~19 GB more.

- **Merge note (`collection-artists-tab` reconciliation).** Both tabs landed the same shared
  helpers independently. This change's `model/grid.rs` shape won: `f32` parameters, so `model/`
  keeps its no-`gpui` rule, and a `row` helper that slices the caller's list instead of
  materialising `Vec<Vec<T>>`, so windowing stays windowed. `Артисты` was ported onto it and
  converts `Pixels` → `f32` at the view boundary. The other change's `SHELL_CHROME_WIDTH` won —
  99, the shell's own four tokens, pinned by `1100 − 99 == 1001`, the design's Content Card — and
  the content card's border and the body's inset that this change had folded into that constant now
  live in `body_content_width`, which both grids call so neither can derive a different width for
  the same window. The five headless tests repointed off `Альбомы` were repointed again: only
  `Плейлисты` is provisional now.

## Merge note (main)

Merging `main` (`2026-08-30-open-albums-and-playlists`, `2026-09-01-card-controls-and-menus`) into
this branch found a second `Альбомы` tab. **This change's windowed grid survives; main's
`LibraryEntries`-backed grid in `views/collection.rs` is dropped**, together with
`CollectionTab::is_implemented`, `draws_cards`, `provisional_subtitle`, `empty_title` and
`empty_detail` — this file owns its own copy — and main's five load-state tests for it, whose subject
is now `LibraryVm`'s snapshot and is pinned there.

**The cards are main's, though.** `ui::ShelfCard` keeps main's hover cluster — the play control, the
heart and the «⋯» — and every card in this grid is wired to it through the new
`views/entity_card.rs`, so activating a card still opens the album while the cluster plays it,
unlikes it or opens `views::entity_menu`'s popup. `ShelfCard::single_line` and `ShelfCard::height`,
which this change added and the windowed row heights depend on, were re-applied on top of main's
restructured `render`.

The grid grew one leading item: `CollectionVm`'s notice line, which is what a failed play, a refused
unlike or a copied link says. Main's review fixes are carried on the surviving implementation — the
card is keyed by identity rather than title, and the wiring is cloned before the builder closure
rather than read back off the view inside `render`, which is what its
`the_albums_tab_renders_its_grid_and_opens_a_cards_menu` test exists to catch.
