## 0. Prerequisites

- [x] 0.1 Confirm the three changes this one is written against have landed and that their
      interfaces carry the names used here: `LibraryVm` with `ensure_loaded` / `retry` / `clear` /
      `watch_session` and `artists` / `own_playlists` (`collection-sync-library`); `Route::Liked`
      and a `CollectionVm` from which `library`, `filter`, `visible`, `notice`, `restores` and the
      two like subscriptions have been **moved** to `LikedVm` (`liked-tracks-screen`);
      `PlayerVm::play_queue_shuffled(ids: Rc<[String]>, cx)` and `AppIcon::Shuffle`
      (`player-shuffle`). Verify `cargo check --workspace` is green on the merge base and that
      `grep -rn "play_queue_shuffled\|Route::Liked\|LibraryVm" packages/desktop/src` finds all
      three.

## 1. `packages/ui` — the header's second slot

- [x] 1.1 Add `beside: Option<AnyElement>` to `PageHeader` (`packages/ui/src/page.rs:96-104`) with a
      `pub fn beside(mut self, beside: impl IntoElement) -> Self` builder beside `below`
      (`:131-137`), documented as: the slot on the *title line*, filled only by Collection, and not a
      return of the old `trailing` — the header is still a column, and `beside` names a position on
      the one line inside it that is a row. Verify `cargo check -p ui`.
- [x] 1.2 Extend the title-line branch (`page.rs:170-200`) from `match self.back` to a single
      condition on `self.back.is_some() || self.beside.is_some()`: `None`-for-both keeps today's
      bare full-width `div` title, unchanged; otherwise an `h_flex().w_full().items_center()`
      holding the optional back control at gap `SPACE_S`, the title, then the optional `beside`
      child at gap `theme::SPACE_L` (21, from `Header` on `WkRkf`) — **not** `HEADER_GAP`, which is
      the column's 12. Verify `cargo check -p ui`.
- [x] 1.3 When `beside` is filled, render the title `flex_none().overflow_hidden()` instead of
      `w_full()`, with a comment recording why: on the title line width is the main axis, so
      `w_full` (`relative(1.)`) would consume the line and push the slot out. Leave the `w_full()`
      path exactly as it is for every header with an empty `beside`. Verify `cargo test -p ui` and
      that `cargo run -p desktop` renders the Home, Search and Settings headers unchanged.
- [x] 1.4 Unit-test the builder in `page.rs`'s test module: a bare `PageHeader` has both slots
      `None`; `.beside(..)` sets only `beside` and leaves `below` `None`; `.back(..).beside(..)`
      sets both and does not disturb the title. Verify `cargo test -p ui page`.

## 2. `packages/ui` — the artist card

- [x] 2.1 Add `packages/ui/src/artist_card.rs` with `ArtistCard::new(id, name)` plus
      `.cover(Option<impl Into<SharedString>>)` filtering blank addresses exactly as
      `ShelfCard::cover` does (`shelf_card.rs:74-80`), and `.width(Pixels)` defaulting to 142.
      Export it from `lib.rs` beside `ShelfCard` (`:52`). Verify `cargo check -p ui`.
- [x] 2.2 Render it: `v_flex().flex_none().w(width).gap(theme::SPACE_S).items_center()`; an
      `w(width).h(width)` cover box at `rounded_full()`, `overflow_hidden()`, filled
      `tokens.cover_placeholder`, containing — when there is an address — an
      `img(url).size_full().rounded_full().object_fit(ObjectFit::Cover)`; then the name at
      `TEXT_BODY_STRONG`'s weight on `TEXT_SMALL`'s size (12/500) in `text_primary`. Comment both
      GPUI traps at their call sites, citing `design.md` decision 8: the text column is `w(width)`
      and never `w_full()`, and the radius is repeated on the `img` because a box's `rounded()`
      clips nothing. Verify `cargo clippy -p ui --all-targets` clean.
- [x] 2.3 Give the card **no** `on_activate` builder and no `cursor_pointer`, with a comment naming
      the reason (no artist screen exists; `artist-screen` adds the method later). Unit-test:
      a fresh card has no cover; a blank or whitespace cover is filtered to `None`; the default
      width is 142; the struct has no click-handler field. Verify `cargo test -p ui artist_card`.

## 3. `packages/desktop` — the tab model

- [x] 3.1 Rewrite `packages/desktop/src/model/collection.rs`: `CollectionTab { Overview, Albums,
      Playlists, Artists }` with `#[default] Overview`, `ALL` in that order, `label()` gaining
      `"Обзор"`, `requires_account()` and `is_implemented()` both becoming
      `matches!(self, Self::Overview)`, and `provisional_subtitle()` returning `None` for `Overview`
      with the three existing strings unchanged. Amend the doc comments that name `Треки`. Verify
      `cargo check -p desktop`.
- [x] 3.2 Rewrite the file's five tests in place rather than replacing them: the labels test gains
      `"Обзор"`, the order test lists `Overview` first, the predicate test's `is_tracks` becomes
      `is_overview`, `every_unimplemented_tab_names_itself` asserts `None` for `Overview`, and
      `the_default_tab_is_the_one_with_content` keeps its name and asserts `Overview`. Verify
      `cargo test -p desktop collection` — no test in this file references `Tracks`.

## 4. `packages/desktop` — `CollectionVm` becomes a tab and a preview

- [x] 4.1 Reduce `CollectionVm` (`viewmodel/collection_vm.rs`) to `tab`, `preview_meta:
      HashMap<String, TrackSummary>`, `requested: HashSet<String>`, `task: Option<Task<()>>` and
      `likes_watch: Option<Subscription>`, deleting `library`, `filter`, `visible`, `notice`,
      `restores`, `ids_watch`, `like_changed`, `like_refused`, `set_library`, `filter_changed`,
      `is_filtered`, `visible_rows`, `visible_ids`, `hydrate`, `apply_batch`, `watch_likes`,
      `UNLIKE_FAILED` and the `BATCH` constant — all of which `liked-tracks-screen` has already
      moved to `LikedVm`. Verify nothing else in the tree references them:
      `cargo check --workspace` and `grep -rn "UNLIKE_FAILED\|visible_ids\|CollectionTab::Tracks"
      packages/` returns nothing outside `liked_vm.rs`.
- [x] 4.2 Add `const PREVIEW_ROWS: usize = 6;` and a derive `pub fn preview(&self, cx: &App) ->
      Vec<TrackSummary>`: take the first `PREVIEW_ROWS` ids from `LikesVm::global(cx).read(cx)
      .state().shared_ids()`, map each through `preview_meta`, stop at the first miss. Store no
      sequence — document that this is what makes an unlike, a refused unlike and a promotion of the
      seventh id fall out with no bookkeeping (`design.md` decision 4). Verify `cargo check -p
      desktop` and that `model/` still imports no `gpui`.
- [x] 4.3 Rewrite `load_tracks` as `load` and `refresh`: `load` arms one `cx.observe(&likes, ..)`
      calling `refresh`, calls `LikesVm::ensure_loaded`, and returns immediately for an anonymous
      session having issued nothing; `refresh` collects the first-six ids absent from both
      `preview_meta` and `requested`, and when that set is non-empty marks them requested and spawns
      **one** `YMApi::tracks(missing)` whose answer is folded into `preview_meta` followed by
      `cx.notify()`. Keep `retry` (re-runs `load`) and `clear` (drops the map, the set, the task and
      the subscription). Verify `cargo clippy -p desktop --all-targets` clean.
- [x] 4.4 Update the headless fixtures `collection_vm` and `collection_vm_with_likes`
      (`packages/desktop/src/headless.rs:5378-5399`) to the new surface and rewrite the Collection
      ViewModel tests: `an_anonymous_collection_issues_no_request` (`:5536`) unchanged in intent;
      `opening_collection_issues_one_liked_ids_request` (`:5789`) plus one — and only one — metadata
      request for six ids; `collection_opened_while_the_ids_load_hydrates_when_they_arrive`
      (`:5836`) becomes the preview arriving; `every_collection_command_repaints` (`:5988`) drops the
      filter command and keeps `select_tab`, `retry`, `clear`. Delete
      `typing_in_the_filter_narrows_the_collection` (`:634`) and
      `a_filter_matching_nothing_is_not_an_empty_collection` (`:774`) — `liked-tracks-screen` owns
      their successors. Verify `cargo test -p desktop`.
- [x] 4.5 Add ViewModel tests for the derive: a preview of a 128-id set is the first six in service
      order; a set of four yields four rows and no placeholder; unliking a drawn id drops that row,
      shortens nothing else and promotes the seventh once its metadata lands; a `LikeRefused` that
      restores the id redraws it with **no** new request (it is still in `preview_meta`); a second
      `load` on an already-hydrated preview issues nothing. Verify `cargo test -p desktop preview`.

## 5. `packages/desktop` — the Overview body

- [x] 5.1 Strip `views/collection.rs` of the list: remove `windowed_route_page`, `v_virtual_list`,
      `VirtualListScrollHandle`, `ItemSizes`, `list_scroll`, `item_sizes`, the `#[cfg(test)]
      built_rows` cell, `header_height` (`:126-152`), `TOOLBAR_HEIGHT`, `NOTICE_HEIGHT`,
      `NO_MATCHES_HEIGHT`, `PLAY_ALL`, `NO_MATCHES`, `NO_MATCHES_DETAIL`, the `input: Entity<InputState>`
      field with its `_typing` subscription, `toolbar` (`:647-776`) and the `FilterField` /
      `FILTER_HEIGHT` / `FILTER_PLACEHOLDER` / `SkeletonList` / `TrackRow` imports. `reset_scroll`
      (`:333`) keeps only the one handle. Verify `cargo clippy -p desktop --all-targets` clean with
      no `dead_code` allowances added.
- [x] 5.2 Replace the `route_page` call (`:458`) with the composition Search already uses:
      `PageContainer::new().child(PageHeader::new(TITLE).beside(tabs(tab, cx)))
      .child(PageContent::new("collection-body", &self.scroll_handle).children(body(..)))`.
      `tabs` is the tab row lifted out of the old `toolbar`'s first child (`:686-722`) unchanged —
      gap 4, padding [12,7], `RADIUS_M`, `surface_raise` + `TEXT_BODY_STRONG` + `text_primary` when
      active, `transparent` + `TEXT_BODY` + `text_secondary` when idle, `hover_overlay` on idle
      hover, `cx.listener(select_tab)`. Verify `cargo run -p desktop`: the tabs sit beside
      `"Коллекция"` in the header band and stay there while the body scrolls.
- [x] 5.3 Add the Liked card as the Overview's first child: `h_flex` at padding 21, gap 21,
      `bg_sunken`, `RADIUS_XL`, `w_full`; the 96 px `accent` cover at `RADIUS_L` with
      `AppIcon::HeartFilled` at 40 in `theme::Tokens::light().text_primary`; the info column at gap
      `SPACE_XS` — kicker `"ПЛЕЙЛИСТ"` at `TEXT_MICRO`/`text_tertiary`, title `"Мне нравится"` at
      `TEXT_HERO`/`text_primary`, the meta line `track_count(count)` at `TEXT_SMALL`/`text_secondary`
      with **no** duration. Verify `cargo run -p desktop` against a real account: the card reads
      `"N треков"` on the frame the ids land and does not climb as the preview arrives.
- [x] 5.4 Add the actions row as a **sibling** of every clickable region, never their ancestor
      (`design.md` decision 6, and the rule `track_row.rs:444-448` writes down): the play pill —
      `accent`, radius 16, padding [15,8], gap `SPACE_XS`, `AppIcon::Play` at 13 and `"Слушать"` at
      `TEXT_BODY_STRONG`, both in `Tokens::light().text_primary` — calling
      `PlayerVm::play_queue(shared_ids, 0, cx)`; and a 32 px round `bg_surface` button with
      `AppIcon::Shuffle` at 14 in `text_secondary` calling `PlayerVm::play_queue_shuffled`. Render
      neither when the liked set is empty, loading or failed — absent, not dimmed. Verify manually
      that pressing `Слушать` plays and does **not** navigate, and that pressing the card's cover
      navigates and does **not** play.
- [x] 5.5 Add the two-column preview: two `v_flex gap SPACE_S` columns of 205 px, three rows each,
      drawn from `CollectionVm::preview()`; a row is `h_flex gap SPACE_S` with a 26 px `RADIUS_S`
      cover (`ymapi::cover_url` at the smallest `CoverSize`), a column of title `TEXT_SMALL` medium
      `text_primary` over artists `TEXT_MICRO` `text_tertiary`, and the `m:ss` duration
      `TEXT_MICRO` `text_tertiary` at the trailing edge. Each row carries the navigate handler; no
      placeholder row is drawn for a missing sixth. Verify `cargo run -p desktop`.
- [x] 5.6 Bind navigation: the cover, the info column's text and every preview row call
      `AppVm::navigate(Route::Liked)` through the view's existing `app` entity (`views/collection.rs:73-79`).
      Verify manually that the Liked screen opens and that its back control returns to Collection
      with `Обзор` still selected.

## 6. `packages/desktop` — the two shelves

- [x] 6.1 Add a `section(title, on_show_all, cx)` helper: `v_flex gap 12` with an `h_flex justify
      space_between` header — title at `TEXT_SECTION_TITLE`/`text_primary`, and `Показать все` as
      `h_flex gap 4` of the label at `TEXT_SMALL`/`text_secondary` and `AppIcon::ArrowRight` at 13
      in `text_secondary`, `cursor_pointer`. Verify `cargo check -p desktop`.
- [x] 6.2 Render `Любимые исполнители`: at most six `ui::ArtistCard`s in an `h_flex gap SPACE_L`
      from `LibraryVm`'s hydrated `artists` in snapshot order, `Показать все` calling
      `Collection::select_tab(CollectionTab::Artists)`. Omit the whole section when the snapshot is
      loaded and names no liked artist. Verify manually that the cards show no pointer cursor and no
      hover response.
- [x] 6.3 Render `Мои плейлисты`: at most four `ui::ShelfCard`s at `.width(px(128.))` from
      `LibraryVm`'s `own_playlists` in service order — cover through `ymapi::cover_url`, title, and
      `track_count(..)` as the subtitle — each activating
      `AppVm::navigate(Route::Context(ContextRef::Playlist { uid, kind }))`; `Показать все` calls
      `select_tab(CollectionTab::Playlists)`. Draw **no** `Создать плейлист` card
      (`design.md` decision 10). Omit the section when `own_playlists` is loaded and empty. Verify
      manually that a card opens the playlist screen and leaves the transport untouched.
- [x] 6.4 Hold `Entity<LibraryVm>` on `Collection`, read it in `render` (which is what subscribes
      the view to its notifies), and pass it from `main.rs:243`. Extend the existing session
      subscription so `Authenticated` calls `LibraryVm::ensure_loaded` beside `CollectionVm::load`
      and `Anonymous` calls both `clear`s. Verify `cargo check -p desktop` and that signing out with
      Collection open leaves no artist, playlist or preview row on screen.

## 7. States

- [x] 7.1 Draw the card's loading form as `ui::Skeleton` blocks in the card's shape — the 96 px
      cover block and three text bars — and its failed form as `ui::EmptyState` with
      `FAILED_TITLE` and a `"Повторить"` `PillButton` calling `LikesVm::ensure_loaded` followed by
      `reset_scroll`. Verify `cargo run -p desktop` with the network cut at launch.
- [x] 7.2 Draw each shelf's loading form as its own skeleton row beneath its header — six 88 px
      blocks at `rounded_full`, four 128 px blocks at `RADIUS_L` — and its failed form as
      `"Не удалось загрузить"` with a `"Повторить"` calling `LibraryVm::retry`. Verify that failing
      one source leaves the other rendering: cut the snapshot and confirm the Liked card is
      untouched, and vice versa.
- [x] 7.3 Keep the anonymous body: `ANONYMOUS_TITLE` with a `"Войти"` action, no Liked card, no
      shelf, and no request of any kind issued. Keep the provisional body for the other three tabs
      (`UNIMPLEMENTED_TITLE` + `provisional_subtitle()`), identical in both session states. Verify
      the existing `collections_renders_in_both_session_states` (`headless.rs:474`) passes after
      being updated to the four new tabs.
- [x] 7.4 View-level tests: the header renders four tabs in order with `Обзор` active by default;
      the tab row is identical over a loading, failed, empty and anonymous body and every tab stays
      clickable; no search field, `search` glyph or `"Поиск в коллекции"` string exists anywhere in
      `views/collection.rs`; `Показать все` on artists selects `Артисты` and lands on its
      provisional placeholder; a tab switch and a retry both return the scroll offset to zero.
      Verify `cargo test -p desktop`.

## 8. Verification

- [x] 8.1 `cargo clippy --workspace --all-targets` clean and `cargo test --workspace` green.
- [x] 8.2 `grep -rn "CollectionTab::Tracks\|Треки" packages/` returns nothing, and
      `grep -rn "v_virtual_list" packages/desktop/src/views/collection.rs` returns nothing — the
      windowed list is gone from this route, while Search's is untouched.
- [ ] 8.3 `cargo run -p desktop` against a real account: open Collection, confirm the header band
      holds the title and four tabs and nothing else; confirm the card's count, the six preview
      rows, the six artists and the four playlists; press `Слушать`, then shuffle, then the card
      itself; press both `Показать все`; unlike a track from the player bar and watch the preview
      row leave and the count fall by one on the same frame.

## 9. Deviations

Recorded so the next change reads the code rather than the plan.

- **`liked-tracks-screen` had already emptied `CollectionVm`.** §4.1 lists fields and methods to
  delete; every one of them was gone on the merge base, and `collection_vm.rs` was 48 lines. The
  work that remained was the *addition* §4.2–§4.3 describes.
- **The `collection_vm` / `collection_vm_with_likes` fixtures are `LikedVm`'s now**, and so are the
  tests §4.4 names — `liked-tracks-screen` repointed all of them at the entity the library moved to
  without renaming them. They are left where they are rather than rewritten in place; the preview
  gets its own `preview_vm` fixture beside them.
- **The filter tests §4.4 says to delete are *migrated*, not deleted.** Their successors on the
  Liked screen do not exist yet, so `typing_in_the_filter_narrows_the_collection` and
  `a_filter_matching_nothing_is_not_an_empty_collection` — along with every other Collection *view*
  test that exercised the track list, its windowing, its menus and its scroll behaviour — now
  construct `Liked` instead of `Collection`. The view surface they drive (`built_rows`,
  `type_filter_for_test`, `list_offset_for_test`, `open_menu_row`) is identical on both, so the
  migration is the constructor line and nothing else. Deleting them would have dropped nine
  behaviours on the floor between two changes.
- **`windowed_route_page` is deleted, not kept.** §5.1 and decision 11 leave it in place for the
  three tab changes, but Collection's windowed list was its only caller and §5.1 also forbids adding
  a `dead_code` allowance. `windowed_crumb_page` — which it delegated to, and which the Liked screen
  calls — is untouched, so the first tab change re-adds the title-only twin in two lines.
- **`LibraryState::queue_ids` and `count` are `#[cfg_attr(not(test), allow(dead_code))]`.** The
  toolbar was their last production caller. They are the shapes a queue and a count are handed over
  in and their tests still read them, so they are marked rather than deleted.
- **`LikedTracks::count` stopped being test-only.** Decision 5 makes it the card's number.
- **The card's retry goes through `CollectionVm::retry`, which calls `LikesVm::ensure_loaded`.**
  §7.1 names the second directly; the first is that call plus dropping the marks on ids that were
  asked about and never answered, without which a retry would find nothing missing and issue
  nothing.
- **`ui::ArtistCard` has a `cover_size` separate from its `width`.** §2.2 writes the cover box as
  `w(width).h(width)`, but the requirement is an 88 px circle centred in a 142 px card, so the two
  cannot be one number. Both are defaults; the shelf states neither.
- **`CoverSize::Artist` was added** for the 88 px portrait (`200x200`, the same string `Bar`
  resolves to and a separate variant so a change to one slot cannot move the other).
  `collection-artists-tab` expects that name.
- **`PageHeader`'s title line nests rather than sharing one gap.** The line's gap is `SPACE_L` (21)
  between the leading run and the `beside` slot, and the back control keeps its own `SPACE_S` inside
  that run. One flat row would have had to give the back control the line's 21.
- **View-level absence is asserted on state, not on bounds.** `VisualTestContext::debug_bounds`
  accumulates across frames, so an element that has *ever* been painted in a window keeps answering:
  "the card is gone from a provisional tab" is checkable only before the card has been drawn once.
  The anonymous body's card-lessness is asserted that way; the post-tab-switch case is asserted on
  the selected tab and on `unimplemented_tabs_are_not_presented_as_empty`.
- **§8.2's `grep -rn "Треки"` still matches comments.** No tab, label or drawn string named `Треки`
  survives; what is left is prose naming the tab that was removed. The two in
  `model/library.rs` and `main.rs` were rewritten; the three in `views/liked.rs` were left because
  two other changes are editing that file concurrently.
- **§1.3, §5.2–§5.6, §6.2, §6.3, §7.1, §7.2 and §8.3 could not be verified by running the app.**
  This change was implemented under an instruction not to launch the GUI. Everything checkable
  headlessly is checked; the manual passes those tasks name remain outstanding.
- **The preview is six real `ui::TrackRow`s, not the design's mini rows.** The plan draws a 26 px
  cover with a 12/500 title in a 205 px column whose only action is opening the Liked screen. The
  user asked for the row the Liked screen itself draws, with every control wired the same way:
  activation plays the whole liked queue from that row's index, the heart goes through `LikesVm`,
  and the `⋯` opens the shared track menu under a `MenuState` the `Collection` view now owns. A
  54 px row does not fit a 205 px column beside a 40 px cover and a trailing control, so each
  preview column is `flex_1 min_w_0` and `PREVIEW_COLUMN` / `PREVIEW_COVER` are gone. `ui::TrackRow`
  gained one thing for it: a `{id}-activate` debug selector, so a test can press the activation
  region — the trailing control already had one, and activation had none.
- **The Liked card has three responsive states**, from `Board - Liked Card Responsive States`
  (`f2qA0`), which the plan predates: wide (≥ 959 px, the width the board's own wide screen draws
  the card at) keeps the preview beside the info block, medium stacks it under a full-width info
  block, and compact (< 560 px) steps the cover to 72, the title to 20/700 and the preview to one
  column. The decision is `model::liked_card_layout`, a pure function over
  `body_content_width(viewport)` — GPUI resolves layout after `render`, so the width is derived, not
  measured. The board's fixed 205 px preview columns are the one number not taken: a 54 px
  `ui::TrackRow` does not fit them, so the wide state keeps the board's *ratio* instead (a
  `flex_none` 349 px info column, a `flex_1 min_w_0` preview). `ui::theme` gained
  `TEXT_HERO_COMPACT` (20/700) for the compact title.

## Merge note (main)

Merging `main` into this branch: the `Треки` tab stays removed and `CollectionVm` does not regain any
tracks state. Main's `CollectionVm` still owned the liked-tracks library, its filter, its memo and
its two `LikesVm` subscriptions; all of that is dropped here in favour of `LikedVm`, and with it
main's `UNLIKE_FAILED` re-export, `CollectionTab::Tracks` and `CollectionTab::key`.

What was taken from main's `CollectionVm` instead is the part that is about *entities*: `play_entity`,
`shuffle_entity`, `play_next_entity`, `unlike_entity`, `share_entity`, `playing()`, the notice, and
the seam behind them — renamed `EntityBackend` / `LiveEntities`, since this branch already has a
`LibraryBackend` that answers what the account has and these two methods answer what may be done to
one entity. `unlike_entity` reloads through `LibraryVm::retry` rather than a per-tab refetch, because
one request answers the whole collection and refreshing only the grid in view would leave the Artists
tab and this Overview stale.
