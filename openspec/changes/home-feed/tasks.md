## 1. API wrappers in `packages/ymapi`

- [ ] 1.1 Add `ShelfEntry { id, title, subtitle: Option<String>, cover_uri: Option<String> }` as a `ymapi`-owned type, with `subtitle` optional because `Playlist.description` is; verify `cargo check -p ymapi`
- [ ] 1.2 Add `YMApi::shelf_entries()` wrapping `get_landing` with `[LandingType::PersonalPlaylists]`, reducing `Landing.blocks[].entities[].data` to `Vec<ShelfEntry>` and skipping entities it cannot reduce rather than failing the call; verify `cargo check -p ymapi`
- [ ] 1.3 Call `require_account()` at the top of `shelf_entries()` so no `landing3` request is issued while anonymous; verify with a unit test in `packages/ymapi/src/client.rs` asserting `Err(ApiError::RequiresAccount)` from an anonymous client without reaching the network, run by `cargo test -p ymapi`
- [ ] 1.4 Add `YMApi::wave_tracks()` wrapping `get_station_tracks` for station id `user:onyourwave` with `settings2` set, mapping `StationTracks.sequence[].track` through the existing `From<&Track> for TrackSummary`; verify `cargo check -p ymapi`
- [ ] 1.5 Call `require_account()` at the top of `wave_tracks()`; verify with a unit test asserting `Err(ApiError::RequiresAccount)` from an anonymous client, run by `cargo test -p ymapi`
- [ ] 1.6 Confirm by review that neither wrapper deserialises `Rotor`, `LandingWave` or `BlockData` — each models fields as required that the service may omit; verify by grepping `packages/ymapi/src` for `Rotor`, `LandingWave` and `BlockData` and finding no hit outside a comment
- [ ] 1.7 Delete `YMApi::landing_block_count()` and its test rather than deprecating it; verify `cargo test -p ymapi` passes and `grep -r landing_block_count packages/` returns nothing
- [ ] 1.8 Confirm no package outside `ymapi` imports `yandex_music`; verify with `grep -r yandex_music packages/desktop packages/ui` returning zero hits

## 2. Shared widgets in `packages/ui`

- [ ] 2.1 Add `ShelfCard` as a `RenderOnce` struct deriving `IntoElement`: `v_flex gap 10`, cover square at `radius-l 12` filled with its tint or `cover-placeholder`, text `v_flex gap 2` with title 13/600 `text-primary` and optional subtitle 12/normal `text-tertiary`; verify `cargo check -p ui`
- [ ] 2.2 Give `ShelfCard` a builder API taking title, optional subtitle, cover tint, a provisional flag and a stable id, plus one activation callback; confirm by review it accepts no ViewModel entity and imports no ViewModel type, as `app-state` requires of `packages/ui`
- [ ] 2.3 Add `TrackRow` as a `RenderOnce` struct: `h_flex gap 14, padding [7,10], radius-m 8, items center`, fill `transparent`, cover 40×40 at `radius-s`, meta `v_flex gap 1` (title 13/500 `text-primary`, artist 12/normal `text-tertiary`), `heart` icon 16 `text-tertiary`, duration 12/normal `text-tertiary`; verify `cargo check -p ui`
- [ ] 2.4 Give `TrackRow` two separate callbacks — activate the row and toggle the like — so the heart is clickable without starting the track; verify with a headless test `the_like_control_does_not_activate_the_row` in `packages/desktop/src/headless.rs`, run by `cargo test -p desktop`
- [ ] 2.5 Put `min_w_0()` on the meta column of `TrackRow` and on the text column of `ShelfCard`, and on neither the cover nor the trailing elements; verify by running `cargo run -p desktop` and confirming a long title shrinks rather than pushing the duration out of the row
- [ ] 2.6 Give both widgets a `hover-overlay` fill on hover, with no transition and no animation; verify by running `cargo run -p desktop` and hovering a card and a row
- [ ] 2.7 Give both widgets a stable `.id(..)` derived from the item rather than from the loop index, since interactivity needs one; verify by review that no id is built from an enumeration counter
- [ ] 2.8 Confirm every `svg()` in both widgets sets its own `text_color`, since an SVG without one rasterises to an alpha mask and paints nothing; verify `cargo run -p desktop` shows the `heart` glyph in each row
- [ ] 2.9 Export both from `packages/ui/src/lib.rs`; verify `cargo check --workspace`

## 3. Home ViewModel

- [ ] 3.1 Add `HomeVm` in `packages/desktop/src/viewmodel/`, not implementing `Render`, holding the shelf source state, the wave-request state and the retained task handles; verify `cargo check -p desktop`
- [ ] 3.2 Model each fetchable section as one state enum with placeholder, loading, loaded and failed arms, so "loading and failed at once" is unrepresentable; confirm by review that no section is modelled as a `bool` plus an `Option` plus an error field
- [ ] 3.3 Add the six designed placeholder shelf cards as a model constant with the exact titles, subtitles and tints from `design/ym-app-design.md` §4.2; verify with a unit test `the_designed_shelf_cards_match_the_design` in the model module asserting all six titles, subtitles and tints, run by `cargo test -p desktop`
- [ ] 3.4 Add the four designed placeholder recent rows as a model constant with the exact titles, artists and durations from §4.3; verify with a unit test `the_designed_recent_rows_match_the_design`, run by `cargo test -p desktop`
- [ ] 3.5 Add a `load_shelf` command that starts the fetch, stores the task handle, applies the result back onto `HomeVm` and calls `cx.notify()`; confirm by review that the view never `await`s and never writes state from a task
- [ ] 3.6 Map `ApiError::RequiresAccount` to the placeholder state rather than the failed state, so no retry is offered for something signing in resolves; verify with a headless test `requires_account_renders_as_placeholder_not_failure`, run by `cargo test -p desktop`
- [ ] 3.7 Implement the shelf precedence — authenticated and loaded gives the real entities, everything else gives the six designed cards, and real entities are never topped up to six; verify with a headless test `the_shelf_never_mixes_real_entities_with_placeholders`, run by `cargo test -p desktop`
- [ ] 3.8 Record a failed fetch as a state and never unwrap on the error path; verify with a headless test `a_failed_shelf_fetch_is_a_state_and_falls_back_to_placeholders`, run by `cargo test -p desktop`
- [ ] 3.9 Add a `retry_shelf` command that returns the section to loading and does not accumulate notices when it fails again; verify with a headless test `retrying_a_failed_shelf_does_not_accumulate_state`, run by `cargo test -p desktop`
- [ ] 3.10 Add a `play_wave` command branching on the session: authenticated calls `wave_tracks()` and sets the first track on the player ViewModel; anonymous issues no request and routes to sign-in; verify with a headless test `play_wave_issues_no_request_while_anonymous`, run by `cargo test -p desktop`
- [ ] 3.11 Confirm `HomeVm` reads the session and player ViewModels rather than copying their state; verify by review that it holds no session field and no play-state field

## 4. Wave hero

- [ ] 4.1 Build the hero container at `h 126`, `radius-l 12`, gradient `hero-a → hero-b` at 270°, clipped; verify by running `cargo run -p desktop` and comparing against §4.1
- [ ] 4.2 Add the hero copy block `v_flex gap 12, padding [0,24], justify center` with `"Моя волна"` 26/700 and `"Бесконечный поток, который подстраивается под вас"` 13/normal `text-secondary`; verify with `cargo run -p desktop` that both strings are exact, including ё
- [ ] 4.3 Add the actions row `h_flex gap 10` with the play pill — fill `accent`, radius 20, padding [9,16], gap 7, icon `play` 14, label `"Слушать"` 13/600; verify with `cargo run -p desktop`
- [ ] 4.4 Add the two chips `"Под настроение"` and `"По жанру"` — fill `chip-surface`, 1px `border-hairline`, radius 20, padding [8,13], label 12/normal; verify with `cargo run -p desktop`
- [ ] 4.5 Add the hero art 126×126 with the `#FFD02B → #FFEFA8` gradient at 135° and a centred `audio-lines` glyph 52 at `#1A1A1ACC`, drawn as a background gradient on the div rather than an SVG, since `svg()` discards colour in the file; verify with `cargo run -p desktop`
- [ ] 4.6 Wire `"Слушать"` to `play_wave`; run `cargo run -p desktop` signed out and confirm it opens sign-in with a one-sentence reason, is not disabled, and issues no request
- [ ] 4.7 Run `cargo run -p desktop` signed in and confirm `"Слушать"` shows an in-flight form on the hero and then puts a track in the player bar
- [ ] 4.8 Make the two chips visibly provisional and inert; run `cargo run -p desktop`, activate each, and confirm nothing changes and no error or notification appears
- [ ] 4.9 Confirm the hero clips its own content with `overflow_hidden` rather than relying on any stacking or sticky behaviour, since GPUI has neither z-index nor `position: sticky`; verify by review

## 5. Shelf `"Собрано для вас"`

- [ ] 5.1 Build the shelf as `v_flex gap 12` with a header carrying `"Собрано для вас"` 15/700 and a trailing `"Все"` 12/normal `text-secondary`; verify with `cargo run -p desktop`
- [ ] 5.2 Build the card row as `h_flex gap 20, justify space_between` of six `ShelfCard`s at `w 140`, with no CSS grid — every shelf is an `h_flex` with `gap`; verify by review and by `cargo run -p desktop` at the designed 1100×720 window
- [ ] 5.3 Render placeholder cards with a visible provisional marking that does not read as a failure; run `cargo run -p desktop` signed out and confirm the marking is present and reads as "not yet real" rather than "something broke"
- [ ] 5.4 Wire card activation to report identity to `HomeVm`, and make a placeholder card report that it is provisional rather than starting playback of content that does not exist; verify with a headless test `activating_a_placeholder_card_starts_nothing`, run by `cargo test -p desktop`
- [ ] 5.5 Run `cargo run -p desktop` signed in and confirm the six cards carry the account's own landing titles with no provisional marking and no designed placeholder mixed in
- [ ] 5.6 Simulate a failed shelf fetch and confirm in `cargo run -p desktop` that the shelf falls back to placeholders, offers a retry, and leaves the hero and the recent section usable
- [ ] 5.7 Confirm `"Все"` renders in both session states; verify with `cargo run -p desktop` signed out and signed in

## 6. `"Недавно прослушанное"`

- [ ] 6.1 Add the section title `"Недавно прослушанное"` 15/700; verify with `cargo run -p desktop`
- [ ] 6.2 Build the two columns as `h_flex gap 21` of two `v_flex`, each with two `TrackRow`s — no CSS grid; verify by review and with `cargo run -p desktop`
- [ ] 6.3 Populate with the four designed rows: `Хмурый`/`Лауд` 1:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52, `Полночь`/`Три дня дождя` 3:07; verify by the unit test from 3.4 and by `cargo run -p desktop`
- [ ] 6.4 Mark the rows provisional and render them identically in both session states; verify with `cargo run -p desktop` signed out and signed in
- [ ] 6.5 Confirm no request is issued for a queue, chart, landing block or search result to stand in for play history; verify by grepping `packages/desktop/src` for `get_queue`, `PlayContexts` and `shelf_entries` inside the recent-section code and finding nothing
- [ ] 6.6 Wire row activation to set the player's current track; verify with a headless test `activating_a_recent_row_sets_the_current_track`, run by `cargo test -p desktop`
- [ ] 6.7 Confirm activation produces no sound and that this is not reported as a failure; run `cargo run -p desktop`, activate a row, and confirm the player bar updates with no error

## 7. Covers

- [ ] 7.1 Render every cover on Home as a flat fill or gradient drawn by the app, never a fetched image; verify by grepping `packages/desktop/src/views/home.rs` and the two new `packages/ui` widgets for `img(` and finding no remote source
- [ ] 7.2 Carry `cover_uri` through `ShelfEntry` and `TrackSummary` without resolving it into a request; verify by review that no code substitutes the `%%` size placeholder
- [ ] 7.3 Use the six designed tints for the placeholder cards and `cover-placeholder` for anything without a designed tint; verify with `cargo run -p desktop`

## 8. Wiring Home

- [ ] 8.1 Replace the nine-line `views/home.rs` placeholder with the three sections in a `v_flex gap 19` inside the content card's scroll area; verify `cargo check -p desktop`
- [ ] 8.2 Start `load_shelf` from a ViewModel command rather than from `render`, since a redraw requested during the draw phase is discarded; confirm by review that `render` mutates nothing and requests no redraw
- [ ] 8.3 Confirm Home paints all three sections before any request settles; verify with a headless test `home_renders_all_three_sections_before_any_fetch_settles`, run by `cargo test -p desktop`
- [ ] 8.4 Confirm the section order is hero, shelf, recent in both session states; verify with `cargo run -p desktop` signed out and signed in
- [ ] 8.5 Confirm signing in while Home is open updates the shelf and the hero with no re-navigation; verify with a headless test `signing_in_while_home_is_open_updates_the_feed`, run by `cargo test -p desktop`
- [ ] 8.6 Confirm every retained task handle is stored on `HomeVm`, since a dropped `Task` cancels the work; verify by review that no spawn result is bound to `_`

## 9. Verification

- [ ] 9.1 `cargo check --workspace` passes
- [ ] 9.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 9.3 `cargo test --workspace` passes
- [ ] 9.4 Run `cargo run -p desktop` with no stored token and confirm Home shows the hero, six marked placeholder cards and four marked placeholder rows, with no blank area and no error
- [ ] 9.5 Run `cargo run -p desktop` with a stored token and confirm the shelf shows the account's own landing entities while the hero and the recent section are unchanged in layout
- [ ] 9.6 Run `cargo run -p desktop` with networking disabled and confirm Home settles into its placeholder and failed forms rather than hanging in a pending state
- [ ] 9.7 Compare the running app against `design/ym-app-design.md` §4 value by value — `h 126`, radius 12, the two gradients, gap 19 / 20 / 21 / 12 / 10, and the type sizes 26/700, 15/700, 13/600, 13/500 and 12/normal — and record any deviation; there is no snapshot or pixel test, so this check is manual and it is the only thing that covers these values
- [ ] 9.8 Confirm every Russian string on the screen matches §4 exactly, including ё in `"Обновлён сегодня"`
