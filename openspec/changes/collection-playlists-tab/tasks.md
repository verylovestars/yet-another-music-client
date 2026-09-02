## 1. `ymapi` — hydrating liked playlists

- [x] 1.1 Add `packages/ymapi/src/playlists.rs` with `PlaylistSummary { context: ContextRef, title:
      String, subtitle: Option<String>, cover_uri: Option<String>, track_count: Option<u64>, owned:
      bool }` and a private wire model for `users/{uid}/playlists?kinds=` in which **every** field is
      `Option`/`#[serde(default)]` and nothing is `#[serde(untagged)]` — the crate's `Playlist`
      requires `playlistUuid`, `cover`, `owner`, `created`, `modified`, `ogImage`, `revision` and
      `snapshot` (`model/playlist/mod.rs:18-52`) and cannot be used. Verify `cargo check -p ymapi`.
- [x] 1.2 Reduce one wire playlist: `uid` + `kind` into `ContextRef::Playlist` (widening the crate's
      `u32` kind to `u64`), `title`, `owner.name` as the subtitle, `cover.uri`, `trackCount`. Skip an
      entry with no uid or no kind — it cannot be addressed. Verify by unit tests covering a playlist
      with no cover, no owner name and no kind.
- [x] 1.3 Add `YMApi::liked_playlists(&self, refs: &[PlaylistRef]) -> Result<Vec<PlaylistSummary>,
      ApiError>` behind `require_account()`: group the refs by `uid`, issue one `GET
      users/{uid}/playlists?kinds=…` per distinct owner through `self.fetch`, then reorder the union
      into the requested ref order and drop refs the service answered nothing for. Verify by unit
      tests that nine refs over three owners produce three request paths, and that a shuffled response
      set comes back in ref order.
- [x] 1.4 Add `YMApi::create_playlist(&self, title: &str) -> Result<PlaylistSummary, ApiError>` behind
      `require_account()`, `POST users/{uid}/playlists/create` with form fields `title` and
      `visibility=public`, reduced through the same optional wire model. Add the form-`POST` sibling of
      the GET-only `fetch` helper (`packages/ymapi/src/client.rs:501-518`) with the same
      status-after-body error rule, unless `collection-sync-library` has already added one for
      `POST collection/sync`. Verify by a test that an anonymous client is refused before reaching the
      network, mirroring `client.rs:881`.
- [x] 1.5 Add redacted fixtures `playlists_by_kinds.json` and `playlist_created.json` under
      `packages/ymapi/fixtures/`, and a regression test driving both through the reduction. Verify
      `cargo test -p ymapi`.
- [x] 1.6 Export `PlaylistSummary` from `packages/ymapi/src/lib.rs`. Verify `cargo clippy --workspace`
      is clean.

## 2. `packages/ui` — the Create card and its glyph

- [x] 2.1 Add the `plus` glyph to `SPRITE_ICONS` in `tools/icons/extract.py`, run it, and verify
      `packages/ui/assets/icons/plus.svg` appears and that a second run leaves `git status` clean.
- [x] 2.2 Add `AppIcon::Plus` in all three places `icon.rs`'s tests require — the enum, `ALL` and
      `path()` (`packages/ui/src/icon.rs:13-47,94-128`). Verify `cargo test -p ui`.
- [x] 2.3 Add `ShelfCard::height(width: Pixels) -> Pixels` to `packages/ui/src/shelf_card.rs` — the
      card's total height for a given width, so a windowed row can declare one. Skip if
      `collection-albums-tab` has already added it; the name is shared deliberately. Verify
      `cargo test -p ui`.
- [x] 2.4 Add `packages/ui/src/create_card.rs`: `CreateCard` as a `RenderOnce` struct deriving
      `IntoElement`, with `new(id, title)`, `.detail(..)`, `.width(..)` and `.on_activate(..)`. Draws
      the square at `width × width`, `radius-l`, `bg-sunken`, hairline border, with the `plus` glyph
      at 26 and an explicit `text_color` — `svg()` is an alpha mask and inherits no colour — over the
      two caption lines at gap 2. Its height matches `ShelfCard::height(width)`. Export it from
      `lib.rs`. Verify `cargo test -p ui` and by eye against the design's Create card.

## 3. `packages/desktop` — model layer, no `gpui` import

- [x] 3.1 Add `packages/desktop/src/model/grid.rs`: `columns(available: f32, card: f32, gap:
      f32) -> usize` returning at least 1, and `rows(cells: usize, per_row: usize) -> usize`. Skip if a
      sibling tab change has already added it. Verify by unit tests that construct no `App`, `Window`
      or `Context`.
- [x] 3.2 In `packages/desktop/src/model/collection.rs`, make `Playlists` implemented and
      account-bound: add it to `is_implemented`, add it to `requires_account`, and drop its
      `provisional_subtitle`. Update the module's tests. Verify `cargo test -p desktop`.
- [x] 3.3 Add the pure ordering-and-dedup function: own playlists then liked playlists, dropping a
      repeated `(uid, kind)` keeping the first and dropping the account's own `kind == 3`. Verify by
      unit tests covering a playlist that is both owned and liked, and a snapshot containing the
      account's own kind 3.

## 4. `packages/desktop` — `LibraryVm` gains liked playlists and the provisional entry

- [x] 4.1 Add `liked_playlists: HydrationState<PlaylistSummary>` to `LibraryVm`, filled from the
      snapshot's `liked_playlists` refs inside the existing `ensure_loaded`, cleared by `clear`, and
      re-run by `retry`. Add the matching method to the `LibraryBackend` trait. Verify by a headless
      test over a fake backend: loading fills it, a failure marks it failed, and `clear` empties it.
- [x] 4.2 Add `LibraryVm::insert_provisional_playlist(title, cx) -> ProvisionalId` and
      `LibraryVm::resolve_provisional_playlist(id, Option<PlaylistSummary>, cx)` — the second replaces
      the entry in place on `Some` and removes it on `None`, and both call `cx.notify()`. Verify by a
      headless test that two provisional entries resolve independently and that resolving an id that
      `clear` already dropped is a no-op.

## 5. `packages/desktop` — creating a playlist

- [x] 5.1 Add `packages/desktop/src/viewmodel/playlist_create_vm.rs`: `PlaylistCreateVm` holding the
      kept title, the in-flight `Task` and nothing else; `open()`, `cancel()`, and `create(title, cx)`
      which inserts the provisional entry and notifies **before** awaiting, then applies the result on
      the main thread through `this.update(..)`. A failure sets the notice rather than unwrapping.
      Verify by a headless test over a fake backend: success resolves the entry, failure removes it and
      keeps the title.
- [x] 5.2 Wire the create failure to `CollectionVm::notice` as the `&'static str`
      `"Не удалось создать плейлист"`, reusing the existing line
      (`packages/desktop/src/viewmodel/collection_vm.rs:47,97`) and the header height it already
      reserves (`packages/desktop/src/views/collection.rs:141-146`). Verify by running the app with the
      network refused and seeing one line, with the grid still usable.
- [x] 5.3 Add the dialog: from the Create card's click handler call
      `window.open_dialog(cx, |dialog, window, cx| …)` (`gpui-component-0.5.1/src/root.rs:44-53`) with
      the title `"Новый плейлист"`, a `Input::new(&state)` child over an `InputState` created **when
      the dialog opens** with the placeholder `"Название плейлиста"`, and a `Dialog::footer` closure
      (`dialog.rs:151-163`) returning `ui::BorderedButton` `"Отмена"` plus, only while the trimmed
      value is non-empty, `ui::PillButton::primary` `"Создать"`. Keep the default `keyboard` and
      overlay-dismiss behaviour, and give `on_ok` a `false` return for a blank title so the `enter`
      binding cannot bypass the absent button. Verify by running the app: the dialog opens above
      everything, `Escape` and an overlay click close it with no request, and `"Создать"` appears only
      once a title is typed.
- [x] 5.4 Confirm that `Root` is still the window's outermost view (`packages/desktop/src/main.rs:79`)
      — `Root::update` panics with `"BUG: window first layer should be a gpui_component::Root."` if it
      is not. Verify by opening the dialog once in a manual run.

## 6. `packages/desktop` — the tab body

- [x] 6.1 In `packages/desktop/src/views/collection.rs`, replace the `Плейлисты` provisional body with
      a windowed grid: `uniform_list` over rows of cards, row height from `ShelfCard::height(128)`,
      cards per row from `model::grid`, cell 0 of row 0 being `ui::CreateCard`. Verify `cargo check -p
      desktop` and by eye against the design's Section - Playlists.
- [x] 6.2 Render each playlist as `ui::ShelfCard` at width 128 with `ymapi::cover_url(uri,
      CoverSize::Card)`, the second line per the spec (owner name for a liked playlist, the Russian
      track count for an owned one, nothing when neither is known), and `on_activate` calling
      `AppVm::navigate(Route::Context(ContextRef::Playlist { uid, kind }))` — the same one-line wiring
      Home's rail uses (`packages/desktop/src/views/home.rs:517-527`). A provisional entry gets
      `.provisional(true)` and **no** `on_activate`. Verify by clicking a card and landing on the
      playlist screen with the player untouched.
- [x] 6.3 Add the four state bodies: loading (pulsing `ui::Skeleton` cards in the grid's shape,
      `packages/ui/src/skeleton.rs:50,73-99`), empty (`ui::EmptyState` with `AppIcon::ListMusic`, no
      action, Create card still rendered), failed (`ui::EmptyState` with `AppIcon::CloudOff` and a
      `"Повторить"` action calling `LibraryVm::retry`), anonymous (the `Треки` sign-in invitation, no
      Create card). Verify each by forcing the state in a manual run.
- [x] 6.4 Make `CollectionVm::select_tab` ask `LibraryVm::ensure_loaded` when the selected tab reads
      the library, and stop the `has_rows` branch from naming `Треки` alone
      (`packages/desktop/src/views/collection.rs:359`). Verify that selecting `Плейлисты` twice issues
      one load, and that switching tabs still returns the page to the top.
- [x] 6.5 Verify `cargo clippy --workspace` is clean and `cargo test --workspace` passes, then run
      `cargo run -p desktop` end to end: open Collection → `Плейлисты`, create a playlist, see the
      provisional card become real, open it, sign out and see the grid clear.

## 7. Deviations

Recorded so the next change reads the code rather than the plan.

- **§1.1–§1.3, §1.5's liked fixture and §1.6 were already done**, by
  `collection-sync-library` §7.1–§7.2. `PlaylistSummary`, the per-owner grouping in
  `YMApi::liked_playlists`, the ref-order reordering and `fixtures/liked_playlists.json` all landed
  there and were probed live on 2026-09-02. What this change added to that surface is one field —
  see the next item — and the create half.
- **The list reductions read the vendor's `Playlist` after all**, so §1.1's hand-written wire model
  for `users/{uid}/playlists?kinds=` does not exist. `collection-sync-library` probed the live
  endpoint and the vendor's type read the real answer, for the owned list and for another owner's,
  and pinned both as fixtures. The *create* response is a different question and does get the
  fully-optional model §1.1 describes (`packages/ymapi/src/playlists.rs`): a playlist made a moment
  ago has no cover and no `ogImage`, and the vendor requires both.
- **`PlaylistSummary` gained `owner_name`, not `subtitle` + `owned`.** The second line's *rule*
  needs two facts — who made it, and whether this account owns it — and only the first is in the
  response. Ownership is decided in the view by comparing the card's uid with the account's, so the
  reduction stays a pure function of one playlist. `owner_name` falls through `name`,
  `displayName`, `fullName` and `login`, because the service returns an empty `name` for an account
  that never set one.
- **The account's own uid is read from the playlists it owns.** `AccountSummary` carries a display
  name, a login and two flags — no uid — so `model::account_uid` takes it from the first entry of
  `own_playlists`, every one of which is this account's by construction. It is `Option`, and `None`
  drops nothing: with no own playlist there is no `Мне нравится` Overview card competing with the
  grid either.
- **`model::columns` takes `f32`, not `Pixels`.** The coordinating brief for the three tab changes
  wrote the signature with `gpui::Pixels`, but AGENTS.md forbids the model layer from importing
  `gpui` at all, and that rule is exactly what makes this helper testable with no `App`, `Window` or
  `Context` — which is what the capability requires of it. §3.1's own signature is `f32`, so the
  spec and the layering agree and the brief is the outlier. `rows` is the brief's generic
  `rows<T: Clone>(&[T], usize) -> Vec<Vec<T>>` rather than §3.1's `rows(usize, usize) -> usize`:
  the windowed builder needs the rows themselves, not a count. A sibling tab change that wrote
  `Pixels` will conflict on one line.
- **§3.3's ordering function lives in `model/playlist_grid.rs`**, beside the `PlaylistCell` type it
  orders, rather than in `model/grid.rs` — `grid.rs` is the geometry the three tabs share and
  knows nothing about playlists.
- **The Create card is *not* drawn on the Overview shelf.** The brief said
  `collection-overview-tab` had already placed one to reuse; it had not, and it says so in
  `views/collection.rs` (`playlists_section`): "No `Создать плейлист` card. This change has no
  create command." This change's own proposal excludes it too ("the Create card drawn on the
  Overview shelf, which is that change's to place"), so `ui::CreateCard` and the command exist and
  the Overview shelf is left exactly as it was. Wiring it there is one call to
  `PlaylistCreateVm::global(cx)` whenever that change wants it.
- **§5.2's notice line is `PlaylistCreateVm`'s, not `CollectionVm`'s.** `CollectionVm::notice` does
  not exist any more — `liked-tracks-screen` emptied that ViewModel, as
  `collection-overview-tab` §9 records, and the header no longer reserves height for a line. The
  failure line is state on the ViewModel that owns the failure, and the tab's own body draws it as
  the windowed list's first item.
- **The tab body is a view of its own**, `views::CollectionPlaylists`, rather than an arm inside
  `views/collection.rs`. It owns a windowed list, that list's scroll position, memoised item sizes
  and a dialog, none of which the Overview has. `views/collection.rs` changed at three lines — a
  field, its construction, and the dispatch arm — plus `reset_scroll` taking a context so it can
  reach the body's own offset.
- **`PlaylistCreateVm` is a global with its own session watch.** §5.1 does not say where it lives;
  a global, because the Overview shelf will reach the same command and neither surface owns the
  other. The watch is what drops a kept title, an open dialog and an in-flight write when the
  session returns to anonymous, which the `playlist-create` spec requires and which nothing else
  would have done.
- **The in-flight write is a `Vec<Task>`, not one field.** Decision 5 says the field is set once
  because the design allows only one creation at a time, but the spec requires two concurrent
  creations to resolve to their own cards — and a single field would cancel the first the moment
  the second started, silently, after its card was already on screen.
- **`SHELL_CHROME_WIDTH` is 143** and is pinned by a test against the six constants it is the sum
  of, so moving any of them fails the suite rather than producing a grid one card too wide.
- **§6.4's `has_rows` branch no longer exists.** It left with the `Треки` tab in
  `collection-overview-tab`. The `ensure_loaded`-on-selection half is done, through a new
  `CollectionTab::reads_library`, so the selection path does not enumerate tabs.
- **The three `unimplemented_tabs_*` tests name two tabs now**, which is the spec's own MODIFIED
  requirement: a tab that acquires a body leaves that requirement.
- **§1.3's "nine refs over three owners produce three request paths" is not covered by a test.**
  The grouping is `collection-sync-library`'s code, ticked there and probed live; it is written
  against the vendor's `GetPlaylistsOptions` rather than a URL this crate builds, so there is no
  path to assert on without a fake HTTP layer the crate does not have.
- **No live probe of `playlists/create`.** It is a write, and probing it would leave a real playlist
  on a real account. `fixtures/playlist_created.json` is authored from the shape
  `fixtures/own_playlists.json` actually has, with the fields a playlist with no tracks cannot
  carry removed — which is the case the reduction exists for.
- **§2.4, §5.2–§5.4, §6.1–§6.3 and §6.5's manual passes are outstanding.** This change was
  implemented under an instruction not to launch the GUI. Everything checkable headlessly is
  checked — 489 desktop tests, 59 in `ui`, 109 in `ymapi`, with `cargo clippy --workspace
  --all-targets` and `cargo fmt --check` clean — but nothing was verified by eye against the design
  or by clicking through a running app.

- **Merge note (`collection-artists-tab` / `collection-albums-tab` reconciliation).** All three tab
  changes added the same shared helpers. `model/grid.rs` is one module in the shape the earlier two
  merged to: `f32` parameters (this change's own §3.1 rationale, which won on both sides) plus
  `row(&[T], row, columns) -> &[T]` in place of the generic `rows<T: Clone>(…) -> Vec<Vec<T>>`,
  because a windowed list must slice its items rather than materialise every row; `columns`, `rows`
  and `row` are re-exported as `grid_columns`, `grid_rows` and `grid_row`, and
  `views/collection_playlists.rs` is ported onto them. This change's `SHELL_CHROME_WIDTH` of 143 is
  gone: the constant is 99 — the shell's own four tokens, pinned by the design's 1001 px Content
  Card — and the outlet border and body inset it also summed are added by `body_content_width`,
  which all three grids call. `ShelfCard::height` kept the two-argument signature; this tab's grid
  passes `true`, which is the one-height-per-row behaviour it declared. And with `Плейлисты` built,
  **no** tab is provisional: `is_implemented` and `provisional_subtitle` are deleted along with the
  placeholder body and its copy, `reads_library` is now exactly `requires_account`, and the three
  `unimplemented_tabs_*` tests are replaced by one that asserts the placeholder's machinery is gone.

## Merge note (main)

Merging `main` (`2026-08-30-open-albums-and-playlists`, `2026-09-01-card-controls-and-menus`) into
this branch found a second `Плейлисты` tab. **This change's `CollectionPlaylists` view survives;
main's `LibraryEntries`-backed grid in `views/collection.rs` is dropped**, along with its
two-request `YMApi::playlists` and the `merge_playlists` dedup — `collection/sync` plus this change's
own-versus-liked split answers the same question in one request, and `model::cells` already decides
the order.

**The cards are main's.** Each playlist card is wired through the new `views/entity_card.rs` to
`ui::ShelfCard`'s hover cluster and `views::entity_menu`'s popup, so main's rule about ownership is
kept exactly: a playlist the account *created* draws no heart and offers no «Убрать из любимых»,
because the likes endpoint would answer `Ok` and change nothing. Main derived that from
`LibraryEntry::owned`; this view derives it from `model::owned_by(account_uid, uid)`, which is the
same fact from the request that produced the card. `CollectionPlaylists` therefore gained a
`CollectionVm`, a `PlayerVm`, a `MenuState` and a menu focus handle, and its notice row now carries
the entity commands' notice as well as a failed creation's.
