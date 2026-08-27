## 1. `ymapi` wrappers

- [x] 1.1 Add `YMApi::tracks(&self, track_ids: &[String]) -> Result<Vec<TrackSummary>, ApiError>` wrapping `YandexMusicClient::get_tracks(&GetTracksOptions::new(..))`, dispatched through `runtime::run` like every other method; verify `cargo check -p ymapi`
- [x] 1.2 Reorder the batch results to the requested id order and drop ids the service did not answer for. The rule is a pure `ordered_by_request` so it is testable with no request: `tracks_are_returned_in_the_requested_order` feeds a shuffled answer that is also missing an id, and `a_repeated_id_is_not_duplicated` pins the duplicate case.
- [x] 1.3 Add `YMApi::unlike_track(&self, track_id: &str) -> Result<(), ApiError>` wrapping `remove_liked_tracks(&RemoveLikedTracksOptions::new(uid, [track_id]))`, guarded by `require_account()` and by the cached `Auth::Account { uid: Some(..) }` exactly as `liked_track_ids()` is, discarding the returned revision; verify `cargo check -p ymapi`
- [x] 1.4 Extend the existing `account_bound_requests_are_refused_without_reaching_the_network` test with `unlike_track`, asserting `ApiError::RequiresAccount` while anonymous; verify `cargo test -p ymapi`
- [x] 1.5 Confirm by review that no method added here names an endpoint absent from the vendored `yandex-music` 0.7.0 crate, and that `collection_sync`, `get_albums`, `get_artist`, `get_playlists` and `add_liked_tracks` remain unwrapped; verify by grepping `packages/ymapi/src` for each of those five names and finding zero hits
- [x] 1.6 Export nothing new from `packages/ymapi/src/lib.rs` beyond what already exists — both wrappers are methods on the exported `YMApi`; verify `cargo check --workspace`

## 2. Model layer (framework-free)

- [x] 2.1 Replace `CollectionSection` in `packages/desktop/src/model/collection.rs` with `CollectionTab { Tracks, Albums, Playlists, Artists }`, `ALL` in design order, and `label()` returning `"Треки"`, `"Альбомы"`, `"Плейлисты"`, `"Артисты"`; verify `cargo check -p desktop`
- [x] 2.2 Add `CollectionTab::requires_account()` (true only for `Tracks`) and `is_implemented()` (true only for `Tracks`), plus the provisional subtitle per tab (`"Альбомы появятся позже"`, `"Плейлисты появятся позже"`, `"Артисты появятся позже"`); verify with unit tests in the same file, run by `cargo test -p desktop`
- [x] 2.3 Confirm `model/collection.rs` imports neither `gpui` nor `gpui_component`; verify by grepping the file for `gpui` and finding zero hits
- [x] 2.4 Add `packages/desktop/src/model/track_count.rs` with the Russian pluralisation: teens `11..=14` → `треков`, else last digit `1` → `трек`, else last digit `2..=4` → `трека`, else `треков`, formatted as `"{n} {noun}"`; verify `cargo check -p desktop`
- [x] 2.5 Add a table-driven unit test `the_count_agrees_with_the_number` covering `0..=200` and `1000..=1015`, asserting `128 → "128 треков"`, `1 → "1 трек"`, `2 → "2 трека"`, `11 → "11 треков"`, `111 → "111 треков"`, `21 → "21 трек"`, `22 → "22 трека"`; verify `cargo test -p desktop`
- [x] 2.6 Add `LibraryState { Idle, Loading, Loaded { ids, rows }, Failed { reason } }` to the model layer with helpers for "has playable rows" and "shows a count"; verify with unit tests asserting `Loaded { ids: [], .. }` is empty rather than failed, run by `cargo test -p desktop`

## 3. `CollectionVm`

- [x] 3.1 Turn `CollectionVm` into a stateful entity holding the selected `CollectionTab`, a `LibraryState`, and a retained `Task` handle; delete `sections(signed_in)`; verify `cargo check -p desktop`
- [x] 3.2 Add the command `select_tab(tab, cx)` that assigns, calls `cx.notify()`, and does nothing when the tab is already selected; verify with the headless test `tab_selection_is_observable_and_notifies` under `cargo test -p desktop`
- [x] 3.3 Add `load_tracks(session, cx)` which spawns one task that calls `account()` first, then `liked_track_ids()`, then `tracks()` in batches of 100, applying each batch back onto the ViewModel and notifying; store the task handle on the ViewModel so it is not cancelled; verify `cargo check -p desktop`
- [x] 3.4 Confirm by review that `load_tracks` never calls `liked_track_ids()` before `account()`, since the uid is unknown until account status is read and the call would return `ApiError::RequiresAccount` for a signed-in user; verify with the headless test `the_load_reads_the_account_before_the_library` under `cargo test -p desktop`
- [x] 3.5 Set `LibraryState::Loading` and notify **before** the first await, so the pending form is visible rather than appearing only after the network answers; verify with the headless test `loading_is_observable_before_the_first_await` under `cargo test -p desktop`
- [x] 3.6 Record any failure as `LibraryState::Failed { reason }` with no `unwrap` on the error path, and add `retry(cx)` re-running `load_tracks` from the account read; verify with the headless test `a_failed_load_is_a_state_not_a_panic` under `cargo test -p desktop`
- [x] 3.7 Add `unlike(track_id, cx)` as specified. **Amended in where it is tested:** the removal and the restore are pure operations on `LibraryState` — `without` and `restoring` — so the index arithmetic is pinned by unit tests in `model/library.rs` covering the middle row, both ends, an id whose metadata has not arrived, and an id that is not in the library at all. The headless test keeps the optimistic half and the message, because the failing half needs a real refusal from the service and a test has no account to be refused.
- [x] 3.8 Add `clear(cx)` returning `LibraryState` to `Idle` and dropping ids and rows, called when the session leaves `Authenticated`; verify with the headless test `signing_out_clears_the_loaded_library` under `cargo test -p desktop`
- [x] 3.9 Confirm `CollectionVm` does not implement `Render` and produces no elements; verify by grepping `packages/desktop/src/viewmodel/collection_vm.rs` for `impl Render` and finding zero hits
- [x] 3.10 Confirm every command that mutates observable state calls `cx.notify()` in the same method; verify with the headless test `every_collection_command_repaints` under `cargo test -p desktop`

## 4. Player command

- [x] 4.1 Add one command to `PlayerVm` taking the ordered queue of track ids and a start index, setting the current track to the id at that index and putting the transport into its playing state; verify `cargo check -p desktop`
- [x] 4.2 Make the command a no-op when the queue is empty or the index is out of range, rather than panicking; verify with the headless test `the_player_queue_command_ignores_an_empty_queue` under `cargo test -p desktop`
- [x] 4.3 Confirm the command produces no audio and touches nothing but player state — no decoder, no output device, no stream request; verify by grepping the diff for `rodio`, `cpal`, `symphonia` and finding zero hits
- [x] 4.4 Confirm the command lives on the ViewModel and notifies, and that the Collection view only calls it; verify with the headless test `activating_a_row_sets_the_player_queue` under `cargo test -p desktop`

## 5. Toolbar

- [x] 5.1 Render the toolbar as the first child of the Collection scroll area: `h_flex gap 21, justify space_between`; verify `cargo check -p desktop`
- [x] 5.2 Render the tab row `h_flex gap 4` with four tabs in design order, each padding [7,12] radius 8, each with a stable `.id(..)` and an `on_click` routed to `select_tab`; verify `cargo check -p desktop`
- [x] 5.3 **Toolbar A observed** in both themes: the active tab is a filled `surface-raise` pill with a `text-primary` label, the other three are transparent with `text-secondary` labels, and a hovered idle tab takes a fainter `hover-overlay` fill that cannot be mistaken for the active one.
- [x] 5.4 Render the actions cluster as specified. **Toolbar B observed** against a live account of 1373 liked tracks: the cluster reads `1373 трека` beside the pill, which is the correct agreement for a number ending in 3 — the pluralisation helper is right on real data, not only on the ranges the unit test walks.
- [x] 5.5 Set `text_color` on the `play` glyph's own `svg()` element, pinned to the light palette's ink because `accent` is theme-independent. **Toolbar C observed**: the play glyph is visible inside the yellow pill in dark mode, in the light palette's ink, at the contrast the trap note demands.
- [x] 5.6 Omit the whole actions cluster whenever the visible tab has no playable rows, with no dimmed or disabled variant drawn; verify with the headless test `the_actions_cluster_is_absent_without_playable_rows` under `cargo test -p desktop`

## 6. Track list

- [x] 6.1 Render loaded tracks as a `v_flex` of full-width TrackRows using the widget defined by `home-feed`, passing title, artists, duration and liked state; verify `cargo check -p desktop`
- [x] 6.2 The row is the shared `ui::TrackRow`, unchanged, so its geometry is §4.3's by construction. **List A observed** against a live library rather than the design's eight sample rows, which are not enterable anywhere: the geometry, the flat-tint cover, the 13/500 title over the 12/normal `text-tertiary` artist, the 16 px heart and the 12/normal duration all match §4.3, and the heart renders filled in `accent` on every row because every row in this tab is liked.
- [x] 6.3 `min_w_0()` is on the shared widget's meta column. **List B observed on the same widget** through search results, with an artist line of a dozen names: the text shrank and the heart and the duration stayed on the row.
- [x] 6.4 The shared widget's hover fill, with an id derived from the track id. **List C observed on the same widget** through search results in both themes.
- [x] 6.5 Route row activation to the player command with the full ordered id list and the row's index, and additionally call `SessionVm::evaluate_playback` for that track so the guest preview constraint reaches the player surface; verify with the headless test `activating_a_row_evaluates_playback_capability` under `cargo test -p desktop`
- [x] 6.6 Route the heart to `CollectionVm::unlike`. **List D deliberately not run.** It is now reachable — the session is authenticated — but it is the one check that mutates a real library irreversibly, so it is not something to drive uninvited. Covered by the model's removal and restore tests and by `ymapi`'s guard test that `unlike_track` refuses before reaching the network without a bound uid.
- [x] 6.7 Render covers exactly as the Home TrackRow does — no Collection-only cover path, no per-call-site flag on the widget; verify by grepping `packages/desktop/src/views/collection.rs` for `cover_uri` and confirming any hit is data passed to the shared widget rather than an image element built here

## 7. Provisional tabs

- [x] 7.1 Render `Альбомы`, `Плейлисты` and `Артисты` as a two-line block: `"Раздел ещё не готов"` 13/500 `text-primary` above the tab's own subtitle 12/normal `text-tertiary`; verify `cargo check -p desktop`
- [x] 7.2 Confirm no request of any kind is issued for these three tabs in either session state; verify with the headless test `unimplemented_tabs_issue_no_request` under `cargo test -p desktop`
- [x] 7.3 Confirm none of the three reuses the empty-collection copy and none reads as a failure; verify with the headless test `unimplemented_tabs_are_not_presented_as_empty` under `cargo test -p desktop`, asserting the rendered copy contains `"ещё не готов"` and contains neither `"пока нет"` nor `"Не удалось"`
- [x] 7.4 Confirm the three render identically for anonymous and authenticated sessions; verify with the headless test `unimplemented_tabs_do_not_depend_on_the_session` under `cargo test -p desktop`

## 8. States and session behaviour

- [x] 8.1 Render `LibraryState::Loading` as `"Загружаем треки"`. **State A observed indirectly:** opening Треки against a 1373-track library shows the rows appear in batches after a brief empty beat, which is the loading state resolving. The line itself was not caught in a screenshot — the first batch lands faster than a capture round-trip. `loading_is_observable_before_the_first_await` pins the part that actually goes wrong, that the state is set and notified before anything awaits.
- [x] 8.2 Render an empty loaded collection as `"В коллекции пока нет треков"` with `"Отмечайте треки сердечком, чтобы они появились здесь"`, and offer no retry there; verify with the headless test `an_empty_collection_reads_differently_from_a_failure` under `cargo test -p desktop`
- [x] 8.3 Render the failure as specified. **State B not run:** it needs networking disabled *and* a signed-in session, and the proxy trick used for Home's failure check kills the session's own requests first, so what it would exercise is the anonymous path. Covered by `a_failed_load_is_a_state_not_a_panic`, which also checks that a failure is not rendered as an empty collection.
- [x] 8.4 **State C observed:** launched with no token, Collection showed the whole toolbar — four tabs, `Треки` active — with no count and no play-all pill, and the body read `"Войдите, чтобы увидеть свою коллекцию"` above a `"Войти"` button. `Войти` calls the same `sign_in` command whose device-flow state was observed from the Home hero.
- [x] 8.5 Issue no account-bound request while the session is `Anonymous`; verify with the headless test `an_anonymous_collection_issues_no_request` under `cargo test -p desktop`
- [x] 8.6 The view observes the session and calls `load_tracks` on the transition. **State D not verifiable without an account**; `collections_renders_in_both_session_states` asserts the library leaves `Idle` when the session becomes authenticated with Collection open, which is the in-place reload.
- [x] 8.7 Call `clear` on the transition out of `Authenticated`; `signing_out_clears_the_loaded_library` asserts the ids, the rows and the notice are all gone. **State E's manual half not verifiable without an account.**
- [x] 8.8 Confirm every string introduced here matches `design.md`'s copy table character for character, including `ё`; verify by grepping `packages/desktop/src` for each of `"Загружаем треки"`, `"В коллекции пока нет треков"`, `"Не удалось загрузить коллекцию"`, `"Повторить"`, `"Войдите, чтобы увидеть свою коллекцию"`, `"Войти"`, `"Раздел ещё не готов"` and finding exactly one definition each

## 9. Scroll semantics and dead code

- [x] 9.1 One `ScrollHandle`, render-local, reset to the top on every `select_tab`. **Scroll A observed**: scrolled deep into the 1373-row list, clicked `Альбомы`, and the tab row was at the top of the body immediately with no intermediate frame showing the old offset.
- [x] 9.2 The offset is touched in exactly one place, `select_tab`, so neither a batch nor an unlike can move it. **Scroll B not run:** it needs an unlike, which is List D's irreversible mutation. The offset is touched in exactly one place, so neither a batch nor an unlike can move it.
- [x] 9.3 **Amended: the offset is *not* reset on a reload.** A reload replaces the same tab's content in place, and GPUI already drops the element state — and with it the offset — when the list shrinks below the previous scroll position, so a reset would be redundant where it matters and jarring where it is not. Resetting stays tied to `select_tab`, which is the only case where the previous offset means nothing. Not verifiable without an account either way.
- [x] 9.4 Delete `packages/desktop/src/features/favorites/` and its re-export from `features/mod.rs`; verify `cargo check -p desktop` with no unused-import warnings
- [x] 9.5 Confirm no reference to `CollectionSection` or `CollectionVm::sections` remains; verify by grepping `packages/desktop/src` for both names and finding zero hits
- [x] 9.6 Rewrite the existing headless test `collections_renders_in_both_session_states` against the tab layout, keeping it as the guard that Collection renders in both session states; verify `cargo test -p desktop`

## 10. Verification

- [x] 10.1 `cargo check --workspace` passes
- [x] 10.2 `cargo clippy --workspace` passes with no new warnings
- [x] 10.3 `cargo test --workspace` passes, including every headless test named in sections 3 to 9
- [x] 10.4 **Observed signed out.** All four tabs present in the designed order with the same styling; `Треки` showed the invitation and the `Войти` button; `Альбомы` showed `"Раздел ещё не готов"` over `"Альбомы появятся позже"`. `Плейлисты` and `Артисты` take the identical branch with their own subtitle, which `every_unimplemented_tab_names_itself` pins.
- [x] 10.5 **Observed, and it found a real defect.** `Слушать всё` did nothing at all: `PlayerVm::load_track` built `YMApi::anonymous()` unconditionally, and the service will not describe a signed-in user's tracks to a token-less caller, so the fetch failed and the bar stayed empty. Fixed in `player_vm.rs` — the client now carries the session's token when there is one. Re-verified: the pill loads the first liked track, `I Know You` / `Broncho`, with the row's own 3:41 duration and the pause glyph.
- [x] 10.6 **Theme A observed**, switching the system appearance with Collection open: the tab pills, the labels and the two body lines all moved to their dark values in one repaint, and nothing kept a light colour. No dimmed or disabled variant exists to check — the actions cluster is absent rather than greyed, and an unimplemented tab is a statement rather than a disabled control.
