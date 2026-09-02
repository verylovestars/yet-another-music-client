## Why

The Settings screen's `"Воспроизведение"` group draws three toggles. Two of them are inert. The
`audio-playback` change gave `"Высокое качество звука"` a consumer, but it named the other two as
non-goals and left a disclosure row under them —
`"Настройки записываются и начнут действовать, когда появится воспроизведение"`
(`packages/desktop/src/views/settings.rs:54`). That row is now false: playback exists
(`f02032c`), and the row still says it does not. `Preferences::crossfade` and
`Preferences::background_playback` (`packages/desktop/src/model/preferences.rs:57-60`) are read by
exactly one place, the Settings screen that draws them.

What the two rows promise, and what the app does today:

- `"Плавный переход между треками"`. The engine stops one stream and starts the next with a
  cut: `RodioEngine::play` discards the previous source and appends the new one on one `Player`
  (`packages/audio/src/rodio_engine.rs:140-146`). Nothing overlaps.
- `"Продолжать в фоне"` / `"Окно можно закрыть, воспроизведение не прервётся"`. Closing the
  window drops `AppLayout` (`packages/desktop/src/main.rs:90`) and with it `PlayerVm` and the
  engine, so the sound stops. Nothing quits the process either: no `on_window_closed` handler
  exists, so the app lingers in the Dock, silent, with no window and no `on_reopen` to get one
  back. That is the worst of both readings of the toggle — the music stops *and* the process
  stays.

This change gives both preferences a consumer and removes the disclosure row, which the
`settings` spec already requires of "the changes that implement crossfade and background
playback".

## What Changes

**`packages/audio`**

- `PlayRequest` gains `crossfade: Option<Duration>`. `Some(d)` asks the engine to start this
  request *over* what is playing, fading the new source in and the old one out across `d`.
  `None` is today's cut. `FakeEngine` records it like every other field.
- `RodioEngine` holds two `Player`s on the one mixer instead of one, and alternates between them
  for a crossfade. The gain ramp runs on the loader thread after the new decoder is appended,
  writing both players' volumes every 20 ms until the fade elapses; then the outgoing player is
  emptied. A cut, a pause, a stop or a second `play` ends any ramp in flight.

**`packages/desktop`**

- `model/crossfade.rs`: `CROSSFADE` (3 s) and the pure rule `crossfade_due(position, duration)`.
- `model/window_policy.rs`: `AfterLastWindow { Quit, KeepPlaying }` and the pure rule
  `after_last_window(background_playback, play_state)`.
- `PlayerVm`: the position tick asks the rule on every poll; when the transition is due and the
  queue has a next entry, the queue advances early with `crossfade: Some(CROSSFADE)`. Only a
  `Full` track with a known duration crossfades, only once per loaded stream, and only when the
  preference is on. Previews never crossfade; they never walk the queue either.
- `main.rs`: the ViewModel graph is built once, before the window, and held in an app-level
  global. `AppLayout` takes it rather than building it. A last-window-close consults the policy:
  quit, or keep the process and the sound. While no window is open, the player stopping quits the
  process, and a Dock click reopens the window on the same ViewModels.
- `views/settings.rs`: the disclosure row and its constant are deleted.
- `viewmodel/preferences_vm.rs`: the two commands' docs stop claiming there is no audio path.

**Specs**

- `settings`: MODIFIED *Playback rows record preferences and claim nothing about audio* → the
  three rows all have consumers and the disclosure is gone.
- `audio-playback` (delta against the pending `audio-playback` change's capability): MODIFIED
  *Only the quality preference gains a consumer* → all three do; ADDED *Tracks crossfade when the
  preference says so*.
- `app-shell`: ADDED *Closing the last window follows the background-playback preference*.

## Non-Goals

- A crossfade duration control. The design draws a toggle; the length is a constant.
- Gapless (zero-overlap) transitions, volume normalisation, or using `TrackFileInfo::gain`.
- A menu bar, a `Cmd-Q` binding, or a Dock menu. Quitting a windowless app is the Dock's
  right-click `Quit`, which already terminates the process.
- Restoring window bounds or route on reopen beyond what the surviving ViewModels already hold.
- Linux/Windows lifecycle. `on_reopen` is a macOS notion; the close policy is portable.

## Capabilities

### Modified Capabilities
- `settings`
- `audio-playback`
- `app-shell`

## Impact

- `packages/audio`: `PlayRequest` gains a field (every literal in `packages/desktop` updates),
  `RodioEngine` internals change, `FakeEngine` unchanged apart from the field.
- `packages/desktop`: `main.rs` restructured around a `Services` global; `PlayerVm` gains a
  transition path; two new model files; Settings loses one row.
- The pending `audio-playback` change's non-goals list names both features as "its own change".
  This is that change, for both.
