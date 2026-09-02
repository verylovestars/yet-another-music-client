## 1. `packages/desktop` — the model remembers an order

- [x] 1.1 Add `original: Option<Rc<[String]>>` to `Queue` (`packages/desktop/src/model/queue.rs:16-23`)
      with a doc comment stating the invariant: `ids` and `original` are permutations of one another
      that share the prefix `[0..=index]`, so the index means the same position in both. Verify
      `cargo check -p desktop` and that `Queue` still derives `Debug, Clone, Default, PartialEq, Eq`.
- [x] 1.2 Add `pub fn shuffle_upcoming(&mut self, seed: u64)`: store the present `ids` in `original`
      **only if** `original` is `None`, then replace `ids` with the prefix `[0..=index]` followed by
      `crate::model::shuffled(&ids[index + 1..], seed)` (`model/shuffle.rs:36`). A no-op on the
      entries themselves for an empty queue or at the last entry, but still records the memory.
      Verify `cargo check -p desktop` and that `model/` imports no `gpui`.
- [x] 1.3 Add `pub fn restore_order(&mut self) -> bool` (take `original`, put it back in `ids`, leave
      `index` alone, `false` when there was nothing to restore) and `pub fn is_shuffled(&self) -> bool`.
      Verify `cargo check -p desktop`.
- [x] 1.4 Keep the two orders aligned in `insert_next` (`queue.rs:112`) and `insert_next_all`
      (`:137`): when `original` is `Some`, splice the same ids at the same `index + 1` into it.
      Verify `cargo test -p desktop queue` — every existing insertion test stays green unchanged.
- [x] 1.5 Unit tests in `model/queue.rs`, seeded with literal `u64`s (the workspace has no `rand`;
      `shuffled` takes a seed):
      `shuffling_leaves_the_current_track_and_its_history_alone` (index and `ids[0..=index]`
      unchanged, `current_id()` unchanged);
      `a_shuffled_queue_holds_the_same_ids` (sorted ids and length equal the input, nothing dropped
      or invented);
      `the_same_seed_shuffles_the_same_way_twice`;
      `some_seed_reorders_a_long_queue` (32 ids: the upcoming slice is not the input order);
      `restoring_puts_the_adopted_order_back_without_moving_the_index`;
      `restoring_an_unshuffled_queue_reports_nothing_to_do` (`restore_order()` is `false`, `ids`
      untouched);
      `a_second_shuffle_does_not_forget_the_adopted_order` (shuffle twice, restore once, get the
      original list);
      `a_track_queued_next_while_shuffled_survives_the_restore` (`insert_next` then
      `restore_order`: the inserted id is still `upcoming()[0]`);
      `shuffling_an_empty_queue_or_the_last_entry_changes_nothing_and_still_restores`;
      `duplicate_ids_restore_to_the_same_position` (a list holding one id twice, started at the
      second occurrence: after shuffle-and-restore the index is still that occurrence).
      Verify `cargo test -p desktop queue`.

## 2. `packages/desktop` — the ViewModel owns the mode

- [x] 2.1 Add `shuffle: bool` to `PlayerVm` (`viewmodel/player_vm.rs:100-142`), initialised `false`
      in `new` (`:145-170`), plus `pub fn shuffle(&self) -> bool` beside `repeat()` (`:196`), and
      add the field to the `Debug` impl beside `repeat` (`:934`). Verify `cargo check -p desktop`.
- [x] 2.2 Add `pub fn toggle_shuffle(&mut self, cx: &mut Context<Self>)`: flip the flag, then
      `queue.shuffle_upcoming(seed_from_clock())` or `queue.restore_order()`, drop `queue_tracks` /
      `queue_requested`, `cx.notify()`, and `load_queue_metadata` when `queue_visible` — the same
      tail `play_next_all` uses (`:536-545`). Doc-comment that nothing is activated, sought or
      stopped. Verify `cargo clippy -p desktop --all-targets` clean.
- [x] 2.3 Apply the mode in `adopt_queue` (`:465`): after installing the queue and clearing the
      cache, `if self.shuffle { self.queue.shuffle_upcoming(seed_from_clock()); }`. Verify
      `cargo test -p desktop` — every existing `play_queue` / `play_queue_shuffled` headless test
      stays green unchanged, including the "same track from a list toggles" case.
- [x] 2.4 Extend `play_queue_shuffled`'s doc comment (`:431-450`) with the consequence design §6
      names: with the mode on, the order it adopted is the only order that queue has had, so a later
      shuffle-off leaves it in place. Change no behaviour. Verify `git diff` on that function shows
      comment lines only.

## 3. `packages/desktop` — the bar draws and toggles it

- [x] 3.1 Read `vm.shuffle()` where the render already reads `repeat` (`features/player/player_view.rs:349-356`)
      and pass it into the transport row `player-bar-layout` added. Verify `cargo check -p desktop`.
- [x] 3.2 Give the Shuffle button its tint — `text_on_dark` when on, `text_on_dark_dim` when off,
      mirroring `repeat_color` (`player_view.rs:737-741`) — and an `on_click` that calls
      `vm.toggle_shuffle(cx)`, mirroring the repeat control's listener (`:757-761`). Do not change
      its size, glyph or position. Verify `cargo clippy -p desktop --all-targets` clean and that no
      `cx.observe` was added for it.

## 4. `packages/desktop` — headless tests

- [x] 4.1 Against `wired_player` (`headless.rs:344`), name them:
      `the_shuffle_mode_starts_off_and_toggles`;
      `turning_shuffle_on_reorders_what_is_coming_without_touching_the_track_playing` (load a list
      of 32, advance a couple of entries, toggle: `queue_ids_for_test()` keeps its prefix and its
      current id, the backend is asked for nothing more, `PlayState` unchanged);
      `turning_shuffle_off_restores_the_adopted_order_at_the_current_track`;
      `a_list_started_while_shuffle_is_on_plays_the_row_that_was_clicked` (`play_queue(ids, 4)`:
      the activated id is `ids[4]`, and `upcoming()` is not `ids[5..]`);
      `the_transport_walks_the_shuffled_order_under_the_mode` (forward, back, and a repeat wrap to
      the shuffled first entry, with the second lap in the same order);
      `the_queue_panel_refetches_after_the_mode_is_toggled` (open the panel, toggle, assert the
      cache was dropped and refetched for the new `upcoming()`);
      `arming_shuffle_with_nothing_playing_starts_nothing` (empty queue: no request, `PlayState`
      untouched, mode on, and the next `play_queue` is randomised);
      `a_track_queued_next_survives_turning_shuffle_off` (`play_next` while on, toggle off, the
      inserted id is still first in `upcoming()`).
      Verify `cargo test -p desktop`.
- [x] 4.2 Confirm the one-shot is unchanged: `play_queue_shuffled`'s five existing cases
      (`headless.rs:5984-6215`) pass untouched, and add
      `the_one_shot_shuffle_is_unaffected_by_the_mode` (mode on, one-shot a list, then toggle off:
      playback does not stop, the entry playing does not move, and the queue is left in a random
      order of the same ids rather than the caller's list order — design §6, the order the queue
      was *adopted* in is the one-shot's own permutation). Verify `cargo test -p desktop`.
- [x] 4.3 Confirm no persistence: `grep -rn "shuffle" packages/desktop/src/model/preferences.rs
      packages/desktop/src/viewmodel/preferences_vm.rs` returns nothing, and a fresh
      `PlayerVm::new` reports `shuffle() == false`. Verify by the grep and the §4.1 first test.

## 5. Manual verification

- [ ] 5.1 `cargo run -p desktop`: press Shuffle with nothing playing — the glyph brightens and
      nothing starts; press it again — it dims. Start an album, press Shuffle mid-track — the music
      does not stutter, and the queue panel's upcoming list is reordered while the current row is
      unchanged. Press Next twice, then press Shuffle again — the album order is back and the
      current track is still the one playing.
- [ ] 5.2 `cargo run -p desktop`: with Shuffle on, press Repeat until it is on, skip to the end of
      the queue and confirm the wrap goes to the shuffled first entry and the second lap is the same
      order. Restart the app and confirm the Shuffle glyph is dim again.

## 6. Verification and archive

- [x] 6.1 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
- [x] 6.2 `player-shuffle` is still unarchived, so the supersession is applied to *its delta*
      rather than to the merged spec, and `openspec/specs/` is not touched: strike the sentence
      "Shuffling SHALL NOT be a persistent mode: no state records that a queue was shuffled,
      nothing displays one, and a later ordinary activation plays in the order it was handed" and
      the scenario *Shuffle is not a mode* from *A list can be started in a random order* in
      `openspec/changes/player-shuffle/specs/audio-playback/spec.md`, leaving the rest of that
      requirement intact, and record in that change's proposal that `player-shuffle-mode`
      supersedes the non-goal. Verify `openspec validate player-shuffle --strict` and
      `openspec validate player-shuffle-mode --strict`.

## 7. Review fix — the restore follows the track that is playing

Review of `3304e89` found the shared-prefix reading of §2 was true only at the instant of the
shuffle: once the index moved (an advance, an end-of-track, a wrap under `RepeatMode::All`, the
back arrow, a click in the panel), `restore_order` swapped the ids wholesale and left the index
alone, so the current entry became an unrelated track while `PlayerVm::track` kept holding the one
that was playing — and a re-shuffle after a restore had nothing to restore. Design §1–§3 now record
the permutation map instead.

- [x] 7.1 Replace `original: Option<Rc<[String]>>` with `original: Option<AdoptedOrder>` in
      `packages/desktop/src/model/queue.rs` — the adopted ids plus `positions: Vec<usize>`, where
      `positions[i]` is where `ids[i]` sits in the adopted order. Doc-comment the invariant as
      holding *at every moment*, not only at the shuffle. Verify `cargo check -p desktop` and that
      `Queue` still derives `Debug, Clone, Default, PartialEq, Eq`.
- [x] 7.2 `shuffle_upcoming` permutes offsets once and applies the same permutation to `ids` and to
      `positions`, so a second shuffle composes rather than forgetting the adopted order; an empty
      queue records nothing (a queue holding nothing must not report `is_shuffled()`), the last
      entry still records. `restore_order` moves the index to `positions[index]`. Verify
      `cargo test -p desktop queue::`.
- [x] 7.3 `insert_next` / `insert_next_all` splice into the adopted order at `positions[index] + 1`
      — not `index + 1`, which is only the same number inside the vanished shared prefix — shift
      every position at or after the hole, and give the new live entries the positions it opened.
      Verify the existing insertion tests stay green unchanged.
- [x] 7.4 Model tests, seeded with literal `u64`s:
      `restoring_after_advancing_lands_on_the_track_that_is_playing`;
      `restoring_after_a_repeat_wrap_lands_on_the_track_that_is_playing`;
      `restoring_after_stepping_back_lands_on_the_track_that_is_playing`;
      `restoring_after_advancing_onto_a_duplicate_keeps_that_occurrence`;
      `a_shuffle_after_a_restore_works_again`;
      `a_second_shuffle_after_advancing_still_restores_the_adopted_order`;
      `a_track_queued_next_after_advancing_survives_the_restore`;
      `a_list_queued_next_after_advancing_survives_the_restore`; and
      `shuffling_an_empty_queue_remembers_nothing_and_the_last_entry_still_restores` replacing the
      old empty-queue case. Verify `cargo test -p desktop queue::`.
- [x] 7.5 `PlayerVm` gains `shuffle_seed: Option<u64>` and a `#[cfg(test)]`
      `set_shuffle_seed_for_test`, read by one private `shuffle_seed()` that falls back to
      `seed_from_clock()`; `toggle_shuffle`, `adopt_queue` and `play_queue_shuffled` all take their
      seed from it. `toggle_shuffle` leaves after the flag when the queue is empty — no permutation,
      no cache drop, no page of an empty `upcoming()`. Verify `cargo clippy -p desktop
      --all-targets` clean.
- [x] 7.6 Headless: pin the seed (`pin_shuffle_seed`) in every shuffle test that asserts an order,
      so `assert_ne!` is a fact rather than a `1 - 1/n!` probability; add
      `turning_shuffle_off_after_advancing_restores_the_order_at_the_track_playing` — advance twice
      inside the shuffled order between the two presses, then assert the loaded track is the queue's
      current entry and the queue is the list order from that entry on. Verify
      `cargo test -p desktop`.
- [x] 7.7 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green;
      `openspec validate player-shuffle-mode --strict` passes.
