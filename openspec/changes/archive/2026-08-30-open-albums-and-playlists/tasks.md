# Tasks

Six commits, in landing order. Each is independently reviewable and leaves the app running; nothing
here is a "part 1 of 2" that ships broken. `cargo check --workspace` and `cargo clippy --workspace`
must pass at every commit boundary, and `cargo test --workspace` must pass at every commit that
touches behaviour.

## 1. Confirm the premise before writing a model

`design.md` decision 1 rests on a fixture and decision 2 rests on a type recorded in an archived
document, not on a response this repository has ever decoded. Both are checked here, and a model
sized from an unverified shape is treated as worse than no model.

- [x] 1.1 Re-read `packages/ymapi/fixtures/landing3_personal_playlists.json` and record, for **every**
      entity in it: its `type`, whether `data.data.kind` and `data.data.uid` are present, and their
      values. Expected from `design.md` decision 1: two entities, both `"type": "personal-playlist"`,
      carrying `186618111 / 692529388` and `163370938 / 692528232`. If any entity lacks either field,
      that is the case `Option<ContextRef>` exists for and it must be named in the test.
- [x] 1.2 Confirm `LandingPlaylist` (`packages/ymapi/src/shelf.rs:161-170`) parses exactly `title`,
      `description` and `cover` today, so `uid` and `kind` are dropped rather than renamed. Record
      the three field names verbatim.
- [x] 1.3 **Verify `collection_sync` against the live service** before writing `LibraryEntry`.
      **Done, and it overturned the premise.** Added `probe_what_the_library_endpoints_answer` beside
      the crate's existing `#[ignore]`d probes (`client.rs`), read-only, printing a shape rather than
      a body — a real library printed verbatim is a person's listening history in a terminal. Run
      against the signed-in account:
      - `collection/sync` — **error on GET**; it is a POST, and nothing here needs it.
      - `users/{uid}/likes/albums?rich=true` — **one request, whole albums**:
        `result: [{ album: {id, title, artists[], coverUri, year, trackCount, likesCount, ..}, timestamp }]`,
        14 entries, no pager.
      - `users/{uid}/likes/albums` — the bare-id form the archive described: `result: [{id, timestamp}]`.
        Same endpoint, minus `?rich=true`.
      - `users/{uid}/likes/playlists` — **one request, whole playlists**:
        `result: [{ playlist: {uid, kind, title, trackCount, cover{uri,itemsUri}, owner{name,uid}, ..}, timestamp }]`,
        **plus a `pager {page, perPage, total}`**.
      - `users/{uid}/playlists/list` — the account's own playlists, flat, whole.
      Ids are numbers. Both liked lists carry an ISO-8601 `timestamp` per entry; the design shows no
      sort control, so service order is rendered and the timestamp is reduced away.
- [x] 1.4 ~~Verify the batch fan-out~~ — **deleted, not answered.** Task 1.3 found there is no fan-out:
      `?rich=true` answers each tab whole in one GET. No batch, so no batch-size question and no
      chunking. `design.md` decision 2 carries the correction.
- [ ] 1.5 Capture one real body per new endpoint, redact identity, trim the arrays deliberately so a
      list length is not equal to a stated count, and commit them under `packages/ymapi/fixtures/`.
      This is the crate's established regression pattern (`packages/desktop/src/model/playlist.rs:157-206`).
      **BLOCKED, not skipped.** `capture_the_library_bodies` is written and committed beside the
      shape probe, but it cannot run unattended: rebuilding the test binary changes its signature, so
      macOS raises a `SecurityAgent` dialog for the keychain item and the process blocks until a
      human clicks Allow. Two runs stalled that way and were killed.
      **To finish it:** `cargo test -p ymapi capture_the_library_bodies -- --ignored --nocapture`,
      approve the dialog, then trim each `/tmp/*.json` to two entries, redact `uid`, `login`, `name`
      and `ogImage`, and commit them under `packages/ymapi/fixtures/`.
      What stands in the meantime: the *shapes* are verified — task 1.3 read them off the live
      service — and the reducers are covered by unit tests over hand-built wire structs
      (`library.rs`'s `mod tests`). What is missing is only the captured-body regression guard, so a
      field the service renames would not be caught until it was noticed on screen. Task 4.7 is
      blocked on this and is unticked for the same reason.
- [x] 1.6 **Verify the search request shape for `type=album` and `type=playlist`.**
      **Done, and the service answers both.** `search/?text=..&page=0&type=album&nocorrect=false`
      answers `result.albums.results[]` with `id`, `title`, `artists[]`, `coverUri`, `trackCount`,
      `year`; `type=playlist` answers `result.playlists.results[]` with `uid`, `kind`, `title`,
      `trackCount`, `cover`, `owner`. Both carry `order`, `perPage`, `total`. **So the vendored
      enum's missing `Playlists` variant reflects the crate, not the API** — the chip was unwirable
      because of the wrapper. Commit 5 ships both chips.
- [x] 1.7 Confirm the three places that name `Tracks` by name, so commit 4 changes each deliberately:
      `views/collection.rs:337-348` (`has_rows`), `views/collection.rs` item 0's toolbar call, and
      the model test `only_tracks_needs_an_account_and_only_tracks_is_implemented`. Record their line
      numbers as they are on the day the work starts.
      **Recorded.** Fixture: block `qwyVjdp8` `personal-playlists`, two entities, both
      `"type": "personal-playlist"` — `kDIOy9a8` / `Премьера` with `kind 186618111`, `uid 692529388`, and
      `JykesBEU` / `Дежавю` with `kind 163370938`, `uid 692528232`. No entity lacks either field, so
      the `None` arm is covered by a hand-built entity rather than by the fixture (task 2.3).
      `LandingPlaylist` parsed exactly `title`, `description`, `cover`. The three `Tracks`-by-name
      sites are `views/collection.rs:337-348`, item 0's `toolbar(CollectionTab::Tracks, ..)` call,
      and `model/collection.rs`'s `only_tracks_needs_an_account_and_only_tracks_is_implemented`.

## 2. Commit 1 — `feat(ymapi): carry the playlist identity through the landing feed`

The smallest real win in the change: Home's shelf cards become openable with no new endpoint.

- [x] 2.1 Add `uid` and `kind` to `LandingPlaylist` (`packages/ymapi/src/shelf.rs:161-170`), both
      `#[serde(default)] Option<u64>`, matching the file's existing style — every field on every
      landing wire type is optional, and an entity that cannot be read is skipped rather than fatal.
- [x] 2.2 Add `pub context: Option<ContextRef>` to `ShelfEntry` (`shelf.rs:11-27`) and populate it in
      `ShelfEntry::from_entity` (`shelf.rs:211-226`): `Some(ContextRef::Playlist { uid, kind })` when
      both are present, `None` otherwise. Keep `id` — it is still the card's element key for an entry
      that resolved nothing.
- [x] 2.3 Unit-test in `shelf.rs`'s existing `mod tests` (`:229-435`), using `Envelope::for_test`
      exactly as the neighbouring tests do: an entity with both fields resolves a `ContextRef`; an
      entity with one of them resolves `None`; an entity with neither resolves `None` and is still
      returned rather than dropped.
- [x] 2.4 Add a fixture-backed test in `packages/desktop` (the crate that has `serde_json`) following
      `model/playlist.rs:157-206`: deserialise `landing3_personal_playlists.json`, reduce it, and
      assert the identities recorded in task 1.1 verbatim. This is the test that would have caught
      the original omission.
- [x] 2.5 Wire Home: in `shelf_section` (`packages/desktop/src/views/home.rs:305-355`), give a card
      whose entry carries a context the same `.on_activate` the recent rail already has
      (`home.rs:509-517`) — `app.navigate(Route::Context(context), cx)`. `Home` does not currently
      hold `Entity<AppVm>` in `shelf_section`'s reach; pass it the way `recent_section` already
      receives it rather than adding a second navigator.
- [x] 2.6 Leave the six `DESIGNED_CARDS` (`home.rs:341-354`) with no activation and
      `provisional(true)`. Verify by review that no branch gives them one.
- [x] 2.7 Headless test in `packages/desktop/src/headless.rs`, in the Home section (`:4781-5205`):
      a shelf built from entries that carry contexts navigates to the right route on activation, and
      an entry with no context navigates nowhere. Follow the fixture shape of
      `collections_renders_in_both_session_states` (`headless.rs:472-528`).
- [x] 2.8 `cargo clippy --workspace -- -D warnings` and `cargo test --workspace` clean. Commit.

## 3. Commit 2 — `feat(ui): give the shelf card hover, a play control and a second intent`

`packages/ui` only. Every existing call site must compile unmodified; verify that by not touching any
of them in this commit.

- [x] 3.1 Add `on_play` to `ShelfCard`, an `Option<ClickHandler>` beside `on_activate`
      (`packages/ui/src/shelf_card.rs:42`), with the same `Rc<dyn Fn(..)>` shape and the same
      builder style.
- [x] 3.2 Add `pending: bool` with a builder, defaulting `false`. Per `entity-card`'s requirement the
      card does not own it.
- [x] 3.3 Group the card on a `SHELF_CARD_GROUP` constant, mirroring `TRACK_ROW_GROUP`
      (`packages/ui/src/track_row.rs`), so children can refine from the card's hover.
- [x] 3.4 Build the play control **unconditionally when `on_play` is wired** and move only its
      opacity with `group_hover`, the pattern and the reason at `track_row.rs:550-575`. Circular,
      36 px, filled `tokens.cover_scrim`, glyph `AppIcon::Play` in `white()`, inset from the cover's
      lower-left by the design's 8 px. It is an `absolute()` child of a `relative()` cover box —
      there is no z-index, so its position in the child order is what puts it over the artwork.
- [x] 3.5a **Done early, in commit 1.** `ShelfCard`'s *root* gained `.debug_selector(move || format!("{selector}"))`
      derived from its own `ElementId`, exactly as `TrackRow` derives its own (`track_row.rs:420`).
      Commit 1 claims a card opens a route, and without a selector no test can click one — a commit
      whose claim cannot be tested is not a commit. The play control's own selector is still 3.5.
- [x] 3.5 Give the control `.debug_selector(|| format!("{id}-play"))`, per `design.md` decision 12 and
      the precedent at `track_row.rs:631,739`.
- [x] 3.6 Underline the title on card hover via `group_hover` (design note 2). Only when the card is
      activatable.
- [x] 3.7 Stop the play control's click from reaching the card: the card's activation and the
      control's are two intents and exactly one must fire per click. Verify which mechanism this
      GPUI actually offers here (`stop_propagation`, or making the control a sibling rather than a
      descendant of the activate target) and record the choice in a comment. **Assert it in a test
      rather than assuming it** — this is the single most likely defect in the whole commit.
- [x] 3.8 Render the pending form in place of the glyph when `pending` is set, at the control's own
      size, so nothing moves. Reuse `ui::Spinner`/`SPINNER_SIZE_SMALL` if it fits inside 36 px;
      if it does not, say so here and use the smallest thing that does.
      **Recorded.** `ui::Spinner` fits: `.size(px(16.))` inside the 36 px control, `.color(white())`
      because `accent` does not read on `cover_scrim`. `a_pending_card_keeps_its_control_where_it_was`
      pins that the control's origin and size are identical in both forms.
- [x] 3.9 `-p ui` unit tests for what a windowless test can see: `is_activatable`, a new
      `has_play`, and that neither is true by default.
- [x] 3.10 Headless geometry tests in `packages/desktop/src/headless.rs`, following
      `a_row_paints_a_menu_trigger_only_where_a_menu_was_wired` (`headless.rs:7613-7673`) exactly:
      a card with no `on_play` paints no `{id}-play`; a card with one does; the control's bounds are
      inside the cover's lower-left quadrant; hovering does not move it; clicking it fires play and
      **not** activate; clicking the title fires activate and **not** play.
- [x] 3.11 Confirm no existing call site changed: `git diff --stat` touches `packages/ui/src/shelf_card.rs`
      and test files only. Commit.

## 4. Commit 3 — `feat(ymapi): wrap the account's liked albums and playlists`

`packages/ymapi` only. No desktop change, so this commit adds capability without changing the app.

- [x] 4.1 Add `LibraryEntry` (`design.md` decision 2) in its own module beside `shelf.rs` and
      `recent.rs`, and export it from `lib.rs`.
- [x] 4.2 Add the wire types for the three responses task 1.3 recorded, in this crate's established
      style: `#[serde(transparent)] pub struct XResponse(Envelope<XResult>)` with a private payload
      and one `into_*` method, every field `#[serde(default)] Option<..>`, and an unreadable item
      skipped rather than fatal (`envelope.rs:19-25`, `shelf.rs:126-181`). The per-entry `timestamp`
      is reduced away: a field parsed by nothing cannot drift.
- [x] 4.3 Add `pub async fn liked_albums(&self) -> Result<Vec<LibraryEntry>, ApiError>` and
      `pub async fn playlists(&self) -> Result<Vec<LibraryEntry>, ApiError>` to `client.rs`.
      Each: `self.require_account()?`, then read the uid from `self.auth` exactly as
      `liked_track_ids` does (`client.rs:296-301`) returning `ApiError::RequiresAccount` when it is
      not yet known, then `format!("{}...", yandex_music::API_PATH)` through `self.fetch::<_>()` —
      the `shelf_entries`/`context_detail` pattern (`client.rs:424-434,476-490`). **No uid is added
      to `AccountSummary` and no accessor is added to `YMApi`** (`design.md` decision 1b).
- [x] 4.4 `playlists()` is two GETs — `playlists/list` then `likes/playlists` — concatenated own-first
      with a playlist appearing in both shown once (`design.md` decision 2). A failure of either is a
      failure of the tab; a half-list presented as a whole one is the failure mode this avoids.
- [x] 4.5 Compare the liked-playlists `pager.total` against the number of entries decoded and record
      the disagreement where a human will see it, because a silently short library says nothing is
      missing (`design.md` open question 2).
- [x] 4.6 Subtitles, decided per producer and written in a doc comment: an album's is its
      `artists[].name`, a playlist's is its track count in Russian. The card never asks what kind of
      thing it is holding.
- [ ] 4.7 Fixture-backed tests in `packages/desktop` against the bodies captured in task 1.5.
      **BLOCKED on task 1.5** — see there. The reduction itself is covered by `library.rs`'s unit
      tests, which assert that an entry the reducer cannot read is skipped and the rest survive; what
      those cannot catch is the service renaming a field, which is exactly what a captured body is
      for.
- [x] 4.8 Confirm by grep that no host, path segment or user id string exists in `packages/desktop`.
      Commit.

## 5. Commit 4 — `feat(collection): the Альбомы and Плейлисты tabs`

The largest commit. `packages/desktop` only.

- [x] 5.1 Add `LibraryBackend` (`design.md` decision 10), following `LikesBackend`
      (`viewmodel/likes_vm.rs:27`) exactly: a trait with one method per new endpoint, a `LiveLibrary`
      production impl, and a `#[cfg(test)]`-only re-export from `viewmodel/mod.rs:30-41` with the
      same note the others carry. Inject it into `CollectionVm`; the tracks path is untouched.
- [x] 5.2 Add a `LibraryEntries` state to `packages/desktop/src/model/` with the same four variants
      and the same argument as `LibraryState` (`model/library.rs:13-26`): `Loaded { entries: [] }`
      and `Failed` mean different things and must never render alike.
- [x] 5.3 Hold one such state per card tab on `CollectionVm`, written through a single setter in the
      spirit of `set_library` (`collection_vm.rs:133-137`) — *"the only writer"*, so the next
      addition cannot forget the memo.
- [x] 5.4 Add `load_albums` / `load_playlists` commands: anonymous → `Idle` and no request; already
      loaded → no request; otherwise `Loading` set and notified **before the first await**, then the
      backend, then re-entry through `this.update(cx, ..)` (`collection_vm.rs:167-281`).
- [x] 5.5 Trigger the load. `select_tab` does not load today (`collection_vm.rs:142`) and the tracks
      load is session-driven from the view (`views/collection.rs:206,224`). Decide which of the two
      the card tabs follow, write the decision in a comment, and make sure selecting a tab whose
      content is loaded issues nothing.
- [x] 5.6 Extend `clear` (`collection_vm.rs:307`) to drop both new states, so signing out clears them
      on the same frame as the tracks.
- [x] 5.7 `CollectionTab::is_implemented` and `requires_account` become true for `Albums` and
      `Playlists` (`model/collection.rs:29-44`); `provisional_subtitle` returns `None` for them.
      Update the doc comment — its current text cites the missing endpoints as the reason and that
      reason is retired by commit 3. Update the test `only_tracks_needs_an_account_and_only_tracks_is_implemented`
      to assert the new truth per tab rather than deleting it.
- [x] 5.8 Render the two tabs in `body()` (`views/collection.rs:764-868`), whose first branch is the
      unimplemented short-circuit and now falls through for them. Order: account gate, loading,
      failed, empty, loaded — the same order and the same widgets `Треки` uses
      (`SkeletonList`, `EmptyState` + `PillButton` retry, `EmptyState` with no action for empty).
- [x] 5.9 Build the grid: chunk the entries into rows of a fixed cards-per-row and render each row as
      an `h_flex` of `ShelfCard`s at the design's gap, in the non-windowed `route_page` path
      (`design.md` decisions 7 and 11). The last row is short, never padded. Element ids are
      `format!("collection-{}", entry.context.element_key())`.
- [x] 5.10 Wire activation to `app.navigate(Route::Context(entry.context), cx)`. `Collection` already
      holds `app: Entity<AppVm>` (`views/collection.rs:71-77`) for the row menu's
      `Перейти к альбому`; use it rather than adding a second navigator.
- [x] 5.11 Wire the play control: fetch the entity's detail, hand the ordered queue to `PlayerVm`,
      keep the route. One task, held on the ViewModel, so a second play supersedes the first and the
      superseded response cannot reach the player — the shape `PlaylistVm::open` already uses for its
      identity guard (`playlist_vm.rs:77-110`). Which card is pending is ViewModel state, not view
      state.
- [x] 5.12 A failed card-play is reported and does not touch the player. Reuse the `notice` channel
      (`collection_vm.rs:370`) rather than inventing a second one, or say here why it does not fit.
- [x] 5.13 Verify `has_rows` (`views/collection.rs:337-348`) still names `CollectionTab::Tracks` and
      that its comment still describes the truth. If the comment has become wrong, fix the comment in
      this commit.
- [x] 5.14 Confirm the filter field and the play-all pill stay `Треки`-only: the design draws neither
      over the card sections.
- [x] 5.15 Headless tests in the Collection sections of `headless.rs` (`:474-1215`, `:5208-6050`),
      using a fake `LibraryBackend`: anonymous shows the invitation and issues nothing; signing in
      loads; loaded renders one card per entry; empty is not failure and offers no retry; failed
      offers a retry that can fail again without a second notice; a failure in one tab leaves the
      other's content; re-selecting a loaded tab issues nothing; signing out clears both; activating
      a card navigates to the right route; play sets the queue and leaves the route; a second play
      supersedes the first.
- [x] 5.16 Add the new strings to `views/collection.rs`'s `COPY` (`:897`) so the copy audit still
      covers every string the page can paint. Commit.

## 6. Commit 5 — `feat(search): answer albums and playlists`

Gated on task 1.6. If the service does not answer playlists, this commit ships albums only and says
so in its message.

- [x] 6.1 Replace the vendored `client.search(&SearchOptions::new(..))` call (`client.rs:266-290`)
      with a hand-built GET through `self.fetch::<SearchResponse>(url)` and this crate's own tolerant
      wire types (`design.md` decision 8b). The query stays percent-encoded by
      `crate::search::encoded_query` (`search.rs:148`), which is already the only encoder and is
      already specified.
- [x] 6.2 Keep the existing track projection behaviourally identical.
      **Four tests changed, and none of them changed what it asserts.** They read the request path out
      of the vendored `SearchOptions` through its public `Endpoint` trait; the wrapper now builds that
      path itself, so the *mechanism* moved to `search_path(..)` while every property survived
      verbatim — the same escaping, the same three-separator count, the same ASCII-only guarantee, the
      same scope and the same page. `from_section` is gone and its two tests are now driven by real
      JSON through `into_page`, which is strictly closer to what the service sends than a hand-built
      vendored struct was. **The termination rule changed shape and not behaviour:**
      `MoreState::after` now measures `page.len()` rather than `page.tracks.len()`, so a page of
      entities terminates by the same rule; for a page of tracks the two are identical.
      Two headless tests were updated because the chips they named as unwired became wired —
      `Playlists` swapped for `Podcasts` — which is the change, not a regression.
- [x] 6.3 Widen `ymapi::SearchScope` (`search.rs:17-21`) with `Albums` and `Playlists`, and add
      `entities: Vec<LibraryEntry>` to `SearchPage` (`search.rs:53-64`). A scope answers tracks or
      entities, not both.
- [x] 6.4 Flip `model::SearchScope::wired` (`packages/desktop/src/model/search_scope.rs:47-53`) for
      those two **in this same commit**, and update its test (`search_scope.rs:63-83`).
      `Исполнители` and `Подкасты` stay `None`.
- [x] 6.5 Add an entities arm to `SearchState::Results` (`model/search.rs:14-46`), or a sibling
      variant — whichever keeps `Empty`, `Failed` and `Pending` untouched and distinct. Do not make
      "no albums" and "search failed" the same value.
- [x] 6.6 Render entity results as rows of `ShelfCard`s in the route's one scrolling body, with no
      scroll container of its own (`openspec/specs/search/spec.md:475`). Element ids are
      `format!("search-{}", entry.context.element_key())`.
- [x] 6.7 Wire activation to the entity's route. Confirm back returns to Search with the query and the
      active chip intact — `SearchVm` is root-owned for exactly this reason
      (`model/route.rs`, `Route::Search`'s doc comment).
- [x] 6.8 Leave `"Часто ищут"` alone: it stays six provisional, inert cards, because it still has no
      source. Verify by review that the diff does not touch `POPULAR` or `popular_section`.
- [x] 6.9 Headless tests: a wired album search returns cards; a card opens the right route; an empty
      album search is empty and not failed; an unreadable item is skipped without failing the page;
      the two still-unwired chips issue no request. Commit.

## 7. Commit 6 — `docs(openspec): sync the specs and archive the change`

- [x] 7.1 Re-read every delta against what actually shipped, and correct the delta rather than the
      code where they disagree — a spec that describes work that was not done is worse than no spec.
- [x] 7.2 Move `ShelfCard`'s anatomy out of `home-feed` and into the new `entity-card` capability,
      per `design.md` decision 9, and confirm no consumer spec restates a pixel value the new
      capability owns.
- [x] 7.3 Record every unticked task above with the reason it is unticked.
      **Two remain unticked, both for the same reason and neither for want of a decision:**
      **1.5** (capture the real bodies as fixtures) and **4.7** (the fixture-backed decode tests that
      depend on them). `capture_the_library_bodies` is written and committed; running it rebuilds the
      test binary, which changes its signature, so macOS raises a keychain `SecurityAgent` dialog that
      only a human at the machine can approve. Two runs stalled on it and were killed. The *shapes*
      are verified — the read-only shape probe did run, against the live account, and everything the
      model was written from came from it — so what is missing is the regression guard, not the
      premise: a field the service renames would not be caught until someone saw it on screen.
      **Also unverified: nothing in this change was looked at in a running app.** `cargo build -p desktop`
      succeeds and 398 headless tests pass, several of them asserting real painted geometry and real
      clicks, but no human has seen the card grid, the hover control or the underline. Said plainly
      rather than implied by silence.
- [x] 7.4 Sync the deltas into `openspec/specs/` and archive the change.

## 8. What this change did not do

Written before the work starts so the boundary is not decided by fatigue.

- [x] 8.1 `Артисты` still says it is not ready. Confirm its wording, its provisional treatment and its
      session-independence are byte-identical to before this change.
- [x] 8.2 No pin control, no card context menu, no album or playlist like. Confirm by grep that
      nothing draws one.
- [x] 8.3 No animation and no blur. Confirm the play control has no transition and no
      `BoxShadow`-based fake blur, and that `design.md` decisions 4 and 5 are still what the code
      does.
- [x] 8.4 The playlist screen's own hero, list, filter, play-all and failure states are untouched.
      Confirm `views/playlist.rs` and `viewmodel/playlist_vm.rs` are absent from the whole change's
      diff, or list every line that is not.
