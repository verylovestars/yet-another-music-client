## Context

### What exists today

`PlayerVm` (`packages/desktop/src/viewmodel/player_vm.rs`, 297 lines) holds `play_state`,
`track: Option<TrackSummary>`, `limit: Option<PlaybackLimit>`, `position: Duration`,
`volume: f32` (0.64 on launch), `repeat: RepeatMode`, `queue: Vec<TrackSummary>`,
`queue_visible: bool` and one `task: Option<Task<()>>`. Commands: `toggle_play`, `set_track`,
`load_track`, `seek_to`, `set_volume`, `cycle_repeat`, `toggle_queue`, `close_queue`,
`play_queue`, `set_queue`. `seekable_to()` (`:107-116`) maps the limit to a furthest position:
`Unavailable → None`, `Preview { duration } → duration.min(total)`, `Full | None → total`.

`load_track` (`:152-184`) builds a client from the session token, calls `YMApi::track`, then
`YMApi::playback_limit`, then `set_track` and pushes the limit into `SessionVm`. That is **two**
round trips per activation and `playback_limit` itself makes two more requests internally
(`packages/ymapi/src/client.rs:136-169`: `get_track` then `get_download_info`), so an activation
costs three requests and still resolves no URL.

`queue: Vec<TrackSummary>` is written only by `set_queue`, which is marked
`expect(dead_code, reason = "consumed by collection-library")`. `play_queue(ids, start)`
(`:245-257`) throws the queue away — it keeps `ids[start]` and calls `load_track`. So today
nothing in the app knows what plays next.

`skip-back` (`player_view.rs:322-327`) and `skip-forward` (`:348-353`) are rendered by the local
`control(..)` helper with **no `.on_click`**. `PlayerVm` has no `next_track` / `previous_track`.

Four call sites start playback: `search_bar.rs:154` (`load_track`), `home_vm.rs:142-143`
(`set_track` then `load_track`), `collection.rs:222-223` and `:339-340` (`play_queue`).

`packages/ymapi` owns a two-worker tokio runtime behind a `oneshot` bridge
(`runtime.rs:8-56`) precisely because GPUI's executor is not a tokio reactor. Everything in the
crate goes through `run(..)`.

### What the API actually offers

Verified against `yandex-music` 0.7.0 source:

- `YandexMusicClient::get_file_info(&GetFileInfoOptions) -> Result<TrackFileInfo, ClientError>`.
  Options builder: `.quality(Quality)`, `.codecs(impl IntoIterator<Item = Codec>)`,
  `.is_encrypted(bool)`; defaults `Quality::Lossless`, all seven codecs, `is_encrypted = false`.
  `TrackFileInfo { bitrate: u32, codec: String, gain: bool, quality: String, real_id: String,
  size: Option<u64>, track_id: String, transport: String, url: String, urls: Vec<String> }`.
  `url` is **already direct**. Request signing (HMAC-SHA256, key `p93jhgh689SBReK6ghtw62`) is
  done inside the crate. The crate's own doc comment on `get_download_info` says to prefer this.
  It carries **no `preview` field**.
- `get_download_info(&GetDownloadInfoOptions) -> Result<Vec<TrackDownloadInfo>, ClientError>`.
  `TrackDownloadInfo { codec: String, gain: bool, preview: bool, download_info_url: String,
  direct: bool, bitrate_in_kbps: u32 }`, plus
  `TrackDownloadInfo::get_direct_link(&reqwest::Client) -> Result<String, ClientError>` which
  fetches the XML, parses `{ host, path, ts, region, s }` and builds
  `https://{host}/get-mp3/{md5(SALT + path[1..] + s):x}/{ts}{path}`. The salt is already in the
  crate. `region` is **not** `Option` in the deserialiser, so a response omitting it fails with
  `ClientError::XmlParseError`.
- **Not available in 0.7.0:** HLS/m3u8 in any form, a `pb=`-style endpoint, a streaming-body
  helper, and any decryptor for `transport = encraw`. `is_encrypted(true)` is therefore unusable.
- `is_preview` can only come from `get_download_info` or from the track metadata's
  `preview_duration`. `get_file_info` cannot answer it.

This is why stream resolution is written as **file-info first, download-info as fallback**, and
why `preview` detection stays on the path that already exists.

### GPUI constraints that shape this design

- **No reactor.** `reqwest` and `stream-download` both need tokio; GPUI's executor is not tokio,
  and awaiting a reqwest future on a GPUI task panics with *"no reactor running"*
  (`runtime.rs:8-14`). The `StreamDownload` reader must therefore be **created inside** the
  `ymapi` runtime, and the decode loop must run off both executors — on the audio thread.
- **A background spawn gets no context.** `cx.background_executor().spawn(..)` is structurally
  incapable of touching an entity (`AGENTS.md:178-180`), so every value produced off the main
  thread re-enters through a foreground `cx.spawn` task. That is the only way the position can
  reach `PlayerVm`.
- **A dropped `Task` cancels its work; reassigning the field cancels the previous one**
  (`AGENTS.md:159-160`). This is the pause mechanism for the position tick: drop the task, the
  tick stops. No flag, no `should_stop`.
- **A redraw requested during the draw phase is discarded** (`AGENTS.md:190-194`). The tick must
  therefore write through a command from a task, never from `render`.
- **Mutation does not repaint.** Every command that writes the position, the queue index or the
  fault ends in `cx.notify()`.
- **No z-index.** The fault pill occupies the Output cluster's slot exactly as the notice pill
  does — a sibling replacement, not an overlay. `player-bar-redesign` already established that
  construction and it is unchanged here.
- **`svg()` is an alpha mask.** The fault pill's glyph must set its own `text_color` or it paints
  nothing.
- **No transitions** (`MOTION_INTENSITY 2`). The progress fill jumps to each new width four times
  a second. It is not tweened, and it must not be — a tween would interpolate past the position
  the decoder actually reached.

### The MPL question

`rodio`'s Symphonia decoder is MPL-2.0; `rodio` itself is MIT/Apache-2.0. The alternative MP3
feature, `minimp3`, **cannot seek** through the `DecoderBuilder` settings path (`Settings` are
documented as Symphonia-only), and seeking is a shipped requirement of this player. Symphonia is
therefore chosen with the licence recorded here rather than discovered later.

## Goals / Non-Goals

**Goals:**

- Pressing play produces sound from the track the bar is showing.
- The elapsed position on screen is the decoder's position, not an estimate. If they can drift,
  the screen is wrong, so the screen reads the decoder.
- A preview limit bounds the **audio**, not just the scrub bar. A guest hears exactly the window
  the response granted and then silence, with no error.
- The queue is real: activation establishes it, end-of-track advances it, `skip-forward` and
  `skip-back` move through it, and `RepeatMode::All` wraps.
- Failure is visible and honest. A stream that will not resolve, a device that will not open and
  a download that dies each reach the user as a fault — distinct from a limit notice.
- The headless test suite still runs with no audio device present.
- `packages/audio` knows nothing about Yandex; `packages/ymapi` knows nothing about audio.

**Non-Goals:**

- **Crossfade.** `rodio` offers no crossfade primitive. Doing it honestly means two `Player`s and
  two gain ramps driven off one clock, which is its own change. The preference stays recorded and
  inert, and the Settings disclosure row keeps saying so for this toggle.
- **Background playback after window close.** The claim
  `"Окно можно закрыть, воспроизведение не прервётся"` requires a process that survives window
  close and a way back to it. Also its own change; also still disclosed.
- **Gapless album playback.** `rodio` appends gaplessly within one decoder, but this change
  resolves one stream per track and stops between them.
- **Volume normalisation.** `TrackFileInfo::gain` and `TrackDownloadInfo::gain` are read and
  ignored.
- **HLS / encrypted transports.** Not exposed by 0.7.0.
- **Cover artwork, lyrics, play-history reporting, like/unlike.** Untouched.
- **Any geometry, token or copy change to the bar** beyond the fault pill's own string.

## Decisions

### 1. A separate `packages/audio` crate, not a module in `desktop`

`packages/desktop/src/model/` may not import `gpui` and must stay unit-testable, but it also may
not own an OS output device and a decode thread — that is not a domain type. `viewmodel/` is
where commands live, not where threads live. A crate is the honest home, and it mirrors the
precedent `ymapi` already set: a package that owns a non-GPUI execution context and hands results
across a channel.

The boundary is drawn at **HTTP URL in, PCM out**. `packages/audio` takes
`{ url: String, byte_len: Option<u64>, mime_hint: Option<String>, end_bound: Option<Duration> }`.
It never sees a track id, a token or a `PlaybackLimit`. Consequences: it is testable against any
static file URL, and a future switch away from Yandex touches `ymapi` only.

*Rejected:* putting `rodio` directly in `packages/desktop`. It would put a `cpal` device handle
inside the same crate as the view tree, and every headless test would link an audio backend.

### 2. The engine is a trait, and the tests get a fake

```rust
pub trait AudioEngine: Send + Sync + 'static {
    fn play(&self, request: PlayRequest) -> Result<(), AudioFault>;
    fn pause(&self);
    fn resume(&self);
    fn stop(&self);
    fn seek(&self, position: Duration) -> Result<(), AudioFault>;
    fn set_volume(&self, level: f32);
    fn position(&self) -> Duration;
    fn events(&self) -> Receiver<AudioEvent>;   // Position is polled; EndOfTrack/Fault pushed
}
```

`RodioEngine` opens the device lazily on the first `play` — not in the constructor — so
constructing the app on a machine with no output device is not fatal, and the failure is reported
as an `AudioFault` at the moment the user asked for sound. `FakeEngine` records the calls and
answers `position()` from a value the test sets.

This is the single most important decision for testability: `headless.rs` has 2005 lines of
`#[gpui::test]` cases that must keep running in a plain `cargo test` with no CoreAudio device.

*Rejected:* a global `AudioEngine`. Globals are not auto-tracked (`AGENTS.md:125-126`), the engine
is not observable state, and injection at the one construction site (`main.rs:93-148`) is both
simpler and testable.

### 3. `rodio` 0.22 + `stream-download` 0.24, not a full download

`rodio::Decoder` requires `R: Read + Seek + Send + Sync + 'static`, so a raw byte stream is not
enough. Three options were considered:

| Option | Start latency | Memory | Seek | Verdict |
| --- | --- | --- | --- | --- |
| `Cursor<Vec<u8>>` after a full GET | whole file | 2–8 MB per track, all resident | free | rejected: a 4-minute track on a slow link means seconds of silence after a click |
| Temp file written by hand | first bytes | small | hand-rolled | rejected: this is `stream-download` with bugs |
| `StreamDownload<TempStorageProvider>` | first bytes | disk-backed | cached + ranged re-request | **chosen** |

`StreamDownload` implements both `Read` and `Seek`; reads ahead of the download block, backward
seeks come from cache, and forward seeks past the cache restart the request with a `Range`
header. Upstream ships an example pairing it with `rodio` 0.22's `Player` / `DeviceSinkBuilder`,
so the two are known to fit.

**Two traps, both mandatory to avoid:**

1. Bare `Decoder::new(reader)` leaves `is_seekable = false` and `byte_len = None`
   (`rodio` `decoder/builder.rs:83-92`). Backward seek then fails with
   `SeekError::SymphoniaDecoder(RandomAccessNotSupported)` **and** MP3 duration is unavailable.
   The build must be
   `Decoder::builder().with_data(reader).with_byte_len(len).with_seekable(true)
   .with_hint("mp3").with_mime_type("audio/mpeg").build()`, with `len` from
   `StreamDownload::content_length()` — falling back to the API's `TrackFileInfo::size`.
   `with_byte_len` sets `is_seekable` as a side effect (`builder.rs:192-196`).
2. `StreamDownload`'s download task runs on the **ambient** tokio runtime and the reader must
   outlive it, so it is created inside `ymapi`'s runtime and then moved into the audio thread.
   Dropping it cancels the download, which is exactly the desired behaviour on track change.

Whether Yandex's signed URLs honour `Range` requests is **not verified from source** and cannot
be: it is server behaviour. Task 3.6 probes it against a real URL, and the fallback if they do
not is `coarse_seek` plus forward-only seeking within the cached window, recorded as an amendment
rather than left as a silent regression.

*Rejected:* `kira` (needs a `symphonia::MediaSource` wrapper, volume in decibels with a mandatory
`Tween`, no queue), `awedio` (no seek and no position query at all — disqualifying),
`oddio` (raw PCM for games, no decoding), `symphonia` + `cpal` by hand (device negotiation,
resampling, a lock-free ring buffer and a frame clock — that is what `rodio` is), and
`libmpv`/GStreamer (system C libraries to ship per platform for a feature set we do not need).

### 4. Position is polled from the decoder at 4 Hz, never integrated from a wall clock

`rodio::Player::get_pos()` reads a `Mutex<Duration>` the audio thread refreshes every 5 ms. It is
the decoder's own count of what has been played, and it already accounts for pause. A wall-clock
timer started at play would drift against it under buffer underruns, device changes and any
resampling — and a progress bar that disagrees with the sound is the same lie the old spec
refused to tell, just with audio attached.

The tick is 250 ms. The bar renders `m:ss`, so a quarter second is finer than the smallest
visible unit; 60 Hz would repaint the whole window sixty times a second for no visible gain, and
notification re-renders the window tree rather than one entity
(`openspec/specs/app-state/spec.md:151-159`).

The tick is one latest-wins `Task` in a named field. `pause`, `stop`, track change and the
`PlayerVm` being dropped all cancel it by dropping or reassigning the field. There is no
`is_ticking` flag, because the field *is* the flag.

*Rejected:* pushing every position update from the audio thread through a channel. It would be
correct and 200× the traffic, and the receiving side still only repaints on a frame.

### 5. The preview bound is enforced in the decoder, not by the tick

A `Preview { duration }` track is played through a source truncated at `duration`, so the audio
stops at the bound whether or not a tick fires, whether or not the window is visible, and whether
or not the position happened to be read at the right moment. Enforcing it by comparing the polled
position against the limit would overshoot by up to a tick and would depend on the UI being
alive.

`Unavailable` resolves no stream at all: no request is made, the transport stays interactive, and
the existing notice explains why. That preserves
`openspec/specs/player-bar/spec.md:89-93` exactly.

Reaching the bound emits `EndOfTrack` with a flag saying the end was the preview bound rather
than the file's end. `PlayerVm` does **not** advance the queue on a preview stop — advancing
would make a guest's activation of one track walk silently through their whole library in
30-second slices. It stops, keeps the notice, and leaves the transport ready.

### 6. `queue` becomes ordered ids plus an index

`Vec<TrackSummary>` cannot answer "what plays next" for a list whose metadata has not arrived
(`collection-library` explicitly queues ids before their metadata,
`openspec/specs/collection-library/spec.md:202`). The new model type is
`Queue { ids: Vec<String>, index: usize }` in `packages/desktop/src/model/queue.rs`, `gpui`-free,
with `next(repeat) -> Option<usize>` and `previous() -> Option<usize>` as pure functions covered
by plain `#[test]`s. `PlayerVm` keeps a separate `Vec<TrackSummary>` for the queue **panel**,
filled by the batch endpoint `YMApi::tracks` that already re-sorts into request order.

`RepeatMode` stays two-variant (`Off`, `All`) — `model/repeat.rs:1-6` records why a third mode
cannot be told apart with one glyph, and this change does not add an icon.

`previous_track` moves to the previous index; at index 0 it restarts the current track rather
than doing nothing, which is what every player does and is not the same as a no-op.

### 7. A fault is not a notice

`PlaybackNotice` is guarded by a test asserting no notice contains the Russian stems `ошиб`,
`сбой`, `не удалось`, `отказ`, `авари`
(`openspec/specs/player-bar/spec.md:278-283`). That rule is correct for a limit and wrong for a
failure: a stream that would not resolve **is** a failure and must not be dressed as a feature.

So `PlaybackFault` is a separate type in `model/playback.rs`, with its own copy, its own tests,
and no obligation to avoid error words — only the obligation not to leak a technical detail or a
signed URL at the user. Precedence in the Output slot: **fault > notice > cluster**. A guest whose
stream fails sees the fault, not the preview pill, because the preview is no longer the reason
nothing is playing.

Faults are cleared by the next successful activation, and a fault never disables the transport —
the same rule the notice already obeys (`openspec/specs/player-bar/spec.md:89-93`).

### 8. Quality selection reuses the existing Plus gate

`quality_control(session, preferences)` (`views/settings.rs:313-323`) already derives
`SignIn | Locked | Settable(bool)`. Stream resolution asks for the high tier only when the
session holds Plus **and** `high_quality` is set — the stored preference is not trusted on its
own, because it survives a sign-out (`headless.rs:1903-1905` pins that). A non-Plus session asks
for the standard tier. Nothing new is invented in Settings; the derivation moves nowhere.

### 9. One request path per activation, not three

`load_track` currently issues `get_track`, then `playback_limit` (which itself issues `get_track`
again plus `get_download_info`). Adding stream resolution on top would make it four. Instead
`ymapi` grows one method that returns metadata, limit and stream source together from the calls
it already makes, and `playback_limit` keeps its signature for the callers that only want the
verdict. Net effect: an activation drops from three requests to two, and the `download-info`
answer is used for both `preview` detection and the fallback URL instead of being discarded.

## Risks / Trade-offs

- **`tokio` bump 1.48 → ≥ 1.52** (`stream-download` requires it). Same major line, no API break
  expected for the two features `ymapi` uses (`rt-multi-thread`, `sync`). Verified by
  `cargo check --workspace`; if it breaks, the fallback is the `Cursor<Vec<u8>>` path from the
  table above, which needs no new tokio.
- **A second TLS stack.** `ymapi` takes `reqwest` with default features (default-tls);
  `stream-download`'s `reqwest-rustls` would add rustls beside it. Task 1.4 selects the
  `stream-download` TLS feature that matches the existing backend and verifies with `cargo tree`
  that exactly one TLS implementation resolves.
- **`Player::try_seek` blocks the caller 0–5 ms.** The progress bar seeks on `mouse_down`, not on
  every drag frame, so this is one 5 ms stall on the main thread per click. Acceptable; noted so
  that a future scrub-while-dragging interaction knows it must debounce or move the seek off the
  main thread.
- **Signed URL lifetime.** Yandex direct links carry a timestamp. A long pause followed by a
  seek that forces a ranged re-request can hit an expired URL. Handled as a fault with a retry
  that re-resolves the stream, not as a crash.
- **`get_pos()` is per-`Player`, not per-track**, and resets on stop and queue-clear. Because
  this design resolves one stream per track and stops between them, the position is
  unambiguous — but it is the reason the queue index lives in `PlayerVm` rather than being
  inferred from `rodio`'s queue length.
- **Anonymous stream resolution is unverified server behaviour.** Whether `download-info` answers
  a token-less client at all is not knowable from the crate source; the existing code already
  treats it as untrusted (`client.rs:155-159` swallows the error and keeps the metadata verdict).
  The same posture applies: a guest whose stream will not resolve gets a fault, and the app does
  not assume.
- **MPL-2.0 Symphonia** in the dependency graph, accepted deliberately (see above).
- **The three-document contradiction is resolved by deletion, not by wording.** This change
  removes the *No audio pipeline is introduced* scenario, retires the *Position is state, not a
  clock* scenario; the third document, the implementation roadmap's audio non-goal, was deleted
  with the roadmap. Leaving any of the three in place while shipping audio would make the spec
  suite self-contradictory.

## Migration Plan

1. `packages/audio` lands first with its trait, its `rodio` implementation, its fake and a
   manual smoke binary that plays a static URL. Nothing in `desktop` depends on it yet, so the
   app keeps building and the crate is verifiable in isolation.
2. `ymapi::stream_source` lands next, exercised by an ignored integration test that needs a real
   token, plus unit tests for the file-info/download-info selection logic with no network.
3. `PlayerVm` takes the engine by injection with the fake wired in tests and the real one in
   `main.rs`. Audio starts working at this step; the position tick and the preview bound land
   with it.
4. Queue advance and the two transport arrows land after the single-track path is verified by
   hand, so a bug in advance cannot be confused with a bug in playback.
5. The fault pill lands last, because the faults it renders only become reachable once the
   pipeline exists.

Each step leaves `cargo check --workspace`, `cargo clippy --workspace` and
`cargo test --workspace` green, and the app runnable.

## Open Questions — answered

All three were probed against the real service and a real device rather than reasoned about. The
answers changed one decision (see the quality mapping below).

- **Does Yandex's signed URL honour `Range`?** **Yes.** `206 Partial Content` with
  `content-range: bytes 0-1023/11345559`. No `accept-ranges` header is advertised, so this could
  only be settled by asking. Backward seeking past the cached window works and
  `with_coarse_seek(true)` is not needed. Pinned by `the_signed_url_honours_a_ranged_request`.
- **Does the service answer a token-less client?** **Yes, with a preview.**
  `limit=Preview { duration: 30s }`, `stream=mp3 @ 128`. A guest hears a real 30-second preview,
  so the pill that has been promising one since `player-bar-redesign` now describes something
  that happens. Recorded by `an_anonymous_session_is_probed_rather_than_assumed`, which prints
  rather than asserts — this is server behaviour and may change.
- **Is `StreamDownload<TempStorageProvider>` auto-`Sync`?** **Yes** — it satisfies
  `rodio::Decoder`'s `Read + Seek + Send + Sync + 'static` bound, confirmed by compiling.

### What the probe changed

`StreamQuality::to_vendor` was going to be `Standard → Low`, `High → Normal`. Asking the service
for the codecs this build can decode returns, for an entitled account:

| asked | offered |
| --- | --- |
| `Low` | `aac` 192 kbps |
| `Normal` | `aac-mp4` 192 kbps |
| `Lossless` | `aac-mp4` 256 kbps |

So the mapping is `Standard → Normal`, `High → Lossless`. The original would have shipped 192 kbps
to a Plus account and, at the Standard tier, a bare ADTS stream — same bitrate, no seek table.
`Lossless` is safe here only because [`decodable_codecs`] excludes FLAC; a test pins that pairing
so the two cannot drift apart.

The service never offered MP3 through file-info despite being asked for it, and `size` was absent
from every file-info answer — which is why the reader's own `content_length` is the byte-length
fallback rather than a nicety. Only the download-info path returns MP3 (320 and 192 kbps), and it
is the path an anonymous session lands on.
