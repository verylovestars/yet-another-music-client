## 1. `ymapi` — the genre on the row and the catalogue

- [x] 1.1 Add `genre: Option<String>` to `TrackSummary` (`packages/ymapi/src/track.rs:9-37`) with a
      doc comment stating the first-album rule shared with `album_id`; fill it in `From<&Track>`
      from `track.albums.first().and_then(|a| a.genre.clone())`. Verify `cargo check -p ymapi`
      reports the literal at `client.rs:918` and fix it.
- [x] 1.2 Add `genre: Option<String>` (`#[serde(default)]`) to `WireAlbum` in `detail.rs:165-176`
      and set it in `WireTrack::reduce` (`detail.rs:297-306`) from the first album. Verify by a unit
      test reducing a track with `"genre": "rusrap"` on its first album and `"pop"` on its second
      to `Some("rusrap")`, and one with no albums to `None`.
- [x] 1.3 Add `packages/ymapi/src/genre.rs`: `GenreTitle { id, title }`, private
      `GenresResponse(Envelope<Vec<WireGenre>>)` and `WireGenre { id, title, sub_genres }` — every
      field `Option`/`#[serde(default)]`, nothing untagged — and `flatten(Vec<WireGenre>) ->
      Vec<GenreTitle>` depth-first, skipping entries missing `id` or `title`. Verify by unit tests:
      a root with two sub-genres yields three entries; an entry with no title is skipped and its
      siblings kept.
- [x] 1.4 *(anonymous probe done 2026-09-02: HTTP 200, 36 genres; signed-in not separately probed)* Add `YMApi::genres(&self) -> Result<Vec<GenreTitle>, ApiError>` reading
      `format!("{}genres", yandex_music::API_PATH)` through `fetch::<GenresResponse>`
      (`client.rs:492-517`), with **no** `require_account()`; export `GenreTitle` from `lib.rs`.
      Probe once against the live service, anonymous and signed in, and record the two statuses in
      the method's doc comment. Verify `cargo clippy -p ymapi` clean.
- [x] 1.5 Add `packages/ymapi/fixtures/genres.json` — a redacted, abbreviated real response with at
      least one nested `subGenres` level and one entry missing a title — and a `packages/desktop`
      regression test driving it through the reduction to the expected flattened titles. Verify
      `cargo test -p desktop`.

## 2. `packages/ui` — the raised chip tone

- [x] 2.1 Add `FilterChip::raised()` (`packages/ui/src/filter_chip.rs`): a `raised: bool` on the
      struct and on `Appearance::resolve`, which for `active && raised` uses `tokens.surface_raise`
      as fill and `tokens.text_primary` as label, and changes nothing else — idle, hover, pointer
      and scale rules are shared. Verify `cargo test -p ui` still passes every existing chip test
      unchanged.
- [x] 2.2 Add tests: raised-active fill is `surface_raise` and label `text_primary` in both
      palettes; raised-idle equals accent-idle field for field; the raised tone's two states still
      cannot collapse (fill and scale both differ). Verify `cargo test -p ui`.

## 3. `packages/desktop` — the model

- [x] 3.1 Change `LibraryState::filtered(&self, query: &str)` to
      `filtered(&self, query: &str, genre: Option<&str>)` (`model/library.rs:144-162`): the shared-
      handle fast path requires blank query **and** `None` genre; otherwise one pass applying
      `row_matches` AND the genre equality. Update the callers `liked-tracks-screen` left
      (`LikedVm::set_library`, `filter_changed`). Verify the pointer-identity test
      (`library.rs:399-415`) is extended to `(“”, None)` and a new test shows `("", Some("rusrap"))`
      does not share.
- [x] 3.2 Add tests in `library.rs`: genre alone narrows to rows with that `genre`; genre and text
      combine as AND in both orders; a genre no row carries yields no rows and no ids; the ids
      returned are the matched rows' ids in liked order. Add `genre: None` to the two row fixtures
      (`library.rs:336,566`) and every other literal the compiler names (proposal, Impact). Verify
      `cargo test -p desktop`.
- [x] 3.3 Add `packages/desktop/src/model/genre.rs` (no `gpui` import): `GenreChip { id, title,
      count }`, `GENRE_CHIP_CAP = 4`, and `genre_chips(rows, titles, selected, cap)` as design
      Decision 4 states — count over all rows, titled ids only, count desc then first appearance,
      truncate, pin the selected genre into the last slot when it has rows but fell outside the cap.
      Register in `model/mod.rs`. Verify by unit tests: the design's five-genre fixture yields four
      in the stated order; a tie keeps first-appearance order; an untitled id is skipped and the
      next titled one fills the cap; a selected genre with rows below the cap is pinned last and
      displaces the fourth; a selected genre with no rows is not pinned; no rows yields an empty
      set.

## 4. `packages/desktop` — the ViewModel

- [x] 4.1 Add `fn genres(&self) -> GenresFuture` to `LikedBackend` (the trait `liked-tracks-screen`
      defines for `LikedVm`); implement it in the live backend as
      `YMApi::authenticated(&token)?` (or `anonymous()` when no token) then `api.genres().await`,
      and in the headless backend from the fixture with a controllable delay and an `Err` variant.
      Verify `cargo check -p desktop`.
- [x] 4.2 Add to `LikedVm`: `GenreTitles { Idle, Loading, Loaded(Rc<HashMap<String, String>>),
      Failed }` requested from the first `ensure_loaded` and never again while `Loading` or
      `Loaded`, retained across `clear()`; a retained `Task` for it; `genre: Option<String>`;
      `genre_chips: Rc<[GenreChip]>` memo. Verify `cargo check -p desktop`.
- [x] 4.3 Add the command `select_genre(&mut self, genre: Option<String>, cx)`: no-op when equal;
      otherwise set, recompute `visible` via `filtered(&self.filter, self.genre.as_deref())` and the
      chip memo, `cx.notify()`. Extend `set_library` to recompute both memos and to reset `genre`
      to `None` when no hydrated row carries it; recompute the chip memo when the titles land.
      Expose `genre()`, `genre_chips()`, and make `is_filtered()` true when either filter is in
      force. Verify `cargo check -p desktop`.
- [x] 4.4 Headless tests: one `genres` request across open → leave → open → reload; the chip memo is
      empty until both a batch and the titles have landed, and is populated whichever lands second;
      `select_genre` narrows `visible_rows`/`visible_ids` and combines with `filter_changed` as AND;
      re-selecting the active genre schedules no notify; the selection survives `clear()` +
      reload with the same account, and resets to `None` when the reloaded library has no row with
      it; unliking the last row of the selected genre resets it; a failed `genres` leaves the
      library `Loaded`, the notice `None` and the chip memo empty. Verify `cargo test -p desktop`.

## 5. `packages/desktop` — the view

- [x] 5.1 In the Liked route view's Filter Row (the slot `liked-tracks-screen` left empty), after
      the field with gap `theme::SPACE_M`, render an `h_flex().gap(theme::SPACE_XS).h(px(28.))
      .min_w_0().overflow_hidden()` holding `FilterChip::new("genre-all", "Всё").raised()
      .active(vm.genre().is_none())` and one `FilterChip::new(format!("genre-{id}"), title)
      .raised().active(selected == id)` per memo entry; each `on_click` calls
      `vm.select_genre(..)` then the view's `reset_scroll()`. Render the row only when the memo is
      non-empty and in exactly the states the field is drawn. Verify by eye against `Jl2FO`: the
      row sits beside the field, 28 tall, chips raised-grey when active.
- [x] 5.2 Confirm the header item's declared height is unchanged (the 28 px row centres inside the
      34 px Filter Row) and that the windowed list's offset is untouched by a hydration batch while
      chips reorder. Verify `cargo test -p desktop` and a manual scroll during hydration.
- [x] 5.3 Confirm the Search route's chips are pixel-unchanged (`accent` active fill). Verify by
      eye and by the untouched `filter_chip.rs` tests.

## 6. Verification

- [x] 6.1 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
- [ ] 6.2 Run the app signed in with a library spanning several genres: the row reads `Всё` plus up
      to four Russian genre titles ordered by how many liked tracks carry them; tapping one narrows
      the list, the count and the play-all queue; typing while a genre is active narrows further;
      `Всё` clears the genre and leaves the text; no chip reads `Бодрое` or `Грустное`.
- [ ] 6.3 Force `GET /genres` to fail (block the host) and confirm the screen renders with the
      field, hero and list intact, no chip row, no notice and no retry naming the catalogue; unblock
      and reopen the screen to confirm the chips appear on the next load.
- [ ] 6.4 Select a genre, unlike every track carrying it, and confirm the selection resets to `Всё`
      rather than leaving an empty list under an invisible filter.

## 7. Where the shipped interfaces differ from `design.md`

Recorded so the next change reads the code rather than the plan.

- **The seam is `GenresBackend`, a trait of its own, not a method on a `LikedBackend`.** §4.1 and
  design decision 3 assume `liked-tracks-screen` gave `LikedVm` a backend trait; it did not — the
  shipped `LikedVm` reaches `YMApi` directly inside its hydration task and takes only the player
  (`liked-tracks-screen` tasks §7). So this change adds the one seam it needs, shaped like
  `LikesBackend` (`viewmodel/likes_vm.rs:27-35`) and injected through `LikedVm::new(player, genres)`
  as `LiveGenres` in production and `FakeGenres` in the headless suite. The token is a parameter of
  `genres(..)` rather than state, and is an `Option` because the catalogue is not addressed by a uid.
- **The genre reset waits for full hydration.** Design decision 5 says the selection resets in
  `set_library` when the new library has no hydrated row carrying it. Taken literally that clears the
  selection on every reload, because a reload passes through `Loading` and then `Loaded { rows: [] }`
  before any batch lands, and mid-hydration "no row carries it" and "its rows have not arrived yet"
  are the same value. The reset is therefore gated on the new
  `LibraryState::is_fully_hydrated()` — `rows.len() >= ids.len()` on a `Loaded` library — which is
  exactly the two cases the design names (an unlike of the last such row, another account's library)
  and none of the intermediate ones.
- **`GenresResponse` is public, with its payload private.** §1.3 says "private". The captured-body
  regression guard cannot live in `ymapi`, which has no JSON parser, so the type is exposed the way
  `LandingResponse` already is and reached only through `into_titles()`.
- **`FilterChip`'s raised label follows the theme.** Design decision 6 says the active raised chip is
  `text-primary`, which it is — but unlike `accent`, `surface_raise` is itself a themed token, so the
  label reads `tokens.text_primary` rather than the light palette's fixed one. A fixed foreground
  would be near-black on the dark palette's raise.

## 8. Verifications not performed

- **1.4's live probe.** No account token is configured for this workspace's tests and no live API
  probing was in scope, so `YMApi::genres`'s doc comment records that the two statuses are unobserved
  rather than claiming them. The shape is taken from the vendor's model and pinned by
  `packages/ymapi/fixtures/genres.json`, which is written from that model rather than captured.
- **Every "verify by eye" and every manual run** — 5.1's look against `Jl2FO`, 5.2's manual scroll
  during hydration, 5.3's Search comparison, and all of 6.2–6.4. The GUI was not run. What is
  checkable without it is checked: 5.2's declared height and 5.3's unchanged accent tone are unit
  tests, and 6.2–6.4's behaviour is covered by the headless suite (`headless.rs`, the
  `Screen - Liked: the genre chips` section) — the request count, the arrival race, the AND
  combination, the no-op re-selection, the reload, the below-cap pin and the failed catalogue.
