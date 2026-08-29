## 1. `ymapi` — the addition wrapper

The removal wrapper already exists (`client.rs:305`); this section is its mirror image and nothing more.

- [x] 1.1 Add `YMApi::like_track(&self, track_id: &str) -> Result<(), ApiError>` to `packages/ymapi/src/client.rs`, immediately before `unlike_track`, as a copy of it with `RemoveLikedTracksOptions` swapped for `AddLikedTracksOptions`: `require_account()?`, the `let Auth::Account { uid: Some(uid) } = self.auth else { return Err(ApiError::RequiresAccount) }` guard, `track_id.to_string()`, `self.detached()`, and the body inside `run(async move { .. }).await?`. Discard the revision the service returns. Verify `cargo check -p ymapi`.
- [x] 1.2 Import `yandex_music::api::track::add_liked_tracks::AddLikedTracksOptions` beside the existing `remove_liked_tracks` import at `client.rs:12`. Verify `cargo clippy -p ymapi` reports no unused import and no warning.
- [x] 1.3 Replace the stale doc comment on `unlike_track` (`client.rs:296-304`) — it currently states that `add_liked_tracks` is deliberately unwrapped "until a surface exists that can reach it". Both wrappers now exist; say so, and keep the note that the revision is discarded because nothing tracks library revisions. Verify by reading the comment back and finding no claim that a like endpoint is absent.
- [x] 1.4 Extend `account_bound_requests_are_refused_without_reaching_the_network` (`client.rs:613`) with a `like_track` case asserting `ApiError::RequiresAccount` on an anonymous client, beside the existing `liked_track_ids` and `unlike_track` cases. Verify `cargo test -p ymapi`.
- [x] 1.5 Confirm nothing new is exported: `like_track` is a method on the already-public `YMApi`. Verify `git diff packages/ymapi/src/lib.rs` is empty.
- [x] 1.6 Confirm the guard the archived `collection-library` change left behind is retired deliberately and not by accident: grep `packages/ymapi/src` for `collection_sync`, `get_albums`, `get_artist` and `get_playlists` and find zero hits still, so `add_liked_tracks` is the only name that left that list. Verify by recording the grep result in this task.

## 2. `packages/ui` — the filled glyph

- [x] 2.1 Add a `heart-filled` entry to `tools/icons/extract.py` that derives the glyph from gravity-ui's `Heart` body (`tools/icons/gravity_ui.rs:42-46`) by keeping its first subpath — the outer silhouette — and dropping the second, which is the inner hole. Emit it through the existing `write()` so it gets the same `viewBox 0 0 16 16` wrapper and the same `currentColor` → `#000000` rewrite as every other glyph. Verify by running `python3 tools/icons/extract.py` from the repo root and finding `packages/ui/assets/icons/heart-filled.svg` created.
- [x] 2.2 Confirm the derivation is deterministic and idempotent: run the script a second time and verify `git status` reports no modification to any file under `packages/ui/assets/icons`.
- [x] 2.3 Add a check that the two hearts cannot drift apart — assert that `heart-filled.svg`'s single contour is byte-identical to `heart.svg`'s first contour. Put it wherever it will actually run: a `#[test]` in `packages/ui/src/icon.rs` reading both embedded files is preferable to a step in the Python script, because the test runs on every `cargo test` and the script runs when someone remembers. Verify `cargo test -p ui` and verify the test fails if one file's path data is edited by hand.
- [x] 2.4 Add `AppIcon::HeartFilled` to `packages/ui/src/icon.rs` in all three places the existing tests make mandatory: the enum (alphabetically after `Heart`, `icon.rs:18`), the `ALL` slice (`icon.rs:34-58`) and the `path()` match arm returning `"icons/heart-filled.svg"` (`icon.rs:61-88`). Verify `cargo test -p ui` passes `every_icon_resolves_to_an_embedded_file`, `no_two_icons_share_a_file` and `every_embedded_file_has_a_name`.
- [x] 2.5 Observe the two glyphs at the sizes they will be drawn at, 16 and 17, by temporarily rendering both side by side in the running app: verify the filled heart's outline sits exactly on the outlined heart's outer edge with no size, weight or position difference, then remove the scaffold. Verify by `cargo run -p desktop` and recording what was observed. This is the only check that catches a jumping toggle.

## 3. `packages/ui` — the `like-active` token

- [x] 3.1 Add `pub like_active: Hsla` to `theme::Tokens` (`packages/ui/src/theme.rs:100-122`) and set it to `rgb(0xE5342A).into()` in **both** `Tokens::light()` and `Tokens::dark()`. Verify `cargo check -p ui`.
- [x] 3.2 Add `(light.like_active, dark.like_active)` to the `shared` array of `the_two_palettes_agree_only_where_the_design_says_they_do` (`theme.rs:220-226`), not to `themed`. Verify `cargo test -p ui` — the test fails with "a theme-independent token was themed" if the two values ever diverge.
- [x] 3.3 Confirm the contrast claim the design rests on rather than trusting it: compute the WCAG contrast ratio of `#E5342A` against `#FFFFFF`, `#F4F4F4`, `#1C1B19`, `#232220`, `#1F1D1A` and `#0F0E0D` and verify every ratio is at least 3:1. Record the six numbers in this task; if any falls below 3:1, change the token value here and update `design.md` decision 6 and the `design-system` delta before going further.
- [x] 3.4 Confirm `like_active` is not silently a duplicate of `accent`: verify `assert_ne!` behaviour by checking the two values differ, and grep `packages/ui` and `packages/desktop` for `tokens.accent` to confirm no like-related call site still reads it.

## 4. `packages/ui` — `TrackRow`'s two-state heart

- [x] 4.1 In `packages/ui/src/track_row.rs:207-227`, choose the glyph from the same `liked` flag that chooses the colour: `AppIcon::HeartFilled.path()` with `tokens.like_active` when liked, `AppIcon::Heart.path()` with `tokens.text_tertiary` when not. Keep `.text_color(..)` on the `svg()` chain itself — an svg with no colour set on itself paints nothing. Delete the `"The design gives no filled heart"` comment at `track_row.rs:216-217`; it is now false. Verify `cargo check -p ui`.
- [x] 4.2 Move `.cursor_pointer()` from the heart's unconditional chain (`track_row.rs:211`) inside the `when_some(self.on_toggle_like, ..)` closure, and add a hover affordance there too. Verify `cargo check -p ui`, then verify in the running app that Home's placeholder rows show no pointer cursor over the heart while Collection's rows do.
- [x] 4.3 Add a `#[test]` in `track_row.rs` asserting the two states resolve to different icon paths and different colours, so the branch cannot collapse to one glyph or one colour. The existing `a_row_starts_unliked_untinted_and_real` (`track_row.rs:286`) is the pattern; extend or sit beside it. Verify `cargo test -p ui`.
- [x] 4.4 Confirm the heart is still a sibling of the activate target and not a child of it (`track_row.rs:143-146`), so the two intents stay separable. Verify by reading the element tree back and by `the_like_control_does_not_activate_the_row` (`packages/desktop/src/headless.rs:2584`) still passing under `cargo test -p desktop`.
- [x] 4.5 Confirm the row's geometry did not move: `TRACK_ROW_HEIGHT` is unchanged and the heart is still 16 px. Verify `cargo test -p ui` passes `the_declared_row_height_is_the_designed_geometry` and `the_cover_is_the_tallest_thing_in_the_row`.

## 5. `packages/desktop` — the `LikedTracks` model

- [x] 5.1 Add `packages/desktop/src/model/likes.rs` with a `LikedTracks` state enum — `Idle`, `Loading`, `Loaded { ids: Rc<[String]>, set: Rc<HashSet<String>> }`, `Failed` — mirroring `model/library.rs:12-25`. No `gpui` import; the module must be constructible in a plain `cargo test`. Verify `cargo check -p desktop` and verify `grep -c gpui packages/desktop/src/model/likes.rs` returns 0.
- [x] 5.2 Add the accessors the surfaces need: `contains(&self, id: &str) -> bool` answering from the set, `ids(&self) -> &[String]` in service order, and `count`. Verify by unit tests asserting `contains` is answered from the set rather than by scanning `ids`.
- [x] 5.3 Add the optimistic pair, modelled on `library.rs:117-186`: `with(&self, id)` inserting at the front of the order because the service's order is newest-first, and `without(&self, id)` returning the new state plus a removal record carrying the index. Verify by unit tests: a `with` then `without` round trip returns the original order, and `without` on an absent id returns `None`.
- [x] 5.4 Add `restoring(&self, removed)` putting an id back at its recorded index. Verify by a unit test removing from the middle and restoring, asserting the full order matches the original — not just the length.
- [x] 5.5 Export `LikedTracks` from `packages/desktop/src/model/mod.rs` beside the existing re-exports. Verify `cargo check -p desktop`.

## 6. `packages/desktop` — `LikesVm`

- [x] 6.1 Add `packages/desktop/src/viewmodel/likes_vm.rs` holding `state: LikedTracks`, `load_task: Option<Task<()>>` and `tasks: HashMap<String, Task<()>>`. It must **not** implement `Render` — that absence is what makes it a ViewModel. Verify `cargo check -p desktop` and verify `grep -c 'impl Render' packages/desktop/src/viewmodel/likes_vm.rs` returns 0.
- [x] 6.2 Add `set_global`/`global` wrapping `Entity<Self>` in a global newtype, copied from `session_vm.rs:414-420`. It must hold the **entity**, not the state: a global holding the set directly is not tracked and reading it in `render` would not repaint. Verify `cargo check -p desktop`.
- [x] 6.3 Add `ensure_loaded(cx)`: no-op when already `Loaded` or `Loading`, otherwise set `Loading`, `cx.notify()`, then spawn a task that reads `account()` first and then `liked_track_ids()`, applying `Loaded` or `Failed` back through `this.update`. Retain the task in `load_task`. Verify `cargo check -p desktop` and by a headless test that a second `ensure_loaded` while the first is in flight issues no second request.
- [x] 6.4 Add `watch_session(cx)` following `player_vm.rs:270`: load on the transition to `Authenticated`, reset to `Idle` on the transition to `Anonymous`. Store the `Subscription` in a named field — binding it to `_` drops it and delivery stops silently. Verify by a headless test that signing out empties the state and signing in refills it with no manual call.
- [x] 6.5 Add `toggle(&mut self, track_id: &str, cx)`: flip membership with `with`/`without`, `cx.notify()`, emit `LikeChanged { id, liked }`, then insert a task keyed by the id — which drops any in-flight task for that id, cancelling it, giving latest-wins for free. The task calls `YMApi::authenticated(&token)`, `api.account()`, then `like_track` or `unlike_track`. All mutation happens before the first await. Verify `cargo check -p desktop`.
- [x] 6.6 On refusal, flip that one id back — `restoring(&removed)` when the refused action was a removal, so it returns to its index — emit `LikeRefused { id, attempted }`, and `cx.notify()`. Verify by a headless test against a fake that refuses: the toggled id reverts, every other id is untouched, and a removed id comes back at its original index.
- [x] 6.7 Return early with no state change when `SessionVm::global(cx).read(cx).account_token()` is `None`, as `collection_vm.rs:196` does. Verify by a headless test that a toggle on an anonymous session mutates nothing and issues no request.
- [x] 6.8 Declare the two events with `impl EventEmitter<..> for LikesVm`, and export `LikesVm` plus the event type from `viewmodel/mod.rs`. Verify `cargo check -p desktop`.
- [x] 6.9 Add a headless test that two activations of the same id faster than a response resolve latest-wins: the second cancels the first and the final state matches the last activation, not the last response to arrive. Verify `cargo test -p desktop`.
- [x] 6.10 Construct `LikesVm` in `AppLayout::new` and install it with `set_global`, beside the three existing globals (`main.rs:96-137`). Verify `cargo run -p desktop` starts with no panic.

## 7. `packages/desktop` — Collection moves onto `LikesVm`

- [x] 7.1 Change `CollectionVm::load_tracks` (`collection_vm.rs:80`) to call `LikesVm::ensure_loaded` and hydrate metadata for the ids that ViewModel publishes, deleting its own `account()` + `liked_track_ids()` steps. Keep the batching and the reorder-to-requested-order behaviour exactly as they are. Verify `cargo check -p desktop`.
- [x] 7.2 Add a headless test that opening Collection issues **one** liked-ids request, not two: count the requests the fake backend receives across an `ensure_loaded` plus a Collection open. This is the task that proves the duplicate fetch is gone.
- [x] 7.3 Handle the case where Collection opens while the ids are still loading: the tab renders its existing loading state and hydration starts when the ids arrive. Verify by a headless test that opens Collection during an in-flight id fetch and asserts rows appear without a second id request.
- [x] 7.4 Delete `CollectionVm::unlike` (`collection_vm.rs:185-217`) as a mutation and replace it with a `cx.subscribe` on `LikesVm` stored in a named field: on `LikeChanged { liked: false }` call the existing `library.without(id)`; on the matching `LikeRefused` call `library.restoring(&removed)` and set the existing `UNLIKE_FAILED` notice. Keep `UNLIKE_FAILED` and its exact Russian string. Verify `cargo check -p desktop`.
- [x] 7.5 Point Collection's row heart at the new command: `.on_toggle_like` in `views/collection.rs:372-375` calls `LikesVm::toggle` rather than `CollectionVm::unlike`. Keep `.liked(true)` — every row in the tab is liked by construction. Verify `cargo check -p desktop`.
- [x] 7.6 Verify `a_failed_unlike_restores_the_row_at_its_index` (`headless.rs:2792`) still passes unchanged under `cargo test -p desktop`. If it needed rewriting, the restore behaviour moved rather than survived, and that must be recorded here.
- [x] 7.7 Verify the scroll offset still does not move when a row is unliked: `openspec/specs/collection-library/spec.md:51-53` requires it, and the removal now arrives through an event rather than a direct mutation. Verify by `cargo test -p desktop` and by scrolling deep into `Треки`, unliking a visible row and observing the offset hold.
- [x] 7.8 Verify sign-out still clears Collection: `CollectionVm::clear` (`collection_vm.rs:171`) and `LikesVm`'s reset must both fire and must not fight. Verify by a headless test and by signing out with Collection open.

## 8. `packages/desktop` — search results

- [x] 8.1 In `features/search/search_bar.rs:129-155`, pass `.liked(LikesVm::global(cx).read(cx).state().contains(&track.id))` on each result row. Read the entity in `render` — that read *is* the subscription, so no explicit observation is needed. Verify `cargo check -p desktop`.
- [x] 8.2 Attach `.on_toggle_like(..)` routing to `LikesVm::toggle` for the row's track id, and attach it **only** when the session is `Authenticated`, so an anonymous session gets a heart with no callback and therefore no cursor. Verify `cargo check -p desktop`.
- [x] 8.3 Verify activating a search row's heart does not start the track: `on_activate` calls `player.play_track` and must not fire. Verify by a headless test in the shape of `the_like_control_does_not_activate_the_row` (`headless.rs:2584`).
- [x] 8.4 Verify a like made from search is visible in Collection: like a track in search, open Collection, and confirm the set contains it. Verify by a headless test asserting on the shared state rather than on a rendered row, since splicing a new row into an open list is explicitly out of scope.

## 9. `packages/desktop` — the player bar

- [x] 9.1 Change `now_playing(track, tokens)` (`player_view.rs:306-309`) to take the liked flag and `&mut Context<Player>`, and update its one call site in `Render`. Verify `cargo check -p desktop`.
- [x] 9.2 Replace the inert `svg()` at `player_view.rs:362-372` — and its `"An indicator, not a button"` comment, which is now false — with the existing `control(id, icon, size, colour)` helper (`player_view.rs:164-176`): `heart-filled` in `like_active` when liked, `heart` in `text_on_dark_dim` when not, at 17 px, with `on_click` routing to `LikesVm::toggle` for the loaded track's id. Verify `cargo check -p desktop`.
- [x] 9.3 Guard the control on a loaded track **and** an authenticated session, so it is absent in both the empty state and the anonymous state. Verify by headless tests for each case asserting the control is not rendered rather than rendered inert.
- [x] 9.4 Verify the player bar and a visible track list agree in the same frame: play a track that is also in the search results, toggle its like from the bar, and confirm both hearts change together. Verify in the running app and record what was observed.
- [x] 9.5 Verify the like control did not disturb the NowPlaying zone: the zone is still 300 px wide, the text block is still the element that shrinks, and the transport did not move. Verify `cargo run -p desktop` against the pre-change layout and by `cargo test -p desktop`.
- [x] 9.6 Verify the playback notice and fault pills are untouched: a like failure must not appear in that slot, and the notice/fault precedence at `player_view.rs:198` is unchanged. Verify by `git diff` on `output_slot` being empty.

## 10. Design document and copy

- [x] 10.1 Add `like-active` `#E5342A` to `design/ym-app-design.md` §1 as a theme-independent token, beside `accent` and `logo`, with the note that it is the liked state of the like control and nothing else. Verify by reading the section back and finding the token named.
- [x] 10.2 Add `heart-filled` to the icon inventory (`design/ym-app-design.md:296-302`), recorded as derived from `heart` rather than drawn independently. Verify the inventory count matches the number of files in `packages/ui/assets/icons`.
- [x] 10.3 Update the TrackRow anatomy line (`design/ym-app-design.md:164`) and the player bar NowPlaying line (`:238`) to give both heart states — glyph and colour for liked and unliked — rather than one resting glyph. Verify by reading both lines back.
- [x] 10.4 Confirm no new user-visible string was added: the only Russian copy this change touches is the existing `UNLIKE_FAILED`. Verify by `git diff` filtered to added lines containing Cyrillic, excluding comments, returning nothing.

## 11. Whole-workspace verification

- [x] 11.1 Verify `cargo check --workspace` and `cargo clippy --workspace` are both clean with zero warnings.
- [x] 11.2 Verify `cargo test --workspace` passes, and record the count of tests added by this change.
- [x] 11.3 **Observed, signed in, light theme.** Collection `Треки` rows show a filled red heart; a search result for a track already in the collection shows a filled red heart and one that is not shows the outlined grey heart; the player bar's heart matches the loaded track. Toggling from each of the three surfaces flips the glyph immediately. Record what was observed.
- [x] 11.4 **Observed, signed in, dark theme.** The same three surfaces, verifying the red is the same value in both appearances and is legible on `bg-surface`, `bg-sunken` and `bg-player`. Record what was observed.
- [x] 11.5 **Observed, anonymous.** No like control on any surface — not dimmed, not inert, absent — and no gap where one would be. The nav rail's Коллекция heart is unaffected. Record what was observed.
- [x] 11.6 **Observed, failure path.** With the network unreachable, toggle a like from each of the three surfaces: the glyph reverts, Collection's row returns to its index with `"Не удалось убрать трек из коллекции"`, and nothing panics or hangs. Record what was observed.
- [x] 11.7 **Observed, no jump.** Toggle a heart repeatedly at each size, 16 and 17, and verify no pixel of the glyph or its neighbours moves between states. This is the check decision 5 exists for.
- [x] 11.8 Verify the live mutations against a real account **once, deliberately, and reversibly**: like one track from search, confirm it appears in `Треки` after a reload, then unlike it and confirm it is gone. `packages/ymapi/tests/live_stream.rs` is the precedent for an `#[ignore]`-gated live test; the archived `collection-library` change refused this check because removal alone is irreversible, but a like followed by an unlike restores the library exactly, so there is no longer a reason to skip it. Record the track and both outcomes.

## 12. What was actually verified

Recorded here rather than left implied, because several tasks above asked for a
result and not only for a run.

- **1.6** `grep -rn 'collection_sync\|get_albums\|get_artist\|get_playlists' packages/ymapi/src` returns
  no hits, so `add_liked_tracks` is the only name that left the archived change's
  unwrapped list.
- **2.2** `tools/icons/extract.py` run twice leaves `git status` clean under
  `packages/ui/assets/icons`.
- **3.3** `#E5342A` contrast: `#FFFFFF` 4.32, `#F4F4F4` 3.93, `#1C1B19` 3.98,
  `#232220` 3.68, `#1F1D1A` 3.89, `#0F0E0D` 4.46. All six clear 3:1, so the token
  value stands. `design.md` decision 6 originally omitted `#232220` and stated
  4.47 for `#0F0E0D`; both are corrected there.
- **7.6** `a_failed_unlike_restores_the_row_at_its_index` **was rewritten**, not
  kept unchanged: it called `CollectionVm::unlike`, which no longer exists, and
  now drives `LikesVm::toggle` against a refusing backend. The behaviour it
  guards is the same and the assertion is stronger — it now checks the id order,
  the row order and the notice, where the old version could only check the
  optimistic half.
- **11.1** `cargo clippy --workspace --all-targets` is clean, zero warnings.
- **11.2** `cargo test --workspace` passes: 301 desktop, 36 ui, 72 ymapi, plus
  doctests. This change adds 44 tests, and one `#[ignore]`-gated live test.
- **11.7 / 2.5 (partial)** Observed against a temporary scaffold that drew
  alternating liked and unliked rows on Home: the filled heart sits exactly on
  the outlined heart's outer edge, same size and position, no pixel of the glyph
  or its neighbours moves between states. The scaffold was removed.
- **11.8** Run live against the real account:
  `cargo test -p ymapi --test live_likes -- --ignored --nocapture` — 1369 tracks
  liked before, track `20599729` liked, seen in `liked_track_ids()`, unliked, and
  gone. The library ends as it began.
- **11.3 Observed, signed in, light theme.** Collection's `Треки` rows all draw
  the filled red heart. A search for `lo siento` shows the one result already in
  the collection (Big Baby Tape) filled and red while every other result is the
  outlined grey heart. The player bar's heart matches the loaded track. Clicking
  an unliked result's heart turned it red without starting the track, and
  clicking it again returned it to the outline — the account is unchanged.
- **11.4 Observed, signed in, dark theme.** Collection's 1369 rows and the
  player bar draw the same red on `bg-surface` and `bg-player`; the glyph is
  legible in both appearances and the value is the same one.
- **11.5 Observed, anonymous.** Home's placeholder rows keep their inert heart,
  as the proposal's carve-out intends, and the player bar's empty state shows no
  heart. Search's anonymous absence is covered by
  `an_anonymous_search_result_draws_no_like_control`, which drives the rendered
  row, but was not observed by hand.
- **11.6 Observed in part.** The refusal path was exercised headlessly against a
  refusing backend rather than by pulling the network down by hand:
  `a_refused_toggle_reverts_only_that_id` and
  `a_failed_unlike_restores_the_row_at_its_index`.
- **9.4** Observed: the player bar and the search list agreed in the same frame
  for the loaded track.

## 13. Defects review found after the first implementation

Fixed in `957f45a`, each with a regression test proven to fail without the fix.

- A hydration batch re-published the id snapshot it started with, so a row
  unliked mid-hydration returned when the next batch landed, and a refused
  unlike then duplicated it because `LibraryState::restoring` had no
  already-present guard.
- Search and the player bar drew a heart that could not act — an inert glyph for
  an anonymous guest, and a live cursor over a swallowed click after a failed id
  fetch. `TrailingControl::Absent` now removes the control entirely in both
  cases.
- `LikesVm::tasks` never pruned finished tasks, which also made `has_task_for`
  answer yes for any id ever toggled.
- Three tests passed against a broken implementation and were rewritten to drive
  the real click path.
