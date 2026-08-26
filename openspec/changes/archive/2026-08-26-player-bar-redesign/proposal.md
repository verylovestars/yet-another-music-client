## Why

The player bar is the only surface visible on every route, and it is currently the least
finished thing in the app. It renders the literal strings `"Title"` and `"Artist"` — not
placeholders derived from a track, but two hard-coded words in
`packages/desktop/src/features/player/player_view.rs`. `PlayerVm` holds exactly two fields:
a `PlayState` and a `current_track: Option<String>` that is `None` on every code path. There
is no position, no progress bar, no seek, no volume, no repeat and no queue. The bar's
background is `hsla(26, 0.6, 0.6)` — a warm orange the design explicitly retires, because an
average-cover-colour bar gives unpredictable contrast against arbitrary artwork.

Meanwhile `packages/ymapi` already returns everything the bar needs and nothing consumes it:
`YMApi::track(track_id)` yields a `TrackSummary { id, title, artists, cover_uri, duration }`
that has never reached a view, and `YMApi::playback_limit(track_id)` yields a `PlaybackLimit`
that today only feeds a one-sentence notice.

The design (`design/ym-app-design.md` §8, §9) specifies the bar completely — three zones,
three states, exact tokens — so this change rebuilds it to that specification and puts real
observable state behind the chrome.

## What Changes

- Rebuild the bar to the designed geometry: `h 70`, `radius-l 12`, fill `bg-player`
  (`#1F1D1A`), `h_flex gap space-m 14`, padding `[0, space-m]`, items centred. Three zones:
  **NowPlaying** `w 300`, **Transport** filling the middle, **Output** `w 260`.
- Replace the hard-coded `"Title"` / `"Artist"` with real metadata read from
  `ymapi::TrackSummary`, loaded through a `PlayerVm` command that calls `YMApi::track` and
  `YMApi::playback_limit`.
- Add the progress row the design draws: elapsed `11` · a 3 px track `#FFFFFF26` at radius 2
  with an `accent` fill · total `11`, both times formatted `m:ss`.
- Add the Output cluster: `repeat` 16 · `volume-2` 16 · a 72×3 volume track with a
  `text-on-dark` fill · `list-music` 16, all glyphs `text-on-dark-dim`.
- Give `PlayerVm` the state the controls need — track summary, playback limit, elapsed
  position, volume level, repeat mode, queue contents and a queue-visibility flag — each
  mutated only through a named command that calls `cx.notify()`.
- Implement the three designed states in full: **Играет**, **На паузе, трек не выбран**
  (`"Ничего не играет"` / `"Выберите трек или включите волну"`, like hidden, `play` glyph,
  `0:00` / `0:00`, zero-width fill) and **Гость, превью 30 секунд** (the Output cluster is
  replaced by a pill reading `"Гостям доступно 30 секунд трека"`).
- Make the progress track seekable, clamped to the range `PlaybackLimit` permits; make the
  volume track draggable; make `repeat` cycle; make `list-music` toggle a queue panel.
- Translate the notice strings in `packages/desktop/src/model/playback.rs` from English to
  Russian, keeping the existing invariant that no notice is worded as an error and keeping
  the preview duration read from the response rather than hard-coded.
- Switch the play glyph from `PlayFilled`/`PauseFilled` to the design's `play` / `pause`, and
  the transport arrows from `previous`/`next` to `skip-back` / `skip-forward`.

**Audio output remains a non-goal.** Nothing in this change decodes audio, opens an audio
device or fetches a stream. Elapsed position moves only when a command moves it; pressing
play does not start a clock and produces no sound.

## Capabilities

### New Capabilities

- `player-bar`: the transport surface itself — its geometry and tokens, the track metadata it
  shows, the three states it can be in, the position/volume/repeat/queue state it owns, and
  the interactions on the progress and volume tracks. Owns the answer to "what is the player
  showing, and what can the user do to it".

### Modified Capabilities

- `guest-mode`: the requirement *Playback capability is read from response fields, not error
  codes* is restated. The rule itself is unchanged — capability still comes from response
  fields, and the preview duration is still read rather than assumed — but the constraint is
  now rendered as a pill occupying the bar's right-hand cluster in place of repeat, volume and
  queue, its copy is Russian, and the preview window is described as the range the player may
  play rather than as audio it produces.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`.

- `packages/desktop` —
  `src/features/player/player_view.rs` is rewritten against the design; new sibling modules for
  the now-playing, transport, output and queue pieces. `src/viewmodel/player_vm.rs` grows the
  position, volume, repeat and queue state and the commands that move it.
  `src/model/playback.rs` is localised to Russian and gains a seconds-pluralisation helper.
  New model types for repeat mode and elapsed position. `src/headless.rs` gains
  `#[gpui::test]` cases for each designed state and for the seek clamp.
- `packages/ui` — the bar consumes the tokens and icons added by `design-tokens-and-theme`;
  this change adds no widget of its own to `ui` unless the time formatter proves shared.
- `packages/ymapi` — **not modified.** `TrackSummary` and `PlaybackLimit` are consumed as
  they already exist. No like/unlike endpoint is added, because none exists upstream in the
  wrapper today and this change does not invent endpoints.

**Depends on** `design-tokens-and-theme` for the corrected numeric tokens (`radius-l 12`,
`space-m 14`, `space-xs 7`), the `bg-player` / `text-on-dark` / `text-on-dark-dim` / `accent`
colours, and the icons `skip-back`, `skip-forward`, `repeat`, `volume-2`, `list-music`.

**Out of scope:** the shell around the bar (`app-shell-redesign`), every screen body, and
audio decode/output. Nothing here calls a track-selection surface into existence — `home-feed`
and `collection-library` are what will call `PlayerVm`'s load command.
