## 1. `packages/audio`: the engine crate

- [ ] 1.1 Create `packages/audio` (edition 2024) and add it to the workspace members and to
  `[workspace.dependencies]` as `audio = { path = "packages/audio" }`; `cargo check --workspace`
- [ ] 1.2 Add `rodio = { version = "0.22.2", default-features = false, features = ["playback", "mp3", "mp4", "symphonia-simd"] }`.
  `playback` is what pulls `cpal`; with `default-features = false` it must be listed explicitly.
  `mp4` covers an AAC/M4A answer from the file-info endpoint; `cargo check -p audio`
- [ ] 1.3 Add `stream-download = { version = "0.24.3", default-features = false, features = ["reqwest", "temp-storage", <tls>] }`
  and confirm at compile time that `StreamDownload<TempStorageProvider>` satisfies
  `rodio::Decoder`'s `Read + Seek + Send + Sync + 'static` bound; `cargo check -p audio`
- [ ] 1.4 Choose `<tls>` so exactly one TLS implementation resolves in the graph beside `ymapi`'s
  `reqwest` (default features, so default-tls); verify with
  `cargo tree --workspace -i rustls` and `cargo tree --workspace -i native-tls` and record which
  one is present. Two TLS stacks is a failure of this task, not an acceptable outcome
- [ ] 1.5 Bump `tokio` in `packages/ymapi/Cargo.toml` to the line `stream-download` 0.24 requires
  (≥ 1.52) and confirm the two features in use (`rt-multi-thread`, `sync`) still compile;
  `cargo check --workspace`
- [ ] 1.6 Define the port: `PlayRequest { url, byte_len: Option<u64>, mime_hint: Option<String>, end_bound: Option<Duration> }`,
  `AudioEvent { Position(Duration), EndOfTrack { reason: EndReason }, Fault(AudioFault) }`,
  `EndReason { FileEnd, Bound }`, `AudioFault` and the `AudioEngine` trait with
  `play`, `pause`, `resume`, `stop`, `seek`, `set_volume`, `position`, `events`;
  `cargo check -p audio`
- [ ] 1.7 Confirm the crate imports neither `gpui` nor `gpui_component` and names no Yandex type;
  verify by grepping `packages/audio/src` for `gpui`, `ymapi`, `token` and finding zero hits
- [ ] 1.8 Implement `RodioEngine`: build the reader with
  `Decoder::builder().with_data(reader).with_byte_len(len).with_seekable(true).with_hint(..).with_mime_type(..).build()`
  — never bare `Decoder::new`, which leaves `is_seekable = false` and breaks backward seek and MP3
  duration; `cargo check -p audio`
- [ ] 1.9 Open the output device lazily on the first `play`, not in the constructor, and turn a
  device failure into `AudioFault` rather than a panic or an `unwrap`; `cargo test -p audio`
- [ ] 1.10 Apply `end_bound` by truncating the decoded source, so the bound holds without any
  polling, and emit `EndOfTrack { reason: Bound }` when it is reached; `cargo test -p audio`
- [ ] 1.11 Implement `FakeEngine`: records every call in order, answers `position()` from a value
  the test sets, and lets a test emit `EndOfTrack` and `Fault` on demand; `cargo test -p audio`
- [ ] 1.12 Add a `#[ignore]`d integration test playing a static remote MP3 URL end to end, and an
  `examples/` or `--bin` smoke target for manual verification; run it by hand and record that
  sound was heard
- [ ] 1.13 Confirm `stop` and dropping the engine cancel the download and release temp storage;
  verify by playing the smoke target, stopping, and confirming the temp file is gone and no
  thread remains

## 2. `packages/ymapi`: stream resolution

- [ ] 2.1 Add `src/stream.rs` with `StreamSource { url: String, codec: String, bitrate_kbps: u32, byte_len: Option<u64>, is_preview: bool }`
  and `StreamQuality { Standard, High }`; `cargo check -p ymapi`
- [ ] 2.2 Add `YMApi::stream_source(&self, track_id, quality) -> Result<StreamSource, ApiError>`
  preferring `get_file_info` with an explicit `.quality(..)` and `.codecs(..)`; `cargo check -p ymapi`
- [ ] 2.3 Fall back to `get_download_info` + `TrackDownloadInfo::get_direct_link(&reqwest::Client)`
  when file-info does not answer, passing the crate's own client so the `XGRlBW9FXlekgbPrRHuSiA`
  signing stays inside `yandex-music`; `cargo check -p ymapi`
- [ ] 2.4 Confirm no URL, host, salt or signature is assembled by code in this workspace; verify by
  grepping `packages` for `get-mp3`, `XGRlBW9` and `md5` and finding zero hits
- [ ] 2.5 Derive `is_preview` from `get_download_info` / the track's `preview_duration`, since
  `TrackFileInfo` carries no `preview` field, and reuse `PlaybackLimit::refined_by_stream` rather
  than writing a second refinement rule; `cargo test -p ymapi`
- [ ] 2.6 Add `YMApi::activation(&self, track_id, quality)` returning metadata, limit and stream
  source from one pass, so an activation issues no more requests than it did before audio existed;
  count the requests in the implementation and record the before/after numbers here
- [ ] 2.7 Keep `playback_limit` working for callers that only want the verdict, without duplicating
  the request the new method already makes; `cargo test -p ymapi`
- [ ] 2.8 Add unit tests for the file-info/download-info selection and for quality mapping that
  need no network; `cargo test -p ymapi`
- [ ] 2.9 Add a `#[ignore]`d integration test behind a real token asserting a resolvable URL, and
  record whether an anonymous client gets one; this answers the open question in `design.md`
- [ ] 2.10 Probe whether the resolved URL honours a `Range` request (`curl -r 0-1024 -o /dev/null -w '%{http_code}'`).
  If it does not, record the amendment here and switch the engine to forward-only seeking within
  the cached window with `with_coarse_seek(true)`

## 3. `PlayerVm`: engine injection and the position tick

- [ ] 3.1 Add `model/queue.rs` — `Queue { ids: Vec<String>, index: usize }` with
  `next(RepeatMode) -> Option<usize>`, `previous() -> Option<usize>` and `current_id()`, no `gpui`
  import, plain `#[test]`s for wrap-on-`All`, stop-on-`Off`, and previous-at-zero;
  `cargo test -p desktop`
- [ ] 3.2 Change `PlayerVm::new` to take `Arc<dyn AudioEngine>`, construct the engine once in
  `AppLayout::new` (`main.rs:93-148`) and inject it; wire `FakeEngine` in every `headless.rs`
  construction site; `cargo test -p desktop`
- [ ] 3.3 Make `toggle_play` start, pause and resume real audio, and make it a no-op with no track
  loaded; verify with a named headless test `toggling_play_with_no_track_starts_nothing`
- [ ] 3.4 Replace `load_track`'s two-call sequence with the single `activation` pass, resolve the
  stream, and start playback; `cargo check -p desktop`
- [ ] 3.5 Add the position tick: one retained `Task` polling `engine.position()` about four times a
  second, writing through a command that notifies; verify with a named headless test
  `the_position_follows_the_engine_while_playing`
- [ ] 3.6 Confirm pausing, stopping and changing track cancel the tick by dropping or reassigning
  the field, and that at most one tick task exists; verify with a named headless test
  `pausing_stops_the_position_tick`
- [ ] 3.7 Confirm no wall-clock integration exists: grep `viewmodel/player_vm.rs` for `Instant`,
  `elapsed()` and `SystemTime` and find zero hits
- [ ] 3.8 Make `seek_to` move the decoder after the existing clamp, and leave the rendered position
  at the decoder's position when the seek is refused; verify with named headless tests
  `seeking_moves_the_engine` and `a_refused_seek_keeps_the_engines_position`
- [ ] 3.9 Make `set_volume` forward to `engine.set_volume`, and apply the held level when playback
  starts rather than relying on the engine's default; verify with a named headless test
  `the_first_track_starts_at_the_players_volume`
- [ ] 3.10 Pass the preview window as `end_bound` for a `Preview` limit, and resolve no stream at
  all for `Unavailable`; verify with named headless tests `a_preview_bounds_the_audio` and
  `an_unavailable_track_resolves_no_stream`
- [ ] 3.11 Confirm an `EndOfTrack { reason: Bound }` does not advance the queue; verify with a named
  headless test `a_preview_stop_does_not_walk_the_queue`
- [ ] 3.12 Select the stream quality from `high_quality` **and** the session's Plus entitlement,
  reusing the existing derivation rather than reading the stored value alone; verify with a named
  headless test `quality_follows_entitlement_not_only_the_preference`
- [ ] 3.13 Stop playback on sign-out; verify with a named headless test `signing_out_stops_playback`
- [ ] 3.14 Run the app, activate a track from search and confirm sound is heard, the elapsed label
  advances, pause silences it and resume continues from the same position; `cargo run -p desktop`

## 4. Queue advance and the transport arrows

- [ ] 4.1 Replace `queue: Vec<TrackSummary>` with the `Queue` model plus a separate
  `Vec<TrackSummary>` for the panel, filled through the existing batch endpoint `YMApi::tracks`;
  `cargo check -p desktop`
- [ ] 4.2 Make `play_queue(ids, start)` store the whole queue instead of discarding it, and remove
  the `expect(dead_code)` on `set_queue` or delete the command if the new path supersedes it;
  `cargo clippy -p desktop`
- [ ] 4.3 Add `next_track` and `previous_track`, with `previous_track` restarting the current track
  at index 0; verify with named headless tests `the_queue_advances_and_retreats` and
  `previous_at_the_first_entry_restarts_the_track`
- [ ] 4.4 Advance the queue on `EndOfTrack { reason: FileEnd }`; verify with a named headless test
  `a_finished_track_starts_the_next_one`
- [ ] 4.5 Stop after the last entry when repeat is `Off` and wrap to the first when it is `All`;
  verify with a named headless test `repeat_decides_what_follows_the_last_entry`
- [ ] 4.6 Do not add a third `RepeatMode`; confirm `packages/ui/assets/icons` still has no
  `repeat-1` and `model/repeat.rs` still has two variants
- [ ] 4.7 Wire `skip-back` and `skip-forward` in `player_view.rs:322-327` and `:348-353` to the two
  new commands; verify with a named headless test `both_transport_arrows_act`
- [ ] 4.8 Confirm both arrows stay interactive with a notice, with a fault and with a one-track
  queue; verify with a named headless test `the_arrows_are_live_in_every_state`
- [ ] 4.9 Confirm an entry whose stream cannot be resolved reports a fault and does not retry
  forever; verify with a named headless test `an_unplayable_entry_does_not_stall_the_queue`
- [ ] 4.10 Confirm the queue survives a route change; verify with a named headless test
  `the_queue_outlives_the_screen_that_made_it`
- [ ] 4.11 Run the app, activate `"Слушать всё"` on the Collection, and confirm the next track
  starts by itself and the arrows move through the list; `cargo run -p desktop`

## 5. The fault state

- [ ] 5.1 Add `PlaybackFault` to `model/playback.rs`, separate from `PlaybackNotice`, with Russian
  copy for: stream not resolved, no output device, download failed, decoder rejected the stream;
  `cargo test -p desktop`
- [ ] 5.2 Confirm the existing `no_notice_is_worded_as_an_error` test still scans notices only, and
  add a test asserting no fault message contains a URL, a host or a library error string;
  `cargo test -p desktop`
- [ ] 5.3 Hold the fault on `PlayerVm`, cleared by the next successful activation;
  verify with a named headless test `a_fault_clears_on_the_next_successful_activation`
- [ ] 5.4 Render the fault pill in the Output slot with the notice pill's geometry — `#FFFFFF1F`,
  `radius-s`, gap 7, padding `[7,10]` — as a sibling replacement with no z-index; verify with a
  named headless test `the_fault_pill_replaces_the_cluster_and_the_notice`
- [ ] 5.5 Give the fault glyph its own `text_color`, since an `svg` without one paints nothing;
  `cargo check -p desktop`
- [ ] 5.6 Confirm the fault outranks the notice and that the notice returns when the fault clears;
  verify with a named headless test `a_fault_outranks_a_preview_notice`
- [ ] 5.7 Confirm a fault disables no transport control; verify with a named headless test
  `a_fault_keeps_an_interactive_transport`
- [ ] 5.8 Reach a fault by hand — run with networking disabled after the app has started, activate
  a track, and confirm the pill appears, the app stays usable and re-activating with networking
  restored clears it; `cargo run -p desktop`

## 6. Settings and preferences

- [ ] 6.1 Narrow the disclosure row's copy to name crossfade and background playback only, and stop
  it naming audio quality; `cargo test -p desktop`
- [ ] 6.2 Confirm `settings_quality_row_gates_on_plus` still passes unchanged — the derivation moves
  nowhere; `cargo test -p desktop`
- [ ] 6.3 Confirm flipping quality mid-playback does not interrupt or re-fetch the current stream,
  and applies to the next one; verify with a named headless test
  `changing_quality_does_not_interrupt_playback`
- [ ] 6.4 Confirm crossfade and background playback still reach no audio path; verify by grepping
  `packages/desktop/src` for `crossfade` and `background_playback` and finding only the
  preference plumbing and the disclosure copy

## 7. Retire the contradicting statements

- [ ] 7.1 Rewrite the `PlayerVm` doc comment (`player_vm.rs:16-21`) and the `toggle_play` comment
  (`:118-122`), which both state that nothing decodes, nothing streams and nothing ticks
- [ ] 7.2 Rewrite the `PlayState` doc comment (`model/play_state.rs:1-4`), which states that
  nothing in the workspace decodes audio
- [ ] 7.3 Amend `design/implementation-roadmap.md:65-66` — *"Audio decode and output remain a
  non-goal throughout"* — to name this change as the point the non-goal ends, keeping line 67-68's
  no-invented-endpoints rule intact
- [ ] 7.4 Retire the old assertion tests: `toggling_play_does_not_advance_the_position`
  (`headless.rs:930`) and task 4.9 of `player-bar-redesign` (`cargo tree | grep -Ei 'rodio|cpal|symphonia'`
  returning nothing) are now false by design. Replace the first with the tick test from 3.5 and
  record the second as superseded
- [ ] 7.5 Grep the workspace for the claims `"no sound is produced"`, `"no audio"` and
  `"non-goal"` in rendered copy and doc comments, and confirm every remaining hit is about
  crossfade, background playback, play history or covers — not about audio output

## 8. Verification

- [ ] 8.1 `cargo check --workspace` passes
- [ ] 8.2 `cargo clippy --workspace` passes with no new warnings
- [ ] 8.3 `cargo test --workspace` passes on a machine with no audio device available, proving the
  fake engine is the only engine the tests use
- [ ] 8.4 `cargo tree --workspace` shows exactly one `reqwest`, one TLS implementation, one
  `symphonia` and one `tokio` major line
- [ ] 8.5 Run the app signed in: play from search, from a Collection row, from `"Слушать всё"` and
  from the wave hero; confirm sound, an advancing progress fill, working pause, seek, volume, both
  arrows and automatic advance; `cargo run -p desktop`
- [ ] 8.6 Run the app anonymously: confirm a preview-limited track plays exactly the granted window,
  stops silently at the bound, keeps the guest pill and does not walk the queue — or, if an
  anonymous session cannot resolve a stream at all, confirm the fault pill appears and record that
  outcome against the open question in `design.md`
- [ ] 8.7 Confirm the temp storage created for streaming is gone after the app exits and no thread
  holds the output device
- [ ] 8.8 Sign out during playback and confirm the sound stops and the transport reflects it
