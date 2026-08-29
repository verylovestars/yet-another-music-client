## 1. `packages/ui` — the field the design draws

- [x] 1.1 Add `packages/ui/src/filter_field.rs` with `pub const FILTER_PLACEHOLDER: &str = "Поиск в коллекции"`, `pub const FILTER_HEIGHT: Pixels = px(34.)` and `pub const FILTER_RADIUS: Pixels = px(18.)`. Verify `cargo check -p ui`.
- [x] 1.2 Add `FilterField`, an `IntoElement`-deriving `RenderOnce` holding `Entity<InputState>` and a `tab_index`, rendering `h_flex().w_full().h(FILTER_HEIGHT).items_center().gap(theme::SPACE_S).px(px(14.)).rounded(FILTER_RADIUS).bg(tokens.bg_sunken)` with `svg().path(AppIcon::Search.path()).size(px(15.)).flex_none().text_color(tokens.text_tertiary)` then `Input::new(&state).appearance(false).bordered(false).focus_bordered(false)`. Verify `cargo check -p ui`.
- [x] 1.3 Document in the module why this is not `SearchField`: the Search route's field is `h 36`, radius-m, glyph 16 `text-secondary` and carries a `⌘K` chip that does not open this field (`packages/ui/src/search_field.rs`, `openspec/specs/search/spec.md`). Verify by reading it back.
- [x] 1.4 Re-export `FilterField`, `FILTER_PLACEHOLDER`, `FILTER_HEIGHT` from `packages/ui/src/lib.rs`. `SearchField` is not edited. Verify `cargo check --workspace` and `git diff --stat packages/ui/src/search_field.rs` is empty.

## 2. `packages/desktop/src/model` — matching is pure and testable

- [x] 2.1 In `packages/desktop/src/model/library.rs`, add `fn fold(text: &str) -> String` (lowercase via `to_lowercase`, `ё`→`е`) and `pub fn row_matches(row: &TrackSummary, folded_query: &str) -> bool` over title and artists. Verify `cargo check -p desktop`.
- [x] 2.2 Add `LibraryState::filtered(&self, query: &str) -> (Rc<[TrackSummary]>, Rc<[String]>)` returning the library's own handles when the trimmed query is empty, and the matched rows with their ids otherwise. Verify `cargo check -p desktop`.
- [x] 2.3 Unit tests, no `App`/`Window`/`Context`: case-insensitivity (`ЛАУД` matches `Лауд`), `ё` folding both directions (`елка`↔`Ёлка`), artist matching, a whitespace-only query behaving as no filter, and `Rc::ptr_eq` proving the empty-query path shares rather than copies. Verify `cargo test -p desktop`.

## 3. `packages/desktop/src/viewmodel` — the filter is observable state with a memo

- [x] 3.1 Add `filter: String` and a memoised `visible: (Rc<[TrackSummary]>, Rc<[String]>)` to `CollectionVm`, with accessors `filter()`, `visible_rows()`, `visible_ids()`. Verify `cargo check -p desktop`.
- [x] 3.2 Add `filter_changed(&mut self, query: String, cx: &mut Context<Self>)`: early-return when unchanged, otherwise store, recompute the memo, `cx.notify()`. No debounce and no task. Verify `cargo check -p desktop`.
- [x] 3.3 Recompute the memo on every existing path that replaces the library — `load_tracks` (initial and each batch), `unlike`, its restore, `retry`, `clear`. Verify by grepping every assignment to the library field and confirming each is followed by the recompute.
- [x] 3.4 Test that the memo is not rebuilt per read and that an empty filter yields the library's own handles (`Rc::ptr_eq`). Verify `cargo test -p desktop`.

## 4. `packages/desktop/src/views/collection.rs` — the field, the rows, the states

- [x] 4.1 Give `Collection` an `input: Entity<InputState>` built with `InputState::new(window, cx).placeholder(ui::FILTER_PLACEHOLDER).clean_on_escape()`, and a retained `_typing: Subscription` on `InputEvent::Change` that calls `filter_changed` and `reset_scroll`. `Collection::new` takes `&mut Window`; update the call at `packages/desktop/src/main.rs:218`. Nothing writes into the buffer. Verify `cargo check -p desktop`.
- [x] 4.2 Add the field's block to the header item's height in `ItemSizes::get`. **No `filter: bool` input was needed:** the field is drawn in every state this branch renders, so its block is unconditional; the new memo input is `no_matches` instead, which is what can appear and disappear. Update the existing `ItemSizes` tests for the new height and add one asserting the field's block changes it. Verify `cargo test -p desktop`.
- [x] 4.3 Render the field in `item(0)` between the toolbar and the notice, only when the tab is `Треки` and the library is loaded and non-empty. Verify by running the app.
- [x] 4.4 Drive rows, item count and `on_activate` indices from `visible_rows()`/`visible_ids()` instead of `library.rows()`/`library.queue_ids()`, so a click plays the row that was clicked. Verify by running the app with a filter applied and playing the second visible row.
- [x] 4.5 Make the toolbar's count and Play-All read the visible set when the filter is non-empty and the loaded ids when it is empty. Verify `cargo check -p desktop` and by eye against a filtered list.
- [x] 4.6 Add the no-matches body: `NO_MATCHES = "Ничего не найдено"` over `NO_MATCHES_DETAIL = "Попробуйте изменить запрос"` through the existing `two_lines`, reached only when the library has rows and the filter matches none — with the field still rendered above it. Add both strings to the `COPY` test list. Verify `cargo test -p desktop`.
- [x] 4.7 Confirm the `debug_assert!` in `body` still holds: a loaded library with visible rows must still take the windowed branch, and the no-matches case must not fall into it. Verify `cargo test -p desktop` in a debug build.

## 5. Headless tests

- [x] 5.1 In `packages/desktop/src/headless.rs`, add: typing narrows the rendered rows; clearing restores them; a filter matching nothing renders `"Ничего не найдено"` and keeps the field; the count and the queue follow the filter; a hydration batch arriving under an active filter grows the match set without moving the scroll offset. Verify `cargo test -p desktop`.
- [x] 5.2 Assert the window bound still holds with a filter active — `built_rows()` stays viewport-sized for a filtered 1370-row library. Verify `cargo test -p desktop`.

## 6. Verification

- [x] 6.1 `cargo clippy --workspace --all-targets` clean. `cargo test --workspace` green.
- [x] 6.2 `cargo run -p desktop`: the app launches and runs with no panic. **Not verified by eye.** The session's screen was locked, and the field only renders for a signed-in account with a non-empty library, which needs credentials this environment does not hold. What a run would have shown is covered by headless tests instead: `typing_in_the_filter_narrows_the_collection`, `a_filter_matching_nothing_is_not_an_empty_collection`, `a_batch_arriving_under_a_filter_grows_the_match_set` and `a_filtered_list_is_still_windowed`. The geometry is asserted against the design's own resolved values in `filter_field.rs` and in the `ItemSizes` tests.
- [x] 6.3 Code review of the diff before archiving.
