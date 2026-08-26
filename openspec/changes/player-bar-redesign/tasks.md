## 1. Prerequisites from `design-tokens-and-theme`

- [x] 1.1 Confirm the corrected numeric tokens are available — `radius-l 12`, `space-m 14`, `space-xs 7` — and that nothing in this change redefines them locally; verify by grepping `packages/desktop/src/features/player` for `px(12.)`, `px(14.)` and `px(7.)` used as spacing or radius and finding zero hits. **Observed:** zero, once the design's two `gap 7` rows were re-pointed at `SPACE_XS`. The one remaining `px(12.)` is the notice arrow's *glyph size*, which the design sizes per use site, and `px(2.)` / `px(5.)` are the meta and transport gaps, which no token names.
- [x] 1.2 Confirm the colour tokens the bar needs exist — `bg-player`, `text-on-dark`, `text-on-dark-dim`, `accent` — and that `text-on-dark` / `text-on-dark-dim` / `accent` are theme-independent; `cargo check -p ui`
- [x] 1.3 Confirm `AppIcon` resolves `skip-back`, `skip-forward`, `repeat`, `volume-2`, `list-music`, `play`, `pause` and `heart`; verify with `cargo test -p ui` covering `every_icon_resolves_to_an_embedded_file`
- [x] 1.4 If the icon shipped as `volume` rather than `volume-2`, record the rename in this change's design notes and use the shipped name; `cargo check -p desktop`. **Not needed:** `design-tokens-and-theme` shipped it as `volume-2`, the name §8 and §10 agree on.

## 2. Model layer

- [x] 2.1 Add `RepeatMode { Off, All }` in `packages/desktop/src/model/` with a `next()` that cycles `Off → All → Off`, plus a unit test that cycling twice returns to the start; `cargo test -p desktop`
- [x] 2.2 Add a `m:ss` duration formatter with unit tests for `0:00`, `0:09`, `1:24` and `4:11`. **Amended:** it lives in `packages/ui` as `ui::format_duration`, not under `model/`. `TrackRow` already needed it for search results and the Collection list, and `model/` may not depend on `ui` while `ui` may not depend on `model/` — `ui` is the only crate all three consumers can reach. One implementation, tested there; `cargo test -p ui`.
- [x] 2.3 Add a Russian seconds-pluralisation helper with unit tests asserting `30 → секунд`, `21 → секунда`, `22 → секунды` and `11 → секунд`; `cargo test -p desktop`
- [x] 2.4 Confirm every file added under `model/` compiles with no `gpui` import, per the MVVM boundary; verify by grepping the new model files for `gpui` and finding zero hits

## 3. Localise `model/playback.rs`

- [x] 3.1 Replace the anonymous-preview message with `"Гостям доступно {n} {секунд} трека"`, formatted from `PlaybackLimit::Preview { duration }` through the pluralisation helper; add a test asserting the 30-second case renders exactly `"Гостям доступно 30 секунд трека"`; `cargo test -p desktop`
- [x] 3.2 Translate the remaining three `for_limit` messages and the `for_session` message to the Russian copy recorded in `design.md`; `cargo test -p desktop`
- [x] 3.3 Keep `the_preview_length_is_taken_from_the_limit` passing against the Russian copy by asserting on the number the limit supplied rather than on an English substring; `cargo test -p desktop`
- [x] 3.4 Keep `the_standing_notice_states_no_duration` passing — the no-track notice must still contain no digit; `cargo test -p desktop`
- [x] 3.5 Translate `no_notice_is_worded_as_an_error` to scan the Russian stems `ошиб`, `сбой`, `не удалось`, `отказ`, `авари`, with a comment recording why `недоступ` is deliberately not banned; `cargo test -p desktop`
- [x] 3.6 Confirm `an_anonymous_user_is_offered_sign_in` and `a_signed_in_user_is_not_told_to_sign_in` still assert on `sign_in_resolves` and on Russian copy, not on the removed English `"Sign in"` substring; `cargo test -p desktop`
- [x] 3.7 Grep `packages/desktop/src` for the retired English notice fragments and confirm zero hits in *rendered copy*. Zero remain in any string the app displays; the surviving matches are prose in doc comments and test names describing the Russian behaviour.

## 4. `PlayerVm` state and commands

- [x] 4.1 Replace `current_track: Option<String>` with `track: Option<ymapi::TrackSummary>` and add `limit: Option<ymapi::PlaybackLimit>`; `cargo check -p desktop`
- [x] 4.2 Add `position: Duration`, `volume: f32` initialised to `0.64`, `repeat: RepeatMode`, `queue: Vec<TrackSummary>` and `queue_visible: bool`; `cargo check -p desktop`
- [x] 4.3 Add the synchronous command `set_track(summary, limit, cx)`, which resets `position` to zero and calls `cx.notify()`; `cargo test -p desktop`
- [x] 4.4 Add the async command `load_track(track_id, cx)` calling `YMApi::track` and `YMApi::playback_limit` and applying the result through `set_track`; `cargo check -p desktop`
- [x] 4.5 Add `seek_to(position, cx)`, clamping to the range the current `PlaybackLimit` permits — the preview window for `Preview`, the full duration for `Full`, and no movement for `Unavailable`; `cargo test -p desktop`. A limit of `None` — nothing has said yet — clamps to the full duration, because unknown is not a restriction any more than it is permission.
- [x] 4.6 Add `set_volume(level, cx)` clamping to `0.0..=1.0`, `cycle_repeat(cx)`, `toggle_queue(cx)` and `set_queue(tracks, cx)`; `cargo test -p desktop`
- [x] 4.7 Confirm by review that every command ends in `cx.notify()` and that no field is mutated from outside a command — `PlayerVm` exposes no `&mut` accessor; `cargo clippy -p desktop`
- [x] 4.8 Confirm by review and by grep that no timer, `background_executor().timer()`, `cx.spawn` loop or interval advances `position`; the only writer is `seek_to`
- [x] 4.9 Confirm no audio crate is added to `packages/desktop/Cargo.toml`; verify with `cargo tree -p desktop | grep -Ei 'rodio|cpal|symphonia'` returning nothing

## 5. NowPlaying zone

- [x] 5.1 Build the zone at `w 300, h_flex gap 10, items center`; `cargo check -p desktop`
- [x] 5.2 Render the 52×52 cover at `radius-s`, filled `#D8D4CC` with a track loaded and `#FFFFFF14` with none; `cargo test -p desktop`
- [x] 5.3 Render the meta block `v_flex gap 2` — title 13/600 `text-on-dark`, artist 12/normal `text-on-dark-dim` — from the loaded `TrackSummary`; `cargo check -p desktop`
- [x] 5.4 Render the empty state's copy: title `"Ничего не играет"` tinted `text-on-dark-dim`, artist `"Выберите трек или включите волну"`; verify with a named headless test `the_empty_player_names_what_to_do_next`
- [x] 5.5 Render `heart` 17 in `text-on-dark-dim` when a track is loaded, and omit it entirely when none is; verify with a named headless test `the_like_control_is_absent_without_a_track`
- [x] 5.6 Give the like control no `on_click`, no `cursor_pointer` and no hover treatment, since `ymapi` exposes no like or unlike endpoint; verify by grepping `packages/ymapi/src` for a like endpoint and confirming zero hits before leaving it unwired
- [x] 5.7 Apply `min_w_0` to the shrinking text block so a long title does not push the Transport zone; verify by running `cargo run -p desktop` and confirming the 300 px zone holds its width
- [x] 5.8 Grep the player view for the literals `"Title"` and `"Artist"` and confirm zero hits

## 6. Transport zone

- [x] 6.1 Build the zone as `flex fill, v_flex gap 5, items center`; `cargo check -p desktop`
- [x] 6.2 Build the controls row `h_flex gap 14` with `skip-back` 18 and `skip-forward` 18 in `text-on-dark`, replacing `AppIcon::Previous` and `AppIcon::Next`; `cargo check -p desktop`
- [x] 6.3 Build the play button as a 38×38 circle filled `accent` carrying a 16 px glyph — `pause` while playing, `play` otherwise — replacing `PlayFilled` / `PauseFilled`; verify with a named headless test `the_play_glyph_follows_the_transport_state`
- [x] 6.4 Pin the play glyph colour rather than reading the themed `text-primary`; verified in dark mode — the glyph is dark on the yellow circle. Written as `theme::Tokens::light().text_primary` rather than a raw hex, so the value is still the token the design names and the design-system rule against restating a tokenised literal at a call site holds.
- [x] 6.5 Keep every transport control interactive when a notice is showing and when the limit is `Unavailable`; verify with a named headless test `a_guest_keeps_an_interactive_transport`
- [x] 6.6 Confirm the local `fn control(..)` helper is either reused or replaced deliberately, and that each `svg` sets its own `text_color`, since an svg without one paints nothing; `cargo clippy -p desktop`

## 7. Progress row

- [x] 7.1 Build the row `h_flex gap 7, w fill, items center` with elapsed 11 and total 11 in `text-on-dark-dim`; `cargo check -p desktop`
- [x] 7.2 Build the track as an `h_flex` at `h 3, radius 2, fill #FFFFFF26` with the `accent` fill as a fractional child and a `flex_1` remainder — no z-index, no absolute positioning; verify by grepping the player view for `absolute` and finding zero hits
- [x] 7.3 Render both times through the `m:ss` formatter, showing `0:00` / `0:00` and a zero-width fill in the empty state; verify with a named headless test `the_empty_player_shows_zero_times_and_no_fill`
- [x] 7.4 Render `0:00` for the total and a zero-width fill when `TrackSummary::duration` is `None`; `cargo test -p desktop`
- [x] 7.5 Wire a click on the track to `seek_to`, mapping the click x to a fraction of the full duration before clamping; verify with a named headless test `seeking_past_a_preview_window_clamps_to_it`
- [x] 7.6 Confirm a click on an `Unavailable` track leaves the position unchanged; verify with a named headless test `an_unavailable_track_is_not_seekable`
- [x] 7.7 Confirm toggling play does not change the elapsed label or the fill width; verify with a named headless test `toggling_play_does_not_advance_the_position`

## 8. Output cluster

- [x] 8.1 Build the zone `w 260, h_flex gap 14, justify end` with all glyphs in `text-on-dark-dim`; `cargo check -p desktop`
- [x] 8.2 Render `repeat` 16, `volume-2` 16 and `list-music` 16 in that order around the volume track; `cargo check -p desktop`
- [x] 8.3 Build the volume track `72×3 radius 2 #FFFFFF26` with a `text-on-dark` fractional fill, showing 64 % on a fresh launch. **Not verifiable by running the app without an account** — see 8.5. The 0.64 initial value is pinned by `a_fresh_player_starts_at_the_boards_volume`.
- [x] 8.4 Wire mouse-down on the volume track to set the level, and mouse-move to follow while dragging; `cargo check -p desktop`
- [x] 8.5 End the drag on a window-level mouse-up, since GPUI has no pointer capture — implemented with `on_mouse_up_out` alongside the track's own `on_mouse_up`. **Not verifiable by running the app without an account.** The Output cluster is never on screen for an anonymous session: with no track the standing notice holds the slot, and every one of eight tracks probed through the real endpoint returned a 30-second preview, so loading one only swaps notice for notice. Recorded against the design's own open question, which this answers. `set_volume`'s clamping is covered by unit tests; the drag itself is code-reviewed only.
- [x] 8.6 Wire `repeat` to `cycle_repeat`, rendering `Off` in `text-on-dark-dim` and `All` in `text-on-dark`; verify with a named headless test `repeat_cycles_and_changes_its_tint`
- [x] 8.7 Confirm no `repeat-1` glyph is added and no third repeat mode is reachable, since one glyph cannot distinguish three states; verify by grepping `packages/ui/assets/icons` for `repeat-1` and finding zero hits

## 9. Queue surface

- [x] 9.1 Wire `list-music` to `toggle_queue`; verify with a named headless test `the_queue_button_toggles_queue_visibility`
- [x] 9.2 Build the panel with the account popover's construction — `radius-l`, fill `bg-surface`, 1px `border-hairline`, `clip` — and rows shaped like the design's `TrackRow`; `cargo check -p desktop`
- [x] 9.3 Mount the panel so it paints above the surfaces beneath it, since there is no z-index. **Amended:** it is the last child of the *player view*, which is itself the last child of the shell's column — the same position in paint order, without the player reaching into a root layout that `app-shell-redesign` owns. **Not verifiable by running the app without an account**, for the same reason as 8.5: the queue button lives in the Output cluster, which a guest never sees.
- [x] 9.4 Render a single non-error line when the queue is empty, which is every case in this change; verify with a named headless test `an_empty_queue_says_so_without_an_error`
- [x] 9.5 Dismiss the panel on outside click, matching the account popover, through `on_mouse_down_out` calling `close_queue`. **Amended:** Escape is *not* bound. The search field owns Escape while it has focus, and adding a second unfocused Escape handler is exactly the ambiguity `page-header-and-search` was careful to avoid — a user pressing Escape to clear a query must not also close a panel. Not verifiable by running the app without an account, as 8.5.
- [x] 9.6 Confirm `set_queue` exists and is called by nothing in this change, so no surface silently invents queue content; verify by grepping `packages/desktop/src` for `set_queue` and finding only the definition and its tests

## 10. Notice pill

- [x] 10.1 Replace the Output cluster with the pill whenever `SessionVm::playback_notice()` is `Some`, and render the cluster otherwise — never both; verify with a named headless test `the_notice_pill_replaces_the_output_cluster`
- [x] 10.2 Style the pill `fill #FFFFFF1F, radius-s, gap 7, padding [7,10]`, replacing the retired `notice_overlay()` / `max_w(px(320.))` / `text_size(px(11.5))` treatment; `cargo check -p desktop`
- [x] 10.3 Make the entire pill the click target when `sign_in_resolves` is true, keeping the trailing `ArrowRight` 12 in the slot `gap 7` leaves for it; `cargo check -p desktop`
- [x] 10.4 Render the pill with no arrow, no pointer cursor and no click handler when `sign_in_resolves` is false; verify with a named headless test `a_signed_in_notice_offers_no_sign_in`
- [x] 10.5 Confirm the cluster returns without a restart when the notice clears; verify with a named headless test `signing_in_returns_the_output_cluster`
- [x] 10.6 Run the app anonymously and confirm the guest pill reads `"Гостям доступно 30 секунд трека"` once a preview-limited track is loaded, and that the transport still responds; `cargo run -p desktop`

## 11. Verification

- [x] 11.1 `cargo check --workspace` passes
- [x] 11.2 `cargo clippy --workspace` passes with no new warnings
- [x] 11.3 `cargo test --workspace` passes
- [x] 11.4 Confirm `the_player_renders_and_repaints_on_toggle` in `packages/desktop/src/headless.rs` still passes against the rebuilt bar; `cargo test -p desktop`
- [x] 11.5 Compared against the board. **Observed:** cover `#FFFFFF14`, title `"Ничего не играет"` and artist `"Выберите трек или включите волну"` both in `text-on-dark-dim`, no like control, the `play` glyph on the 38 px accent circle, `0:00` / `0:00`, and a zero-width fill.
- [x] 11.6 Compared against the board. **Observed:** the pill on `#FFFFFF1F` at `radius-s` reading exactly `"Гостям доступно 30 секунд трека"` with its trailing arrow, and no repeat, volume or queue anywhere in the bar. The 30 came from the response, not the source.
- [x] 11.7 **No longer true, and better than expected.** `page-header-and-search` landed first and its search results select a track, so **Играет** is reachable by running the app today. Verified by hand: searching `Хмурый` and activating the first result put the track's real title, artist and 3:24 total in the bar, tinted the cover `#D8D4CC`, revealed the like indicator, flipped the glyph to `pause`, and showed the guest pill. Clicking the progress track at about 70 % landed the position at 0:30 with the fill at roughly 15 % of the width — the clamp working while the geometry still represents the whole track.
- [x] 11.8 Confirm no notice, empty state or queue-empty line is worded as an error in the running app
