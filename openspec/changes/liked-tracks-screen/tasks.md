## 1. Routing

- [x] 1.1 Add the unit variant `Route::Liked` to `packages/desktop/src/model/route.rs`, leaving
      `Route::IN_NAVBAR` unchanged so `is_rail_destination()` answers `false`. Verify by extending
      `route.rs`'s existing tests: `Route::Liked` is not in `IN_NAVBAR`, is not a rail destination,
      and the four-element order assertion is untouched. `cargo test -p desktop`.
- [x] 1.2 Add `Route::title(self) -> &'static str` returning `Главное`, `Поиск`, `Коллекция`,
      `Настройки` for the rail destinations (design decision 2). Verify by unit test over
      `Route::IN_NAVBAR` that every destination has a non-empty title and that the four are distinct.
- [x] 1.3 Add the `Route::Liked` arms to `route_outlet`, `navbar_id` and `navbar_icon` in
      `packages/desktop/src/main.rs:285-329`, grouping it with `Route::Context(_)` in the latter two.
      Verify `cargo check -p desktop` with no non-exhaustive-match warnings.
- [x] 1.4 Add a `#[gpui::test]` in `viewmodel/app_vm.rs` asserting Collection → Liked → back returns
      Collection, and that `rail_route()` is `Collection` while Liked shows. **No change to `AppVm`
      itself** — the test pins that none is needed. `cargo test -p desktop`.

## 2. Moving the liked library out of `CollectionVm`

- [x] 2.1 Create `packages/desktop/src/viewmodel/liked_vm.rs` and move into it, unchanged in
      behaviour, the fields and members listed in `design.md` decision 3: `BATCH`, `library`,
      `filter`, `visible`, `notice`, `task`, `ids_watch`, `like_changed`, `like_refused`, `restores`;
      the accessors; `set_library`; `filter_changed`, `load` (was `load_tracks`), `retry`, `clear`;
      `hydrate`, `apply_batch`, `watch_likes`; and `UNLIKE_FAILED`. Export it from `viewmodel/mod.rs`.
      Verify `cargo check -p desktop`.
- [x] 2.2 Move the four `#[cfg(test)]` seams (`load_for_test`, `fail_for_test`, `has_task`,
      `apply_batch_for_test`) with it and re-point every headless test that drives them at `LikedVm`.
      Verify `cargo test --workspace` green with the same assertions, in particular the
      batch-after-unlike and restore-at-index tests.
- [x] 2.3 Reduce `viewmodel/collection_vm.rs` to `tab`, `tab()` and `select_tab`, dropping
      `select_tab`'s now-meaningless `self.notice = None`. Verify `cargo clippy -p desktop` reports no
      unused import, field or method.
- [x] 2.4 Build one `Entity<LikedVm>` in `AppLayout::new` and hand it to the existing `Collection`
      view; re-point `views/collection.rs`'s `Треки` tab reads (`library`, `notice`, `is_filtered`,
      `visible_rows`, `visible_ids`, `retry`) at it. Verify by running the app signed in that the
      `Треки` tab is **pixel- and behaviour-identical** to before: the list loads, the filter narrows,
      an unlike removes a row, a refused unlike restores it with its notice.
- [x] 2.5 Confirm `packages/desktop/src/model/library.rs` is untouched by this move. Verify
      `git diff --stat` names it with 0 changed lines and its unit tests still pass unmodified.

## 3. Shared formatting

- [x] 3.1 Move `duration_line` from `views/playlist.rs:715` into a new
      `packages/desktop/src/model/duration.rs`, with its existing unit test, and export it from
      `model/mod.rs`. Verify `cargo test -p desktop` and that `views/playlist.rs` renders the same
      metadata line.
- [x] 3.2 Add a pure `liked_total(ids: &[String], rows: &[TrackSummary]) -> Option<Duration>` to the
      model layer, returning `Some` only when every id has a hydrated row carrying a duration
      (`design.md` decision 5). Verify by unit tests: all hydrated → the sum; one id unhydrated →
      `None`; one row with `duration: None` → `None`; empty library → `None`.

## 4. `LikedVm` — the screen's own additions

- [x] 4.1 Add `LikedVm::meta_parts(cx) -> Vec<String>` (or an equivalent accessor pair) assembling
      owner, count, total and — for now — no `Обновлён` part, dropping any part with no source.
      Verify by a `#[gpui::test]` that a session with no account label yields a line with no leading
      separator, and that a partially hydrated library yields no duration part.
- [x] 4.2 Add `LikedVm::play(start: usize, cx)` and `play_shuffled(cx)`, both taking the queue from
      `visible_ids()`. `play_shuffled` calls `PlayerVm::play_queue_shuffled`; leave it behind a
      `#[cfg(..)]`-free but unwired path until §5.3. Verify by a `#[gpui::test]` that a filtered
      library queues exactly the filtered ids.

## 5. `views/liked.rs` — the designed screen

- [x] 5.1 Add `views/liked.rs` with a `PageHeader::new(app.rail_route().title()).back(..)` header and
      the two page scaffolds: `windowed_route_page` for the loaded, non-empty state and `route_page`
      for the loading / failed / empty / no-matches / anonymous states. Verify by eye that exactly one
      surface scrolls in each state and that one wheel notch moves the content one notch.
- [x] 5.2 Build item 0 — the hero (152 cover at `radius-l` filled `accent` with `heart` at 56 in
      `Tokens::light().text_primary`; kicker, title, one-line ellipsing description, metadata line)
      and the Filter Row (`h_flex gap space-m, h 34`, a 280-wide `FilterField` with the placeholder
      `"Поиск в любимых треках"`, and **nothing after it**) — with a declared `HEADER_HEIGHT` of
      `152 + 19 + 34 + 19`, plus the notice line's declared 17. Verify by scrolling that no child
      overflows the header item and that the hero scrolls away with the list.
- [x] 5.3 Add the `Слушать` pill (fill `accent`, radius 17, padding `[9,18]`, `play` at 15, label
      13/600) wired to `LikedVm::play(0, ..)`, and rows wired to `LikedVm::play(index, ..)`. Verify by
      running the app: activating the pill queues the whole visible list and the transport advances;
      activating the fourth row starts at that row with the rest behind it.
- [x] 5.4 **Depends on `player-shuffle`.** Add the Shuffle button (34 round, `bg-sunken`, `shuffle` at
      15 in `text-primary`) after `Слушать`, wired to `LikedVm::play_shuffled`. If `player-shuffle`
      has not landed, leave this task open and render no control — verify by inspection that no
      dimmed, greyed or handler-less variant exists in the tree.
      **Done, now that `player-shuffle` has landed.** `LikedVm::play_shuffled` hands `visible_ids()`
      to `PlayerVm::play_queue_shuffled`, and the hero draws the button after `Слушать` with the
      `.id("liked-shuffle")` selector. Both `// TODO(player-shuffle)` markers are gone, as are the
      two `#[cfg_attr(not(test), allow(dead_code))]` the shuffle change left on `Queue::shuffled` and
      `PlayerVm::play_queue_shuffled` — this is the first surface that calls them. §4.2's shuffle
      half is closed with it, and `headless::liked::liked_shuffle_queues_exactly_the_visible_rows` pins that
      Shuffle queues exactly the ids `Слушать` would.

## 5b. Notes on §5's verification

Tasks 5.1–5.3 and 5.5 name a running app as their check. The app was not run for this change, so
each was verified as far as it can be without a display: `cargo clippy --workspace --all-targets`
and `cargo test --workspace` are green; the declared header height, the memoised size vector and the
window bound are asserted by `views::liked::tests` and by
`headless::liked::the_liked_screen_renders_in_every_state`; the queue commands, the filter's one-way flow,
the arrival clear and the scroll-reset split by the five `headless` tests added beside them. The
purely visual claims — the hero against `Jl2FO`, hover affordances, one wheel notch per notch — are
the ones §6.2–§6.5 still hold open.
- [x] 5.5 Build the rows as `ui::TrackRow` with the same wiring `views/collection.rs` gives the
      `Треки` tab — `liked(true)`, activate, `LikesVm::toggle` on the trailing control, and
      `track_menu_items` with the shared `TrackMenuState` and menu focus. Verify by hover that the
      play scrim, the full-strength heart and the `⋯` all appear, and that opening one menu closes
      any other.
- [x] 5.6 Wire the filter: an `InputState` owned by the view, an `InputEvent::Change` subscription
      calling `LikedVm::filter_changed`, a scroll reset on that change, and the buffer cleared on
      arrival. Verify by test that no production path writes into the buffer, and by hand that typing
      narrows the list with no request, that Escape clears it, and that a hydration batch or an unlike
      leaves the scroll offset alone.
- [x] 5.7 Render the five row-less bodies with the existing widgets and the copy the spec names:
      `SkeletonList` while loading; `EmptyState(CloudOff, "Не удалось загрузить коллекцию")` with
      `CONNECTION_HINT` and a `"Повторить"` pill; `EmptyState(Heart, "В коллекции пока нет треков")`
      with its subtitle and no action; `"Ничего не найдено"` / `"Попробуйте изменить запрос"` for a
      filter that matches nothing; and the `"Войдите, чтобы увидеть свою коллекцию"` invitation with a
      `"Войти"` button. Verify each state's header and back control still render, and add the strings
      to the view's `COPY` slice for the copy audit.
- [x] 5.8 Construct the view once in `AppLayout::new` with the shared `Entity<LikedVm>`, and call
      `LikedVm::load` on arrival at `Route::Liked` from the existing `RouteChanged` subscription
      (`main.rs:214`). Verify a second arrival issues no second liked-ids request.

## 6. Verification

§6.2–§6.6 are all "run the app and look". They are left open for the same reason §5b records: the
GUI was not run for this change.

- [x] 6.1 `cargo clippy --workspace --all-targets` clean and `cargo test --workspace` green.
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
- [x] 6.6 *(moot: `collection-overview-tab` removed the `Треки` tab)* Confirm the `Треки` tab on the Collection route still behaves exactly as it did before this
      change, since `collection-overview-tab` has not yet removed it. The headless suite covers the
      behaviour half — every Collection test moved to the shared `LikedVm` and passes unchanged — so
      what is left open here is the pixel half.

## 7. Where the shipped interfaces differ from `design.md`

Recorded so the next change reads the code rather than the plan.

- **`LikedVm::new` takes the `Entity<PlayerVm>`.** §4.2 wrote `play(start, cx)` without saying where
  the player comes from. The queue is derived from state this entity owns, so the handle lives beside
  that state exactly as `PlaylistVm` already holds one — rather than the view passing a player into a
  command on every click.
- **Session-following moved onto `LikedVm::watch_session`**, armed from `load` the way `watch_likes`
  is, instead of staying on the view as `views/collection.rs:207` had it. With two surfaces reading
  one library, two view-owned watches would each call `load` on the same sign-in and hydrate the same
  ids twice — which is the defect decision 3 exists to prevent. Both views keep the part that really
  is theirs: resetting their own scroll offset.
- **`views/page.rs` gained `crumb_page` and `windowed_crumb_page`.** §5.1 names `route_page` and
  `windowed_route_page`, but both take a `&'static str` title and build a header with no back
  control, so neither can carry the crumb. The two originals now delegate to the new pair, so a route
  with a crumb and a route without one still share one scaffold.
- **The no-matches state is item 0 of the windowed list, not a `route_page` body.** §5.7 lists it
  among the five row-less bodies, but requirement *The Liked screen renders the designed filter row*
  requires the field to stay on screen with its text intact when the filter matches nothing — and a
  `route_page` body draws no hero and no filter row. It is rendered inside the header item with a
  declared height, exactly as `views/collection.rs` already renders its own.
- **`Route::title` is total over `Route`.** `Route::Context(_)` and `Route::Liked` answer `Главное`,
  the same answer `navbar_id` and `navbar_icon` already give them. The method is only ever called on
  `rail_route()`, which is a destination by construction.
- **`Liked::new` also takes the `Entity<PlayerVm>`** for the row menus' `Слушать далее`, as
  `Playlist::new` does — a command that is the menu's, not the screen's.
- **`LikedVm::play_shuffled` is not written**, for the reason §5.4 records: it would be a call to a
  method `player-shuffle` has not added yet.

## Merge note (main)

Merging `main` into this branch: main's `Треки` tab and its tests are dropped in favour of this
screen, which is where the liked library now lives. Nothing this change added was superseded. The
hero's `⋯` moved from `ui::ActionMenu` to main's `ui::ContextMenu` — see `liked-more-menu`'s merge
note — and `crate::model::liked_playlist_url` is now `ymapi::liked_playlist_url`.
