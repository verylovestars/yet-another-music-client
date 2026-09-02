## 1. `packages/ui` — the glyph

- [x] 1.1 Add `"shuffle_xs": "shuffle"` to `SPRITE_ICONS` in `tools/icons/extract.py` beside
      `repeat_xs`, run `python3 tools/icons/extract.py`, and verify `packages/ui/assets/icons/shuffle.svg`
      appears as a single filled `evenodd` path with no `<clipPath>`, and that a second run leaves
      `git status` clean.
- [x] 1.2 Add `AppIcon::Shuffle` in all three places `packages/ui/src/icon.rs`'s tests require —
      the enum, `ALL`, and `path()` → `"icons/shuffle.svg"`. Verify `cargo test -p ui`
      (`every_icon_resolves_to_an_embedded_file`, `no_two_icons_share_a_file`,
      `every_embedded_file_has_a_name` all green).

## 2. `packages/desktop` — the model

- [x] 2.1 Add `rand = "0.9.2"` to `packages/desktop/Cargo.toml` with a comment recording that it is
      already in `Cargo.lock` through `gpui`. Verify `cargo check -p desktop` and that `Cargo.lock`
      gains no new `[[package]]`.
- [x] 2.2 Add `Queue::shuffled(ids: Rc<[String]>, rng: &mut impl rand::Rng) -> Option<Self>` to
      `packages/desktop/src/model/queue.rs`: `None` for an empty list, otherwise a Fisher–Yates
      permutation via `SliceRandom::shuffle` positioned at index 0. Verify `cargo check -p desktop`
      and that `model/` still imports no `gpui`.
- [x] 2.3 Unit-test it with `rand::rngs::StdRng::seed_from_u64`: an empty list is `None`; a list of
      one is that one; the same seed yields the same order twice; a seeded shuffle of 32 ids has the
      same sorted ids and count as the input and is not the input order; `upcoming()` is the rest of
      the shuffled order. Verify `cargo test -p desktop queue`.

## 3. `packages/desktop` — the command

- [x] 3.1 Factor the tail of `PlayerVm::play_queue` (`viewmodel/player_vm.rs:393-417`) into a private
      `start_queue(&mut self, queue: Queue, cx)` that adopts the queue, resets `queue_tracks` /
      `queue_requested` and calls `activate` on the current id; `play_queue` keeps its `holds` →
      `toggle_play` branch in front of it. Verify `cargo test -p desktop` — every existing
      `play_queue` headless test stays green unchanged, including the "same track from a list toggles"
      case at `headless.rs:4060`.
- [x] 3.2 Add `pub fn play_queue_shuffled(&mut self, ids: Rc<[String]>, cx: &mut Context<Self>)`:
      `Queue::shuffled(ids, &mut rand::rng())` then `start_queue`, a silent no-op for an empty list.
      Verify `cargo clippy -p desktop --all-targets` clean.
- [x] 3.3 Headless tests against `wired_player` (`headless.rs:3690`), named:
      `a_shuffled_list_starts_playing_one_of_its_tracks` (the activated id is in the list, the queue
      length equals the list length, `PlayState::Playing`);
      `a_shuffle_restarts_the_held_track_instead_of_pausing_it` (load `"a"`, then shuffle a
      one-id list `["a"]` so the held track is certainly first; the backend is asked again and the
      state is `Playing`, not `Paused`);
      `a_shuffle_of_nothing_changes_nothing` (empty list: no request, queue and state untouched);
      `the_transport_walks_the_shuffled_order` (after a shuffle, `next_track` activates
      `queue.upcoming()[0]`, and with `RepeatMode::All` the last entry wraps to the shuffled first);
      `the_queue_panel_lists_the_shuffled_order` (opening the panel fetches metadata for the
      shuffled `upcoming()`, none for the original order). Verify `cargo test -p desktop`.
- [x] 3.4 Confirm no persistent shuffle state exists: `PlayerVm` gains no field, `player_view.rs` is
      untouched, and a subsequent `play_queue(ids, 0)` queues `ids` in list order (assert in the
      walk test). Verify by `git diff --stat` showing only the files this change names.

## 4. Verification

- [x] 4.1 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
- [ ] 4.2 `cargo run -p desktop` starts and plays a list from Collection exactly as before — this
      change adds no button, so the manual check is that nothing regressed; the shuffle buttons are
      exercised by `collection-overview-tab` and `liked-tracks-screen` when they land.

## Merge note (main)

Merging `main` (`2026-09-01-card-controls-and-menus`) into this branch found two shuffle
implementations of the same concept. **`Queue::shuffled` is dropped in favour of main's
`model/shuffle.rs`.**

What went: `Queue::shuffled(ids, &mut impl Rng)`, its five unit tests in `model/queue.rs`, and the
`rand` dependency in `packages/desktop/Cargo.toml`. Main's `model::shuffled(&[T], seed)` is a seeded
xorshift Fisher–Yates that needs no crate at all, and its own tests pin the same properties (a
permutation that loses nothing, a seed that reproduces, two seeds that differ, an empty input that
does not panic) plus the dead-zero-state case ours had no equivalent for.

What stayed: `PlayerVm::play_queue_shuffled` and every behaviour §3.3 pins — it now builds its queue
from `Queue::new(shuffled(&ids, seed_from_clock()).into(), 0)`, so the clock still enters only at the
call site and the permutation is still a pure function a test can seed. `AppIcon::Shuffle` stayed;
its asset is main's `shuffle_xxs` extract, which is the `_xxs` family every other menu glyph comes
from, rather than the 24 px file this change added.
