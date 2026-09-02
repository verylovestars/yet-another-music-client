## Context

`PlayerVm` already owns a real queue. `Queue { ids: Rc<[String]>, index }`
(`packages/desktop/src/model/queue.rs:16-23`) is `gpui`-free, shares the caller's id list by
refcount rather than copying it, and answers `next_index(repeat)` / `previous_index()` /
`upcoming()` for the transport and the queue panel. `PlayerVm::play_queue(ids, start)`
(`viewmodel/player_vm.rs:393-417`) adopts a queue, drops the panel's metadata cache
(`queue_tracks`, `queue_requested`) and either **toggles** the held track — when `holds(id)`
(`:255-260`), a second click on the loaded track must pause rather than re-resolve — or
`activate`s it (`:609-635`). Every list surface calls that one command: Collection rows and
`Слушать всё` (`views/collection.rs:616`, `:771`), the playlist screen (`viewmodel/playlist_vm.rs:149`)
and the wave (`viewmodel/home_vm.rs:213`).

What the redesign asks for is the same queue in a different order. The design draws Shuffle as a
button beside `Слушать` on two surfaces — the Overview's Liked card (`shuffle` 14 in a 32 px round
`bg-surface` button) and the Liked hero (`shuffle` 15 in a 34 px round `bg-sunken` button) — and
nowhere else: not on the player bar, not beside `Repeat`. It is an action, not a state.

The sprite carries the glyph twice: `shuffle_xs` (24 × 24, one `evenodd` path, no clip) and
`shuffle_xxs` (20 × 20, wrapped in a `<clipPath>`). Neither is extracted today.

## Goals / Non-Goals

**Goals.** One command a button can call — `PlayerVm::play_queue_shuffled(ids, cx)` — that starts
a list in a random order using the queue the app already has. A pure, seedable permutation in the
model layer. The `shuffle` glyph under the design's name. Nothing else moves.

**Non-Goals.** A shuffle *mode* (a toggle on the bar, re-shuffling on wrap, "shuffle on" copy).
Keeping the currently playing track first — the design's button is "start over, at random", not
"shuffle what follows". Any button: the surfaces that render one are `collection-overview-tab` and
`liked-tracks-screen`. Any change to `player-bar` geometry or the Output cluster. Shuffling a
queue that is already playing in place (there is no surface that asks for it).

## Decisions

### 1. Shuffle is a queue constructor, not a queue flag

`Queue::shuffled(ids: Rc<[String]>, rng: &mut impl rand::Rng) -> Option<Self>` builds a
Fisher–Yates permutation of `ids` and returns a queue positioned at 0, or `None` for an empty
list — the same contract as `Queue::new` (`queue.rs:31-37`). The shuffled order **is** the queue's
`ids`, so `next_index`, `previous_index`, `upcoming`, `insert_next` and repeat's wrap all work on
it unchanged, and the queue panel lists it because `fetch_queue_metadata` reads `upcoming()`.

*Alternative rejected — a `shuffled: bool` on `Queue` that maps indices through a permutation
table.* That is a mode: it would have to be displayed, toggled off, preserved across `insert_next`,
and it would make "what is index 3" answerable only through a second array. The whole reason the
queue is ids-plus-index (`queue.rs:12-14`) is that the question has one answer.

*Alternative rejected — shuffle in the view or in `PlayerVm`.* The permutation is the one piece of
logic here worth a plain `#[test]`, and `model/` is the layer that may not import `gpui` and is
constructible without an `App` (AGENTS.md, *State layering*). Randomness enters by argument for
the same reason: a function that reaches for the OS generator itself cannot be pinned by a test.

The one copy this makes — `ids.to_vec()`, permute, `Rc::from` — is a user action taken once, the
same trade `insert_next` already records (`queue.rs:107-111`); the sharing exists to keep row
building free, not to forbid a copy per click.

### 2. `rand` 0.9.2, as an edge

`rand::seq::SliceRandom::shuffle` is an unbiased Fisher–Yates and `rand::rng()` seeds from the OS.
`rand 0.9.2` is already resolved in `Cargo.lock` as a dependency of `gpui`, so naming it in
`packages/desktop/Cargo.toml` adds an edge and no package — the same reasoning the file records
for `serde`, `serde_json` and `dirs`. Tests use `rand::rngs::StdRng::seed_from_u64(..)`.

*Alternative rejected — a hand-rolled `splitmix64` + Fisher–Yates.* Twenty lines, no dependency,
but a second PRNG in the tree for a case where the standard one is already compiled. If `rand`
ever leaves `gpui`'s tree the hand-rolled one is a drop-in, and the model signature (`&mut impl
Rng`) is the only seam that would change.

### 3. `play_queue_shuffled` always starts; `play_queue` keeps its toggle

```rust
pub fn play_queue_shuffled(&mut self, ids: Rc<[String]>, cx: &mut Context<Self>) {
    let Some(queue) = Queue::shuffled(ids, &mut rand::rng()) else { return };
    self.start_queue(queue, cx);
}
```

`start_queue(queue, cx)` is the tail of today's `play_queue` after the `holds` branch: adopt the
queue, clear `queue_tracks` / `queue_requested` (the panel's cache describes an order that no
longer exists — `player_vm.rs:428-431` gives the same reason for `play_next`), and `activate` the
current id. `play_queue` becomes `Queue::new` → `if holds { toggle_play } else { start_queue }`,
so its behaviour — including the tested "same track clicked again from a list toggles"
(`headless.rs:4060-4065`) — is unchanged.

Shuffle skips the `holds` branch deliberately. With `n` ids the held track lands first with
probability `1/n`; through `play_queue` that press would *pause* the music one time in `n`, which
is a control that does something different at random. Re-resolving the held track costs one round
trip and a restart from zero, which is what "start over, at random" means. The empty-list case is
a silent no-op exactly like `play_queue`'s (`:394-396`): the caller is a list that may be empty
while its ids are still loading, and starting nothing is correct.

*Alternative rejected — rotate the permutation so the held track is never first.* It biases the
order and still leaves the *next* press with the same problem.

### 4. The glyph is `shuffle_xs`, extracted like every other

`"shuffle_xs": "shuffle"` in `SPRITE_ICONS` (`tools/icons/extract.py:24-60`), then
`AppIcon::Shuffle => "icons/shuffle.svg"` in the enum, `ALL` and `path()` — `icon.rs`'s three
tests (`:143`, `:155`, `:167`) fail if any of the three is missed or if the file is not embedded.
`_xs` rather than `_xxs`: it is the family `repeat_xs` comes from, so the two order-related glyphs
share one stroke weight and no `<clipPath>` has to be carried into the file. The design draws it at
14 and 15 px; a 24-grid glyph scales there exactly as `repeat` does at 16 (`player_view.rs:757`).

## GPUI constraints that shape this

- **Alpha-mask tinting.** `svg()` keeps only the alpha channel, so the glyph must be a *filled*
  path — the sprite's is — and the button that draws it must set `text_color` from a token on
  itself or it paints nothing (`design-system`, *A glyph takes its colour from the element*). The
  consuming changes own that call site; this change only guarantees the file is a filled shape.
- **Commands notify.** `start_queue` reaches `activate`, which sets `Playing` and calls
  `cx.notify()` before it awaits (`player_vm.rs:620-624`); the no-op paths change no state and
  notify nothing, so a spurious repaint is not scheduled for an empty list.
- **No z-index, no sticky, no backdrop filter** — none needed: this change draws nothing.

## Risks / Trade-offs

- [`StdRng`'s stream is not guaranteed stable across `rand` major versions] → tests assert
  properties (same seed ⇒ same order; the result is a permutation; a seeded shuffle of 32 ids is
  not the identity), never a literal expected order.
- [A shuffle of a large liked library copies the id list once] → one `Vec` of a few thousand
  `String`s per press, the same cost `insert_next` accepts; no per-row or per-frame work.
- [The held track is re-resolved when it lands first] → one request in `1/n` presses, and it is
  the behaviour the spec names; the alternative is a control that sometimes pauses.
- [Two pending changes ADD to one capability, `audio-playback`] → this delta is ADDED-only and
  names no requirement of the other change, so the merged spec is the union in either archive
  order.

## Open Questions

None. The consuming surfaces, sizes and ids are fixed by `collection-overview-tab` and
`liked-tracks-screen`.
