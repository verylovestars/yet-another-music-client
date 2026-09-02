## Why

The player-bar redesign draws Shuffle **beside Repeat**, in the transport row, as the third
32×32 button of seven (`shuffle` 18, `text-on-dark-dim`). A glyph drawn next to Repeat and tinted
by the same two-token convention is not an action — it is a *state*, and the user will read it as
one: press it, and what comes next is random until it is pressed again.

The app cannot honour that. `PlayerVm` has one shuffle command,
`play_queue_shuffled(ids, cx)` (`packages/desktop/src/viewmodel/player_vm.rs:451`), and it is a
one-shot: it builds `Queue::new(shuffled(&ids, seed_from_clock()).into(), 0)`, starts the first
entry, and remembers nothing. `Queue` (`packages/desktop/src/model/queue.rs:16-23`) is ids plus an
index with no notion of a second order, so there is no way back to the list order once a queue has
been permuted. `PlayerVm` has no `shuffle` field, and `player_view.rs`'s transport row
(`packages/desktop/src/features/player/player_view.rs:620-676`) draws three controls, none of them
Shuffle.

**This change supersedes a declared non-goal.** The pending change `player-shuffle` states, in its
proposal and in the requirement *A list can be started in a random order*
(`openspec/changes/player-shuffle/specs/audio-playback/spec.md`), that there is **no shuffle
mode** — "no persistent 'shuffle on' state, no toggle on the player bar and no re-shuffle on
wrap … The design draws Shuffle as an action beside `Слушать`, not as a state beside `Repeat`."
That was true of the Collection boards it was written against. The player-bar board
(`ym-app-design.pen`, `Board - Player States`, component `PlayerBar` id `QMoHy`) draws it as a
state beside Repeat, so the non-goal is retired here, deliberately and in one place. The one-shot
command keeps its own behaviour: `player-shuffle`'s buttons on the Liked card and the Liked hero
still mean "start this list over, at random", and nothing about them changes.

## What Changes

- **`Queue` remembers the order it was adopted in.** A new private
  `original: Option<Rc<[String]>>` beside `ids`/`index`, with two pure commands:
  `shuffle_upcoming(seed)` permutes only the entries *after* the current index and stores the
  order it replaced; `restore_order()` puts that order back. The current entry does not move and
  the index does not change, in either direction — the two orders share the prefix `[0..=index]`,
  which is what makes the round trip exact even when a list holds the same id twice.
- **`PlayerVm` gains observable `shuffle: bool`** with a getter `shuffle()` beside `repeat()`
  (`player_vm.rs:196`) and one command, `toggle_shuffle(cx)`, that flips it, shuffles or restores
  the live queue, drops the queue panel's metadata cache and `cx.notify()`s.
- **Every newly adopted queue honours the mode.** `adopt_queue` (`player_vm.rs:465`) shuffles the
  upcoming entries when the mode is on, so `play_queue(ids, start)` starts the row the user clicked
  and randomises what follows it. The transport (`next_track` `:552`, `previous_track` `:561`),
  repeat's wrap (`Queue::next_index`, `queue.rs:74`), the end-of-track advance (`:838`) and the
  queue panel all read the effective order, because it *is* the queue's `ids` — nothing downstream
  learns a second concept.
- **`play_queue_shuffled` is unchanged.** It still builds a fully random order and starts entry 0
  without consulting the mode's `holds` toggle. When the mode is on, the queue it adopts is
  remembered as that queue's original order, so a later shuffle-off restores *the order this queue
  was started in* — which for the one-shot is already a random one. Stated in the spec so it is
  not a surprise.
- **The bar draws the mode.** The 32×32 Shuffle button `player-bar-layout` renders inert becomes a
  toggle: `text-on-dark-dim` off, `text-on-dark` on — the same two tokens Repeat already uses
  (`player_view.rs:737-741`, `:757`) — clickable in every state, including with no track loaded, where it
  toggles the mode and nothing else.
- **No persistence.** The mode is not written to preferences and resets to off on restart.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `audio-playback`: gains the requirement *Shuffle is a mode the queue can be taken out of* —
  **ADDED only**. Every queue rule lives in this capability, introduced by the pending
  `audio-playback` change (`openspec/changes/audio-playback/specs/audio-playback/spec.md`, *The
  queue is explicit and the transport moves through it*); there is still no
  `openspec/specs/audio-playback/`. The delta adds one requirement and modifies none, so it merges
  cleanly whichever of `audio-playback`, `player-shuffle` and this change archives first.
  **Supersession, already applied:** `player-shuffle` is unarchived, so its own delta was edited
  rather than the merged spec: the sentence "Shuffling SHALL NOT be a persistent mode…" and the
  scenario *Shuffle is not a mode* have been struck from
  `openspec/changes/player-shuffle/specs/audio-playback/spec.md`, and that change's proposal now
  records that this change supersedes the non-goal. `openspec/specs/` is untouched, and whichever
  of the two archives first leaves the other consistent — tasks §6.2 carries the record.
- `player-bar`: gains the requirement *The shuffle control is a mode, not an action* — **ADDED
  only**. It deliberately does not `MODIFY` *The Output cluster owns repeat, volume and the queue*
  (`openspec/specs/player-bar/spec.md`), because `player-bar-layout` is rewriting that requirement
  concurrently; an ADDED requirement about behaviour composes with whatever geometry that change
  lands.

## Impact

**Packages touched:** `packages/desktop` only. `packages/ui`, `packages/ymapi`, `packages/audio`
and `tools/icons` are **not** modified — `AppIcon::Shuffle` and `assets/icons/shuffle.svg` already
exist (`player-shuffle` §1).

- `packages/desktop/src/model/queue.rs` — `original` field, `shuffle_upcoming`, `restore_order`,
  `is_shuffled`; `insert_next` (`:112`) and `insert_next_all` (`:137`) keep the two orders aligned;
  new unit tests.
- `packages/desktop/src/model/shuffle.rs` — unchanged, and reused: `shuffled(&[T], seed)`
  (`:36`) is the permutation, `seed_from_clock()` (`:63`) stays at the ViewModel call site.
- `packages/desktop/src/viewmodel/player_vm.rs` — `shuffle` field, `shuffle()`, `toggle_shuffle`,
  one line in `adopt_queue`.
- `packages/desktop/src/features/player/player_view.rs` — the Shuffle button gains a colour
  expression and an `on_click`.
- `packages/desktop/src/headless.rs` — new cases against `wired_player` (`:344`).

**Depends on** `player-bar-layout`, which places the 32×32 Shuffle button with the `shuffle` 18
glyph in the transport row and renders it inert. This change makes that button do something; it
does not move it, resize it or re-tint anything else in the row.
**Related:** `player-shuffle` (the one-shot command and the glyph) is already on this branch;
`collection-overview-tab` and `liked-tracks-screen` call `play_queue_shuffled` and are unaffected.
