## 1. Confirm the premise before changing anything

The proposal corrects half the original diagnosis, so the corrected half is checked first; a
reservation sized from a wrong measurement is worse than no reservation.

- [ ] 1.1 Confirm the figures in `packages/ui/assets/fonts/Inter-Regular.ttf` are tabular: read
      `unitsPerEm` from `head` and the advance of `0`–`9` and `:` from `hmtx`, and verify all eleven
      advances are equal (expected 1344/2048 = 0.65625 em = 7.875 px at `TEXT_SMALL`'s 12 px,
      `packages/ui/src/theme.rs:85`). Record the eleven numbers in this task. If they are **not**
      equal, `design.md` decision 1 and decision 3's cell arithmetic are both wrong and must be
      rewritten before task 2 starts.
- [ ] 1.2 Confirm the same in the running app rather than only in the font file: in
      `cargo run -p desktop`, find two Collection rows whose durations are the same glyph count but
      different digits (`3:41` and `4:11`) and verify their durations occupy the same width, then two
      of different counts (`9:59` and `10:00`) and verify they do not. Record what was observed. This
      is what distinguishes "the digits are proportional" from "the strings are different lengths".
- [ ] 1.3 Confirm `None` is genuinely reachable and not a theoretical branch: verify
      `ymapi::TrackSummary::duration` is `Option<Duration>` (`packages/ymapi/src/track.rs:24`) and
      that all four call sites pass it through unfiltered — `views/collection.rs:349`,
      `views/search.rs:412`, `views/search.rs:482`, `features/player/player_view.rs:737`. Record
      whether a durationless row was actually observed in the running app and on which surface; if
      none was, say so, because the search-history query row (`views/search.rs:398-400`) is the one
      that is durationless *by design* and it alone justifies the reservation.
- [ ] 1.4 Confirm the row's current structure matches what `design.md` argues against: the trailing
      control at `track_row.rs:359-368` and the conditional duration at `:369-377` are siblings under
      one `gap(theme::SPACE_M)` (`:234`), with the activate target as the only elastic child
      (`:246-248`). Verify by reading the file back; if the structure has moved, every line citation
      in this change is stale and must be re-derived first.

## 2. `packages/ui` — the constant and the tests that pin it

- [ ] 2.1 Add `pub const DURATION_SLOT: gpui::Pixels = px(40.);` to `packages/ui/src/track_row.rs`
      beside `COVER` and `HEART` (`:19-20`), with a doc comment in the register of `ROW_HEIGHT`'s
      (`:22-35`): it is a *declared* trailing width for the same reason the height is declared, five
      tabular glyph cells at `TEXT_SMALL` covers `0:00`–`99:59`, and it is a **minimum** so a longer
      string grows rather than being clipped. State it as a literal because `Pixels` arithmetic is not
      `const`, exactly as `ROW_HEIGHT` does. Verify `cargo check -p ui`.
- [ ] 2.2 Add `the_declared_duration_slot_is_the_designed_glyph_budget` to the existing `mod tests`
      (`track_row.rs:381`), modelled on `the_declared_row_height_is_the_designed_geometry` (`:398`):
      assert `DURATION_SLOT == px(40.)` as a literal, assert `theme::TEXT_SMALL.size == 12.` so the
      budget's premise fails here if the type scale moves, and assert
      `DURATION_SLOT >= px(5. * 0.65625 * theme::TEXT_SMALL.size)` with the 0.65625 named as Inter's
      measured figure advance from task 1.1. Do **not** assert `DURATION_SLOT == COVER`; the two
      numbers agree by coincidence and `design.md` decision 3 forbids pinning the coincidence.
      Verify `cargo test -p ui`.
- [ ] 2.3 Add `a_duration_under_a_hundred_minutes_fits_the_slot` asserting
      `format_duration(..).chars().count() <= 5` for `0`, `9`, `84`, `251`, `599` and `5999` seconds
      and `== 6` for `6000` and `7684` seconds (`128:04`). This makes decision 4's boundary an
      assertion rather than a belief: the slot is exact up to `99:59` and grows past it. Verify
      `cargo test -p ui`, and verify it fails if `format_duration` (`track_row.rs:195-198`) is changed
      to zero-pad the minutes.
- [ ] 2.4 Verify the vertical geometry is untouched: `cargo test -p ui` still passes
      `the_declared_row_height_is_the_designed_geometry` and `the_cover_is_the_tallest_thing_in_the_row`
      (`track_row.rs:398`, `:442`) with no edit to either.

## 3. `packages/ui` — the reserved slot

- [ ] 3.1 Replace `.when_some(self.duration, ..)` (`track_row.rs:369-377`) with an unconditional
      child: `h_flex().flex_none().min_w(DURATION_SLOT).justify_end()` whose text child is added by a
      `when_some` **inside** it. The slot is drawn whether or not there is a duration; only its
      contents are conditional. Keep the existing `type_scale(theme::TEXT_SMALL)` and
      `text_color(tokens.text_tertiary)` on the element that carries the string. Verify
      `cargo check -p ui`.
- [ ] 3.2 Do **not** use `Styled::text_right()`. Record in a comment on the slot why the flex
      `justify_end()` is the mechanism: `text_right()` exists (`gpui-0.2.2/src/styled.rs:117-119`) but
      aligns within the text element's *own* bounds (`.../src/elements/text.rs:459-476`,
      `.../src/text_system/line.rs:569-590`), and a measured leaf's bounds equal its glyph run
      (`.../src/elements/text.rs:346-430`), so it is inert here. Verify by reading the comment back
      and by task 3.5's observation.
- [ ] 3.3 Add `.debug_selector(|| format!("{}-trailing", control_id_source))` to the trailing control
      element (`track_row.rs:359-368`), deriving the selector from the row's own id so two rows in one
      window do not collide. It compiles to a no-op outside `cfg(any(test, feature = "test-support"))`
      (`gpui-0.2.2/src/elements/div.rs:704-721`), which is what makes task 4 possible at all. Verify
      `cargo check -p ui` and `cargo clippy -p ui` are clean with no warning about an unused
      argument.
- [ ] 3.4 Confirm nothing else in `render` moved: the row's `gap`, `px`, `py`, `h(ROW_HEIGHT)`, the
      activate target's `flex_1().min_w_0()` and the cover block are byte-for-byte unchanged. Verify
      `git diff packages/ui/src/track_row.rs` touches only the constant, the trailing block, the
      `debug_selector` line and the tests.
- [ ] 3.5 **Observed.** In `cargo run -p desktop`, open Collection `Треки` and verify the hearts of
      consecutive rows form a straight vertical line whatever their durations are — including a
      `9:59` next to a `10:00` — and that no duration is clipped. Record what was observed, and
      record that rows at 4-glyph durations moved **left** by ~8 px from their pre-change position,
      which is the fix and not a regression.
- [ ] 3.6 **Observed, the durationless case.** Open Search, commit a query so a `"Запрос"` history
      row exists, activate a track so a `"Трек"` history row exists beside it, and verify both rows'
      `x` controls share one *x*. Record what was observed. This is the list decision 6 exists for,
      and the one where a drifting control deletes the wrong entry.

## 4. `packages/desktop` — a test that fails on real drift

- [ ] 4.1 Confirm the affordance works before building on it: add a throwaway `#[gpui::test]` in
      `packages/desktop/src/headless.rs` that renders one `ui::TrackRow` in an
      `add_window_view` host — the shape `the_like_control_does_not_activate_the_row`
      (`headless.rs:3126`) already uses — calls `cx.run_until_parked()`, and asserts
      `cx.debug_bounds("row-trailing")` (`gpui-0.2.2/src/app/test_context.rs:809`) is `Some`. Record
      whether the bounds arrive from `rendered_frame` after `run_until_parked` alone or whether an
      explicit `cx.draw(..)` is needed. If they never arrive, stop and fall back to task 4.4.
- [ ] 4.2 Add `the_trailing_control_does_not_move_when_a_row_has_no_duration`: render two rows in one
      window, one with `.duration(Some(Duration::from_secs(251)))` and one with `.duration(None)`,
      and assert their `debug_bounds(..).origin.x` are equal. Verify `cargo test -p desktop`, and
      verify the test **fails** when the slot is temporarily reverted to the conditional
      `when_some` — a geometry test that passes against the defect is worthless, so exercise it
      against the defect before keeping it.
- [ ] 4.3 Extend the same test with a third and fourth row at `Duration::from_secs(599)` (`9:59`) and
      `Duration::from_secs(600)` (`10:00`), asserting all four share one `origin.x`. This is the
      glyph-count half of the defect, which task 4.2 alone does not cover. Verify `cargo test -p desktop`.
- [ ] 4.4 **Only if 4.1 showed `debug_bounds` unusable.** Fall back to asserting aimability instead of
      geometry: render the same rows in a window of known width, `simulate_click`
      (`gpui-0.2.2/src/app/test_context.rs:771`) at one fixed point inside the trailing control's
      expected box, and assert every row's `on_trailing_click` fired. Record which approach was taken
      and why.
- [ ] 4.5 Verify the existing headless suite is undisturbed: `cargo test -p desktop` passes with no
      change to `the_like_control_does_not_activate_the_row` or to any Collection or search test.

## 5. The design document

- [ ] 5.1 Amend the TrackRow anatomy line in `design/ym-app-design.md:199-201` so the duration is
      described as a reserved right-aligned slot of 40 rather than as a trailing text run, and note
      that the slot is drawn on rows with no duration. `design-system`'s first requirement checks the
      code against the design, so a constant the design does not name has nowhere to be checked from.
      Verify by reading the section back.
- [ ] 5.2 Amend `design/ym-app-design.md:405-412` — the search-history section, which states that a
      query row has no duration — to add that the column is nevertheless reserved, so the `x`
      controls align. Do not weaken the existing sentence that inventing a duration is worse than
      omitting one; it is still true and this change does not invent one. Verify by reading it back.
- [ ] 5.3 Confirm no new user-visible string was added anywhere: `git diff` filtered to added lines
      containing Cyrillic, excluding comments and this change's own documents, returns nothing.

## 6. Whole-workspace verification

- [ ] 6.1 Verify `cargo check --workspace` and `cargo clippy --workspace` are clean with zero
      warnings.
- [ ] 6.2 Verify `cargo test --workspace` passes, and record the number of tests this change added.
- [ ] 6.3 **Observed, all five surfaces.** In `cargo run -p desktop`, signed in: Home's placeholder
      rows, Collection `Треки`, search results, search history, and the player's queue panel
      (`features/player/player_view.rs:730-738`). Verify on each that the trailing controls line up
      column-straight and that no duration is clipped or missing. Record what was observed per
      surface — the queue panel especially, because it is the surface no spec delta in this change
      covers.
- [ ] 6.4 **Observed, the long-duration case.** Construct or find a track over 99:59, or temporarily
      force one row's duration to `Duration::from_secs(7684)`, and verify it renders `128:04` in full
      with its own control pushed ~8 px left while every other row in the list holds its position.
      Record what was observed. This is decision 4's accepted trade-off, and seeing it once is what
      makes the acceptance honest.
- [ ] 6.5 **Observed, both themes.** Repeat 6.3's Collection check in light and dark. Nothing here is
      theme-dependent, so the expected result is "identical"; record it, because an unexpected
      difference would mean the slot picked up a fill it should not have.
- [ ] 6.6 Confirm the conflict recorded in `proposal.md` is still accurate at landing time: re-read
      `openspec/changes/add-track-like-button/tasks.md` sections 4.1–4.2 and verify they still target
      the trailing region of `track_row.rs`. If that change landed first, this change's edit to the
      trailing block and its `specs/home-feed/spec.md` delta must both be rebased onto its text before
      going further. Record which order actually happened.
