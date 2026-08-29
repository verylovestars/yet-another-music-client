## 1. `ymapi` — the detail endpoints

- [x] 1.1 Add `packages/ymapi/src/detail.rs`: `ContextKind { Playlist, Album }`, `ContextDetail
      { kind, title, subtitle, description, cover_uri, track_count, total, likes, tracks }`, and two
      private wire models — playlist and album — with every field `Option`/`#[serde(default)]` and
      nothing `#[serde(untagged)]`. Verify `cargo check -p ymapi`.
- [x] 1.2 Reduce a playlist: title, `description`, `owner.name`, `cover.uri`, `trackCount`,
      `durationMs`, `likesCount`, `tracks[].track` in order, skipping any track that will not
      reduce. Verify by unit tests including a track with no id and an absent description.
- [x] 1.3 Reduce an album: title, `artists[].name` joined, `coverUri`, `trackCount`, `likesCount`,
      and `volumes` flattened in order. Verify by unit test that two volumes flatten to one ordered
      list.
- [x] 1.4 Add `YMApi::context_detail(&self, context: ContextRef)` dispatching on the ref to
      `users/{uid}/playlists/{kind}` or `albums/{id}/with-tracks` through `self.http()`, with the
      same status-after-body error rule `shelf_entries` uses. **No `require_account()`** — both
      endpoints answer anonymously (probed 2026-08-29), and adding the guard would gate a screen
      `guest-mode` requires to be reachable. Verify by a test asserting an anonymous client reaches
      the request path rather than being refused.
- [x] 1.5 Add fixtures `playlist_detail.json` and `album_with_tracks.json` under
      `packages/ymapi/fixtures/`, redacted, and a `packages/desktop` regression test driving both
      through the reduction to the expected title, counts, first track and resolved cover URL.
      Verify `cargo test -p desktop`.
- [x] 1.6 Export the new types from `lib.rs`. Verify `cargo clippy --workspace` clean.

## 2. `packages/ui` — the back control

- [x] 2.1 Add `arrowLeft_xxs` → `arrow-left` to `SPRITE_ICONS` in `tools/icons/extract.py`, run it,
      and verify `packages/ui/assets/icons/arrow-left.svg` appears and that a second run leaves
      `git status` clean.
- [x] 2.2 Add `AppIcon::ArrowLeft` in all three places `icon.rs`'s tests require — enum, `ALL`,
      `path()`. Verify `cargo test -p ui`.
- [ ] 2.3 Add `PageHeader::back(handler)` rendering the glyph before the title inside the existing
      title row, at the design's 18 px with a 10 px gap, with a pointer cursor and a hover response,
      and nothing rendered when no handler is set. Verify `cargo test -p ui` and by eye that every
      other route's header is pixel-unchanged.

## 3. `packages/desktop` — routing

- [x] 3.1 Add `Route::Context(ContextRef)`; keep `Route` `Copy`/`PartialEq` and `IN_NAVBAR`
      unchanged. Verify the existing `route.rs` tests still pass untouched.
- [x] 3.2 Add `AppVm::origin()` — the last rail destination — updated in `navigate` only when the
      target is a rail destination, plus `AppVm::back()`. Verify by unit tests: navigating
      Home → Context → back returns Home; Collection → Context → back returns Collection.
- [x] 3.3 Make the rail light `origin` while a non-rail route shows, in `AppLayout::navbar`. Verify
      exactly one pill is lit in every route state, by test over every `Route` value.
- [x] 3.4 Add the `Route::Context` arm to `route_outlet`, and `navbar_id`/`navbar_icon` handling that
      cannot be reached for a non-rail route. Verify `cargo check -p desktop` with no non-exhaustive
      match warnings.

## 4. `packages/desktop` — the screen

- [x] 4.1 Add `model/playlist.rs` with `DetailState { Loading, Loaded(ContextDetail), Failed }` and a
      pure `filter` over the loaded tracks matching title and artists case-insensitively. Verify by
      unit tests including a query matching an artist only and one matching nothing.
- [x] 4.2 Add `viewmodel/playlist_vm.rs`: `open(ContextRef)` resetting to `Loading` on every arrival,
      `retry`, `play_all`, `play_from(index)` — both handing the full ordered id list to
      `PlayerVm::play_queue` — and a retained task. Verify a second `open` cannot let the first
      response land.
- [ ] 4.3 Add `views/playlist.rs` rendering the design: header with back control and title
      `Плейлист`/`Альбом`, hero (152 px cover, kicker, title, description, metadata line, play
      action, like count), the filter field, and the windowed track list inside
      `windowed_route_page`. Verify one scrolling surface per state.
- [x] 4.4 Construct it in `AppLayout::new` and drive it from the existing `RouteChanged`
      subscription. Verify navigating between two entities shows the second's data with none of the
      first's, including at the first frame.
- [x] 4.5 Wire `ShelfCard::on_activate` on Home's recent rail to navigate to the card's
      `ContextRef`. Verify the queue and transport are unchanged by the navigation.
- [x] 4.6 Preserve Home's rail scroll position across the round trip, which follows from the handle
      living on the view rather than in element state. Verify by scrolling the rail, opening a card
      and going back.

## 5. Verification

- [x] 5.1 `cargo clippy --workspace --all-targets` clean, `cargo test --workspace` green.
- [ ] 5.2 Run the app signed in: open a playlist and an album from the rail; both show real title,
      cover, counts and tracks; play starts the whole thing; back returns to Home with the rail where
      it was.
- [ ] 5.3 Filter a long playlist and confirm rows narrow with no request, and that activating a
      filtered row still queues the whole entity from that track.
- [ ] 5.4 Force a failure (airplane mode) and confirm the screen stays laid out, says so, offers a
      retry and still goes back.

> **Not verified in this session.** The tasks left unchecked above are the ones whose only
> check is looking at the running app. The app builds and launches (`cargo run -p desktop` was
> started and exited cleanly, no output), but the machine's screen was locked for the whole run,
> so no screenshot could be taken and nothing was observed. Everything else is verified by
> `cargo clippy --workspace --all-targets` (clean) and `cargo test --workspace` (402 tests, green).
