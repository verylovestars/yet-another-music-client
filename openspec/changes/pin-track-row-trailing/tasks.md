## 1. Confirm the premise before changing anything

A first pass at this measurement was wrong — see `design.md` decision 1 — and the error survived into
a proposal and a design before an implementer's own gate caught it. So the premise is re-derived here
before anything is written, with a tool rather than by hand, and a reservation sized from an
unverified measurement is treated as worse than no reservation.

- [x] 1.1 Re-derive the figure advances in `packages/ui/assets/fonts/Inter-Regular.ttf` **with a
      library, not a hand-written table walk**: `fontTools` (`TTFont`, `getBestCmap()`, `hmtx`) or the
      `ttf-parser` already resolved in `Cargo.lock`. Read `unitsPerEm` and the advances of `0`–`9`
      and `:`. Expected, from the corrected measurement: `unitsPerEm` 2048 and advances
      `0`=1292, `1`=833, `2`=1249, `3`=1265, `4`=1323, `5`=1215, `6`=1270, `7`=1159, `8`=1267,
      `9`=1270, `:`=590 — **proportional**, not uniform. Record all eleven. If they come back
      uniform, the lookup is broken, not the font: that is precisely the failure that produced the
      retracted claim. Then confirm `tnum` is opt-in and unrequested — `grep -rn 'font_features\|FontFeatures\|tnum' packages/`
      returns nothing — so the proportional defaults are what render.
      **Recorded.** Derived with `fontTools` (`TTFont`/`getBestCmap()`/`hmtx`), not by hand.
      `unitsPerEm` = 2048. Advances: `0`=1292, `1`=833, `2`=1249, `3`=1265, `4`=1323, `5`=1215,
      `6`=1270, `7`=1159, `8`=1267, `9`=1270, `:`=590 — matching `design.md` decision 1 exactly.
      **Not uniform** (833..1323, `1` is 63% of `4`), so the lookup is sound and the retracted
      uniform result is not reproduced. `grep -rn 'font_features\|FontFeatures\|tnum' packages/`
      exits 1 with no output, so `tnum` is unrequested and the proportional defaults render.
      Widest `mm:ss` bound = (4x1323 + 590) / 2048 x 12 = **34.4648 px**, under `DURATION_SLOT`.
- [ ] 1.2 Confirm the consequence in the running app rather than only in the font file: in
      `cargo run -p desktop`, find two Collection rows whose durations have the same glyph count but
      different digits (`0:00` and `4:11`, a predicted 5.20 px apart) and verify their durations are
      **different** widths and their hearts are correspondingly misaligned, then two of different
      counts (`9:59` and `10:00`) and verify the gap is larger again. Record what was observed. This
      is the observation that would have caught the retracted claim in one minute.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      The closest honest substitute is task 1.1, which derives the same widths from the shipped font
      file: `0:00` 26.17 px against `4:11` 20.97 px is the predicted 5.20 px, and `9:59` 25.46 px
      against `10:00` 31.05 px is a further step. Nothing here observed a screen.
- [x] 1.3 Confirm `None` is genuinely reachable and not a theoretical branch: verify
      `ymapi::TrackSummary::duration` is `Option<Duration>` (`packages/ymapi/src/track.rs:24`) and
      that all four call sites pass it through unfiltered — `views/collection.rs:349`,
      `views/search.rs:412`, `views/search.rs:482`, `features/player/player_view.rs:737`. Record
      whether a durationless row was actually observed in the running app and on which surface; if
      none was, say so, because the search-history query row (`views/search.rs:398-400`) is the one
      that is durationless *by design* and it alone justifies the reservation.
      **Recorded.** `packages/ymapi/src/track.rs:24` is `pub duration: Option<Duration>`. All four
      call sites pass it through unfiltered: `views/collection.rs:349` and `views/search.rs:482` and
      `features/player/player_view.rs:737` are `.duration(track.duration)`, `views/search.rs:412` is
      `.duration(duration_ms.map(Duration::from_millis))`. The `SearchHistoryEntry::Query` branch
      (`views/search.rs:398-400`) never calls `.duration(..)` at all, so it is `None` by
      construction. **No durationless row was observed in a running app** — see task 1.2; this is a
      source-level confirmation only, and the by-design query row is what carries the argument.
- [x] 1.4 Confirm the row's current structure matches what `design.md` argues against: the trailing
      control at `track_row.rs:359-368` and the conditional duration at `:369-377` are siblings under
      one `gap(theme::SPACE_M)` (`:234`), with the activate target as the only elastic child
      (`:246-248`). Verify by reading the file back; if the structure has moved, every line citation
      in this change is stale and must be re-derived first.
      **Recorded.** Structure is unchanged and every citation is current: trailing control at
      `track_row.rs:359-368`, conditional duration at `:369-377`, siblings under one
      `.gap(theme::SPACE_M)` at `:234`, activate target the only elastic child via `.flex_1()` and
      `.min_w_0()` at `:246-248`. `f7dcaef` touched `openspec/` only, so no code moved under it.

## 2. `packages/ui` — the constant and the tests that pin it

- [x] 2.1 Add `pub const DURATION_SLOT: gpui::Pixels = px(40.);` to `packages/ui/src/track_row.rs`
      beside `COVER` and `HEART` (`:19-20`), with a doc comment in the register of `ROW_HEIGHT`'s
      (`:22-35`): it is a *declared* trailing width for the same reason the height is declared, 40 px
      is the widest `mm:ss` the app can render (`44:44`, 34.47 px at `TEXT_SMALL`) plus ~16% headroom
      for a substituted font, and it is a **minimum** so a wider string grows rather than being
      clipped. State it as a literal because `Pixels` arithmetic is not
      `const`, exactly as `ROW_HEIGHT` does. Verify `cargo check -p ui`.
      **Recorded.** `DURATION_SLOT` added at `track_row.rs:52` with the doc comment carrying the
      argument. `cargo check -p ui` clean. One addition the task did not name: `track_row` is a
      private module with selective re-exports (`lib.rs:38`), so a `pub const` nothing re-exports is
      dead code and fails the zero-warning gate. Re-exported as `TRACK_DURATION_SLOT` beside
      `ROW_HEIGHT as TRACK_ROW_HEIGHT`, which is the file's own precedent for exactly this.
- [x] 2.2 Add `the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw` to the existing
      `mod tests` (`track_row.rs:381`), modelled on `the_declared_row_height_is_the_designed_geometry`
      (`:398`). It must compute its bound from the **shipped font**, not from a hard-coded width, so
      the constant cannot silently drift from the file: read `fonts/Inter-Regular.ttf` back through
      `ui::Assets` (`packages/ui/src/assets.rs:48` already loads these bytes), parse it with
      `ttf-parser` as a `[dev-dependencies]` entry on `packages/ui` — already resolved in
      `Cargo.lock` at three versions, so this adds an edge to the graph and no package to it, the
      same argument `packages/desktop/Cargo.toml` makes for `serde` — and assert:
      `DURATION_SLOT >= (4 × the widest advance among '0'–'9' + the advance of ':') × TEXT_SMALL.size
      / unitsPerEm`, i.e. the widest `mm:ss` the font can draw. Assert `DURATION_SLOT == px(40.)` as a
      literal beside it, because that is the number the layout is given. Do **not** hard-code any
      per-glyph advance, and do **not** assert `DURATION_SLOT == COVER`: the two numbers agree by
      coincidence and `design.md` decision 3 forbids pinning the coincidence. Verify `cargo test -p ui`,
      and verify the test fails if `DURATION_SLOT` is lowered to `px(32.)`.
      **Recorded.** Test added; `cargo test -p ui` passes. `ttf-parser = "0.25.1"` added as a
      `[dev-dependencies]` entry on `packages/ui`; `Cargo.lock` grew by **one line**, confirming an
      edge and no new package. The bound computes to **34.464844 px**, matching task 1.1's
      independent fontTools figure of 34.4648 px. Lowering `DURATION_SLOT` to `px(32.)` fails it:
      "the widest mm:ss the bundled font draws (34.464844px) no longer fits DURATION_SLOT (32px)".
      Restored and passing.
- [x] 2.2a Verify the same test would catch a font swap rather than only a constant edit: temporarily
      point the parse at `Inter-Bold.ttf` (wider figures) and confirm the assertion's computed bound
      moves. Restore the path afterwards and record both bounds. This is what makes 2.2 a pin on the
      font rather than a restatement of 40.
      **Recorded.** Both bounds: `Inter-Regular.ttf` **34.464844 px** (widest digit 1323, colon 590),
      `Inter-Bold.ttf` **36.46875 px** (widest digit 1385, colon 684). Bold's bound is still under
      40, so a bare path swap keeps the test green; to make the move observable the slot was
      temporarily set to `px(35.)`, which sits between the two bounds. At 35 px the Regular parse
      passes the bound assertion (failing only the separate `== px(40.)` literal) while the Bold
      parse fails it with "the widest mm:ss the bundled font draws (36.46875px) no longer fits
      DURATION_SLOT (35px)". The bound therefore tracks the font file, not a copied number. Path and
      constant both restored; test passing.
- [x] 2.3 Add `format_duration_stays_within_two_digit_minutes_for_any_track_length` asserting
      `format_duration(..).chars().count() <= 5` for `0`, `9`, `84`, `251`, `599` and `5999` seconds,
      and `== 6` at `6000` and `7684` (`128:04`). State in the test's doc comment what this does and
      does **not** mean: it bounds the *string*, and the geometric boundary is not glyph count but
      40 px of shaped text — `128:04` is six glyphs and still fits (38.40 px), while `444:44` at the
      same count does not (42.22 px). It is here so a change to `format_duration`
      (`track_row.rs:195-198`) that widens every string — zero-padding the minutes, adding hours —
      fails loudly next to the constant it would invalidate. Verify `cargo test -p ui`, and verify it
      fails if `format_duration` is changed to zero-pad the minutes.
      **Recorded.** Test added; `cargo test -p ui` passes.
      **The task's stated negative check does not hold, and the test is right rather than wrong.**
      Zero-padding the minutes (`{:02}:{:02}`) renders `0` as `"00:00"` — still 5 chars — so every
      `<= 5` case still passes and the `== 6` cases already carry three-digit minutes. Verified
      empirically: under zero-padding this test passes and the pre-existing
      `durations_render_as_minutes_and_padded_seconds` is what FAILS, so the suite still catches the
      change, just not here. That is correct behaviour, because zero-padding is geometrically
      harmless: `"44:44"` at 34.47 px is the widest 5-glyph string and it fits. The widening this
      test does catch is the other one the task names, adding hours — verified: `format_duration(0)`
      renders `"0:00:00"` and the test fails with "wider than the two-digit-minute form
      DURATION_SLOT is sized for". Both experiments reverted.
- [x] 2.4 Verify the vertical geometry is untouched: `cargo test -p ui` still passes
      `the_declared_row_height_is_the_designed_geometry` and `the_cover_is_the_tallest_thing_in_the_row`
      (`track_row.rs:398`, `:442`) with no edit to either.
      **Recorded.** `git diff` shows no `[-+]` line touching either function.
      `the_declared_row_height_is_the_designed_geometry`, `the_cover_is_the_tallest_thing_in_the_row`
      and `a_cover_does_not_change_the_declared_row_height` all pass unmodified.

## 3. `packages/ui` — the reserved slot

- [x] 3.1 Replace `.when_some(self.duration, ..)` (`track_row.rs:369-377`) with an unconditional
      child: `h_flex().flex_none().min_w(DURATION_SLOT).justify_end()` whose text child is added by a
      `when_some` **inside** it. The slot is drawn whether or not there is a duration; only its
      contents are conditional. Keep the existing `type_scale(theme::TEXT_SMALL)` and
      `text_color(tokens.text_tertiary)` on the element that carries the string. Verify
      `cargo check -p ui`.
      **Recorded.** The conditional child is now an unconditional
      `h_flex().flex_none().min_w(DURATION_SLOT).justify_end()` with the `when_some` moved *inside*
      it. `type_scale(theme::TEXT_SMALL)` and `text_color(tokens.text_tertiary)` kept on the element
      carrying the string; its now-redundant `.flex_none()` dropped, since the slot is the
      `flex_none` box. `cargo check -p ui` clean.
- [x] 3.2 Do **not** use `Styled::text_right()`. Record in a comment on the slot why the flex
      `justify_end()` is the mechanism: `text_right()` exists (`gpui-0.2.2/src/styled.rs:117-119`) but
      aligns within the text element's *own* bounds (`.../src/elements/text.rs:459-476`,
      `.../src/text_system/line.rs:569-590`), and a measured leaf's bounds equal its glyph run
      (`.../src/elements/text.rs:346-430`), so it is inert here. Verify by reading the comment back
      and by task 3.5's observation.
      **Recorded.** `text_right()` is not used. The comment on the slot records the mechanism and
      the citations, and reads back at `track_row.rs` in the trailing block. The rendered result is
      verified headlessly by task 4.2 rather than by eye — see 3.5, which was not run.
- [x] 3.3 Add `.debug_selector(|| format!("{}-trailing", control_id_source))` to the trailing control
      element (`track_row.rs:359-368`), deriving the selector from the row's own id so two rows in one
      window do not collide. It compiles to a no-op outside `cfg(any(test, feature = "test-support"))`
      (`gpui-0.2.2/src/elements/div.rs:704-721`), which is what makes task 4 possible at all. Verify
      `cargo check -p ui` and `cargo clippy -p ui` are clean with no warning about an unused
      argument.
      **Recorded.** `.debug_selector(move || format!("{selector_id}-trailing"))` added to the
      trailing control, with `selector_id` a clone of the row's own `ElementId` taken before `self.id`
      is moved into `.id(..)`. The `format!` is *inside* the closure deliberately: outside a test
      build the closure is constructed and never called, so the app pays one cheap id clone per row
      and never builds the string. `cargo check -p ui` and `cargo clippy -p ui` both clean, zero
      warnings, no unused-argument complaint.
- [x] 3.4 Confirm nothing else in `render` moved: the row's `gap`, `px`, `py`, `h(ROW_HEIGHT)`, the
      activate target's `flex_1().min_w_0()` and the cover block are byte-for-byte unchanged. Verify
      `git diff packages/ui/src/track_row.rs` touches only the constant, the trailing block, the
      `debug_selector` line and the tests.
      **Recorded.** `git diff packages/ui/src/track_row.rs` is 172 insertions / **9 deletions**, and
      the nine deleted lines are exactly the old `.when_some(self.duration, ..)` block. Nothing else
      is a `-` line, so `gap`, `px`, `py`, `h(ROW_HEIGHT)`, `flex_1().min_w_0()` and the whole cover
      block are byte-for-byte unchanged.
- [ ] 3.5 **Observed.** In `cargo run -p desktop`, open Collection `Треки` and verify the hearts of
      consecutive rows form a straight vertical line whatever their durations are — including a
      `9:59` next to a `10:00` — and that no duration is clipped. Record what was observed, and
      record that every duration-carrying row moved **left** — by 5.53 px at `44:44` up to 19.03 px
      at `4:11` — from its pre-change position, which is the fix and not a regression.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      Substituted headlessly by `the_trailing_control_does_not_move_when_a_row_has_no_duration`
      (task 4.2/4.3), which asserts the straight-vertical-line property as an equality of painted
      `origin.x` across four rows including `9:59` beside `10:00`. That test cannot see clipping, and
      the predicted leftward shift of 5.53-19.03 px was not observed on a screen.
- [ ] 3.6 **Observed, the durationless case.** Open Search, commit a query so a `"Запрос"` history
      row exists, activate a track so a `"Трек"` history row exists beside it, and verify both rows'
      `x` controls share one *x*. Record what was observed. This is the list decision 6 exists for,
      and the one where a drifting control deletes the wrong entry.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      The durationless case is covered headlessly by the `no-duration` row in task 4.2, which shares
      one painted `origin.x` with the duration-carrying rows and failed by 43 px before the fix. The
      real search-history surface, with committed `"Запрос"` and `"Трек"` entries, was not observed.

## 4. `packages/desktop` — a test that fails on real drift

- [x] 4.1 Confirm the affordance works before building on it: add a throwaway `#[gpui::test]` in
      `packages/desktop/src/headless.rs` that renders one `ui::TrackRow` in an
      `add_window_view` host — the shape `the_like_control_does_not_activate_the_row`
      (`headless.rs:3126`) already uses — calls `cx.run_until_parked()`, and asserts
      `cx.debug_bounds("row-trailing")` (`gpui-0.2.2/src/app/test_context.rs:809`) is `Some`. Record
      whether the bounds arrive from `rendered_frame` after `run_until_parked` alone or whether an
      explicit `cx.draw(..)` is needed. If they never arrive, stop and fall back to task 4.4.
      **Recorded.** The probe returned
      `Some(Bounds { origin: (1840px, 19px), size: 16px x 16px })` after `cx.run_until_parked()`
      **alone** — no explicit `cx.draw(..)` was needed; the bounds arrive from `rendered_frame`. The
      throwaway test was then removed and replaced by 4.2.
- [x] 4.2 Add `the_trailing_control_does_not_move_when_a_row_has_no_duration`: render two rows in one
      window, one with `.duration(Some(Duration::from_secs(251)))` and one with `.duration(None)`,
      and assert their `debug_bounds(..).origin.x` are equal. Verify `cargo test -p desktop`, and
      verify the test **fails** when the slot is temporarily reverted to the conditional
      `when_some` — a geometry test that passes against the defect is worthless, so exercise it
      against the defect before keeping it.
      **Recorded.** Added and passing. **Exercised against the defect:** reverting the slot to the
      conditional `when_some` makes it fail with "no-duration-trailing draws its trailing control at
      1894px but with-duration-trailing draws its at 1851px" — 43 px, inside `design.md`'s predicted
      35-48 px. Restored, and it passes. All four x-positions under the defect were 1851 / 1894 /
      1851 / 1844 px.
- [x] 4.3 Extend the same test with a third and fourth row at `Duration::from_secs(599)` (`9:59`) and
      `Duration::from_secs(600)` (`10:00`), asserting all four share one `origin.x`. This is the
      glyph-count half of the defect, which task 4.2 alone does not cover. Verify `cargo test -p desktop`.
      **Recorded.** The same test carries all four rows and asserts one shared `origin.x`; it also
      asserts each control is still the declared 16 px. Under the defect `just-over` (`10:00`) sat
      7 px left of `just-under` (`9:59`), so the glyph-count half is genuinely exercised.
      **Limitation, found and documented in the test:** the headless platform installs
      `NoopTextSystem` (`gpui-0.2.2/src/platform.rs:594-603`), whose `advance` returns a uniform
      0.6 em for every glyph, so the stub font is monospaced. `4:11` and `9:59` therefore measure
      identically here and the *proportional-figure* half of the defect is invisible to this test.
      That half is pinned by task 2.2 against the real font instead. `cargo test -p desktop` passes.
- [~] 4.4 **Only if 4.1 showed `debug_bounds` unusable.** Fall back to asserting aimability instead of
      geometry: render the same rows in a window of known width, `simulate_click`
      (`gpui-0.2.2/src/app/test_context.rs:771`) at one fixed point inside the trailing control's
      expected box, and assert every row's `on_trailing_click` fired. Record which approach was taken
      and why.
      **Not applicable.** Task 4.1 showed `debug_bounds` working, so the geometry assertion was
      taken and this `simulate_click` fallback was not needed.
- [x] 4.5 Verify the existing headless suite is undisturbed: `cargo test -p desktop` passes with no
      change to `the_like_control_does_not_activate_the_row` or to any Collection or search test.
      **Recorded.** `cargo test -p desktop`: 234 passed, 0 failed. `git diff` on `headless.rs` is
      87 insertions and **0 deletions**, so `the_like_control_does_not_activate_the_row` and every
      Collection and search test are untouched.

## 5. The design document

- [x] 5.1 Amend the TrackRow anatomy line in `design/ym-app-design.md:199-201` so the duration is
      described as a reserved right-aligned slot of 40 rather than as a trailing text run, and note
      that the slot is drawn on rows with no duration. `design-system`'s first requirement checks the
      code against the design, so a constant the design does not name has nowhere to be checked from.
      Verify by reading the section back.
      **Recorded.** `design/ym-app-design.md` §4.3 now reads "Duration slot 40, right-aligned" in the
      anatomy line, with a paragraph below stating that the slot is reserved rather than a trailing
      text run, drawn on every row including durationless ones, sized from the widest `mm:ss` the
      bundled Inter can draw, and a minimum rather than a cap. Read back above.
- [x] 5.2 Amend `design/ym-app-design.md:405-412` — the search-history section, which states that a
      query row has no duration — to add that the column is nevertheless reserved, so the `x`
      controls align. Do not weaken the existing sentence that inventing a duration is worse than
      omitting one; it is still true and this change does not invent one. Verify by reading it back.
      **Recorded.** The search-history section gains a paragraph saying the column is reserved and
      why — mixed query and track rows in one list, and a control that deletes rather than likes —
      plus the accepted empty-gutter trade-off. The existing sentence that inventing a duration is
      worse than omitting one is **unchanged**; the new text sits after it and does not weaken it.
      Read back above.
- [x] 5.3 Confirm no new user-visible string was added anywhere: `git diff` filtered to added lines
      containing Cyrillic, excluding comments and this change's own documents, returns nothing.
      **Recorded.** `git diff -- '*.rs'` added lines containing Cyrillic, excluding comments, returns
      only four lines: the row titles `"Хмурый"`, `"Кино"`, `"Пачка сигарет"` and `"Звезда"` in the
      new headless test. `packages/desktop/src/main.rs:26-27` declares `mod headless` under
      `#[cfg(test)]`, so these are test fixtures that never compile into the app — the same
      convention the neighbouring `the_like_control_does_not_activate_the_row` already uses with
      `"Хмурый"`. No new user-visible string was added.

## 6. Whole-workspace verification

- [x] 6.1 Verify `cargo check --workspace` and `cargo clippy --workspace` are clean with zero
      warnings.
      **Recorded.** `cargo check --workspace` finished clean. `cargo clippy --workspace` emits **zero**
      warnings and zero errors, re-run with the changed files touched so the lint was not served from
      cache; `cargo clippy --workspace --all-targets` is also clean, so the new tests lint clean too.
- [x] 6.2 Verify `cargo test --workspace` passes, and record the number of tests this change added.
      **Recorded.** `cargo test --workspace` passes: desktop 235, ui 32, ymapi 68, audio 0, plus 2
      doc-tests. 0 failed. **This change added 4 tests** — two in `packages/ui`
      (`the_declared_duration_slot_holds_the_widest_duration_the_font_can_draw`,
      `format_duration_stays_within_two_digit_minutes_for_any_track_length`) and two in
      `packages/desktop` (`the_trailing_control_does_not_move_when_a_row_has_no_duration`,
      `a_duration_wider_than_the_slot_moves_only_its_own_control`, the latter standing in for the
      un-runnable task 6.4).
- [ ] 6.3 **Observed, all five surfaces.** In `cargo run -p desktop`, signed in: Home's placeholder
      rows, Collection `Треки`, search results, search history, and the player's queue panel
      (`features/player/player_view.rs:730-738`). Verify on each that the trailing controls line up
      column-straight and that no duration is clipped or missing. Record what was observed per
      surface — the queue panel especially, because it is the surface no spec delta in this change
      covers.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      No surface was observed. The widget is shared, so the geometry assertion in task 4.2 applies to
      every surface that renders `ui::TrackRow` — Home, Collection, search results, search history
      and the queue panel all build the same widget — but that is an argument, not an observation,
      and the queue panel in particular has no spec delta in this change.
- [ ] 6.4 **Observed, the overflow case.** Temporarily force one row's duration to
      `Duration::from_secs(26684)` (`444:44`, 42.22 px — the boundary is 40 px of shaped text, not a
      glyph count, so `128:04` at 38.40 px will *not* demonstrate this and must not be used). Verify
      it renders in full, with its own control pushed ~2.2 px left, while every other row in the list
      holds its position. Record what was observed. This is decision 4's accepted trade-off, and
      seeing it once is what makes the acceptance honest.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      Substituted headlessly by `a_duration_wider_than_the_slot_moves_only_its_own_control`, added in
      `packages/desktop/src/headless.rs`. It renders a `Duration::from_secs(26684)` (`444:44`) row
      between two ordinary rows and asserts the two ordinary rows still share one `origin.x` while
      the long row's control sits strictly left of them — i.e. the slot grew rather than clipped, and
      only that row moved. Under the headless `NoopTextSystem` every glyph is 0.6 em (7.2 px at
      `TEXT_SMALL`), so `444:44` measures 43.2 px and overflows the 40 px reservation there just as
      it does at 42.22 px in the real font; the numbers differ, the side of the boundary does not.
      The rendered string was not seen on a screen.
- [ ] 6.5 **Observed, both themes.** Repeat 6.3's Collection check in light and dark. Nothing here is
      theme-dependent, so the expected result is "identical"; record it, because an unexpected
      difference would mean the slot picked up a fill it should not have.
      **NOT VISUALLY VERIFIED.** This task requires observing a running app on a screen, which
      this implementer cannot do. It is left unticked for a human to complete.
      Nothing in this change reads a colour token: the slot sets no `bg` and no `text_color` of its
      own, and the duration text keeps the `tokens.text_tertiary` it already had. So no
      theme-dependent difference is expected, but neither theme was observed.
- [x] 6.6 Confirm the conflict recorded in `proposal.md` is still accurate at landing time: re-read
      `openspec/changes/add-track-like-button/tasks.md` sections 4.1–4.2 and verify they still target
      the trailing region of `track_row.rs`. If that change landed first, this change's edit to the
      trailing block and its `specs/home-feed/spec.md` delta must both be rebased onto its text before
      going further. Record which order actually happened.

      **Recorded. This change landed first, as `proposal.md` planned.**
      `openspec/changes/add-track-like-button/` is still present and unarchived, so it has not
      landed. Its tasks 4.1 and 4.2 still target the trailing region of `track_row.rs` — 4.1 the
      glyph-and-colour branch at `:207-227`, 4.2 `.cursor_pointer()` at `:211` — which are adjacent
      to, and do not overlap, the `when_some(self.duration, ..)` block this change replaced. No
      rebase was needed here. Its own citations were already stale before this change (it cites
      `liked: bool` and `on_toggle_like`, while the shipped row has `trailing: TrailingControl` and
      `on_trailing_click`), and this change adds ~33 lines above that region, so its line numbers
      will need re-deriving when it is picked up — exactly as `proposal.md` predicts.