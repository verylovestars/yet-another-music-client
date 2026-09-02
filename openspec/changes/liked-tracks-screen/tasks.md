## 1. Routing

- [ ] 1.1 Add the unit variant `Route::Liked` to `packages/desktop/src/model/route.rs`, leaving
      `Route::IN_NAVBAR` unchanged so `is_rail_destination()` answers `false`. Verify by extending
      `route.rs`'s existing tests: `Route::Liked` is not in `IN_NAVBAR`, is not a rail destination,
      and the four-element order assertion is untouched. `cargo test -p desktop`.
- [ ] 1.2 Add `Route::title(self) -> &'static str` returning `Главное`, `Поиск`, `Коллекция`,
      `Настройки` for the rail destinations (design decision 2). Verify by unit test over
      `Route::IN_NAVBAR` that every destination has a non-empty title and that the four are distinct.
- [ ] 1.3 Add the `Route::Liked` arms to `route_outlet`, `navbar_id` and `navbar_icon` in
      `packages/desktop/src/main.rs:285-329`, grouping it with `Route::Context(_)` in the latter two.
      Verify `cargo check -p desktop` with no non-exhaustive-match warnings.
- [ ] 1.4 Add a `#[gpui::test]` in `viewmodel/app_vm.rs` asserting Collection → Liked → back returns
      Collection, and that `rail_route()` is `Collection` while Liked shows. **No change to `AppVm`
      itself** — the test pins that none is needed. `cargo test -p desktop`.

## 2. Moving the liked library out of `CollectionVm`

- [ ] 2.1 Create `packages/desktop/src/viewmodel/liked_vm.rs` and move into it, unchanged in
      behaviour, the fields and members listed in `design.md` decision 3: `BATCH`, `library`,
      `filter`, `visible`, `notice`, `task`, `ids_watch`, `like_changed`, `like_refused`, `restores`;
      the accessors; `set_library`; `filter_changed`, `load` (was `load_tracks`), `retry`, `clear`;
      `hydrate`, `apply_batch`, `watch_likes`; and `UNLIKE_FAILED`. Export it from `viewmodel/mod.rs`.
      Verify `cargo check -p desktop`.
- [ ] 2.2 Move the four `#[cfg(test)]` seams (`load_for_test`, `fail_for_test`, `has_task`,
      `apply_batch_for_test`) with it and re-point every headless test that drives them at `LikedVm`.
      Verify `cargo test --workspace` green with the same assertions, in particular the
      batch-after-unlike and restore-at-index tests.
- [ ] 2.3 Reduce `viewmodel/collection_vm.rs` to `tab`, `tab()` and `select_tab`, dropping
      `select_tab`'s now-meaningless `self.notice = None`. Verify `cargo clippy -p desktop` reports no
      unused import, field or method.
- [ ] 2.4 Build one `Entity<LikedVm>` in `AppLayout::new` and hand it to the existing `Collection`
      view; re-point `views/collection.rs`'s `Треки` tab reads (`library`, `notice`, `is_filtered`,
      `visible_rows`, `visible_ids`, `retry`) at it. Verify by running the app signed in that the
      `Треки` tab is **pixel- and behaviour-identical** to before: the list loads, the filter narrows,
      an unlike removes a row, a refused unlike restores it with its notice.
- [ ] 2.5 Confirm `packages/desktop/src/model/library.rs` is untouched by this move. Verify
      `git diff --stat` names it with 0 changed lines and its unit tests still pass unmodified.

## 3. Shared formatting

- [ ] 3.1 Move `duration_line` from `views/playlist.rs:715` into a new
      `packages/desktop/src/model/duration.rs`, with its existing unit test, and export it from
      `model/mod.rs`. Verify `cargo test -p desktop` and that `views/playlist.rs` renders the same
      metadata line.
- [ ] 3.2 Add a pure `liked_total(ids: &[String], rows: &[TrackSummary]) -> Option<Duration>` to the
      model layer, returning `Some` only when every id has a hydrated row carrying a duration
      (`design.md` decision 5). Verify by unit tests: all hydrated → the sum; one id unhydrated →
      `None`; one row with `duration: None` → `None`; empty library → `None`.

## 4. `LikedVm` — the screen's own additions

- [ ] 4.1 Add `LikedVm::meta_parts(cx) -> Vec<String>` (or an equivalent accessor pair) assembling
      owner, count, total and — for now — no `Обновлён` part, dropping any part with no source.
      Verify by a `#[gpui::test]` that a session with no account label yields a line with no leading
      separator, and that a partially hydrated library yields no duration part.
- [ ] 4.2 Add `LikedVm::play(start: usize, cx)` and `play_shuffled(cx)`, both taking the queue from
      `visible_ids()`. `play_shuffled` calls `PlayerVm::play_queue_shuffled`; leave it behind a
      `#[cfg(..)]`-free but unwired path until §5.3. Verify by a `#[gpui::test]` that a filtered
      library queues exactly the filtered ids.

## 5. `views/liked.rs` — the designed screen

- [ ] 5.1 Add `views/liked.rs` with a `PageHeader::new(app.rail_route().title()).back(..)` header and
      the two page scaffolds: `windowed_route_page` for the loaded, non-empty state and `route_page`
      for the loading / failed / empty / no-matches / anonymous states. Verify by eye that exactly one
      surface scrolls in each state and that one wheel notch moves the content one notch.
- [ ] 5.2 Build item 0 — the hero (152 cover at `radius-l` filled `accent` with `heart` at 56 in
      `Tokens::light().text_primary`; kicker, title, one-line ellipsing description, metadata line)
      and the Filter Row (`h_flex gap space-m, h 34`, a 280-wide `FilterField` with the placeholder
      `"Поиск в любимых треках"`, and **nothing after it**) — with a declared `HEADER_HEIGHT` of
      `152 + 19 + 34 + 19`, plus the notice line's declared 17. Verify by scrolling that no child
      overflows the header item and that the hero scrolls away with the list.
- [ ] 5.3 Add the `Слушать` pill (fill `accent`, radius 17, padding `[9,18]`, `play` at 15, label
      13/600) wired to `LikedVm::play(0, ..)`, and rows wired to `LikedVm::play(index, ..)`. Verify by
      running the app: activating the pill queues the whole visible list and the transport advances;
      activating the fourth row starts at that row with the rest behind it.
- [ ] 5.4 **Depends on `player-shuffle`.** Add the Shuffle button (34 round, `bg-sunken`, `shuffle` at
      15 in `text-primary`) after `Слушать`, wired to `LikedVm::play_shuffled`. If `player-shuffle`
      has not landed, leave this task open and render no control — verify by inspection that no
      dimmed, greyed or handler-less variant exists in the tree.
- [ ] 5.5 Build the rows as `ui::TrackRow` with the same wiring `views/collection.rs` gives the
      `Треки` tab — `liked(true)`, activate, `LikesVm::toggle` on the trailing control, and
      `track_menu_items` with the shared `TrackMenuState` and menu focus. Verify by hover that the
      play scrim, the full-strength heart and the `⋯` all appear, and that opening one menu closes
      any other.
- [ ] 5.6 Wire the filter: an `InputState` owned by the view, an `InputEvent::Change` subscription
      calling `LikedVm::filter_changed`, a scroll reset on that change, and the buffer cleared on
      arrival. Verify by test that no production path writes into the buffer, and by hand that typing
      narrows the list with no request, that Escape clears it, and that a hydration batch or an unlike
      leaves the scroll offset alone.
- [ ] 5.7 Render the five row-less bodies with the existing widgets and the copy the spec names:
      `SkeletonList` while loading; `EmptyState(CloudOff, "Не удалось загрузить коллекцию")` with
      `CONNECTION_HINT` and a `"Повторить"` pill; `EmptyState(Heart, "В коллекции пока нет треков")`
      with its subtitle and no action; `"Ничего не найдено"` / `"Попробуйте изменить запрос"` for a
      filter that matches nothing; and the `"Войдите, чтобы увидеть свою коллекцию"` invitation with a
      `"Войти"` button. Verify each state's header and back control still render, and add the strings
      to the view's `COPY` slice for the copy audit.
- [ ] 5.8 Construct the view once in `AppLayout::new` with the shared `Entity<LikedVm>`, and call
      `LikedVm::load` on arrival at `Route::Liked` from the existing `RouteChanged` subscription
      (`main.rs:214`). Verify a second arrival issues no second liked-ids request.

## 6. Verification

- [ ] 6.1 `cargo clippy --workspace --all-targets` clean and `cargo test --workspace` green.
- [ ] 6.2 Run the app signed in, reach `Route::Liked`, and confirm against `Screen - Liked` (`Jl2FO`):
      crumb `Коллекция` with a working back control, the `accent` hero with its kicker, title,
      description and metadata line, the 280-wide filter field with nothing beside it, and the rows.
- [ ] 6.3 Confirm the metadata line omits what it cannot know: no `Обновлён` part at all, and no
      duration part until the last hydration batch lands.
- [ ] 6.4 Scroll a large library and confirm the row count built per frame stays small and constant
      while the hero scrolls away; then unlike a row mid-list and confirm the offset does not move.
- [ ] 6.5 Force a failure (airplane mode), confirm the failure body, the retry, and that back still
      works; then sign out with the screen open and confirm the invitation replaces the list with no
      row from the previous account left behind.
- [ ] 6.6 Confirm the `Треки` tab on the Collection route still behaves exactly as it did before this
      change, since `collection-overview-tab` has not yet removed it.
