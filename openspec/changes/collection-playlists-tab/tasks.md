## 1. `ymapi` — hydrating liked playlists

- [ ] 1.1 Add `packages/ymapi/src/playlists.rs` with `PlaylistSummary { context: ContextRef, title:
      String, subtitle: Option<String>, cover_uri: Option<String>, track_count: Option<u64>, owned:
      bool }` and a private wire model for `users/{uid}/playlists?kinds=` in which **every** field is
      `Option`/`#[serde(default)]` and nothing is `#[serde(untagged)]` — the crate's `Playlist`
      requires `playlistUuid`, `cover`, `owner`, `created`, `modified`, `ogImage`, `revision` and
      `snapshot` (`model/playlist/mod.rs:18-52`) and cannot be used. Verify `cargo check -p ymapi`.
- [ ] 1.2 Reduce one wire playlist: `uid` + `kind` into `ContextRef::Playlist` (widening the crate's
      `u32` kind to `u64`), `title`, `owner.name` as the subtitle, `cover.uri`, `trackCount`. Skip an
      entry with no uid or no kind — it cannot be addressed. Verify by unit tests covering a playlist
      with no cover, no owner name and no kind.
- [ ] 1.3 Add `YMApi::liked_playlists(&self, refs: &[PlaylistRef]) -> Result<Vec<PlaylistSummary>,
      ApiError>` behind `require_account()`: group the refs by `uid`, issue one `GET
      users/{uid}/playlists?kinds=…` per distinct owner through `self.fetch`, then reorder the union
      into the requested ref order and drop refs the service answered nothing for. Verify by unit
      tests that nine refs over three owners produce three request paths, and that a shuffled response
      set comes back in ref order.
- [ ] 1.4 Add `YMApi::create_playlist(&self, title: &str) -> Result<PlaylistSummary, ApiError>` behind
      `require_account()`, `POST users/{uid}/playlists/create` with form fields `title` and
      `visibility=public`, reduced through the same optional wire model. Add the form-`POST` sibling of
      the GET-only `fetch` helper (`packages/ymapi/src/client.rs:501-518`) with the same
      status-after-body error rule, unless `collection-sync-library` has already added one for
      `POST collection/sync`. Verify by a test that an anonymous client is refused before reaching the
      network, mirroring `client.rs:881`.
- [ ] 1.5 Add redacted fixtures `playlists_by_kinds.json` and `playlist_created.json` under
      `packages/ymapi/fixtures/`, and a regression test driving both through the reduction. Verify
      `cargo test -p ymapi`.
- [ ] 1.6 Export `PlaylistSummary` from `packages/ymapi/src/lib.rs`. Verify `cargo clippy --workspace`
      is clean.

## 2. `packages/ui` — the Create card and its glyph

- [ ] 2.1 Add the `plus` glyph to `SPRITE_ICONS` in `tools/icons/extract.py`, run it, and verify
      `packages/ui/assets/icons/plus.svg` appears and that a second run leaves `git status` clean.
- [ ] 2.2 Add `AppIcon::Plus` in all three places `icon.rs`'s tests require — the enum, `ALL` and
      `path()` (`packages/ui/src/icon.rs:13-47,94-128`). Verify `cargo test -p ui`.
- [ ] 2.3 Add `ShelfCard::height(width: Pixels) -> Pixels` to `packages/ui/src/shelf_card.rs` — the
      card's total height for a given width, so a windowed row can declare one. Skip if
      `collection-albums-tab` has already added it; the name is shared deliberately. Verify
      `cargo test -p ui`.
- [ ] 2.4 Add `packages/ui/src/create_card.rs`: `CreateCard` as a `RenderOnce` struct deriving
      `IntoElement`, with `new(id, title)`, `.detail(..)`, `.width(..)` and `.on_activate(..)`. Draws
      the square at `width × width`, `radius-l`, `bg-sunken`, hairline border, with the `plus` glyph
      at 26 and an explicit `text_color` — `svg()` is an alpha mask and inherits no colour — over the
      two caption lines at gap 2. Its height matches `ShelfCard::height(width)`. Export it from
      `lib.rs`. Verify `cargo test -p ui` and by eye against the design's Create card.

## 3. `packages/desktop` — model layer, no `gpui` import

- [ ] 3.1 Add `packages/desktop/src/model/grid.rs`: `columns(available: f32, card: f32, gap:
      f32) -> usize` returning at least 1, and `rows(cells: usize, per_row: usize) -> usize`. Skip if a
      sibling tab change has already added it. Verify by unit tests that construct no `App`, `Window`
      or `Context`.
- [ ] 3.2 In `packages/desktop/src/model/collection.rs`, make `Playlists` implemented and
      account-bound: add it to `is_implemented`, add it to `requires_account`, and drop its
      `provisional_subtitle`. Update the module's tests. Verify `cargo test -p desktop`.
- [ ] 3.3 Add the pure ordering-and-dedup function: own playlists then liked playlists, dropping a
      repeated `(uid, kind)` keeping the first and dropping the account's own `kind == 3`. Verify by
      unit tests covering a playlist that is both owned and liked, and a snapshot containing the
      account's own kind 3.

## 4. `packages/desktop` — `LibraryVm` gains liked playlists and the provisional entry

- [ ] 4.1 Add `liked_playlists: HydrationState<PlaylistSummary>` to `LibraryVm`, filled from the
      snapshot's `liked_playlists` refs inside the existing `ensure_loaded`, cleared by `clear`, and
      re-run by `retry`. Add the matching method to the `LibraryBackend` trait. Verify by a headless
      test over a fake backend: loading fills it, a failure marks it failed, and `clear` empties it.
- [ ] 4.2 Add `LibraryVm::insert_provisional_playlist(title, cx) -> ProvisionalId` and
      `LibraryVm::resolve_provisional_playlist(id, Option<PlaylistSummary>, cx)` — the second replaces
      the entry in place on `Some` and removes it on `None`, and both call `cx.notify()`. Verify by a
      headless test that two provisional entries resolve independently and that resolving an id that
      `clear` already dropped is a no-op.

## 5. `packages/desktop` — creating a playlist

- [ ] 5.1 Add `packages/desktop/src/viewmodel/playlist_create_vm.rs`: `PlaylistCreateVm` holding the
      kept title, the in-flight `Task` and nothing else; `open()`, `cancel()`, and `create(title, cx)`
      which inserts the provisional entry and notifies **before** awaiting, then applies the result on
      the main thread through `this.update(..)`. A failure sets the notice rather than unwrapping.
      Verify by a headless test over a fake backend: success resolves the entry, failure removes it and
      keeps the title.
- [ ] 5.2 Wire the create failure to `CollectionVm::notice` as the `&'static str`
      `"Не удалось создать плейлист"`, reusing the existing line
      (`packages/desktop/src/viewmodel/collection_vm.rs:47,97`) and the header height it already
      reserves (`packages/desktop/src/views/collection.rs:141-146`). Verify by running the app with the
      network refused and seeing one line, with the grid still usable.
- [ ] 5.3 Add the dialog: from the Create card's click handler call
      `window.open_dialog(cx, |dialog, window, cx| …)` (`gpui-component-0.5.1/src/root.rs:44-53`) with
      the title `"Новый плейлист"`, a `Input::new(&state)` child over an `InputState` created **when
      the dialog opens** with the placeholder `"Название плейлиста"`, and a `Dialog::footer` closure
      (`dialog.rs:151-163`) returning `ui::BorderedButton` `"Отмена"` plus, only while the trimmed
      value is non-empty, `ui::PillButton::primary` `"Создать"`. Keep the default `keyboard` and
      overlay-dismiss behaviour, and give `on_ok` a `false` return for a blank title so the `enter`
      binding cannot bypass the absent button. Verify by running the app: the dialog opens above
      everything, `Escape` and an overlay click close it with no request, and `"Создать"` appears only
      once a title is typed.
- [ ] 5.4 Confirm that `Root` is still the window's outermost view (`packages/desktop/src/main.rs:79`)
      — `Root::update` panics with `"BUG: window first layer should be a gpui_component::Root."` if it
      is not. Verify by opening the dialog once in a manual run.

## 6. `packages/desktop` — the tab body

- [ ] 6.1 In `packages/desktop/src/views/collection.rs`, replace the `Плейлисты` provisional body with
      a windowed grid: `uniform_list` over rows of cards, row height from `ShelfCard::height(128)`,
      cards per row from `model::grid`, cell 0 of row 0 being `ui::CreateCard`. Verify `cargo check -p
      desktop` and by eye against the design's Section - Playlists.
- [ ] 6.2 Render each playlist as `ui::ShelfCard` at width 128 with `ymapi::cover_url(uri,
      CoverSize::Card)`, the second line per the spec (owner name for a liked playlist, the Russian
      track count for an owned one, nothing when neither is known), and `on_activate` calling
      `AppVm::navigate(Route::Context(ContextRef::Playlist { uid, kind }))` — the same one-line wiring
      Home's rail uses (`packages/desktop/src/views/home.rs:517-527`). A provisional entry gets
      `.provisional(true)` and **no** `on_activate`. Verify by clicking a card and landing on the
      playlist screen with the player untouched.
- [ ] 6.3 Add the four state bodies: loading (pulsing `ui::Skeleton` cards in the grid's shape,
      `packages/ui/src/skeleton.rs:50,73-99`), empty (`ui::EmptyState` with `AppIcon::ListMusic`, no
      action, Create card still rendered), failed (`ui::EmptyState` with `AppIcon::CloudOff` and a
      `"Повторить"` action calling `LibraryVm::retry`), anonymous (the `Треки` sign-in invitation, no
      Create card). Verify each by forcing the state in a manual run.
- [ ] 6.4 Make `CollectionVm::select_tab` ask `LibraryVm::ensure_loaded` when the selected tab reads
      the library, and stop the `has_rows` branch from naming `Треки` alone
      (`packages/desktop/src/views/collection.rs:359`). Verify that selecting `Плейлисты` twice issues
      one load, and that switching tabs still returns the page to the top.
- [ ] 6.5 Verify `cargo clippy --workspace` is clean and `cargo test --workspace` passes, then run
      `cargo run -p desktop` end to end: open Collection → `Плейлисты`, create a playlist, see the
      provisional card become real, open it, sign out and see the grid clear.
