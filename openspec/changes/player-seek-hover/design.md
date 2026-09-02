## Context

The bar's progress row is built by `transport()` (`player_view.rs:620-728`). Its interactive part
is one `div().id("progress").flex_1().cursor_pointer()` (`:692-716`) wrapping `filled_track`
(`:199-238`), which is a `v_flex` of a zero-height `canvas` — the bounds recorder — over an
`h_flex` of a `w(relative(fraction))` fill and a `flex_1` remainder. A mouse-down maps
`event.position.x` through `fraction_at(bounds, x)` (`:188-195`, clamped to `0.0..=1.0`) and calls
`PlayerVm::seek_to(total.mul_f32(fraction))` (`player_vm.rs:580-594`). `seek_to` clamps to
`seekable_to()` (`:255-265`) — the preview window for a `Preview` limit, `None` for `Unavailable`
— and notifies.

That whole mechanism is reused unchanged. What this change adds is a rendered *hover* state on top
of it, which the bar has no precedent for: `Player` holds `progress_bounds`, `volume_bounds` and
`dragging_volume` as `Rc<Cell<..>>` (`:63-66`), which is right for values whose change is always
accompanied by a ViewModel notify (a drag calls `set_volume`, which notifies). A hover changes
nothing in the ViewModel, so it cannot borrow that ride.

`player-bar-layout` lands first and gives this change its geometry: the bar becomes a `v_flex` with
padding `[4, 12, 2, 12]`, a 50 px main row, a 2 px gap, and a full-width 12 px progress row at the
bottom carrying a 3 px track and no inline labels (70 = 4 + 50 + 2 + 12 + 2).

The design export (`design/yeTu9.png`) draws the hovered row with both popups overlapping the main
row above it, the yellow fill ending in a ringed thumb, and no time labels anywhere.

## Goals / Non-Goals

**Goals.** The four hover overrides the board draws — an 8 px track, an 8 px fill, a thumb at the
fill's end, and two 50×20 pills — driven by pointer x, removed on leave. A generous hit area: the
whole 12 px row. One pure, unit-tested function for "pointer x → time and popup left, clamped".

**Non-Goals.** Dragging the thumb (mouse-down still seeks once; there is no scrub). A hover state
on the volume track. Touching `seek_to`, `seekable_to` or the preview clamp. A hover concept in
`PlayerVm`. Restoring the inline elapsed/total labels that `player-bar-layout` removes. Animating
the 3 → 8 px growth: GPUI rebuilds elements every frame and the app animates nothing today.

## Decisions

### 1. The hovered pointer x is a field on the view, and the notify is the view's own

`Player` gains `seek_hover: Option<Pixels>` — the pointer's **window** x while the pointer is
inside the progress row, `None` otherwise. It is a plain field and not an `Rc<Cell<..>>` because
its whole purpose is to change what is painted: a mutation without `cx.notify()` is one of the
silent failures AGENTS.md names, and the ViewModel is not going to notify on our behalf. The
handlers are `cx.listener`s on the row:

```rust
.on_hover(cx.listener(|this, hovered: &bool, _, cx| {
    if !*hovered && this.seek_hover.take().is_some() {
        cx.notify();
    }
}))
.on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
    if this.seek_hover != Some(event.position.x) {
        this.seek_hover = Some(event.position.x);
        cx.notify();
    }
}))
```

`on_hover` gives the leave edge (`&false`) and `on_mouse_move` gives the x; both need the stable
`.id("progress")` the row already carries. The equality guard keeps a mouse resting still from
notifying, and the `take().is_some()` guard keeps a leave that was never an enter from repainting.

*Alternative rejected — hover state on `PlayerVm`.* Nothing outside this bar can ask where the
pointer is, the value dies with the frame that draws it, and a ViewModel field would have to be
cleared by the view anyway. The layering rule is that ViewModels hold state other surfaces read;
this is render-local interaction state, the same class as `dragging_volume`.

*Alternative rejected — `.hover(|this| ..)` styling alone.* It can grow the track, because that is
pure style, but it cannot tell the popups where the pointer is, and a hover style plus a
mouse-move field would give two sources of truth for one state — the row could be thick with no
popup, or the reverse, for a frame.

### 2. One pure helper carries every clamp

```rust
/// The popup box the design draws (50×20).
const POPUP_WIDTH: Pixels = px(50.);

struct SeekPreview {
    /// The time under the pointer, for the Current Time popup's text.
    time: Duration,
    /// The popup's left edge, relative to `container`'s origin.
    left: Pixels,
}

fn seek_preview(
    track: Bounds<Pixels>,
    container: Bounds<Pixels>,
    pointer_x: Pixels,
    duration: Duration,
) -> SeekPreview;

/// The End Time popup's left edge, relative to `container`'s origin.
fn end_popup_left(track: Bounds<Pixels>, container: Bounds<Pixels>) -> Pixels;
```

`time = duration.mul_f32(fraction_at(track, pointer_x))`, so the popup and a click at the same x
agree by construction — one clamp of x to the track, reused. `left` is
`pointer_x - POPUP_WIDTH / 2` clamped to `track.left ..= track.right - POPUP_WIDTH`, then made
container-relative by subtracting `container.origin.x`; a track narrower than 50 px collapses the
range, so the clamp is written low-then-high (`max(low)` after `min(high)`) and pins the popup to
the track's left edge rather than inverting. `end_popup_left` carries the same low clamp — it is
`track.right - POPUP_WIDTH` `max`ed against `track.left` — for the same reason and so the two pills
cannot disagree about where the track's left end is.

These are the only lines here a rendered test cannot pin cheaply — a headless test can see *that* a
popup painted, not that its left edge is right at the window's edge — and they are pure, so they
take a plain `#[cfg(test)] mod tests` in `player_view.rs`. They stay in the view file rather than
moving to `model/`, because `model/` may not import `gpui` and these speak `Bounds<Pixels>`.

Both bounds come from zero-height `canvas` recorders, the trick `filled_track` already uses
(`:203-212`): the track's is `progress_bounds`, and the bar's root gets a second one,
`root_bounds`, because an absolute `left` is measured from the parent's origin while the pointer
and the track are in window coordinates. The bar is mounted at the window's full width
(`main.rs:483-489`) so today `origin.x` is 0 — recording it anyway is what keeps that a fact about
the mount rather than an assumption in the arithmetic.

### 3. The popup names the time under the pointer, not the time the seek will reach

For a `Preview` limit, hovering at 3:00 of a four-minute track shows `3:00` and clicking lands at
`0:30`. The popup labels a position on the track, and the track's width represents the whole
duration — which `player-bar`'s *Seeking is bounded by what the playback limit permits* already
insists on ("The track's rendered width SHALL continue to represent the full duration"). Showing
the clamped value instead would make the pill disagree with the x it is centred on: the pointer
would be at 3:00 and the label would read `0:30` at every x past the window, which reads as a
broken control rather than as a limit. The clamp remains visible where it always was — the fill and
the elapsed position stop at the preview's end after the click, and no error is reported.

### 4. The thumb is a ring drawn as a box, not a border

The design names an 8 px `accent` ellipse with a 2 px `bg-player` stroke. GPUI's `border_2()`
insets the border rather than growing the box, so applying it to an 8 px circle would leave a 4 px
core. Instead the thumb is a 12 px `rounded_full` `bg-player` box with an 8 px `rounded_full`
`accent` box centred inside it — the stroke drawn outward, which is what the export shows, and 12
is exactly the progress row's height, so the thumb fits the hit area without changing its layout.

Placement stays inside the flex row rather than reaching for absolute positioning: the hovered
track is `h_flex().items_center()` of the fill (`w(relative(fraction))`, 8 px), the thumb
(`flex_none`, 12 px, `ml(px(-6.))` so its centre lands on the fill's end), and a `flex_1`
remainder. At fraction 0 the negative margin lets the thumb hang 6 px into the padding rather than
pushing the fill; if the layout engine refuses the negative margin, the equivalent is the thumb as
the fill's trailing child with `mr(px(-6.))` and the fill `overflow_visible`. Either way there is
no stacking, which is what *The progress and volume tracks need no stacking* already requires of
this row. The fill is `flex_none`: the thumb is 12 wide and pulled back only 6, so near the track's
end the row's children want 6 px more than the track has, and a flexible fill would be the one to
shrink — walking the fill's end away from the thumb exactly where the two must agree.

### 5. The popups are absolutely positioned children of the bar's root

`Player::render` already returns `v_flex().relative().size_full()` holding the bar and, last, the
queue panel as an `.absolute()` overlay (`:401-460`, `:1027-1030`). The popups join it the same
way, added after the bar and before the queue panel:

```rust
div()
    .absolute()
    .top(PLAYER_BAR_HEIGHT - POPUP_BOTTOM - POPUP_HEIGHT) // 70 - 13 - 20
    .left(preview.left)
    .w(px(50.))
    .h(px(20.))
```

`POPUP_BOTTOM = 13` is derived, not measured, and it is measured off the **bar frame**: the frame's
bottom padding is 2 and the progress row is 12, so the row spans 2..14 above the frame's bottom
edge, and an 8 px track centred in that row spans 4..12. A popup bottom at 13 therefore sits 1 px
above the track's top edge, which is what the export draws.

It is written as a `top` and not as a `bottom`, because the parent is the view's root, and that root
is `size_full()` while the bar is a fixed `PLAYER_BAR_HEIGHT` first child. A `bottom()` there means
the *window's* bottom, which coincides with the bar's only in a window exactly 70 tall; in any
taller window — every real one, and the maximized window headless tests open — it would paint the
pills hundreds of pixels below the track. The frame starts at the root's top, so a top offset names
the same edge in any window.

The pills therefore overlap the 50 px main row, which is what the export draws. 13 is inside the
row's own 2..14, so they also clip the hit area's topmost pixel — which costs nothing, because they
carry no `id`, no `occlude` and no handler: they are inert paint and cannot take the hover that
produced them.

The End Time popup is drawn first and the Current Time popup second, so where the pointer is near
the track's right end and the two boxes overlap, the pointer's own time paints on top. That is the
whole meaning of "no z-index": order is the mechanism.

## GPUI constraints that shape this

- **No z-index.** Both popups are later siblings inside the bar's `relative()` root; the queue
  panel already establishes that pattern (`player_view.rs:1027`). Nothing is layered inside the
  progress row itself.
- **No `position: sticky`.** The popup follows the pointer through an absolute `left` recomputed
  every frame from the recorded bounds, not by sticking to anything.
- **No text measurement needed.** The popup box is a fixed 50×20, so the text is centred inside a
  known box and no `m:ss` string can change the geometry. `10:00` at 11/700 fits 50 px with room;
  a track over 100 minutes would not, and there is none.
- **A hover needs a stable id.** `.on_hover` is `StatefulInteractiveElement`; the row's existing
  `.id("progress")` supplies it.
- **No element hears a pointer leave the window.** `on_hover` and `on_mouse_move` are both driven by
  `MouseMoveEvent`. The exit is `MouseExitEvent`, delivered only to window-level listeners
  registered through `Window::on_mouse_event`, which asserts the paint phase — so it is registered
  from a `canvas`'s paint closure, not from `render`.
- **`svg()` tinting and `.shadow()`.** No glyph is added. The shadow is a `gpui::BoxShadow` list,
  the construction `ui::ContextMenu` already uses (`packages/ui/src/context_menu.rs:258-264`).
- **Mutation without `cx.notify()` is silent.** Every hover write notifies; every write that
  changes nothing does not.

## Risks / Trade-offs

- [A mouse-move notify per pixel repaints the whole window] → the window repaints as a whole on any
  notify anyway (AGENTS.md), and the guard suppresses same-x moves. The bar is already repainted
  per frame while playing; this adds the same work only while the pointer is on the row.
- [`on_hover(false)` never fires when the pointer leaves the *window*] → and that is the common
  path, not a rare one: the row sits 2 px from the bar's bottom edge, so downwards out of the window
  is the natural way off it. GPUI's hover and mouse-move handlers both ride on `MouseMoveEvent`, and
  leaving the window produces no move — so the thick track, the thumb and both pills would stay
  painted over a window the pointer has left. The bar therefore registers a **window-level**
  `MouseExitEvent` listener, which GPUI delivers to every window listener regardless of hit testing,
  and clears `seek_hover` from it. `Window::on_mouse_event` asserts the paint phase while `render`
  runs in the layout phase, so the registration lives in the paint closure of the root-bounds
  `canvas` the popups already need — the one place inside a view that reaches the paint phase. The
  listener observes and does not consume: no `stop_propagation`.

  An earlier draft instead treated `seek_hover` as advisory in `render`, clearing it whenever the
  recorded track bounds were empty. That guard was a no-op — the row is `w_full`, so its bounds are
  never empty once it has painted once — and it is gone.
- [The popup may name a time a `Preview` seek will not reach] → decision 3; the alternative
  disagrees with the pointer.
- [`debug_bounds` accumulates across frames in tests] → a popup that has ever painted keeps
  answering, so *absence* after leaving is asserted on `Player`'s own state through a
  `#[cfg(test)]` accessor, the way Collection asserts a scroll reset (`headless.rs:768-781`).
- [Two changes edit `transport()` at once] → `player-bar-layout` rewrites that function's layout
  and this change adds a branch inside it. They land in order, `player-bar-layout` first, and this
  change's tasks are written against the row it leaves behind.

## Open Questions

1. **`#FFFFFF52` and `#00000052` as call-site literals.** `design-system`'s *Every value the
   design names has a token* lists four values as deliberately untokenised and calls anything else
   a gap. These two are new to the redesign board. They are written at the one call site that
   draws them, citing the board, exactly as `#FFFFFF26` is on this same row — but if
   `player-bar-layout` chooses to tokenise the bar's redesign literals instead, both constants move
   there and this change keeps only the reference.
2. **Shadow constants.** `theme.rs:30-47` calls the menu shadow "the one drop shadow in the app"
   and splits it into `MENU_SHADOW_OFFSET_Y` / `MENU_SHADOW_BLUR` / `menu_shadow`. This popup's
   shadow is a second, different one; it is written at the call site rather than promoted, so the
   menu's constants keep meaning the menu. Promoting a generic `SHADOW_*` pair would be a
   `design-system` change and is not proposed here.
