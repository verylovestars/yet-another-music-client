## Context

`Queue` is `gpui`-free ids-plus-index (`packages/desktop/src/model/queue.rs:16-23`), shared by
`Rc` so a 1370-track library is never copied per row. Everything that asks "what plays next" reads
it: `next_index(repeat)` (`:74`) for the forward arrow and the end-of-track advance,
`previous_index()` (`:94`) for the back arrow, `upcoming()` (`:64`) for the queue panel's metadata
fetch, `go_to` (`:151`) for a click in that panel.

`PlayerVm` owns one queue and three ways to adopt one. `play_queue(ids, start)`
(`viewmodel/player_vm.rs:410`) builds `Queue::new`, and either **toggles** the held track — when
`holds(id)` (`:272`) — after adopting the new queue, or `start_queue`s it. `play_queue_shuffled`
(`:451`) builds `Queue::new(shuffled(&ids, seed_from_clock()).into(), 0)` and always starts.
`adopt_queue` (`:465`) is the one place a queue is installed: it sets `self.queue` and drops the
panel's page cache (`queue_tracks`, `queue_requested`), because the cache describes an order that
no longer exists. `start_queue` (`:475`) is `adopt_queue` plus `activate`.

The bar's Repeat control is the shape this change copies: `RepeatMode` is observable state with a
getter (`player_vm.rs:196`) and one command that notifies (`cycle_repeat`, `:610`); the view reads
it, picks `text_on_dark` when `is_on()` and `text_on_dark_dim` otherwise
(`features/player/player_view.rs:737-741`), and hands it to `control(..)` with an `on_click`
(`:757`). `control` (`:240`) is the 32×32-style hit frame: `.id(..)`, `cursor_pointer`, an opacity
hover, and one `svg()` tinted from the passed colour.

`player-bar-layout` places a 32×32 Shuffle button carrying `shuffle` 18 between Dislike and
Previous, tinted `text-on-dark-dim` and inert. This change gives it its two states and its click.

## Goals / Non-Goals

**Goals.** A shuffle *mode*: observable on the ViewModel, drawn by the bar, honoured by every
queue the player adopts while it is on, and exactly reversible — turning it off puts the queue
back in the order it was adopted in, still on the track that is playing. The permutation stays a
pure, seedable model function with unit tests and no `gpui` import. One concept downstream: the
effective order *is* `Queue::ids`, so the transport, repeat's wrap, the end-of-track advance and
the queue panel need no changes at all.

**Non-Goals.** Persistence — the mode is not a preference and resets on restart. Re-shuffling on
wrap: repeat sends the last entry to the shuffled first entry, not to a fresh permutation. A
"smart shuffle", weighting, or a no-repeats-within-N window. Changing `play_queue_shuffled`'s
one-shot behaviour or the buttons that call it. Any geometry: sizes, gaps and glyph belong to
`player-bar-layout`.

## Decisions

### 1. The original order lives in the model, on `Queue`

```rust
pub struct Queue {
    ids: Rc<[String]>,
    index: usize,
    /// The order `ids` was in when the queue was adopted, and where each live
    /// entry sits in it. `None` when the queue is in the order it was adopted
    /// in.
    original: Option<AdoptedOrder>,
}

struct AdoptedOrder {
    ids: Rc<[String]>,
    /// `positions[i]` is the index in `ids` of the entry the live queue holds
    /// at `i` — the permutation map, live order to adopted order.
    positions: Vec<usize>,
}

/// Permute the entries after the current one, remembering the order replaced.
pub fn shuffle_upcoming(&mut self, seed: u64);
/// Put the remembered order back. `false` when there was nothing remembered.
pub fn restore_order(&mut self) -> bool;
pub fn is_shuffled(&self) -> bool;
```

`Queue` is the only type that knows what an order *is*: `insert_next` (`:112`) and
`insert_next_all` (`:137`) already rebuild `ids` behind the index, and a second order kept in the
ViewModel would go stale at both of those call sites with nothing to catch it. The model layer is
also the layer with no `App`, no `Window` and an ordinary `cargo test` (AGENTS.md, *State
layering*), and the round trip — shuffle, insert, restore, and get the list order back — is
precisely what deserves a `#[test]`.

*Alternative rejected — `PlayerVm` holds `original: Option<Rc<[String]>>` beside the queue.* It
puts a two-field invariant in the layer that cannot be unit-tested and splits one fact across two
layers; every `insert_next*` would have to remember to patch the ViewModel's copy.

*Alternative rejected — `original: Option<Rc<[String]>>` alone, with no map.* This was the first
implementation and it is wrong; §2 records why. "What is at index 3" stays answerable from `ids`
alone — the map is consulted by exactly one method, `restore_order`, and never by the transport,
the panel or a row.

### 2. The permutation map is the invariant; the shared prefix was not enough

`shuffle_upcoming(seed)` permutes `ids[index + 1..]` only, via
`crate::model::shuffled(&[T], seed)` (`model/shuffle.rs:36`), and leaves `ids[0..=index]` alone, so
the current entry keeps playing at the same index and the back arrow still walks the history the
user actually heard (`previous_index`, `:94`).

**The invariant is `original.positions[i]` is where `ids[i]` sits in `original.ids`, for every `i`,
at every moment** — not only at the instant of the shuffle. `restore_order()` puts `original.ids`
back and moves the index to `positions[index]`.

*The shared prefix `[0..=index]` was the first version of this decision and it is not an
invariant.* It holds at the instant of the shuffle and stops holding the moment the index moves,
which is every advance, every end-of-track, every wrap under `RepeatMode::All`, every step back and
every click in the panel. `restore_order` then swapped `ids` wholesale and left the index alone, so
the current entry became `original[index]` — some unrelated track — while `PlayerVm::track` went on
holding the one that was playing. Everything downstream reads that index: `next_track`,
`upcoming()`, the panel, `holds`. The map is what makes the round trip correct for an index that
has moved, and it is what makes a *re-shuffle* well defined: a second `shuffle_upcoming` permutes
the tail of `ids` and the same positions of `positions` together, so the order to go back to is
still the adopted one.

The map is positional, which is what makes this exact with duplicate ids. A playlist may hold the
same track twice; restoring by looking up the current *id* in the original list picks the first
match and can silently jump the queue backwards past an entry the user already heard.
`positions[index]` names the occurrence that is playing and no other.

*Alternative rejected — move the current track to index 0 and shuffle everything else.* It is what
some players do, but it destroys the back arrow's history.

`shuffle_upcoming` on an **empty** queue records nothing and reports no order to go back to: there
is no entry for a map to be about, and claiming `is_shuffled()` for a queue that holds nothing
makes `restore_order` report work it did not do. At the **last** entry there is nothing to permute
but the memory is still taken, because a wrap under `RepeatMode::All` moves the index back into a
queue that must then restore.

*Two shuffles in a row do not stack a second memory:* `shuffle_upcoming` records `original` only
when it is `None` and otherwise composes into the existing map, so the remembered order is always
"the order this queue was adopted in".

### 3. `insert_next` and `insert_next_all` insert into both orders

While shuffled, `insert_next(id)` puts `id` at `index + 1` of `ids` **and** at
`positions[index] + 1` of `original.ids` — immediately after the entry that is playing, in each
order's own terms, which is not the same number once the queue has been shuffled and walked. Every
position at or after the hole shifts up by the number inserted, and the new live entries take the
positions the hole opened. So the map stays a bijection and «Слушать далее» followed by shuffle-off
keeps the inserted track queued next instead of losing it.

*Alternative rejected — drop `original` on insertion.* Turning shuffle off would then do nothing
at all, which is a control that silently stops working after an unrelated menu action.

### 4. Seed at the call site, permutation in the model

`shuffle_upcoming` takes `seed: u64` and `PlayerVm` passes `PlayerVm::shuffle_seed()`, which is
`seed_from_clock()` (`model/shuffle.rs:63`) unless a test pinned one through the `#[cfg(test)]`
`set_shuffle_seed_for_test`. One field, `shuffle_seed: Option<u64>`, `None` in every production
path. It exists because a headless assertion of the form "the order came back different" is true
with probability `1 - 1/n!` when the clock supplies the seed: a test that fails for nobody's bug,
rarely enough that the failure is never reproduced. Pinning the seed makes those assertions facts.
The
workspace has no `rand` dependency — `player-shuffle`'s merge note records that `Queue::shuffled`
and `rand` were dropped in favour of main's `model/shuffle.rs` xorshift — so tests seed with a
literal `u64` rather than `StdRng::seed_from_u64`, and assert properties (same seed twice ⇒ same
order; a permutation that loses nothing; the prefix untouched; not the identity for some seed)
rather than a literal expected order.

### 5. `toggle_shuffle` is the only command, and it acts on the live queue

```rust
pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>) {
    self.shuffle = !self.shuffle;

    if self.queue.is_empty() {
        cx.notify();
        return;
    }

    if self.shuffle {
        self.queue.shuffle_upcoming(self.shuffle_seed());
    } else {
        self.queue.restore_order();
    }

    self.queue_tracks = Rc::from([]);
    self.queue_requested = 0;
    cx.notify();

    if self.queue_visible {
        self.load_queue_metadata(cx);
    }
}
```

An empty queue leaves after the flag: there is no order to permute, no page cache describing one,
and no page of an empty `upcoming()` worth fetching.

Turning the mode on reorders what is already queued rather than waiting for the next activation:
a user who presses Shuffle mid-album expects the *next* track to be random, not the one after the
next list they open. The panel's page cache is dropped and refetched-if-open for the same reason
`play_next_all` drops it (`player_vm.rs:536-545`): it is a page of `upcoming()` for an order that
no longer exists. Nothing is activated, sought or stopped — the track playing keeps playing, which
is the whole point of §2.

### 6. `adopt_queue` applies the mode; `play_queue_shuffled` keeps its own contract

One line at the end of `adopt_queue` (`player_vm.rs:465-471`):

```rust
if self.shuffle {
    self.queue.shuffle_upcoming(self.shuffle_seed());
}
```

`adopt_queue` is the single funnel for `play_queue`'s toggle branch and for `start_queue`, so
placing it there means every queue the app adopts honours the mode with no second call site to
forget. With the mode on, `play_queue(ids, 4)` plays row 4 — the row the user clicked, which must
never be random — and randomises the rest.

`play_queue_shuffled` is untouched. It already hands `adopt_queue` a fully permuted list starting
at 0; with the mode on, `adopt_queue` then permutes the entries after that first one again, which
is harmless (a permutation of a permutation) and keeps the rule uniform. The consequence to state
plainly, and the spec does: `original` is the order the queue was *adopted* in, so after a one-shot
shuffle, turning the mode off restores that random order rather than the caller's list order.
There is no list order to restore — the one-shot never handed one to the queue.

### 7. The bar reads `shuffle()` and calls `toggle_shuffle`, exactly like repeat

```rust
let shuffle_color = if shuffle { tokens.text_on_dark } else { tokens.text_on_dark_dim };
control("shuffle", AppIcon::Shuffle, px(18.), shuffle_color)
    .on_click(cx.listener(|this, _, _, cx| this.vm.update(cx, |vm, cx| vm.toggle_shuffle(cx))))
```

Read in `render` — that read *is* the subscription (AGENTS.md), so no `cx.observe` is registered.
The control stays interactive with no track loaded: unlike the like control, whose absence is a
real answer because there is nothing to like, shuffle is a property of the *queue policy* and a
user can arm it before starting anything. It is never dimmed-as-disabled or removed; `dim` here
means "off", and that is the only thing dimness means for this glyph.

## GPUI constraints that shape this

- **Alpha-mask svg tinting.** `svg()` keeps only the alpha channel, so the on/off difference must
  be `text_color` on the element; `AppIcon::Shuffle`'s asset is a filled path and carries no colour
  of its own. Forgetting `text_color` paints nothing rather than painting black.
- **Mutation needs `cx.notify()`.** `toggle_shuffle` flips a field the bar reads in `render`; the
  glyph does not change colour without the notify, and the notify is what also repaints an open
  queue panel with the new order.
- **No z-index, no `position: sticky`, no backdrop filter.** None needed — this change adds no
  layer and no overlay; the queue panel's existing last-child paint order is unchanged.
- **`opacity` hover, not a colour hover.** `control` (`player_view.rs:240-255`) already expresses
  hover as `opacity(0.9) → 1.0`, which composes with either tint; the toggle must not introduce a
  second hover convention.

## Risks / Trade-offs

- [A user turns shuffle on, then off, expecting the album order back from the start] → they get
  the album order positioned at the track that is playing, which is what every player does; the
  design draws no "restart" affordance and none is added.
- [The xorshift is not cryptographic and two clicks in the same nanosecond shuffle alike] →
  documented in `model/shuffle.rs:1-11`; the output is the order of somebody's tracks.
- [`shuffle_upcoming` copies the id list once per press] → one `Vec` of a few thousand `String`s
  per user action, the same trade `insert_next` already records (`queue.rs:100-111`); no per-row or
  per-frame cost, and `Rc` sharing still protects row building.
- [Mode on plus the one-shot means shuffle-off restores a random order] → stated in the spec and
  in `play_queue_shuffled`'s doc comment rather than left to be discovered.
- [Two pending changes ADD to `audio-playback`, and `player-shuffle`'s requirement says shuffle is
  not a mode] → this delta is ADDED-only so it applies in any archive order, and tasks §6.2 strikes
  the superseded sentence from the merged spec at archive time.

## Open Questions

1. **Should the mode survive a restart?** Specified here as **no** (§Non-Goals), because
   `RepeatMode` does not persist either and a queue does not survive a restart for a remembered
   mode to apply to. If the user wants it in `PreferencesVm`, that is a follow-up change, not a
   silent addition.
2. **Should turning shuffle on re-shuffle a queue that is already `is_shuffled()`?** Specified as
   **no**: `toggle_shuffle` off-then-on produces a new permutation, but a single press while
   already on is not reachable. There is no "reshuffle" affordance in the design.
