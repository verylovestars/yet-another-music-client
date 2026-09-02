## 0. Prerequisite

- [x] 0.1 Confirm `player-bar-layout` has landed on this branch: the bar is a `v_flex` with padding
      `[4, 12, 2, 12]`, the progress row is a full-width 12 px row at the bottom holding a 3 px
      track, and no inline elapsed/total labels remain in
      `packages/desktop/src/features/player/player_view.rs`. Verify by `grep -n "format_duration"
      packages/desktop/src/features/player/player_view.rs` returning no progress-row call site, and
      by `cargo check -p desktop` clean before any edit here.

## 1. `packages/ui` — the popup's type scale

- [x] 1.1 Add `pub const TEXT_MICRO_STRONG: TypeScale = TypeScale::new(11., FontWeight::BOLD, 1.);`
      to `packages/ui/src/theme.rs` beside `TEXT_MICRO` (`theme.rs:119`), documented as the seek
      popups' 11/700 label, line-height 1 because the box is a fixed 20 px. Verify
      `cargo test -p ui` green and `cargo clippy -p ui --all-targets` clean.

## 2. `packages/desktop` — the pure mapping

- [x] 2.1 Add to `player_view.rs`, beside `fraction_at` (`:188-195`): `const POPUP_WIDTH: Pixels =
      px(50.);`, `const POPUP_HEIGHT: Pixels = px(20.);`, `struct SeekPreview { time: Duration,
      left: Pixels }`, `fn seek_preview(track: Bounds<Pixels>, container: Bounds<Pixels>,
      pointer_x: Pixels, duration: Duration) -> SeekPreview` and `fn end_popup_left(track:
      Bounds<Pixels>, container: Bounds<Pixels>) -> Pixels`. `time` is
      `duration.mul_f32(fraction_at(track, pointer_x))`; `left` is `pointer_x - POPUP_WIDTH / 2`
      clamped into `track.left ..= track.right - POPUP_WIDTH` (written so a track narrower than
      50 px pins to the left edge rather than inverting) and then made relative by subtracting
      `container.origin.x`. Verify `cargo check -p desktop`.
- [x] 2.2 Unit-test both in a `#[cfg(test)] mod tests` in `player_view.rs` — plain `#[test]`s, no
      `App`: the midpoint of a 200 px track on a 4-minute track is `2:00`; an x left of the track
      yields `0:00` and an x right of it yields the full duration; a zero-width track yields `0:00`
      and does not panic or divide by zero; the popup's left is `pointer_x - 25` in the middle of a
      wide track; it is pinned to the track's left end for a pointer at the left end and to
      `right - 50` for a pointer at the right end; a container whose `origin.x` is non-zero shifts
      the returned left by exactly that origin; `end_popup_left` is always `track.right - 50 -
      container.origin.x`. Verify `cargo test -p desktop seek_preview`.

## 3. `packages/desktop` — the view's hover state

- [x] 3.1 Add `seek_hover: Option<Pixels>` to `Player` (`player_view.rs:57-90`), initialised `None`
      in `Player::new` (`:99-101`), documented as the pointer's window x while it is over the
      progress row and as render-local state that the ViewModel must not learn about. Add a
      `#[cfg(test)] pub(crate) fn seek_hover_for_test(&self) -> Option<Pixels>` accessor, because
      `debug_bounds` accumulates across frames and cannot prove an absence
      (`headless.rs:768-771`). Verify `cargo check -p desktop --all-targets`.
- [x] 3.2 Add a second zero-height, full-width `canvas` bounds recorder for the bar's root
      (`root_bounds: Rc<Cell<Bounds<Pixels>>>` on `Player`), following `filled_track`'s recorder
      (`:203-212`), so an absolute `left` can be made relative to the root's origin. Verify
      `cargo check -p desktop`.
- [x] 3.3 On the progress row's existing `div().id("progress")`: add
      `.on_mouse_move(cx.listener(..))` storing `event.position.x` and `.on_hover(cx.listener(..))`
      clearing on `&false`, each calling `cx.notify()` **only** when the stored value actually
      changes. Confirm the existing `.on_mouse_down` seek handler (`:704-716`) is untouched. Verify
      `cargo clippy -p desktop --all-targets` clean.
- [x] 3.4 Confirm the ViewModel is untouched: `git diff --stat` shows no
      `packages/desktop/src/viewmodel/player_vm.rs`, and `grep -n "hover" packages/desktop/src/
      viewmodel/player_vm.rs` finds nothing. Verify `cargo test -p desktop` — every existing player
      test stays green with no edit.

## 4. `packages/desktop` — the hovered row

- [x] 4.1 Give the progress row's interactive `div` the full 12 px row height so the whole row is
      the hit area, not just the track. Verify by a manual run (`cargo run -p desktop`): the hover
      state appears with the pointer at the very top and very bottom of the row.
- [x] 4.2 Draw the hovered track: 8 px tall, `#FFFFFF52` background written at this call site with
      a comment citing the redesign board (the treatment `#FFFFFF26` already gets, `:696-699`), and
      an 8 px `accent` fill at the same fraction. The resting state stays 3 px / the layout
      change's colour. Verify `cargo check -p desktop` and a manual run: hovering thickens the row
      and moving off restores 3 px, with no change in the bar's height.
- [x] 4.3 Draw the thumb at the fill's end: a 12 px `rounded_full` `bg-player` box holding a
      centred 8 px `rounded_full` `accent` box, `flex_none`, pulled back 6 px so its centre lands
      on the fill's end, with a `flex_1` remainder after it — no absolute positioning inside the
      track. Verify a manual run at position 0 %, ~50 % and 100 %: the thumb stays inside the bar's
      padding, the row does not reflow, and nothing is clipped.

## 5. `packages/desktop` — the popups

- [x] 5.1 Render both popups as absolutely positioned children of the bar's root `v_flex`
      (`:401`), after the bar and before the queue panel (`:449-460`), only while
      `seek_hover.is_some()` **and** the ViewModel reports a duration: `.absolute()
      .top(theme::PLAYER_BAR_HEIGHT - POPUP_BOTTOM - POPUP_HEIGHT) .w(POPUP_WIDTH) .h(POPUP_HEIGHT) .rounded(theme::RADIUS_S)`, centred text at
      `theme::TEXT_MICRO_STRONG` in `theme::Tokens::light().text_primary` (`#1A1A1A`, pinned the
      way the play glyph is, `:665-671`), and `.shadow(vec![BoxShadow { color:
      rgba(0x00000052).into(), offset: point(px(0.), px(2.)), blur_radius: px(6.), spread_radius:
      px(0.) }])` — the construction `ui::ContextMenu` uses (`packages/ui/src/context_menu.rs:258-
      264`). End Time first (filled `tokens.text_on_dark`, left from `end_popup_left`, text
      `format_duration(total)`), Current Time second (filled `tokens.accent`, left and text from
      `seek_preview`), so the pointer's own time paints on top. Neither carries an `id`, an
      `occlude` or a handler. Verify `cargo clippy -p desktop --all-targets` clean.
- [ ] 5.2 Verify by manual run that the popups' bottom edge is 1 px above the
      8 px track, that they overlap the main row as `design/yeTu9.png` draws, and that they never
      cover the 12 px hit area — moving the pointer under a popup must keep the hover state alive.
- [ ] 5.3 Verify by manual run at both ends of the track that the current-time popup stops at the
      track's ends and is never clipped by the bar's 12 px padding, and that with the pointer at
      the far right the two popups overlap with the yellow one on top.
- [ ] 5.4 Verify by manual run with no track loaded that hovering thickens the row and draws
      neither popup, and that clicking does nothing.

## 6. `packages/desktop` — headless tests

- [x] 6.1 In `packages/desktop/src/headless.rs`, add a helper beside `click_selector` (`:398-405`)
      that moves the pointer to a point through the window's real hit testing —
      `cx.simulate_mouse_move(point, None, gpui::Modifiers::none())` then `run_until_parked` — and
      a `debug_selector` on the progress row (`"player-progress"`, `#[cfg(test)]` only, the way the
      bar's heart carries one, `:600-616`) so a test can find the row's painted bounds. Verify
      `cargo test -p desktop` green.
- [x] 6.2 `hovering_the_progress_row_shows_the_seek_popups`: `wired_player` (`:344`), a track with
      a known duration, `add_window_view(|_, _| Player::new(vm))` (`:10816`); move the pointer to
      the centre of `debug_bounds("player-progress")`; assert `seek_hover_for_test()` is `Some`
      and that both popups painted (`debug_selector`s `"player-seek-time"` and
      `"player-seek-total"`). Verify `cargo test -p desktop`.
- [x] 6.3 `leaving_the_progress_row_clears_the_seek_state`: hover, then move the pointer far above
      the bar; assert `seek_hover_for_test()` is `None`. Asserted on view state, not on
      `debug_bounds`, which keeps answering for anything ever painted (`:768-771`).
- [x] 6.4 `hovering_the_progress_row_seeks_nothing`: hover across several x positions without a
      click; assert `PlayerVm::position()` is unchanged, the play state is unchanged and the fake
      engine recorded no seek.
- [x] 6.5 `a_click_on_the_hovered_row_seeks_to_the_pointed_time`: hover at a known x inside the
      recorded row, click at that same x, and assert the resulting position equals
      `seek_preview`'s time for that x — the popup and the seek cannot drift apart.
- [x] 6.6 `a_preview_limit_still_clamps_a_click_from_the_hovered_row`: with
      `PlaybackLimit::Preview { duration: 30s }` on a 4-minute track, hover and click past the
      window; assert the position is 30 s while the popup's own mapping for that x is the pointed
      time, and that no fault or notice is produced by the difference.
- [x] 6.7 `no_duration_draws_no_seek_popups`: no track loaded; hover the row; assert
      `seek_hover_for_test()` is `Some` (the affordance lives) and that neither popup selector ever
      painted in that window. Verify `cargo test -p desktop`.

## 7. Verification

- [x] 7.1 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.
- [ ] 7.2 `cargo run -p desktop`, play a track and walk the pointer across the progress row: the
      row thickens, the thumb tracks the fill, the yellow pill follows the pointer with a `m:ss`
      that matches where a click lands, the white pill holds the total at the right end, leaving in
      any direction — including out of the window's bottom and side edges — restores the 3 px row
      with no popup left behind, and the queue panel, volume drag and transport are unaffected.

## 8. Review fixes

Findings raised against the first implementation, fixed here.

- [x] 8.1 Anchor the pills off the bar frame, not the root. `.bottom(POPUP_BOTTOM)` on a
      `size_full()` root means the *window's* bottom, which is the bar's bottom only in a window
      exactly `PLAYER_BAR_HEIGHT` tall; in the maximized window headless tests open the pills
      painted hundreds of pixels below the track. Replaced by
      `.top(theme::PLAYER_BAR_HEIGHT - POPUP_BOTTOM - POPUP_HEIGHT)` in `seek_popup`, with
      `design.md`'s decision 5 amended to match.
- [x] 8.2 Clear the hover when the pointer leaves the **window**. `on_hover` and `on_mouse_move`
      both ride on `MouseMoveEvent`, and leaving the window produces none — so the thick track, the
      thumb and both pills stayed painted, and the row being 2 px from the bar's bottom edge makes
      downwards out of the window the *common* exit. `Player::render` now registers a window-level
      `gpui::MouseExitEvent` listener that clears `seek_hover` and notifies. `Window::on_mouse_event`
      asserts the paint phase and `render` runs in the layout phase, so the registration lives in
      the paint closure of the root-bounds `canvas`. The spec gains a *Leaving the window clears the
      hover too* scenario and `design.md`'s risk bullet is rewritten.

      Simulable headless: `VisualTestContext::simulate_event` accepts any `InputEvent`, and
      `MouseExitEvent` is one — `leaving_the_window_clears_the_seek_state` sends the real platform
      event. Confirmed non-vacuous: disabling the listener fails it.
- [x] 8.3 `end_popup_left` gained the low clamp `seek_preview` already carried
      (`(right - POPUP_WIDTH).max(left)`), with the unit test
      `end_popup_left_pins_to_a_track_narrower_than_the_popup`.
- [x] 8.4 Removed the stale-hover guard `seek_hover.filter(|_| track_bounds.size.width > px(0.))`
      and its comment. It was a no-op — the row is `w_full`, so its recorded bounds are never empty
      once it has painted — and §8.2 is the mechanism that actually clears a missed leave.
- [x] 8.5 `flex_none()` on the hovered fill. The thumb is 12 wide and pulled back only 6, so near
      the track's end the row's children want 6 px more than the track has and taffy shrank the
      fill, walking the fill's end away from the thumb.
- [x] 8.6 `hovering_the_progress_row_shows_the_seek_popups` asserts *geometry*, not existence: each
      pill's bottom edge is at or above the hovered track's top edge and inside the bar frame, the
      current-time pill's centre is within 1 px of the pointer, and the end-time pill's right edge
      is the track's right edge. Needs a painted box for the hovered track, so `hovered_track` gains
      a `#[cfg(test)]` `debug_selector` of `"player-progress-track"`. Confirmed non-vacuous:
      restoring `.bottom(POPUP_BOTTOM)` fails it.
- [x] 8.7 `no_duration_draws_no_seek_popups` asserts the *painted* affordance — the
      `"player-progress-track"` box is 8 px tall — instead of reading `seek_hover_for_test()` back.
- [x] 8.8 `POPUP_BOTTOM`'s comment corrected: 13 is 1 px above the 8 px track's top edge (4..12 in
      the row's 2..14) but it is *inside* the 12 px hit row, clipping its topmost pixel. That costs
      nothing because the pills are inert paint — no id, no `occlude`, no handler. The value stays
      13, as the design draws; the claim that the pills never touch the hit area is what was wrong,
      in the constant's comment, `seek_popup`'s doc, `design.md` and the delta spec.
- [x] 8.9 `cargo clippy --workspace --all-targets` clean; `cargo test --workspace` green.

## Manual verification still outstanding

No GUI screenshots are possible in this environment (Orca/`screencapture` permissions are absent),
so every step whose only check is "by eye" is left for a human at the keyboard: 5.2, 5.3, 5.4 and
7.2 above, plus the manual halves of 4.1, 4.2 and 4.3 — those three are ticked for the code they
land and their `cargo check` half, not for a run of the app.
