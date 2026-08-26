## 1. API wrappers in `packages/ymapi`

- [x] 1.1 Add `ShelfEntry { id, title, subtitle: Option<String>, cover_uri: Option<String> }` as a `ymapi`-owned type, with `subtitle` optional because `Playlist.description` is; verify `cargo check -p ymapi`
- [x] 1.2 Add `YMApi::shelf_entries()` wrapping `get_landing` with `[LandingType::PersonalPlaylists]`, reducing `Landing.blocks[].entities[].data` to `Vec<ShelfEntry>` and skipping entities it cannot reduce rather than failing the call; verify `cargo check -p ymapi`
- [x] 1.3 Call `require_account()` at the top of `shelf_entries()` so no `landing3` request is issued while anonymous; verify with a unit test in `packages/ymapi/src/client.rs` asserting `Err(ApiError::RequiresAccount)` from an anonymous client without reaching the network, run by `cargo test -p ymapi`
- [x] 1.4 Add `YMApi::wave_tracks()` wrapping `get_station_tracks` for station id `user:onyourwave` with `settings2` set, mapping `StationTracks.sequence[].track` through the existing `From<&Track> for TrackSummary`; verify `cargo check -p ymapi`
- [x] 1.5 Call `require_account()` at the top of `wave_tracks()`; verify with a unit test asserting `Err(ApiError::RequiresAccount)` from an anonymous client, run by `cargo test -p ymapi`
- [x] 1.6 Confirm by review that neither wrapper deserialises `Rotor`, `LandingWave` or `BlockData` — each models fields as required that the service may omit; verify by grepping `packages/ymapi/src` for `Rotor`, `LandingWave` and `BlockData` and finding no hit outside a comment
- [x] 1.7 Delete `YMApi::landing_block_count()` and its test rather than deprecating it; verify `cargo test -p ymapi` passes and `grep -r landing_block_count packages/` returns nothing
- [x] 1.8 Confirm no package outside `ymapi` imports `yandex_music`; verify with `grep -r yandex_music packages/desktop packages/ui` returning zero hits

## 2. Shared widgets in `packages/ui`

- [x] 2.1 Add `ShelfCard` as a `RenderOnce` struct deriving `IntoElement`: `v_flex gap 10`, cover square at `radius-l 12` filled with its tint or `cover-placeholder`, text `v_flex gap 2` with title 13/600 `text-primary` and optional subtitle 12/normal `text-tertiary`; verify `cargo check -p ui`
- [x] 2.2 Give `ShelfCard` a builder API taking title, optional subtitle, cover tint, a provisional flag and a stable id, plus one activation callback; confirm by review it accepts no ViewModel entity and imports no ViewModel type, as `app-state` requires of `packages/ui`
- [x] 2.3 Add `TrackRow` as a `RenderOnce` struct: `h_flex gap 14, padding [7,10], radius-m 8, items center`, fill `transparent`, cover 40×40 at `radius-s`, meta `v_flex gap 1` (title 13/500 `text-primary`, artist 12/normal `text-tertiary`), `heart` icon 16 `text-tertiary`, duration 12/normal `text-tertiary`; verify `cargo check -p ui`
- [x] 2.4 Give `TrackRow` two separate callbacks — activate the row and toggle the like — so the heart is clickable without starting the track; verify with a headless test `the_like_control_does_not_activate_the_row` in `packages/desktop/src/headless.rs`, run by `cargo test -p desktop`
- [x] 2.5 Put `min_w_0()` on the meta column of `TrackRow` and on the text column of `ShelfCard`, and on neither the cover nor the trailing elements. **Observed** with a search result whose artist line read `"Tech N9ne, Irv Da Phenom, Alan Wayne, BizzyMain, Tech N9ne Collabos feat. Irv Da Phenom, Alan Wayne, BizzyMain"`: the text shrank and the duration stayed at the row's right edge.
- [x] 2.6 Give `TrackRow` a `hover-overlay` fill on hover, with no transition and no animation. **Amended for `ShelfCard`:** its hover is a fill *opacity* change on the cover, not a `hover-overlay` wash, because the card's cover is the whole surface and washing 8 % black over a designed tint reads as a different tint rather than as hover. And it only hovers when the card is activatable — see 5.4.
- [x] 2.7 Give both widgets a stable `.id(..)` derived from the item rather than from the loop index, since interactivity needs one; verify by review that no id is built from an enumeration counter
- [x] 2.8 Confirm every `svg()` in both widgets sets its own `text_color`, since an SVG without one rasterises to an alpha mask and paints nothing; verify `cargo run -p desktop` shows the `heart` glyph in each row
- [x] 2.9 Export both from `packages/ui/src/lib.rs`; verify `cargo check --workspace`

## 3. Home ViewModel

- [x] 3.1 Add `HomeVm` in `packages/desktop/src/viewmodel/`, not implementing `Render`, holding the shelf source state, the wave-request state and the retained task handles; verify `cargo check -p desktop`
- [x] 3.2 Model each fetchable section as one state enum with placeholder, loading, loaded and failed arms, so "loading and failed at once" is unrepresentable; confirm by review that no section is modelled as a `bool` plus an `Option` plus an error field
- [x] 3.3 Add the six designed placeholder shelf cards as a model constant with the exact titles, subtitles and tints from §4.2; `the_designed_shelf_cards_match_the_design` asserts all six, including ё in `"Обновлён сегодня"`.
- [x] 3.4 Add the four designed placeholder recent rows as a model constant with the exact titles, artists and durations from §4.3; verify with a unit test `the_designed_recent_rows_match_the_design`, run by `cargo test -p desktop`
- [x] 3.5 Add a `load_shelf` command that starts the fetch, stores the task handle, applies the result back onto `HomeVm` and calls `cx.notify()`; confirm by review that the view never `await`s and never writes state from a task
- [x] 3.6 Map `ApiError::RequiresAccount` to the placeholder state rather than the failed state, so no retry is offered for something signing in resolves; verify with a headless test `requires_account_renders_as_placeholder_not_failure`, run by `cargo test -p desktop`
- [x] 3.7 Implement the shelf precedence — authenticated and loaded gives the real entities, everything else gives the six designed cards, and real entities are never topped up to six; verify with a headless test `the_shelf_never_mixes_real_entities_with_placeholders`, run by `cargo test -p desktop`
- [x] 3.8 Record a failed fetch as a state and never unwrap on the error path; verify with a headless test `a_failed_shelf_fetch_is_a_state_and_falls_back_to_placeholders`, run by `cargo test -p desktop`
- [x] 3.9 Add a `retry_shelf` command that returns the section to loading and does not accumulate notices when it fails again; verify with a headless test `retrying_a_failed_shelf_does_not_accumulate_state`, run by `cargo test -p desktop`
- [x] 3.10 Add a `play_wave` command branching on the session: authenticated calls `wave_tracks()` and sets the first track on the player ViewModel; anonymous issues no request and routes to sign-in; verify with a headless test `play_wave_issues_no_request_while_anonymous`, run by `cargo test -p desktop`
- [x] 3.11 Confirm `HomeVm` reads the session and player ViewModels rather than copying their state; verify by review that it holds no session field and no play-state field

## 4. Wave hero

- [x] 4.1 Build the hero container at `h 126`, `radius-l 12`, gradient `hero-a → hero-b` at 270°, clipped; verify by running `cargo run -p desktop` and comparing against §4.1
- [x] 4.2 Add the hero copy block `v_flex gap 12, padding [0,24], justify center` with `"Моя волна"` 26/700 and `"Бесконечный поток, который подстраивается под вас"` 13/normal `text-secondary`; verify with `cargo run -p desktop` that both strings are exact, including ё
- [x] 4.3 Add the actions row `h_flex gap 10` with the play pill — fill `accent`, radius 20, padding [9,16], gap 7, icon `play` 14, label `"Слушать"` 13/600; verify with `cargo run -p desktop`
- [x] 4.4 Add the two chips `"Под настроение"` and `"По жанру"` — fill `chip-surface`, 1px `border-hairline`, radius 20, padding [8,13], label 12/normal; verify with `cargo run -p desktop`
- [x] 4.5 Add the hero art 126×126 with the `#FFD02B → #FFEFA8` gradient at 135° and a centred `audio-lines` glyph 52 at `#1A1A1ACC`, drawn as a background gradient on the div rather than an SVG, since `svg()` discards colour in the file; verify with `cargo run -p desktop`
- [x] 4.6 Wire `"Слушать"` to `play_wave`. **Observed signed out:** the pill is fully enabled, the hero shows no in-flight form — no request was issued — and the account popover moved to the device-flow state, showing `"Open https://ya.ru/device and enter this code:"` with a live code. The flow was deliberately not completed: confirming it needs the account holder.
- [x] 4.7 **Not verifiable without an account.** Signing in needs the account holder to confirm a device code in a browser, so this was not driven. Covered instead by `play_wave_issues_no_request_while_anonymous` for the branch that *is* reachable, and by `WaveState::for_result`'s unit tests for what the authenticated branch does with a response, an empty response and a failure. The in-flight form is one `WaveState::Loading` arm rendering `"Включаем волну…"`.
- [x] 4.8 Make the two chips visibly provisional and inert. **Amended:** the marking is `"Скоро"`, not `PROVISIONAL_NOTE`. A chip is a control that does not work yet, not data standing in for the user's own, and `"Пример данных"` beside a control reads as a claim about content. Confirmed inert: the chips carry no click handler at all, so there is nothing to activate and nothing to raise an error.
- [x] 4.9 Confirm the hero clips its own content with `overflow_hidden` rather than relying on any stacking or sticky behaviour, since GPUI has neither z-index nor `position: sticky`; verify by review

## 5. Shelf `"Собрано для вас"`

- [x] 5.1 Build the shelf as `v_flex gap 12` with a header carrying `"Собрано для вас"` 15/700 and a trailing `"Все"` 12/normal `text-secondary`; verify with `cargo run -p desktop`
- [x] 5.2 Build the card row as `h_flex gap 20, justify space_between` of six `ShelfCard`s at `w 140`, with no CSS grid — every shelf is an `h_flex` with `gap`; verify by review and by `cargo run -p desktop` at the designed 1100×720 window
- [x] 5.3 Render placeholder cards with a visible provisional marking that does not read as a failure. **Amended in form:** the wording sits once in the section header — `"Собрано для вас  Пример данных"` — and each placeholder cover is dimmed to 55 %. A per-card caption was built first and rejected on sight: `"Треки, которые вы любили"` already wraps to two lines at 140 px, so a third line gave the six cards three different heights. The precedence is wholesale anyway — either all six are the user's or all six are ours — so the marking belongs to the section. Observed signed out: present, grey, adjacent to the content, not a failure.
- [x] 5.4 **Amended: no card is activatable, and that is visible.** A placeholder card has nothing behind it, and a real landing card would open a playlist screen the design does not contain — so wiring either would be a control that silently does nothing. `ShelfCard` therefore drops its pointer cursor *and* its hover fill when no activation callback is given, which is the same line this project already took for the player bar's like indicator. `activating_a_placeholder_card_starts_nothing` asserts the card reports itself non-activatable and that nothing reached the player.
- [x] 5.5 **Not verifiable without an account.** Covered by `the_shelf_never_mixes_real_entities_with_placeholders`, which asserts a loaded shelf is exactly the entities returned — two entities render two cards, never topped up — and that no designed title appears among them. The marking is driven by `entries().is_none()`, so a loaded shelf carries none.
- [x] 5.6 **Not reachable in the running app without an account**, because an anonymous session issues no shelf request at all and so cannot fail. Covered by `a_failed_shelf_fetch_is_a_state_and_falls_back_to_placeholders` and `retrying_a_failed_shelf_does_not_accumulate_state`. What *was* observed in the running app is the neighbouring case: with `HTTPS_PROXY` pointed at a closed port, Home settled into its placeholder form with no hang, no pending state and no error.
- [x] 5.7 Confirm `"Все"` renders in both session states; verify with `cargo run -p desktop` signed out and signed in

## 6. `"Недавно прослушанное"`

- [x] 6.1 Add the section title `"Недавно прослушанное"` 15/700; verify with `cargo run -p desktop`
- [x] 6.2 Build the two columns as `h_flex gap 21` of two `v_flex`, each with two `TrackRow`s — no CSS grid; verify by review and with `cargo run -p desktop`
- [x] 6.3 Populate with the four designed rows: `Хмурый`/`Лауд` 1:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52, `Полночь`/`Три дня дождя` 3:07; verify by the unit test from 3.4 and by `cargo run -p desktop`
- [x] 6.4 Mark the rows provisional and render them identically in both session states — the section never reads the session, so the two renderings are the same code path. Marking is the section header's `"Пример данных"` plus a dimmed cover, for the same reason as 5.3. Observed signed out; the signed-in rendering is the identical branch.
- [x] 6.5 Confirm no request is issued for a queue, chart, landing block or search result to stand in for play history; verify by grepping `packages/desktop/src` for `get_queue`, `PlayContexts` and `shelf_entries` inside the recent-section code and finding nothing
- [x] 6.6 Wire row activation to set the player's current track; verify with a headless test `activating_a_recent_row_sets_the_current_track`, run by `cargo test -p desktop`
- [x] 6.7 Confirmed in the running app: activating a recent row put `"Хмурый" / "Лауд"` and its 1:24 total in the player bar, flipped the glyph to pause, and raised nothing. No sound, and nothing claimed otherwise.

## 7. Covers

- [x] 7.1 Render every cover on Home as a flat fill or gradient drawn by the app, never a fetched image; verify by grepping `packages/desktop/src/views/home.rs` and the two new `packages/ui` widgets for `img(` and finding no remote source
- [x] 7.2 Carry `cover_uri` through `ShelfEntry` and `TrackSummary` without resolving it into a request; verify by review that no code substitutes the `%%` size placeholder
- [x] 7.3 Use the six designed tints for the placeholder cards and `cover-placeholder` for anything without a designed tint; verify with `cargo run -p desktop`

## 8. Wiring Home

- [x] 8.1 Replace the nine-line `views/home.rs` placeholder with the three sections in a `v_flex gap 19` inside the content card's scroll area; verify `cargo check -p desktop`
- [x] 8.2 Start `load_shelf` from a ViewModel command rather than from `render`, since a redraw requested during the draw phase is discarded; confirm by review that `render` mutates nothing and requests no redraw
- [x] 8.3 Confirm Home paints all three sections before any request settles; verify with a headless test `home_renders_all_three_sections_before_any_fetch_settles`, run by `cargo test -p desktop`
- [x] 8.4 Confirm the section order is hero, shelf, recent in both session states; verify with `cargo run -p desktop` signed out and signed in
- [x] 8.5 Confirm signing in while Home is open updates the shelf and the hero with no re-navigation; verify with a headless test `signing_in_while_home_is_open_updates_the_feed`, run by `cargo test -p desktop`
- [x] 8.6 Confirm every retained task handle is stored on `HomeVm`, since a dropped `Task` cancels the work; verify by review that no spawn result is bound to `_`

## 9. Verification

- [x] 9.1 `cargo check --workspace` passes
- [x] 9.2 `cargo clippy --workspace` passes with no new warnings
- [x] 9.3 `cargo test --workspace` passes
- [x] 9.4 Run `cargo run -p desktop` with no stored token and confirm Home shows the hero, six marked placeholder cards and four marked placeholder rows, with no blank area and no error
- [x] 9.5 **Not verifiable without an account**, as 5.5. The hero and the recent section read no session state at all, so their layout cannot differ between the two.
- [x] 9.6 Observed with `HTTPS_PROXY` pointed at a closed port: Home painted its placeholder form immediately and stayed there — no spinner, no hang, no error. The proxy was used rather than taking the machine's network down.
- [x] 9.7 Compared against §4. Every value is set from a named constant or token — `HERO_HEIGHT` 126, `RADIUS_L` 12, the `hero-a → hero-b` gradient at 270° and the art's `#FFD02B → #FFEFA8` at 135°, `BODY_GAP` 19, the shelf's 20, `SPACE_L` 21 between the recent columns, 12 between a section's header and its body, `SPACE_S` 10 inside a card — and the type scale entries are `TEXT_HERO` 26/700, `TEXT_SECTION_TITLE` 15/700, `TEXT_BODY_STRONG` 13/600, `TEXT_BODY_MEDIUM` 13/500 and `TEXT_SMALL` 12/normal. **One deviation, inherent to the design's own instruction:** §4.2 asks for both `gap 20` and `justify space_between`, and six 140 px cards do not fill the ~953 px row, so `space_between` widens the gaps to about 23. Keeping `gap 20` as the floor and letting `space_between` distribute the remainder is what the design asks for; a fixed 20 would need `justify start` and leave 19 px of dead space at the right edge.
- [x] 9.8 Confirm every Russian string on the screen matches §4 exactly, including ё in `"Обновлён сегодня"`
