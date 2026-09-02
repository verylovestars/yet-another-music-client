## Why

The redesign board `Board - Player States` draws a fourth state,
**«Наведение на шкалу · точное перемещение»** (export `yeTu9`), that the bar cannot express: the
progress row is 3 px tall, carries no thumb, and names no time under the pointer. Today the only
seek affordance is a mouse-down on a 3 px strip
(`packages/desktop/src/features/player/player_view.rs:692-716`), and the inline `m:ss` labels that
told the user where they were are removed by `player-bar-layout`. A click that must land within
3 px and reports nothing before it commits is a control the user cannot aim.

The state the design draws answers both: the row thickens under the pointer, a thumb marks where
the fill would end, and two 50×20 pills name the time under the pointer and the track's total. All
of it is hover feedback — it changes nothing until the click that `PlayerVm::seek_to`
(`packages/desktop/src/viewmodel/player_vm.rs:580-594`) already handles.

## What Changes

- **A `Seek Hover` state on the progress row.** While the pointer is inside the 12 px progress row
  — the whole row, not the 3 px track — the track grows to 8 px filled `#FFFFFF52`, the `accent`
  fill grows with it, and a 8 px `accent` thumb ringed 2 px in `bg-player` sits at the fill's end.
  Leaving the row returns the 3 px track and removes everything the hover added.
- **Two popups, absolutely positioned inside the bar.** *Current Time* — 50×20, `accent`,
  `radius-s` 6, shadow `(0, 2)` blur 6 `#00000052`, text 11/700 pinned `#1A1A1A` — names the time
  at the pointer's x, is centred on the pointer and clamped inside the track's ends. *End Time* —
  the same box filled `text-on-dark` — names the track's total duration and is right-aligned to
  the track's right end. Both sit 1 px above the track and overlap the main row, exactly as the
  export draws them.
- **Hover is view-local state.** `Player` gains one field holding the hovered pointer x;
  `PlayerVm` gains no field, no command and no notion of a hover. `seek_to` stays the only
  mutation, and the click that calls it is unchanged.
- **One pure helper, `seek_preview`,** maps a pointer x plus the track's and the bar's painted
  bounds to *(the time under the pointer, the popup's left edge)* with all clamping — the one
  piece of this change that is worth a plain `#[test]`, and the one piece a headless test cannot
  reach through a rendered frame.
- **The preview clamp is untouched.** The popup names the time the pointer is over, even when a
  `Preview` limit will clamp the seek short of it (`player_vm.rs:580-594`, `seekable_to`
  `:255-265`). The pill labels the *track*, not the permission; the clamp keeps working exactly as
  `player-bar`'s *Seeking is bounded by what the playback limit permits* already specifies.
- **Nothing else on the bar moves.** No transport, Output, NowPlaying or queue-panel change; no
  audio, no timer, no new request.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `player-bar`: gains the requirement *The progress row expands under the pointer for precise
  seeking* — **ADDED only**. No existing requirement is modified, so this delta applies cleanly
  whatever `player-bar-layout` does to *The progress row reports position without implying
  playback* and to *Seeking is bounded by what the playback limit permits*; both of those keep
  their current text and this change adds no scenario to either.
- `design-system` is **not** modified. Adding `TEXT_MICRO_STRONG` (11/700/1.0) is already governed
  by *One bundled family and one named type scale*
  (`openspec/specs/design-system/spec.md:190`), the same way `TEXT_STATE_TITLE` was added by
  `loaders-and-empty-states`. The two new colour values — `#FFFFFF52` and the shadow's
  `#00000052` — are written as call-site literals in the player bar citing the redesign board, the
  treatment `#FFFFFF26` and `#FFFFFF1F` already get on this bar (`player_view.rs:696-699`,
  `:849-850`). See design.md, *Open Questions*.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`. `packages/ymapi`, `packages/audio` and
`tools/icons` are **not** modified — this state draws no glyph.

- `packages/desktop` — `features/player/player_view.rs`: one field on `Player`, the `seek_preview`
  helper and its unit tests, hover listeners and a hover branch on the progress row, and the two
  popups as absolutely positioned children of the bar's root. `headless.rs` gains rendered cases
  driven by `VisualTestContext::simulate_mouse_move` against `wired_player` (`headless.rs:344`)
  and `add_window_view(|_, _| Player::new(vm))` (`headless.rs:10816`).
- `packages/ui` — `theme.rs` gains `TEXT_MICRO_STRONG`; no token colour changes.

**Depends on `player-bar-layout`**, which lands first: it makes the bar a vertical stack with
padding `[4, 12, 2, 12]` and a full-width 12 px progress row at the bottom holding a 3 px track and
no inline time labels. This change describes only the hover overrides on that row, and every
vertical figure here (`bottom: 13` for the popups, an 8 px track centred in a 12 px row) is derived
from that geometry.
