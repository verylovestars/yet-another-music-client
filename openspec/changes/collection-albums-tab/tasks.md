## 1. The card: height and single-line mode in `packages/ui`

- [ ] 1.1 Add `ShelfCard::single_line()` to `packages/ui/src/shelf_card.rs` — a builder flag that puts
      `truncate()` on the title and the subtitle, the same way `track_row.rs:595-603` does. Default
      stays off, so Home's cards are unchanged. `cargo check -p ui`.
- [ ] 1.2 Add `ShelfCard::height(width: Pixels, has_subtitle: bool) -> Pixels`, computed from
      `theme::SPACE_S`, `theme::TEXT_BODY_STRONG.line_height_px()`, the 2 px inter-line gap and
      `theme::TEXT_SMALL.line_height_px()` — no literal total.
- [ ] 1.3 Unit-test `height` against that geometry (both `has_subtitle` values), and test that
      `single_line()` is off by default. `cargo test -p ui`.
- [ ] 1.4 Add `SkeletonCards` to `packages/ui/src/skeleton.rs`: N square cover blocks at a given width
      and gap, each over a title bar and a subtitle bar, wrapped in the existing `pulse`. Replace the
      "deliberately not built" comment at `skeleton.rs:180-188` with the reason it now exists.
      `cargo test -p ui`.
- [ ] 1.5 Confirm `AppIcon::Album` and `AppIcon::CloudOff` resolve (`packages/ui/src/icon.rs:95,103`);
      add no icon if both are present.

## 2. The grid arithmetic in the model layer

- [ ] 2.1 Add `packages/desktop/src/model/grid.rs` with `columns(available, card, gap) -> usize`
      (never below 1) and `rows(count, columns) -> usize`, plus a row-slicing helper. Framework free:
      no `App`, `Window` or `Context`. Register the module in `model/mod.rs`.
- [ ] 2.2 Unit-test it: six columns for the designed body width at card 128 / gap 21; at least one
      column at any width including zero; ids partitioned in order with none dropped or duplicated;
      the last row short rather than padded. `cargo test -p desktop`.
- [ ] 2.3 State the shell's fixed horizontal chrome as one `SHELL_CHROME_WIDTH` constant in
      `packages/desktop/src/main.rs`, beside the elements that contribute to it, with a test asserting
      it equals the sum of those padding and rail values.

## 3. `CollectionTab::Albums` stops being provisional

- [ ] 3.1 In `packages/desktop/src/model/collection.rs`, make `Albums` report `is_implemented` and
      `requires_account`, and return `None` from `provisional_subtitle`; delete
      `"Альбомы появятся позже"`.
- [ ] 3.2 Update the three tests at `model/collection.rs:84-110` so they assert the new answers for
      `Albums` and the unchanged ones for `Playlists` and `Artists`. `cargo test -p desktop`.

## 4. Wiring the library ViewModel into the tab

- [ ] 4.1 In `viewmodel/collection_vm.rs`, have `select_tab` (:142) ask `LibraryVm::ensure_loaded`
      when the newly selected tab reads the library. No load from `render`.
- [ ] 4.2 Headless test with the `LibraryBackend` fake: selecting `Альбомы` triggers exactly one
      snapshot load, and re-selecting it after it loaded triggers none. `cargo test -p desktop`.

## 5. The Albums body in `views/collection.rs`

- [ ] 5.1 Add the loaded body: read `LibraryVm`'s album ids and `HydrationState<AlbumSummary>`, derive
      the column count from `window.viewport_size().width - SHELL_CHROME_WIDTH` through `model::grid`, and
      build a `v_virtual_list` whose items are the toolbar header then one row of cards each — reusing
      `ItemSizes::get` (`windowed.rs:62`) with the row height from `ShelfCard::height`.
- [ ] 5.2 Build each card as `ShelfCard::new(...).width(px(128.)).single_line().subtitle(artists)`,
      with the cover through `ymapi::cover_url` at the smallest named size covering 256 device px, and
      a stable id keyed on the album id, not the title.
- [ ] 5.3 Join the summary's artists with `", "` through a pure helper in the model layer, returning
      `None` when there is no artist so no empty second line is drawn. Unit-test it.
- [ ] 5.4 Wire `.on_activate` to `AppVm::navigate(Route::Context(ContextRef::Album { id }))`, taking
      the id from the snapshot so an unhydrated card still opens. No player call anywhere in this body.
- [ ] 5.5 Carry `BODY_PADDING_X` / `BODY_PADDING_BOTTOM` on the list itself, as the `Треки` body does
      at `views/collection.rs:433-435`, so the scrollbar sits at the card's edge.
- [ ] 5.6 Add the four non-grid bodies in the non-windowed branch: `SkeletonCards` for loading;
      `EmptyState` with `cloud-off`, `"Не удалось загрузить альбомы"`, `copy::CONNECTION_HINT` and
      `"Повторить"` → `LibraryVm::retry` for failure; `EmptyState` with `album`,
      `"В коллекции пока нет альбомов"` and `"Отмечайте альбомы сердечком, чтобы они появились здесь"`,
      no action, for empty; the route's existing sign-in invitation for anonymous.
- [ ] 5.7 Extend the `has_rows` branch condition (`views/collection.rs:679-684`) so it names `Треки`
      *or* `Альбомы` with its own source of rows, rather than hardcoding `Tracks`; the filter field and
      the actions cluster stay on `Треки` alone.
- [ ] 5.8 Reset the grid's scroll handle from the existing `reset_scroll` (`views/collection.rs:648`)
      and from nowhere else. `cargo clippy --workspace`.

## 6. Tests and verification

- [ ] 6.1 Headless view test: a loaded snapshot of N ids renders `rows(N, columns)` row items in the
      window, and the count of built row items does not grow when N is multiplied. Follow the
      `built_rows` pattern at `views/collection.rs:396-400`.
- [ ] 6.2 Headless view test: activating a card calls `AppVm::navigate` with
      `Route::Context(ContextRef::Album { id })` and leaves `PlayerVm`'s queue, current track and
      transport untouched.
- [ ] 6.3 Headless view tests for the four states, including that `"Раздел ещё не готов"` renders for
      `Альбомы` in no session state, and that an anonymous session issues no request.
- [ ] 6.4 Memo test: two frames with the same row count and row height share one size vector by
      `Rc::ptr_eq`; a changed column count builds a new one.
- [ ] 6.5 `cargo test --workspace` and `cargo clippy --workspace` clean.
- [ ] 6.6 Manual run (`cargo run -p desktop`), signed in: `Альбомы` shows six columns at 1100 × 720,
      re-flows without clipping at the 760 px minimum width, scrolls to the last row with a scrollbar
      matching the whole grid, and a card opens its album screen with the rail still on `Коллекция`.
- [ ] 6.7 Manual run, signed out: the sign-in invitation, no request in the log, and signing in fills
      the tab in place.
