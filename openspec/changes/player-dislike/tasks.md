## 1. `packages/ymapi` — the dislike trio

- [x] 1.1 Add `disliked_track_ids(&self) -> Result<Vec<String>, ApiError>` beside `liked_track_ids`
      (`src/client.rs:344`): `require_account()?`, then the
      `let Auth::Account { uid: Some(uid) } = self.auth else { return Err(ApiError::RequiresAccount) }`
      guard, then `self.detached()` and `run(async move { client.get_disliked_tracks(&GetDislikedTracksOptions::new(uid)).await })`,
      mapping the `Library`'s tracks to their ids exactly as the liked version does. Import
      `yandex_music::api::track::get_disliked_tracks::GetDislikedTracksOptions`. Verify
      `cargo check -p ymapi`.
- [x] 1.2 Add `dislike_track(&self, track_id: &str)` and `undislike_track(&self, track_id: &str)`
      beside `like_track` (`:400`) and `unlike_track` (`:427`), same two guards, same detached
      client, `AddDislikedTracksOptions::new(uid, [track_id])` /
      `RemoveDislikedTracksOptions::new(uid, [track_id])`, returning `Ok(())` and discarding the
      revision. Verify `cargo clippy -p ymapi --all-targets` clean.
- [x] 1.3 Unit test `the_dislike_calls_build_the_documented_paths` beside
      `the_like_calls_build_the_documented_paths` (`:1822`): assert
      `AddDislikedTracksOptions::new(1, ["2"]).path()` is `"users/1/dislikes/tracks/add-multiple"`,
      `RemoveDislikedTracksOptions::new(1, ["2"]).path()` is `"users/1/dislikes/tracks/remove"`
      (**no** `-multiple` — asymmetric, and that is the point of the test), and
      `GetDislikedTracksOptions::new(1).path()` is `"users/1/dislikes/tracks"`. Read them through
      `yandex_music::api::Endpoint`, not through a constant this crate spells. Verify
      `cargo test -p ymapi the_dislike_calls`.
- [x] 1.4 Unit test `a_dislike_is_refused_until_the_account_uid_is_known`, mirroring
      `an_entity_like_is_refused_until_the_account_uid_is_known` (`:1806`): an anonymous client and
      an authenticated-but-unread client both answer `ApiError::RequiresAccount` from all three new
      methods. Verify `cargo test -p ymapi`.

## 2. `packages/desktop` — one honest set type

- [x] 2.1 Rename `model::LikedTracks` → `model::TrackIdSet` and `model::RemovedLike` →
      `model::RemovedId`, moving `model/likes.rs` to `model/track_id_set.rs` and updating
      `model/mod.rs:55`, `viewmodel/likes_vm.rs:10`, `viewmodel/liked_vm.rs:11`, and the doc
      comments in `model/library.rs` that name the old types. Name-only: no variant, method body or
      test assertion changes. Verify `cargo check --workspace` and that
      `git diff -U0 | grep -v '^[-+].*\(TrackIdSet\|RemovedId\|LikedTracks\|RemovedLike\|likes.rs\|track_id_set\)'`
      shows no other edited line.
- [x] 2.2 Verify the rename kept `model/` free of `gpui` (`! grep -rn '^use gpui' packages/desktop/src/model/`)
      and that `cargo test -p desktop track_id_set` runs the moved module's own unit tests unchanged.

## 3. `packages/desktop` — the disliked set on `LikesVm`

- [x] 3.1 Add `disliked_ids(&self, token) -> IdsFuture` and
      `set_disliked(&self, token, track_id: String, disliked: bool) -> MutationFuture` to
      `LikesBackend` (`viewmodel/likes_vm.rs:27`), and implement them on `LiveLikes` (`:38`) the way
      the like pair is implemented: build the client from the token, `api.account().await?` first,
      then the new `ymapi` method. Verify `cargo check -p desktop`.
- [x] 3.2 Add `DislikeChanged { id, disliked }` and `DislikeRefused { id, attempted }` beside
      `LikeChanged` (`:76`) / `LikeRefused` (`:86`), with their `EventEmitter` impls, and export them
      from `viewmodel/mod.rs:62`. Verify `cargo check -p desktop`.
- [x] 3.3 Rename `LikesVm::state` to `liked` and add `disliked: TrackIdSet` plus a second
      `dislikes_load_task: Option<Task<()>>` field (`:103-120`), with accessors `liked()` /
      `disliked()` (keep a `state()` alias only if the diff to existing call sites would otherwise
      exceed the rename in §2.1). Extend `ensure_loaded` (`:151`) to start both fetches, each behind
      its own `is_loaded() || is_loading()` guard and each landing in its own state; extend `clear`
      (`:211`) to reset both states and drop both tasks. `watch_session` (`:190`) is unchanged.
      Verify `cargo check -p desktop` and that no second `cx.observe` was added.
- [x] 3.4 Add `set_disliked(&mut self, track_id: &str, disliked: bool, cx)` and
      `toggle_disliked(&mut self, track_id: &str, cx)`, modelled on `set_liked` (`:262`) /
      `toggle` (`:242`): `prune_finished_tasks()`, the token guard, `with`/`without` on the disliked
      set returning early when nothing changes, then — **in the same command, before the single
      `cx.notify()` and before the first await** — remove the id from the liked set when
      `disliked == true`, keeping the `RemovedId` so both halves can be reverted. Emit
      `DislikeChanged` always, and `LikeChanged { liked: false }` only when the liked half actually
      changed. Key the spawned task in the existing per-id `tasks` map. Verify
      `cargo clippy -p desktop --all-targets` clean.
      **Landed without `LikesVm::toggle_disliked`.** The only toggle site is the bar, which routes
      through `PlayerVm::toggle_track_disliked` (§5.1) — and that command has to know the *direction*
      before it calls, because the direction is what decides the skip. A `toggle_disliked` beside it
      would compute the same thing a second time and is dead code in the shipped binary, which
      `cargo clippy --all-targets` reports. `set_disliked` is the whole command.
- [x] 3.5 Extend `set_liked` (`:262`) to drop the id from the disliked set in the same command,
      emitting `DislikeChanged { disliked: false }` when it changed something, and extend `revert`
      (`:320`) — or add its dislike twin — so a refusal restores **both** halves at their own
      indices and emits both refusal events. Verify `cargo check -p desktop`.
- [x] 3.6 Add the `#[cfg(test)]` helpers the suite needs beside `load_for_test` (`:365`):
      `load_dislikes_for_test(ids, cx)` and a disliked-order reader. Verify `cargo check -p desktop --all-targets`.
      The order reader is `disliked_order(&LikesVm)` in `headless.rs`, beside the `liked_order` the
      suite already reads the other set through, rather than a second method on the ViewModel.

## 4. `packages/desktop` — the headless suite

- [x] 4.1 Extend `FakeLikes` (`headless.rs:10074`) with `disliked_ids: RefCell<Vec<String>>`,
      `dislike_fetches: Cell<usize>` and `dislike_mutations: RefCell<Vec<(String, bool)>>`, and
      implement the two new `LikesBackend` methods with the same `delay` / `refuse` behaviour the
      like pair has (`:10116-10155`). Verify `cargo check -p desktop --all-targets`.
- [x] 4.2 `LikesVm` cases against `likes_vm` (`headless.rs:10159`), named:
      `both_opinion_sets_load_once_per_session` (one fetch each, a second `ensure_loaded` in the same
      frame adds none);
      `a_failed_dislike_fetch_leaves_the_likes_loaded`;
      `signing_out_clears_both_sets` (drive it through the session watch, as the existing sign-out
      case does at `headless.rs:9359`);
      `a_dislike_drops_the_like_in_one_notify` (load both sets with the same id, dislike it, assert
      the id is in `disliked()` and out of `liked()` and that one `LikeChanged { liked: false }` was
      observed);
      `a_refused_dislike_restores_the_like_at_its_index` (refuse mode on, dislike the middle id of a
      three-id liked set, assert the liked order is byte-identical to before and that
      `LikeRefused { attempted: false }` was emitted);
      `a_like_drops_the_dislike`;
      `disliking_an_already_disliked_track_asks_for_nothing` (`dislike_mutations` empty,
      `has_task_for` false);
      `a_repeated_dislike_is_latest_wins` (with `delay` set, as the existing latest-wins like case
      does). Verify `cargo test -p desktop likes`.
- [x] 4.3 A `LikedVm` case proving the screen follows the dislike through the events it already
      subscribes to (`viewmodel/liked_vm.rs:651`, `:668`), named
      `disliking_a_liked_track_takes_its_row_out_and_a_refusal_puts_it_back`. No new subscription may
      be added to `LikedVm` for this to pass — assert that by leaving `liked_vm.rs` unedited in this
      task. Verify `cargo test -p desktop liked`.
- [x] 4.4 `PlayerVm` cases against `wired_player` (`headless.rs:344`), with the likes global
      installed the way `likes_for_search` (`:10159`) installs it, named:
      `disliking_the_playing_track_advances_the_queue` (the next id is loaded, `PlayState::Playing`);
      `disliking_the_last_track_of_a_queue_stops_without_a_fault` (`fault()` is `None`);
      `repeat_decides_the_wrap_when_the_last_track_is_disliked` (with `RepeatMode::All` the transport
      wraps to the first id);
      `disliking_a_track_that_is_not_playing_moves_nothing` (loaded id, queue index and play state
      unchanged);
      `removing_a_dislike_does_not_advance`. Verify `cargo test -p desktop player`.

## 5. `packages/desktop` — the two surfaces

*Requires `player-bar-layout` to have landed the Dislike button as an inert 32 × 32 element with a
stable id. §1-§4 and §6 do not.*

- [x] 5.1 Add `PlayerVm::set_track_disliked(&mut self, track_id: &str, disliked: bool, cx)` and
      `toggle_track_disliked(&mut self, track_id: &str, cx)` to `viewmodel/player_vm.rs`: forward to
      `LikesVm::global(cx).update(cx, ..)` using the **inner** closure context, then, when
      `disliked` and `self.queue.current_id() == Some(track_id)`, call `next_track` (`:552`) so
      repeat's wrap and the end-of-queue stop stay in one place. Verify `cargo clippy -p desktop --all-targets`
      clean and that §4.4's cases go green through these commands rather than through `LikesVm`
      directly.
- [x] 5.2 Wire the transport's Dislike button at the call site `player-bar-layout` already drew in
      `features/player/player_view.rs`, adding only a handler, an element id and the second colour —
      no glyph, size, frame, gap or order changes. Render it only when a track is loaded, the
      session is `Authenticated` and the disliked set is loaded; `heart-off` 19 with `text_color`
      set **on the glyph element itself** — `text-on-dark-dim` when not disliked, `text-on-dark`
      when disliked; `.on_click` → `player.toggle_track_disliked(&id, cx)`. Verify by a headless case
      `the_bar_dislike_button_toggles_through_the_player`, clicked through `click_selector`
      (`headless.rs:398`) so the handler the element actually carries is the one that runs, plus
      `the_bar_draws_no_dislike_control_without_an_account` and
      `the_bar_draws_no_dislike_control_before_the_set_loads`.
      Three consequences worth recording:
      (a) the call site's condition moved from the *liked* control's presence to a new pure guard
      `dislike_control(track, authenticated, &TrackIdSet) -> Option<(String, bool)>`, beside
      `like_control`, because this specification keys the control to the **disliked** set;
      (b) `inert_control` (`player_view.rs:524`) had exactly one caller — this button — so wiring it
      left the helper dead and it is deleted, as is `LikeControl::is_present`, which existed only to
      draw the inert glyph under the like's condition. No geometry moved: the same `HIT_TARGET`
      frame, the same `heart-off` at 19, the same place in the row;
      (c) `the_transport_holds_the_like_control` asserted the heart's *absence* after a sign-out in a
      window that had already drawn it. `Frame::clear` does not clear `debug_bounds`
      (`gpui-0.2.2/src/window.rs:740-760`), so a painted selector stays in that frame buffer for the
      life of the window and the assertion was passing on frame parity alone; this change's extra
      fetch flipped that parity. The case now asserts absence in a window opened anonymous, which is
      the only window in which a `debug_bounds` miss is a real absence.
- [x] 5.3 Rewire `Не нравится` in `views/track_menu.rs:251-268`: split the two-item loop so
      `Нравится` keeps `LikesVm::set_liked(&id, true, cx)` and `Не нравится` calls
      `context.player`'s `set_track_disliked(&id, true, cx)` — the player entity is already on
      `TrackMenuContext` (`:240`). Leave the `context.likeable` condition and the `DISLIKE` constant
      (`:35`) as they are. Verify by a headless case
      `the_menu_dislike_records_a_dislike_rather_than_an_unlike` (the id is in `disliked()`, out of
      `liked()`, and `FakeLikes::mutations()` records no un-like), and by
      `a_menu_dislike_on_a_row_that_is_not_playing_moves_nothing`.
- [x] 5.4 Confirm no other surface grew a control: `git diff --stat` names only the files §1-§5
      list, and `grep -rn "HeartOff\|toggle_track_disliked" packages/desktop/src/views/` matches
      nothing outside `track_menu.rs`. Verify by reading the diff.

## 6. Verification

- [x] 6.1 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
- [x] 6.2 `openspec validate player-dislike --strict` passes.
- [ ] 6.3 *(by eye, not run — see the report)* `cargo run -p desktop`, signed in: play a track, press the transport's Dislike — the glyph
      brightens for the instant before the queue advances and the next track starts; open the same
      track's row menu elsewhere and confirm `Не нравится` leaves its heart empty; sign out and
      confirm both the Like and the Dislike controls are gone rather than dimmed.

## 7. Review fixes on `55556bd`

Seven findings against the landed change. Each is recorded with what it broke, because the fix is
only half of what a review finding leaves behind.

- [x] 7.1 **The skip fired on intent, not on what was recorded.** `LikesVm::set_disliked` is a no-op
      against a disliked set that is `Idle`, `Loading` or `Failed` and against an id already in the
      asked-for state, but `PlayerVm::set_track_disliked` advanced the transport whenever its caller
      said `disliked`. After a failed dislike fetch the menu's `Не нравится` therefore skipped the
      playing track and wrote nothing down. `set_disliked` now answers `bool` — whether it applied —
      and the advance is gated on that answer. Covered by
      `a_dislike_the_set_cannot_record_moves_nothing`.
- [x] 7.2 **The menu offered an item its set could not honour.** `Не нравится` was gated on
      `context.likeable`, the *liked* set's loaded-ness, while §2 exists so the two sets can differ.
      `TrackMenuContext` gains `dislikeable`, answered once by `views::track_menu::dislikeable(cx)`
      and passed at all six construction sites; `Нравится` keeps `likeable`. design §5 claimed the
      condition was unchanged in practice and is corrected in place, as are the `track-likes` and
      `track-dislikes` deltas. Covered by `the_menu_offers_no_dislike_before_the_set_loads`.
- [x] 7.3 **An already-disliked loaded track advanced the transport while nothing was recorded.**
      The same `applied` gate, since `with` answers `None` for a no-change dislike. Covered by
      `disliking_an_already_disliked_playing_track_moves_nothing`.
- [x] 7.4 **The skip was keyed to the queue's cursor, not the loaded track.** The spec says the track
      the player *holds*, and `show_track` sets `self.track` without moving the queue. Now keyed to
      `self.track`'s id, with the queue's current id required to match it as well — a queue standing
      elsewhere has nothing to advance past. `track-dislikes` gains the requirement text and two
      scenarios. Covered by `a_dislike_is_keyed_to_the_loaded_track_not_the_queue`.
- [x] 7.5 **A refused dislike raised the un-like notice.** `revert_dislike` announces the like half
      with `LikeRefused { attempted: false }`, which `LikedVm` answered with `UNLIKE_FAILED` —
      copy for an operation the user never asked for, against a spec that says the reverted glyph is
      the whole report. `LikeRefused` gains `from_dislike`; `LikedVm` still puts the row back and
      raises no notice when it is set. `headless.rs`'s assertion at the refused-dislike case is
      corrected from `Some(UNLIKE_FAILED)` to `None`.
- [x] 7.6 **The bar's lazy load read only the liked set.** `ensure_likes_loaded` returned early on a
      settled *liked* set, so liked-`Loaded` + disliked-`Failed` never retried. It now requires both
      to be settled; `ensure_loaded`'s own per-set guards keep the loaded half from re-requesting.
      `the_bar_draws_no_dislike_control_before_the_set_loads` reached its state through the bug and
      now reaches it through `FakeLikes::fail_dislike_fetch`, which is a real `Failed`.
- [x] 7.7 **`a_dislike_drops_the_like_in_one_notify` counted no notifies.** It now observes the
      ViewModel into an `Rc<Cell<usize>>`, zeroes the counter after the fixture, and asserts exactly
      one.
- [x] 7.8 **The reverts put an id in both sets between two statements.** `revert_like` and
      `revert_dislike` restored the *other* opinion before undoing their own. Both now undo their own
      set first. No frame could observe the overlap, but the ordering is what makes exclusion a
      property of the code; `track-dislikes`' mutual-exclusion requirement now states it.
- [x] 7.9 `cargo clippy --workspace --all-targets` clean, `cargo fmt --all -- --check` clean,
      `cargo test --workspace` green, `openspec validate player-dislike --strict` passes.
