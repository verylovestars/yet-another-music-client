## 1. `packages/audio`: the engine crate

- [x] 1.1 Create `packages/audio` (edition 2024) and add it to the workspace members and to
  `[workspace.dependencies]` as `audio = { path = "packages/audio" }`; `cargo check --workspace`
- [x] 1.2 Add `rodio = { version = "0.22.2", default-features = false, features = ["playback", "mp3", "mp4", "symphonia-simd"] }`.
  `playback` is what pulls `cpal`; with `default-features = false` it must be listed explicitly.
  `mp4` covers an AAC/M4A answer from the file-info endpoint; `cargo check -p audio`.
  **Observed:** `mp4` was not optional in the end — the service answers `aac-mp4` for every tier
  an entitled account can ask for, so without it there is nothing to play. See 2.2.
- [x] 1.3 Add `stream-download = { version = "0.24.3", default-features = false, features = ["reqwest", "temp-storage", <tls>] }`
  and confirm at compile time that `StreamDownload<TempStorageProvider>` satisfies
  `rodio::Decoder`'s `Read + Seek + Send + Sync + 'static` bound; `cargo check -p audio`.
  **Observed:** it satisfies the bound; the open question in `design.md` about `Sync` is closed.
- [x] 1.4 Choose `<tls>` so exactly one TLS implementation resolves in the graph beside `ymapi`'s
  `reqwest`. **Observed:** `reqwest-rustls`. `cargo tree --workspace -i rustls` shows one
  `rustls v0.23.35` shared by `stream-download`, `yandex-music`, `ymapi` and `gpui`'s own
  `zed-reqwest`; `cargo tree --workspace -i native-tls` matches no package at all; one `reqwest`
  version in the graph. `reqwest` 0.13 already defaults to rustls, so there was no second stack to
  avoid — the task's premise about `default-tls` was wrong.
- [x] 1.5 Bump `tokio` in `packages/audio` and `packages/ymapi` to the line `stream-download` 0.24
  requires (≥ 1.52) and confirm the features in use still compile; `cargo check --workspace`
- [x] 1.6 Define the port: `PlayRequest { url, byte_len, mime_hint, end_bound }`,
  `AudioEvent`, `EndReason { FileEnd, Bound }`, `AudioFault` and the `AudioEngine` trait.
  **Amended:** no `AudioEvent::Position` and no `events()` channel. The caller already wakes on a
  timer to read the position, so events are drained by `poll_event()` on the same wake-up; a
  second delivery mechanism would have bought nothing. `AudioFault` carries no payload, so a
  signed URL structurally cannot reach a rendered string.
- [x] 1.7 Confirm the crate imports neither `gpui` nor `gpui_component` and names no Yandex type;
  verify by grepping `packages/audio/src` for `gpui`, `ymapi`, `token` and finding zero hits
- [x] 1.8 Implement `RodioEngine` with the decoder builder rather than bare `Decoder::new`;
  `cargo check -p audio`. **Observed:** the trap is real and now covered — the manual run seeks
  backwards successfully, which is the exact operation that fails without a byte length.
- [x] 1.9 Open the output device lazily on the first `play`, not in the constructor, and turn a
  device failure into `AudioFault` rather than a panic or an `unwrap`; `cargo test -p audio`
- [x] 1.10 Apply `end_bound` by truncating the decoded source, so the bound holds without any
  polling, and emit `EndOfTrack { reason: Bound }` when it is reached; `cargo test -p audio`.
  **Observed:** a three-second bound stopped the audio at 3.00 s and reported `Bound`.
- [x] 1.11 Implement `FakeEngine`: records every call in order, answers `position()` from a value
  the test sets, and lets a test emit `EndOfTrack` and `Fault` on demand; `cargo test -p audio`
- [x] 1.12 Add `#[ignore]`d integration tests and an `examples/smoke` target for manual
  verification. **Observed:** `cargo test -p audio -- --ignored` passes three cases — position
  advances, the bound reports itself, an unreachable URL faults rather than panicking — and the
  manual run shows the position advancing at wall-clock rate, freezing across a pause, resuming,
  and landing a backward seek.
- [x] 1.13 Confirm `stop` and dropping the engine cancel the download and release temp storage.
  **Observed:** the storage provider is given the prefix `ym-audio-` so the files can be found.
  During playback `lsof` shows exactly one, `$TMPDIR/ym-audio-ywowb5`, held by the process; after
  exit zero files match the prefix and no process remains.

## 2. `packages/ymapi`: stream resolution

- [x] 2.1 Add `src/stream.rs` with `StreamSource` and `StreamQuality { Standard, High }`;
  `cargo check -p ymapi`. **Amended:** `is_preview` is `Option<bool>`, not `bool` — the file-info
  endpoint carries no such field, and `false` would have been a claim it never made.
  `StreamSource::container_hint()` maps the service's codec name onto Symphonia's registered
  extension, because `aac-mp4` matches no demuxer and `m4a` does.
- [x] 2.2 Add `YMApi::stream_source(&self, track_id, quality) -> Result<StreamSource, ApiError>`
  preferring `get_file_info` with an explicit `.quality(..)` and `.codecs(..)`; `cargo check -p ymapi`.
  **Observed, and it changed the design:** the quality mapping was chosen by probing a real
  account with `probe_what_the_service_offers`, kept in the tree for the next person who doubts
  it. Asking for the codecs this build can decode returns `Low → aac 192`,
  `Normal → aac-mp4 192`, `Lossless → aac-mp4 256`. So `Standard → Normal` and `High → Lossless`:
  `Low` costs a worse container at the same bitrate, and bare `aac` is an ADTS stream with no seek
  table. `Lossless` is safe only because the codec set excludes FLAC, which a test now pins.
  The original plan of `High → Normal` would have shipped 192 kbps to a Plus account.
- [x] 2.3 Fall back to `get_download_info` + `TrackDownloadInfo::get_direct_link(&reqwest::Client)`
  when file-info does not answer, passing the crate's own client so the `XGRlBW9FXlekgbPrRHuSiA`
  signing stays inside `yandex-music`; `cargo check -p ymapi`
- [x] 2.4 Confirm no URL, host, salt or signature is assembled by code in this workspace; verify by
  grepping `packages` for `get-mp3`, `XGRlBW9` and `md5` and finding zero hits
- [x] 2.5 Derive `is_preview` from `get_download_info` / the track's `preview_duration`, and reuse
  `PlaybackLimit::refined_by_stream` rather than writing a second refinement rule;
  `cargo test -p ymapi`
- [x] 2.6 Add `YMApi::activation(&self, track_id, quality)` returning metadata, limit and stream
  source from one pass. **Counted:** before, one activation was `track()` — 1 request — plus
  `playback_limit()` — `get_account_status` + `get_track` + `get_download_info` — for **4
  requests and no stream**. Now one pass makes `get_account_status` + `get_track` +
  `get_download_info` + `get_file_info` = **4 requests and a playable URL**. The fallback path
  adds the download-info XML fetch only when file-info declines, and reuses the download-info
  list the pass already has instead of asking again.
- [x] 2.7 Keep `playback_limit` working for callers that only want the verdict, without duplicating
  the request the new method already makes; `cargo test -p ymapi`. **Observed:** both now call one
  `resolve_capability`, so the limit rule exists once rather than twice.
- [x] 2.8 Add unit tests for the file-info/download-info selection and for quality mapping that
  need no network; `cargo test -p ymapi` — 43 pass.
- [x] 2.9 Add a `#[ignore]`d integration test behind a real token asserting a resolvable URL, and
  record whether an anonymous client gets one. **Answered:** an anonymous client *does* get one.
  `limit=Preview { duration: 30s }`, `stream=mp3 @ 128`. So a guest hears a real 30-second
  preview rather than a fault, and the guest pill describes something that now happens.
  Authenticated: `Standard → aac-mp4 192`, `High → aac-mp4 256`, `byte_len` absent from the
  response in both cases — which is why the reader's own `content_length` is the fallback.
- [x] 2.10 Probe whether the resolved URL honours a `Range` request. **Answered: yes.** The signed
  URL answers `206 Partial Content` with `content-range: bytes 0-1023/11345559`. No
  `accept-ranges` header is sent, so the answer had to be probed rather than read. Backward
  seeking past the cached window therefore works and `with_coarse_seek` is not needed.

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
- [x] 7.3 ~~Amend `design/implementation-roadmap.md:65-66`~~ — the roadmap was removed once all
  eight changes it sequenced were archived; its audio non-goal is gone with it. The
  no-invented-endpoints rule survives in this change's design.md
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
