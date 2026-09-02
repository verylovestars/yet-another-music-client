## Why

The redesigned Collection draws a Shuffle control twice — a 32 px round button beside `Слушать`
on the Overview's `Мне нравится` card and a 34 px one on the Liked screen's hero — and the app has
no way to honour it: `PlayerVm` can start a list only in the order it was handed
(`packages/desktop/src/viewmodel/player_vm.rs:393`, `play_queue(ids, start)`), `model/queue.rs`
has no notion of a reordered queue, and no `shuffle` glyph is extracted from the sprite even though
the sheet carries one (`tools/icons/sprite.svg`, symbols `shuffle_xs` and `shuffle_xxs`). Two
changes — `collection-overview-tab` and `liked-tracks-screen` — will each render that button and
each needs the same command behind it; one change that lands the command, the model and the icon
first is what lets both of them stay independently applicable.

## What Changes

- **`PlayerVm` gains one command**, `play_queue_shuffled(ids: Rc<[String]>, cx)`: take the ordered
  ids a surface is already holding, put them in a random order, and start the first of them. It is
  a fresh start every time, not a toggle — pressing it while the same list is already playing
  begins a new order rather than pausing, which is what the existing `play_queue` does for the
  held track (`player_vm.rs:409-413`).
- **`Queue` gains a pure constructor**, `Queue::shuffled(ids, rng)`, in `model/queue.rs`: a
  Fisher–Yates permutation positioned at index 0, taking its randomness by argument so unit tests
  can seed it and prove it is a permutation. The order the transport walks, repeat wraps and the
  queue panel lists is the shuffled one, because it *is* the queue — nothing downstream learns
  a new concept.
- **No shuffle mode — superseded by `player-shuffle-mode`.** This change was written against the
  Collection boards, which draw Shuffle as an action beside `Слушать`, and it declared that there
  is no persistent "shuffle on" state and no toggle on the player bar. The player-bar board
  (`ym-app-design.pen`, `Board - Player States`) draws Shuffle as a *state* beside `Repeat`, and
  the pending change `player-shuffle-mode` adds the requirement *Shuffle is a mode the queue can be
  taken out of*. That non-goal is therefore retired: the sentence "Shuffling SHALL NOT be a
  persistent mode…" and the scenario *Shuffle is not a mode* have been struck from this change's
  delta spec so the two changes merge in any archive order. What this change ships is unchanged —
  the one-shot command still always begins a new order, starts playback, never pauses a held track,
  and never re-shuffles on wrap.
- **`AppIcon::Shuffle`** — `shuffle_xs` → `shuffle` added to `SPRITE_ICONS` in
  `tools/icons/extract.py`, and the variant added to `packages/ui/src/icon.rs` in the three places
  its tests require.
- **The buttons are not here.** Which surfaces call the command, at what size and with which ids,
  is specified by `collection-overview-tab` and `liked-tracks-screen`. This change ships nothing
  the user can click.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `audio-playback`: gains the requirement *A list can be started in a random order* — ADDED only.
  This capability is introduced by the pending `audio-playback` change
  (`openspec/changes/audio-playback/specs/audio-playback/spec.md`, *The queue is explicit and the
  transport moves through it*), which is where every queue rule already lives; there is no
  `openspec/specs/audio-playback/` yet. The delta here is purely additive so it applies cleanly
  whichever of the two archives first, and it modifies no requirement of that change.
- `design-system` and `player-bar` are **not** modified. *Every icon the design names resolves to
  exactly one embedded file* (`openspec/specs/design-system/spec.md:222`) already governs a new
  glyph, and the bar's chrome, transport and Output cluster are untouched.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`, `tools/icons`. `packages/ymapi` and
`packages/audio` are **not** modified.

- `packages/desktop` — `model/queue.rs` gains `Queue::shuffled` and its tests;
  `viewmodel/player_vm.rs` gains `play_queue_shuffled` and factors the queue-adoption tail of
  `play_queue` into one private helper both commands share; `headless.rs` gains cases against the
  existing fake engine and backend (`wired_player`, `headless.rs:3690`). `Cargo.toml` names
  `rand` 0.9.2, which is already in `Cargo.lock` through `gpui` — an edge, not a package.
- `packages/ui` — `icon.rs` gains `AppIcon::Shuffle`; `assets/icons/shuffle.svg` is generated.
- `tools/icons/extract.py` — one `SPRITE_ICONS` entry.

**Depends on** nothing unlanded: `Queue` and `play_queue` are in `main`
(`a404924`, `f02032c`) even though `audio-playback` is not yet archived.
**Consumed by** `collection-overview-tab` (Liked card shuffle) and `liked-tracks-screen` (hero
shuffle), both of which name `PlayerVm::play_queue_shuffled` and `AppIcon::Shuffle` exactly.
