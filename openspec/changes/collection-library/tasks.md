## 1. `ymapi` wrappers

- [ ] 1.1 Add `YMApi::tracks(&self, track_ids: &[String]) -> Result<Vec<TrackSummary>, ApiError>` wrapping `YandexMusicClient::get_tracks(&GetTracksOptions::new(..))`, dispatched through `runtime::run` like every other method; verify `cargo check -p ymapi`
- [ ] 1.2 Reorder the batch results to the requested id order inside the wrapper and drop ids the service did not answer for; verify with a new unit test `tracks_are_returned_in_the_requested_order` in `packages/ymapi/src/client.rs`, run by `cargo test -p ymapi`
- [ ] 1.3 Add `YMApi::unlike_track(&self, track_id: &str) -> Result<(), ApiError>` wrapping `remove_liked_tracks(&RemoveLikedTracksOptions::new(uid, [track_id]))`, guarded by `require_account()` and by the cached `Auth::Account { uid: Some(..) }` exactly as `liked_track_ids()` is, discarding the returned revision; verify `cargo check -p ymapi`
- [ ] 1.4 Extend the existing `account_bound_requests_are_refused_without_reaching_the_network` test with `unlike_track`, asserting `ApiError::RequiresAccount` while anonymous; verify `cargo test -p ymapi`
- [ ] 1.5 Confirm by review that no method added here names an endpoint absent from the vendored `yandex-music` 0.7.0 crate, and that `collection_sync`, `get_albums`, `get_artist`, `get_playlists` and `add_liked_tracks` remain unwrapped; verify by grepping `packages/ymapi/src` for each of those five names and finding zero hits
- [ ] 1.6 Export nothing new from `packages/ymapi/src/lib.rs` beyond what already exists — both wrappers are methods on the exported `YMApi`; verify `cargo check --workspace`

## 2. Model layer (framework-free)

- [ ] 2.1 Replace `CollectionSection` in `packages/desktop/src/model/collection.rs` with `CollectionTab { Tracks, Albums, Playlists, Artists }`, `ALL` in design order, and `label()` returning `"Треки"`, `"Альбомы"`, `"Плейлисты"`, `"Артисты"`; verify `cargo check -p desktop`
- [ ] 2.2 Add `CollectionTab::requires_account()` (true only for `Tracks`) and `is_implemented()` (true only for `Tracks`), plus the provisional subtitle per tab (`"Альбомы появятся позже"`, `"Плейлисты появятся позже"`, `"Артисты появятся позже"`); verify with unit tests in the same file, run by `cargo test -p desktop`
- [ ] 2.3 Confirm `model/collection.rs` imports neither `gpui` nor `gpui_component`; verify by grepping the file for `gpui` and finding zero hits
- [ ] 2.4 Add `packages/desktop/src/model/track_count.rs` with the Russian pluralisation: teens `11..=14` → `треков`, else last digit `1` → `трек`, else last digit `2..=4` → `трека`, else `треков`, formatted as `"{n} {noun}"`; verify `cargo check -p desktop`
- [ ] 2.5 Add a table-driven unit test `the_count_agrees_with_the_number` covering `0..=200` and `1000..=1015`, asserting `128 → "128 треков"`, `1 → "1 трек"`, `2 → "2 трека"`, `11 → "11 треков"`, `111 → "111 треков"`, `21 → "21 трек"`, `22 → "22 трека"`; verify `cargo test -p desktop`
- [ ] 2.6 Add `LibraryState { Idle, Loading, Loaded { ids, rows }, Failed { reason } }` to the model layer with helpers for "has playable rows" and "shows a count"; verify with unit tests asserting `Loaded { ids: [], .. }` is empty rather than failed, run by `cargo test -p desktop`

## 3. `CollectionVm`

- [ ] 3.1 Turn `CollectionVm` into a stateful entity holding the selected `CollectionTab`, a `LibraryState`, and a retained `Task` handle; delete `sections(signed_in)`; verify `cargo check -p desktop`
- [ ] 3.2 Add the command `select_tab(tab, cx)` that assigns, calls `cx.notify()`, and does nothing when the tab is already selected; verify with the headless test `tab_selection_is_observable_and_notifies` under `cargo test -p desktop`
- [ ] 3.3 Add `load_tracks(session, cx)` which spawns one task that calls `account()` first, then `liked_track_ids()`, then `tracks()` in batches of 100, applying each batch back onto the ViewModel and notifying; store the task handle on the ViewModel so it is not cancelled; verify `cargo check -p desktop`
- [ ] 3.4 Confirm by review that `load_tracks` never calls `liked_track_ids()` before `account()`, since the uid is unknown until account status is read and the call would return `ApiError::RequiresAccount` for a signed-in user; verify with the headless test `the_load_reads_the_account_before_the_library` under `cargo test -p desktop`
- [ ] 3.5 Set `LibraryState::Loading` and notify **before** the first await, so the pending form is visible rather than appearing only after the network answers; verify with the headless test `loading_is_observable_before_the_first_await` under `cargo test -p desktop`
- [ ] 3.6 Record any failure as `LibraryState::Failed { reason }` with no `unwrap` on the error path, and add `retry(cx)` re-running `load_tracks` from the account read; verify with the headless test `a_failed_load_is_a_state_not_a_panic` under `cargo test -p desktop`
- [ ] 3.7 Add `unlike(track_id, cx)` that removes the row and decrements the count optimistically, then calls `YMApi::unlike_track`, restoring the row at its original index and recording `"Не удалось убрать трек из коллекции"` on failure; verify with the headless test `a_failed_unlike_restores_the_row_at_its_index` under `cargo test -p desktop`
- [ ] 3.8 Add `clear(cx)` returning `LibraryState` to `Idle` and dropping ids and rows, called when the session leaves `Authenticated`; verify with the headless test `signing_out_clears_the_loaded_library` under `cargo test -p desktop`
- [ ] 3.9 Confirm `CollectionVm` does not implement `Render` and produces no elements; verify by grepping `packages/desktop/src/viewmodel/collection_vm.rs` for `impl Render` and finding zero hits
- [ ] 3.10 Confirm every command that mutates observable state calls `cx.notify()` in the same method; verify with the headless test `every_collection_command_repaints` under `cargo test -p desktop`

## 4. Player command

- [ ] 4.1 Add one command to `PlayerVm` taking the ordered queue of track ids and a start index, setting the current track to the id at that index and putting the transport into its playing state; verify `cargo check -p desktop`
- [ ] 4.2 Make the command a no-op when the queue is empty or the index is out of range, rather than panicking; verify with the headless test `the_player_queue_command_ignores_an_empty_queue` under `cargo test -p desktop`
- [ ] 4.3 Confirm the command produces no audio and touches nothing but player state — no decoder, no output device, no stream request; verify by grepping the diff for `rodio`, `cpal`, `symphonia` and finding zero hits
- [ ] 4.4 Confirm the command lives on the ViewModel and notifies, and that the Collection view only calls it; verify with the headless test `activating_a_row_sets_the_player_queue` under `cargo test -p desktop`

## 5. Toolbar

- [ ] 5.1 Render the toolbar as the first child of the Collection scroll area: `h_flex gap 21, justify space_between`; verify `cargo check -p desktop`
- [ ] 5.2 Render the tab row `h_flex gap 4` with four tabs in design order, each padding [7,12] radius 8, each with a stable `.id(..)` and an `on_click` routed to `select_tab`; verify `cargo check -p desktop`
- [ ] 5.3 Style the active tab `surface-raise` with its label 13/600 `text-primary`, and idle tabs `transparent` with labels 13/normal `text-secondary`; verify by named manual check **Toolbar A** in `cargo run -p desktop`: the active tab is a filled pill, not only a darker label, in both light and dark themes
- [ ] 5.4 Render the actions cluster `h_flex gap 12` with the count 12/normal `text-tertiary` then the Play-All pill — fill `accent`, radius 20, padding [8,15], gap 7, icon `play` 13, label 13/600 `"Слушать всё"`; verify by named manual check **Toolbar B** in `cargo run -p desktop`: the pill reads `Слушать всё` beside a filled count such as `128 треков`
- [ ] 5.5 Set `text_color` on the `play` glyph's own `svg()` element, since an svg with no colour of its own paints nothing; verify by named manual check **Toolbar C** in `cargo run -p desktop`: the play glyph is visible inside the yellow pill
- [ ] 5.6 Omit the whole actions cluster whenever the visible tab has no playable rows, with no dimmed or disabled variant drawn; verify with the headless test `the_actions_cluster_is_absent_without_playable_rows` under `cargo test -p desktop`

## 6. Track list

- [ ] 6.1 Render loaded tracks as a `v_flex` of full-width TrackRows using the widget defined by `home-feed`, passing title, artists, duration and liked state; verify `cargo check -p desktop`
- [ ] 6.2 Confirm the row geometry matches §4.3 — gap 14, padding [7,10], radius 8, cover 40 radius 6, title 13/500, artist 12/normal `text-tertiary`, `heart` 16, duration 12/normal; verify by named manual check **List A** in `cargo run -p desktop` against the design's eight Collection rows: `Хмурый`/`Лауд` 3:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52, `Полночь`/`Три дня дождя` 3:07, `Пыль`/`Свидание с Москвой` 3:38, `Сентябрь`/`Мальбэк, Сюзанна` 4:02, `Гроза`/`Цветы и сны` 2:47, `Стёкла`/`Фейс` 3:16
- [ ] 6.3 Give the meta column `min_w_0()` so a long Russian title shrinks instead of pushing the duration off the row; verify by named manual check **List B** in `cargo run -p desktop`: `Свидание с Москвой` at a narrow window keeps the like icon and the duration on the row
- [ ] 6.4 Fill the row with `hover-overlay` on hover, using a stable `.id(..)`; verify by named manual check **List C** in `cargo run -p desktop`: hovering a row tints it in both themes
- [ ] 6.5 Route row activation to the player command with the full ordered id list and the row's index, and additionally call `SessionVm::evaluate_playback` for that track so the guest preview constraint reaches the player surface; verify with the headless test `activating_a_row_evaluates_playback_capability` under `cargo test -p desktop`
- [ ] 6.6 Route the heart to `CollectionVm::unlike`; verify by named manual check **List D** in `cargo run -p desktop` with a signed-in account: the row leaves the list, the count drops by one, and the track is gone after a restart
- [ ] 6.7 Render covers exactly as the Home TrackRow does — no Collection-only cover path, no per-call-site flag on the widget; verify by grepping `packages/desktop/src/views/collection.rs` for `cover_uri` and confirming any hit is data passed to the shared widget rather than an image element built here

## 7. Provisional tabs

- [ ] 7.1 Render `Альбомы`, `Плейлисты` and `Артисты` as a two-line block: `"Раздел ещё не готов"` 13/500 `text-primary` above the tab's own subtitle 12/normal `text-tertiary`; verify `cargo check -p desktop`
- [ ] 7.2 Confirm no request of any kind is issued for these three tabs in either session state; verify with the headless test `unimplemented_tabs_issue_no_request` under `cargo test -p desktop`
- [ ] 7.3 Confirm none of the three reuses the empty-collection copy and none reads as a failure; verify with the headless test `unimplemented_tabs_are_not_presented_as_empty` under `cargo test -p desktop`, asserting the rendered copy contains `"ещё не готов"` and contains neither `"пока нет"` nor `"Не удалось"`
- [ ] 7.4 Confirm the three render identically for anonymous and authenticated sessions; verify with the headless test `unimplemented_tabs_do_not_depend_on_the_session` under `cargo test -p desktop`

## 8. States and session behaviour

- [ ] 8.1 Render `LibraryState::Loading` as `"Загружаем треки"`; verify by named manual check **State A** in `cargo run -p desktop`: opening Collection signed in shows the loading line before the rows
- [ ] 8.2 Render an empty loaded collection as `"В коллекции пока нет треков"` with `"Отмечайте треки сердечком, чтобы они появились здесь"`, and offer no retry there; verify with the headless test `an_empty_collection_reads_differently_from_a_failure` under `cargo test -p desktop`
- [ ] 8.3 Render `LibraryState::Failed` as `"Не удалось загрузить коллекцию"` with a `"Повторить"` action wired to `retry`, leaving the tab row and the rest of the app usable; verify by named manual check **State B** in `cargo run -p desktop`: disable networking, open Collection signed in, confirm the failure line and that `Повторить` re-runs the load once networking returns
- [ ] 8.4 Render the anonymous `Треки` body as `"Войдите, чтобы увидеть свою коллекцию"` with a `"Войти"` action opening the sign-in surface; verify by named manual check **State C** in `cargo run -p desktop`: launch with no token, open Collection, confirm the invitation and that `Войти` opens sign-in
- [ ] 8.5 Issue no account-bound request while the session is `Anonymous`; verify with the headless test `an_anonymous_collection_issues_no_request` under `cargo test -p desktop`
- [ ] 8.6 Run `load_tracks` on the transition into `Authenticated` so the list fills with no manual refresh and no re-navigation; verify by named manual check **State D** in `cargo run -p desktop`: sign in with Collection already open and confirm the list appears in place
- [ ] 8.7 Call `clear` on the transition out of `Authenticated`; verify with the headless test `signing_out_clears_the_loaded_library` under `cargo test -p desktop` and by named manual check **State E** in `cargo run -p desktop`: sign out with Collection open and confirm no previous-account track remains visible
- [ ] 8.8 Confirm every string introduced here matches `design.md`'s copy table character for character, including `ё`; verify by grepping `packages/desktop/src` for each of `"Загружаем треки"`, `"В коллекции пока нет треков"`, `"Не удалось загрузить коллекцию"`, `"Повторить"`, `"Войдите, чтобы увидеть свою коллекцию"`, `"Войти"`, `"Раздел ещё не готов"` and finding exactly one definition each

## 9. Scroll semantics and dead code

- [ ] 9.1 Keep one `ScrollHandle` render-local on the Collection view and reset its offset to the top on every `select_tab`; verify by named manual check **Scroll A** in `cargo run -p desktop`: scroll deep into `Треки`, click `Альбомы`, confirm the tab row is visible immediately
- [ ] 9.2 Leave the offset untouched when a metadata batch arrives or a row is unliked; verify by named manual check **Scroll B** in `cargo run -p desktop`: scroll into the list, unlike a row, confirm the view does not jump
- [ ] 9.3 Reset the offset to the top whenever the tracks list is loaded again — retry, sign-in, sign-out; verify by named manual check **Scroll C** in `cargo run -p desktop`
- [ ] 9.4 Delete `packages/desktop/src/features/favorites/` and its re-export from `features/mod.rs`; verify `cargo check -p desktop` with no unused-import warnings
- [ ] 9.5 Confirm no reference to `CollectionSection` or `CollectionVm::sections` remains; verify by grepping `packages/desktop/src` for both names and finding zero hits
- [ ] 9.6 Rewrite the existing headless test `collections_renders_in_both_session_states` against the tab layout, keeping it as the guard that Collection renders in both session states; verify `cargo test -p desktop`

## 10. Verification

- [ ] 10.1 `cargo check --workspace` passes
- [ ] 10.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 10.3 `cargo test --workspace` passes, including every headless test named in sections 3 to 9
- [ ] 10.4 Run `cargo run -p desktop` signed out and walk all four tabs: confirm the toolbar is identical to the signed-in one, `Треки` shows the invitation, and the other three show the provisional block
- [ ] 10.5 Run `cargo run -p desktop` signed in against a real account and confirm the liked tracks render, the count reads correctly for that account's real number, and `Слушать всё` puts the first track into the player bar with no sound
- [ ] 10.6 Confirm in both themes that every colour used comes from a token in §1 and that no disabled or dimmed variant was invented; verify by named manual check **Theme A** in `cargo run -p desktop`, switching theme with Collection open
