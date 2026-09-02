## Context

Sound comes from `RodioEngine` (`packages/audio/src/rodio_engine.rs`): one `MixerDeviceSink`,
one `Player` on its mixer, one loader thread per `play` that opens the HTTP stream, builds the
Symphonia decoder, appends it and then blocks in `sleep_until_end` to report `EndOfTrack`. A
generation counter lets an abandoned loader drop its work silently. `PlayerVm`
(`packages/desktop/src/viewmodel/player_vm.rs`) polls `engine.position()` four times a second
from one retained tick task and drains events on the same wake-up; `EndOfTrack { FileEnd }`
calls `next_track`, which resolves the next id through the backend and calls `engine.play`.

The ViewModel graph — `AppVm`, `CollectionVm`, `PlayerVm`, `LikedVm`, `SessionVm`,
`PreferencesVm`, `ThemeVm`, `LikesVm`, `LibraryVm`, `PlaylistCreateVm` — is built inside
`AppLayout::new` (`packages/desktop/src/main.rs:137`), which is the window's root view. Six of
those are also installed as globals, so they already outlive the window; the four that are not
(`AppVm`, `CollectionVm`, `PlayerVm`, `LikedVm`) die with it, and the engine dies with
`PlayerVm`. No `on_window_closed` or `on_reopen` handler exists.

## Goals / Non-Goals

**Goals**

- `"Плавный переход между треками"` on: the next queue entry starts before the current one
  ends, and the two overlap with one fading out as the other fades in.
- `"Продолжать в фоне"` on: closing the window while playing keeps the sound; the Dock icon
  brings the window back on the same state. Off: closing the window quits.
- No silent Dock zombie in either mode: a windowless process either has sound or exits.
- The headless suite still runs with no audio device and no real window lifecycle.

**Non-Goals**

- Perfect sample-accurate overlap. The next stream is resolved over the network when the fade is
  due; the overlap is as long as the fade minus that latency.
- Anything listed under Non-Goals in the proposal.

## Decisions

### 1. The crossfade is a field on `PlayRequest`, not a second method

`PlayRequest { crossfade: Option<Duration> }` rather than `play_crossfading(..)`. The request
already carries everything about *what* to play; how to enter it is one more attribute of the
same request. `FakeEngine` records the request whole, so a test asserts
`last_play().crossfade == Some(CROSSFADE)` with no new recording code. The one literal in the
app (`player_vm.rs:926`) sets it.

### 2. Two players on one mixer, alternating

`rodio::Mixer` sums whatever is connected to it. Two `Player::connect_new(sink.mixer())` give
two independent queues with independent volume, position and `sleep_until_end`. The engine keeps
`players: [Arc<Player>; 2]` and `active: usize`. A cut `play` uses the active player and empties
both. A crossfading `play` empties the *inactive* player (the previous fade's outgoing, if any),
swaps `active`, sets the new player's volume to zero and loads into it; the old active becomes
the outgoing.

Considered and rejected: `Source::fade_in` / `fade_out` on the decoders. `fade_out` needs the
source's total length at construction, which a stream still downloading does not know, and it
cannot be applied to a source already appended. `Player::set_volume` is a shared `Mutex<f32>`
the audio thread reads through `periodic_access` every few milliseconds, so ramping it from a
thread is what the library already does internally for volume changes.

### 3. The ramp runs on the loader thread, after the append

The fade cannot start before the incoming decoder exists, and the loader thread is the one that
knows when that is. After `player.append(decoder)` it loops: every 20 ms, `t = elapsed / fade`,
incoming volume `= user_volume * t`, outgoing `= user_volume * (1 - t)`; then it empties and
pauses the outgoing, sets the incoming to `user_volume`, and only then blocks in
`sleep_until_end`. `user_volume` is re-read from the shared cell each step, so a volume drag
during a fade lands. A `fade` generation counter, bumped by every `play`, `pause` and `stop`,
ends the loop early; the caller that bumped it owns the volumes from then on.

If the stream cannot be opened or decoded in crossfade mode, the outgoing player is emptied
before the fault is pushed. The alternative — letting the old track run out with its end
discarded by the generation check — leaves sound playing under a fault pill that says playback
did not start.

### 4. The rule is a pure function; the ViewModel only asks it

`model/crossfade.rs`:

```rust
pub const CROSSFADE: Duration = Duration::from_secs(3);
pub fn crossfade_due(position: Duration, duration: Option<Duration>) -> bool
```

True when `duration` is known and `position + CROSSFADE >= duration`, false for an unknown
duration and for `position == 0`. `PlayerVm::poll_engine` calls it after reading the position,
under its own guards: playing, `stream_loaded`, `limit == Full`, the preference on, the queue has
a next entry, and `crossfade_started` is false. It then sets the flag and advances the queue
through `go_to(index, Some(CROSSFADE))`. The flag is cleared in `apply`, so each loaded stream
fades at most once; a two-second track with repeat on fades into itself once and the engine
handles the re-entry.

The transition rides on the activation: `activate` stashes it in `self.transition`, and `apply`
takes it into the `PlayRequest`. A user click between the two calls `activate(.., None)`, which
overwrites the stash — a cut, which is what a click means.

### 5. The tick stops on the trigger

`poll_engine` returns `false` after starting the transition. `apply` starts a fresh tick when the
stream is loaded, and `fail` clears it. Letting the old tick run would poll the outgoing player's
position while the bar already names the next track.

### 6. A `Services` global, built before the window

`main.rs` gains `struct Services { app, collection, player, liked, theme, .. }` marked
`Global`, built by `fn services(cx: &mut App) -> Services` exactly once in `Application::run`
before `open_window`. `AppLayout::new(window, cx)` reads it and builds only views. The six
existing `set_global` calls move into `services`; nothing about how they are read changes.

`ThemeVm` is the one ViewModel constructed from the window (its system appearance). It is built
in `services` with `Appearance::Light` and told the real appearance by `AppLayout::new` through
the existing `system_appearance_changed` command, which is the same call the appearance observer
already makes — so a reopened window corrects the theme the same way a system switch does.

`CoverCache` stays per window. It is not observable state and its disk tier is shared through the
directory, so a rebuilt cache costs one prune and no correctness.

### 7. Close policy in the model, lifecycle in `main.rs`

`model/window_policy.rs`:

```rust
pub enum AfterLastWindow { Quit, KeepPlaying }
pub fn after_last_window(background_playback: bool, play_state: PlayState) -> AfterLastWindow
```

`KeepPlaying` only when the preference is on *and* the state is `Playing`. A paused player has
nothing to keep alive; keeping the process for it is the Dock zombie the app has today.

`main.rs` registers three handlers, all outside any view:

- `cx.on_window_closed`: if `cx.windows()` is empty, ask the rule with the preference and the
  player's state; `Quit` → `cx.quit()`.
- `cx.observe(&player)`: if no window is open and the player is no longer `Playing`, `cx.quit()`.
  This covers the queue running out, a fault, and sign-out (which already stops playback).
- `Application::on_reopen`: if no window is open, `open_main_window(cx)`. GPUI fires this only
  when the app has no visible windows, so a Dock click on a windowed app is untouched.

`open_main_window` is the existing `open_window` call, extracted so launch and reopen share it.

### 8. The disclosure row goes, and nothing replaces it

The `settings` spec says the row "SHALL be removed by the changes that implement crossfade and
background playback". Both are implemented here, so the row and `PLAYBACK_DISCLOSURE` are
deleted. The two secondary lines now describe what happens.

## GPUI constraints that shape this

- Entities are owned by the `App`, not the window; an `Entity<T>` held by a `Global` survives
  every window. That is what makes decision 6 a move rather than a rewrite.
- A `Task` spawned from an entity context is app-level: the position tick keeps running after the
  window closes, which is what keeps the queue advancing in the background.
- `on_window_closed` runs after the window is gone; `cx.windows()` is the only question to ask
  there. `on_reopen` is registered on `Application`, before `run`.
- `observe_window_appearance` is per window and is re-registered by each `AppLayout`.
- No window-lifecycle test exists in `TestAppContext` that is worth the flakiness; the rule is a
  plain `#[test]`, and the wiring is a manual task.

## Risks / Trade-offs

- **Overlap shorter than the fade.** The next stream resolves over the network when the fade is
  due, so the first few hundred milliseconds of the three seconds are the old track alone.
  Accepted: resolving the next stream early would be a prefetch change with its own cache and
  cancellation story.
- **Two decoders during the fade.** For three seconds, two Symphonia decoders and two HTTP bodies
  are live. The audio-playback requirement "only one stream is being downloaded and decoded at a
  time" is loosened to permit exactly this overlap; the outgoing is emptied and its reader dropped
  when the fade ends.
- **Background off + playing + close = silence and exit.** That is what the toggle says.
- **A windowless app with nothing to play exits without asking.** Quitting is what the user
  asked for by closing the window; the process stayed only for the sound.

## Open Questions

None. The one product choice — the fade length — is a constant in one file.
