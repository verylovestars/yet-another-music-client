## 1. `packages/audio` — the engine can overlap two sources

- [x] 1.1 Add `crossfade: Option<Duration>` to `PlayRequest`, documented as "start over what is
  playing, fading across this length"; update the one literal in `player_vm.rs`;
  `cargo check --workspace`
- [x] 1.2 Replace `Output { player }` with `players: [Arc<Player>; 2]` and `active: usize`, both
  connected to the one mixer; `cargo check -p audio`
- [x] 1.3 Make a cut `play` empty both players and load into the active one, and a crossfading
  `play` empty the inactive one, swap `active`, start the new player at volume zero and load into
  it; `cargo check -p audio`
- [x] 1.4 Add a `fade` generation counter and a `fading` flag; bump the counter from `play`,
  `pause` and `stop`; make `set_volume` only store the level while `fading` is set
- [x] 1.5 Run the ramp on the loader thread after the append: 20 ms steps, both volumes written
  from the shared level each step, loop ends on elapsed or on a generation change, then empty and
  pause the outgoing and set the incoming to the shared level; `cargo check -p audio`
- [x] 1.6 On a stream or decode failure in crossfade mode, empty the outgoing before pushing the
  fault
- [x] 1.7 Make `position`, `seek`, `pause` and `resume` act on the active player, and `pause` and
  `stop` empty the inactive one; `cargo test -p audio`
- [x] 1.8 Extend `examples/smoke` (or the ignored integration test) to play a file over itself
  with a 3 s crossfade and confirm by ear that both are audible during the overlap and only the
  second after it; `cargo run -p audio --example smoke`.
  **Observed:** `smoke <url> crossfade` hands over at 3 s with no fault event and no stall; the
  position restarts from zero on the incoming player and advances at wall-clock rate through and
  past the fade. The ear check is the user's: this session had no way to listen.

## 2. `packages/desktop` — the model rules

- [x] 2.1 Add `model/crossfade.rs` with `CROSSFADE` and `crossfade_due(position, duration)`, and
  `#[test]`s for: unknown duration, position zero, one step before due, exactly due, past due;
  `cargo test -p desktop`
- [x] 2.2 Add `model/window_policy.rs` with `AfterLastWindow` and `after_last_window(background,
  play_state)`, and a `#[test]` over all four combinations; `cargo test -p desktop`
- [x] 2.3 Export both from `model/mod.rs`; confirm neither file imports `gpui`

## 3. `packages/desktop` — the player crossfades

- [x] 3.1 Give `PlayerVm` a `transition: Option<Duration>` stash and a `crossfade_started: bool`;
  thread a `transition` argument through `go_to` and `activate`; `apply` takes the stash into
  `PlayRequest::crossfade` and clears the flag; `cargo check -p desktop`
- [x] 3.2 In `poll_engine`'s position branch, after updating the position: when playing,
  `stream_loaded`, limit `Full`, the crossfade preference on, `crossfade_due`, the flag clear and
  the queue has a next index — set the flag, `go_to(index, Some(CROSSFADE))`, return `false`
- [x] 3.3 Headless test `a_due_crossfade_advances_the_queue_with_a_fade`: two `Full` tracks with
  durations, preference on, position set to duration − 3 s, one tick; assert the backend was asked
  for the second id, `last_play().crossfade == Some(CROSSFADE)`, and the transport names the
  second track
- [x] 3.4 Headless test `crossfade_off_means_a_cut`: same setup with the preference off; assert no
  request until `EndOfTrack`, and that request's `crossfade` is `None`
- [x] 3.5 Headless test `a_preview_never_crossfades`: a `Preview` limit at its bound with the
  preference on; assert no second activation
- [x] 3.6 Headless test `one_fade_per_stream`: after the trigger, set the position past due again
  on the same stream and tick; assert exactly two activations in total.
  **Amended:** named `each_stream_fades_at_most_once`, and it also asserts that the incoming
  stream fades once itself when it reaches its own point; plus `the_last_entry_plays_to_its_end`.
- [x] 3.7 Headless test `an_unknown_duration_plays_to_the_end`: a track with `duration: None`,
  preference on, position advanced; assert no early activation

## 4. `packages/desktop` — the shell outlives the window

- [x] 4.1 Add `Services` (`Global`) holding every ViewModel `AppLayout::new` builds, plus the
  player observation; add `fn services(cx: &mut App) -> Services` built once in `run` before the
  window; move the six `set_global` calls and the `watch_session` arming into it
- [ ] 4.2 Build `ThemeVm` in `services` with `Appearance::Light` and have `AppLayout::new` call
  `system_appearance_changed(window.appearance())` before the first frame; confirm a dark system
  still gets no light frame by running the app. **Code done; the run is the user's** — the
  correction happens inside the `open_window` closure, before the first frame is scheduled.
- [x] 4.3 Extract `open_main_window(cx: &mut App)` from `run`; call it from `run` and from
  `on_reopen` when `cx.windows().is_empty()`
- [x] 4.4 Register `cx.on_window_closed`: when `cx.windows().is_empty()`, read the preference and
  `play_state` and quit on `AfterLastWindow::Quit`; store the subscription on `Services`
- [x] 4.5 Register `cx.observe(&player)`: when `cx.windows().is_empty()` and the player is not
  `Playing`, `cx.quit()`; store the subscription on `Services`
- [x] 4.6 `cargo clippy --workspace` clean; `cargo test -p desktop` green

## 5. `packages/desktop` — Settings

- [x] 5.1 Delete the disclosure row and `PLAYBACK_DISCLOSURE` from `views/settings.rs`; update
  the `PreferencesVm` command docs that say there is no audio path; grep the workspace for
  `когда появится воспроизведение` and find zero hits
- [x] 5.2 Confirm `settings_quality_row_gates_on_plus` still passes; `cargo test -p desktop`

## 6. Manual verification

- [ ] 6.1 Crossfade on, `"Слушать всё"` on a playlist, seek to 10 s before the end: the next
  track is audible under the current one for about three seconds, the bar names the next track
  when the fade starts, and the volume slider works during the fade
- [ ] 6.2 Crossfade off, same seek: a clean cut at the end
- [ ] 6.3 Background on, playing, close the window: sound continues; click the Dock icon: the
  window returns with the same track and position; let the queue end: the process exits
- [ ] 6.4 Background off, playing, close the window: the process exits and the sound stops
- [ ] 6.5 Background on, paused, close the window: the process exits
- [ ] 6.6 Sign out from the account menu, close the window with background on: the process exits

## 7. Verification and archive

- [x] 7.1 `openspec validate play-settings --strict`
- [x] 7.2 `cargo fmt --all`, `cargo clippy --workspace`, `cargo test --workspace`
