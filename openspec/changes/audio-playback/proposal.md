## Why

The app has a complete transport and no sound. `PlayerVm` holds `play_state`, `track`, `limit`,
`position`, `volume`, `repeat`, `queue` and `queue_visible`, and its own doc comment states the
problem plainly (`packages/desktop/src/viewmodel/player_vm.rs:16-21`): *"there is no decoder, no
output device and no stream fetch in this workspace, and in particular nothing advances `position`
on a clock"*. `toggle_play` flips an enum. Four surfaces — search results, Home's wave hero,
Collection rows and `"Слушать всё"` — call `load_track` / `play_queue`, and every one of them ends
in a bar that says `pause` and produces silence. `skip-back` and `skip-forward` are rendered with
no `on_click` at all (`player_view.rs:322-327`, `348-353`).

That was deliberate: `design/implementation-roadmap.md:65-66` made audio a non-goal for all eight
preceding changes, and three documents now forbid it — `openspec/specs/player-bar/spec.md:124-144`
(*"SHALL NOT decode audio, open an audio device, or fetch a stream"*), the roadmap line above, and
the `PlayerVm` doc comment. This change is the one that lifts that constraint, and it must
supersede those requirements explicitly rather than quietly contradict them.

Two facts found during investigation make it a smaller change than the roadmap assumed:

- **`yandex-music` 0.7.0 already resolves a playable URL.** `YandexMusicClient::get_file_info`
  returns a `TrackFileInfo` whose `url` / `urls` are already direct — no XML round trip, no md5
  step — with `.quality(..)` and `.codecs(..)` on its options builder. The older path,
  `get_download_info` plus `TrackDownloadInfo::get_direct_link(&reqwest::Client)`, is also present
  and does the `XGRlBW9FXlekgbPrRHuSiA` signing internally. `ymapi` already calls
  `get_download_info` for `PlaybackLimit` (`packages/ymapi/src/client.rs:155-166`) and throws the
  URL away. No endpoint has to be invented, which keeps `design/implementation-roadmap.md:67-68`
  satisfied.
- **`ymapi::runtime` is already the template for a non-GPUI thread.** A package owning its own
  runtime and handing results back through a channel a GPUI task can await
  (`packages/ymapi/src/runtime.rs:8-56`) is exactly the shape an audio engine needs.

The preferences are also waiting: `Preferences { high_quality, crossfade, background_playback }`
persist today with no consumer, and `openspec/specs/settings/spec.md:194-205` requires a
disclosure row to be **removed by the change that adds audio output**. Only one of the three
gains a consumer here, so that row narrows rather than disappears.

## What Changes

- Add a new workspace package `packages/audio` that owns the decoder, the output device and its
  own audio thread. It is Yandex-free: it takes an HTTP URL, an optional byte length and an
  optional hard end bound, and reports position and end-of-track back through a channel. It
  depends on `rodio` 0.22 (`playback`, `mp3`, `mp4`/`aac`, `symphonia-simd`) and
  `stream-download` 0.24 so playback starts before the file has finished downloading.
- Expose the engine behind a trait so the headless tests never open a real output device. The
  production implementation is the `rodio` one; the tests get a fake that answers position
  queries from a value they control.
- Add `YMApi::stream_source(track_id, quality)` to `packages/ymapi`, returning a `StreamSource
  { url, codec, bitrate_kbps, byte_len, is_preview }`. It prefers `get_file_info` and falls back
  to `get_download_info` + `get_direct_link`. The existing `PlaybackLimit` derivation is reused,
  not duplicated: `refined_by_stream` already exists for exactly this.
- Make `PlayState` mean what it says. `toggle_play` starts and stops real audio; `set_track` /
  `play_queue` resolve a stream and begin decoding; `seek_to` moves the decoder as well as the
  label; `set_volume` sets the output gain.
- Replace `position` as a written field with `position` as a **reading of the decoder**. A single
  latest-wins task polls the engine roughly four times a second while audio is running, writes
  the position through a command and notifies. Pausing drops the task; nothing ticks while
  nothing plays.
- Bound the audio, not only the bar, by the reported `PlaybackLimit`. A `Preview { duration }`
  track stops exactly at the preview end, and that stop is an expected outcome, not an error.
  An `Unavailable` track never resolves a stream at all.
- Wire the two dead transport arrows and make the queue advance: `next_track`, `previous_track`,
  auto-advance on end-of-track, `RepeatMode::Off` stopping after the last track and
  `RepeatMode::All` wrapping. `queue` becomes an ordered list plus a current index, so "what
  plays next" is a fact rather than an assumption.
- Add a **playback fault** state, separate from `PlaybackNotice`. A notice describes a limit and
  may never be worded as an error; a fault describes a stream that could not be resolved, a
  device that could not be opened or a download that died, and it must say so honestly. The
  fault takes the same slot as the notice, with the fault winning when both apply.
- Give `Preferences::high_quality` a real consumer: it selects the quality asked of
  `get_file_info`, still gated on Plus by the existing `quality_control` derivation. `crossfade`
  and `background_playback` gain none, so the Settings disclosure row narrows to name those two
  instead of being deleted.
- Stop cleanly: changing track cancels the previous download and drops the previous decoder;
  signing out stops playback; the audio thread does not outlive the app.

**Explicitly not in this change:** crossfade (`rodio` has no crossfade primitive; it needs two
players and gain ramps), background playback after the window closes (needs a process that
survives window close), gapless album playback, cover artwork, lyrics, a like/unlike endpoint,
volume normalisation from the API's `gain` field, and HLS — `yandex-music` 0.7.0 exposes no HLS
path at all.

## Capabilities

### New Capabilities

- `audio-playback`: the audio pipeline itself — stream resolution, decode, output, the position
  the decoder reports, the preview bound, queue advance, and the fault states the pipeline can
  reach. Owns the answer to "is sound actually being produced, from what, and what happens when
  it cannot be".

### Modified Capabilities

- `player-bar`: the requirement *The progress row reports position without implying playback* and
  its scenarios *Position is state, not a clock* and *No audio pipeline is introduced* are
  retired and replaced. The geometry, the copy, the three designed states and the seek clamp are
  unchanged; what changes is that the position now comes from a decoder, the progress fill does
  advance while playing, and the two transport arrows become live controls.
- `guest-mode`: *Playback capability is read from response fields, not error codes* keeps its
  rule and loses its escape hatch. The preview window now bounds audio as well as seeking, and
  the sentence deferring audio to "elsewhere" is replaced by the hard stop this change
  implements.
- `home-feed`: the wave hero and the shared widgets no longer state that no audio is produced.
  Activating the wave starts the first track for real.
- `collection-library`: *Row activation and "Слушать всё" set player state from the current list
  order* keeps the command shape and drops *No audio SHALL be decoded or produced*. Activation
  now also establishes the queue the transport advances through.
- `settings`: *Playback rows record preferences and claim nothing about audio* is narrowed.
  `"Высокое качество звука"` gains a real consumer; the disclosure row stays but names only
  crossfade and background playback, which remain recorded and inert.

## Impact

**Packages touched:** `packages/audio` (new), `packages/ymapi`, `packages/desktop`. `packages/ui`
is **not** modified.

- `packages/audio` — new crate. No `gpui` dependency, no Yandex types, no `serde`. Exposes a
  trait, a `rodio` implementation, a fake for tests, a command surface (`play`, `pause`,
  `resume`, `seek`, `set_volume`, `stop`) and an event channel (`Position`, `EndOfTrack`,
  `Fault`).
- `packages/ymapi` — `client.rs` gains `stream_source`; a new `stream.rs` holds `StreamSource` and
  `StreamQuality`. `Cargo.toml` bumps `tokio` to the line `stream-download` requires. The
  `playback_limit` path is refactored to share one `get_download_info` call with stream
  resolution rather than issuing a third request per activation.
- `packages/desktop` — `viewmodel/player_vm.rs` is the main body of work: it takes the engine by
  injection, owns the position poll task, the queue index and the fault state.
  `model/playback.rs` gains the fault type beside `PlaybackNotice`. `model/queue.rs` is new
  (ordered ids plus a current index, `gpui`-free and unit-testable).
  `features/player/player_view.rs` wires `skip-back` / `skip-forward` and renders the fault pill.
  `main.rs` constructs the engine once and injects it. `headless.rs` gains cases for the tick,
  the preview stop, queue advance, repeat wrapping and the fault precedence, all against the
  fake engine.
- **New dependencies:** `rodio` 0.22.2, `stream-download` 0.24.3, and a `tokio` bump from 1.48 to
  ≥ 1.52 in `packages/ymapi`. `rodio`'s Symphonia decoder is MPL-2.0; `cpal` on macOS needs no
  system package. None of the three is currently in `Cargo.lock`, so this is the first change in
  the project to add packages rather than edges.

**Depends on** nothing unlanded. `player-bar-redesign` supplied the transport state this change
fills in, and `guest-mode-and-auth` supplied the `PlaybackLimit` this change enforces in audio.

**Out of scope:** every non-goal listed above, plus any change to the bar's geometry, tokens or
Russian copy beyond the fault pill's own string.
