## Context

The row is one `h_flex` with three children and a `gap(SPACE_M)` between them
(`packages/ui/src/track_row.rs:224-377`): the activate target at `flex_1().min_w_0()`
(`:246-248`), the trailing control at `flex_none()` around a 16 px `svg` (`:359-368`), and a
duration that exists only when `self.duration` is `Some` (`:369-377`). Flexbox resolves the
remaining width onto the elastic child, so the two `flex_none` children are pushed against the row's
right edge and their *x* is a function of their own widths. Both of those widths are content-derived
today, and one of them is sometimes zero.

Constraints that shape everything below, all of them GPUI's rather than the design's:

- **Taffy sizes a measured leaf to what it measured.** `StyledText` requests a measured layout whose
  closure returns the shaped line's own size (`gpui-0.2.2/src/elements/text.rs:346-430`;
  `size.width = size.width.max(line_size.width).ceil()` at `:414-418`). Along a flex row's main axis
  nothing stretches it, so a text element's box **is** its glyph run. Any horizontal reservation must
  therefore come from a `Styled` ancestor, never from the text.
- **`text_align` is resolved against the text element's own bounds.** `Styled::text_right()` does
  exist in this gpui (`gpui-0.2.2/src/styled.rs:117-119`, `TextAlign` at `.../src/style.rs:339-349`),
  and the paint path reads it from `window.text_style()` and passes the element's bounds as the
  alignment box (`.../src/elements/text.rs:459-476`), where `aligned_origin_x` computes
  `origin.x + align_width - line_width` (`.../src/text_system/line.rs:569-590`). With the previous
  point, `align_width == line_width` for a shrink-wrapped leaf and the whole expression collapses to
  `origin.x`. `text_right()` on a fixed-width `div` wrapping a bare string is therefore a **no-op**,
  not a mechanism.
- **No z-index, no `position: sticky`, no backdrop filter.** Nothing here wants them; the slot is an
  inline flex sibling. Paint order is document order, which is why the trailing control stays a
  sibling of the activate target rather than a child of it (`track_row.rs:240-244`).
- **`svg()` rasterises to an alpha mask** and paints nothing unless the element itself sets a colour
  (`track_row.rs:203-206`). Untouched by this change, but it is why the control cannot simply be
  wrapped in a new coloured box without care.
- **A windowed list is told each item's size in advance** (`track_row.rs:22-34`,
  `openspec/specs/collection-library/spec.md:161`). This change adds the horizontal half of that
  argument and must not disturb the vertical half.
- **`packages/ui` has no window in its test build.** `cargo test -p ui` runs plain `#[test]`
  functions (`track_row.rs:381-522`), so a `-p ui` test can pin a constant and its arithmetic but can
  never observe a laid-out box. Real geometry has to be asserted from `packages/desktop`, which does
  have `gpui/test-support` (`packages/desktop/Cargo.toml` dev-dependencies).

## Goals / Non-Goals

**Goals:**

- The trailing control's *x* is the same on every row of a list, whatever the row's duration is and
  whether it has one.
- The duration is never invented, never truncated and never clipped.
- The reservation is a stated constant with a test that fails when the reasoning behind it moves,
  the way `ROW_HEIGHT` has one (`track_row.rs:398-436`).
- One test that would fail on real drift, not only on a changed literal.

**Non-Goals:**

- Any change to `ROW_HEIGHT`, `COVER`, the meta column, hover, the callbacks, or the like control's
  colour or behaviour.
- A right-hand column shared with anything outside `TrackRow`; the player bar's own duration
  (`features/player/player_view.rs:219`) is a different surface and is not in scope.
- Making the row a grid, or introducing a general column system for `packages/ui`.
- Any call-site change. `duration(None)` keeps meaning what it means.

## Decisions

### 1. Both original causes are real: proportional figures **and** a missing element

An earlier revision of this decision said the opposite, in bold: that Inter's figures are tabular,
that every digit and the colon advance 1344/2048 em, and that the drift was therefore glyph count
alone. **That was wrong.** It is corrected here rather than quietly replaced, because it is the kind
of error that removes a cause from a diagnosis and then argues confidently from what is left. Its
origin was a hand-written `cmap` format-4 walk with faulty `idRangeOffset` arithmetic: every
character resolved to the same glyph id, so one advance was reported eleven times and looked like
perfect uniformity. Re-read through a correct lookup — `unitsPerEm` 2048, advances from `hmtx` via
the best `cmap` subtable of `packages/ui/assets/fonts/Inter-Regular.ttf`, the family `theme.rs:15`
names and `packages/desktop/src/main.rs:334` installs:

| glyph | `0` | `1` | `2` | `3` | `4` | `5` | `6` | `7` | `8` | `9` | `:` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| units | 1292 | 833 | 1249 | 1265 | 1323 | 1215 | 1270 | 1159 | 1267 | 1270 | 590 |
| px @ 12 | 7.57 | 4.88 | 7.32 | 7.41 | 7.75 | 7.12 | 7.44 | 6.79 | 7.42 | 7.44 | 3.46 |

The figures are **proportional**, spanning 833 to 1323 — `1` is 63% the width of `4`. Inter does
carry `tnum` in `GSUB` (alongside `aalt calt case ccmp cv01–cv14 dlig dnom frac locl numr ordn pnum
salt sinf ss01–ss08 subs sups zero`), but it is opt-in and nothing in `packages/` asks for it:
`font_features`, `FontFeatures` and `tnum` all grep to nothing. The proportional defaults are what
renders. So both causes the original report named are real:

| string | width @ 12 px |
| --- | --- |
| `4:11` | 20.97 |
| `1:24` | 23.41 |
| `3:41` | 23.50 |
| `9:59` | 25.46 |
| `0:09` | 26.04 |
| `0:00` | 26.17 |
| `10:00` | 31.05 |
| `99:59` | 32.90 |
| `44:44` | 34.47 |
| `128:04` | 38.40 |
| `444:44` | 42.22 |
| absent | 0, **and one `SPACE_M` gap disappears with it** |

— **5.20 px of drift between two four-glyph durations** (`0:00` against `4:11`), 13.50 px between
`4:11` and `44:44`, and 35–48 px whenever `duration` is `None`, which `views/collection.rs:349`,
`views/search.rs:412`, `views/search.rs:482` and `features/player/player_view.rs:737` all permit
because `ymapi::TrackSummary::duration` is an `Option` (`packages/ymapi/src/track.rs:24`).

The remedy is unchanged by the correction — a slot whose left edge is fixed pins the control whatever
the digits do — but the *width* of that slot is set by these numbers, so decision 3 now rests on the
right ones.

*Caveat on the measurement:* these are `hmtx` advances summed per glyph, not a CoreText shaping run,
so they ignore kerning and any `liga`/`calt` substitution, and gpui `ceil()`s the shaped width
(`gpui-0.2.2/src/elements/text.rs:417`). Figure kerning in Inter is nil and none of the alternate
features is on, so the numbers should be the layout's to within a pixel — but the whole reason this
decision needed rewriting is that an unchecked measurement was believed, so task 1.1 re-derives them
from the shipped font and task 1.2 confirms the consequence in the running app.

*Considered and rejected: enabling `tnum`.* It is reachable — `FontFeatures` is a public tuple struct
over `Arc<Vec<(String, u32)>>` (`gpui-0.2.2/src/text_system/font_features.rs:8`) and
`Styled::text_style()` (`gpui-0.2.2/src/styled.rs:388`) exposes the `TextStyleRefinement` that
`.font_features(..)` writes into (`.../src/styled.rs:635`). It is nevertheless **not** the fix for
this defect and is not adopted. The complaint is that the *control* moves; the control's position is
pinned by the slot's left edge, which is fixed the moment the slot has a declared width, whatever the
digits inside it measure. Tabular figures would only steady glyph positions *within* the slot — a
different and much smaller quality, worth having on a column of numbers the eye scans vertically, and
worth proposing on its own evidence rather than smuggling in here. It also carries an unverified
dependency: whether the macOS shaper honours the tag through this path has not been measured, and
adopting a typographic change on an unmeasured assumption is exactly what produced the error at the
top of this decision.

### 2. The reservation is a declared constant on the row, not a rule at each call site

`DURATION_SLOT` joins `COVER` and `HEART` (`track_row.rs:19-20`) as a `pub const` with the doc
comment carrying the argument, exactly as `ROW_HEIGHT`'s does. The alternative — asking every caller
to pass a duration, so the element is never absent — was rejected twice over: a query row genuinely
has no duration and the search capability says inventing one is a lie
(`openspec/specs/search/spec.md:355`), and a rule that lives at four call sites is a rule that the
fifth breaks. The widget owns its own anatomy; that is the whole reason `TrailingControl` is a named
enum rather than a free element slot (`track_row.rs:37-43`).

The slot is rendered **unconditionally**; `when_some` chooses only what goes *inside* it. `None`
therefore produces an empty box of declared width instead of no box at all.

### 3. `DURATION_SLOT` is 40 px, set by the widest `mm:ss` the app can render

With proportional figures there is no cell to multiply, so the bound is the widest **string**, and
the widest string the app can put in this slot within the two-digit-minute range is **`44:44` at
34.47 px** — `4` is Inter's widest figure at 7.752 px and that string spends four of them either side
of the colon. Every duration from `0:00` to `99:59` is therefore at most 34.47 px wide, and most are
far narrower (`4:11` is 20.97).

**40 px** is that bound plus 5.53 px, about 16% headroom. The headroom is not padding for its own
sake: it is what absorbs a font substitution if the embedded Inter ever fails to load
(`packages/ui/src/assets.rs:48` treats that as a hard failure today, but a system fallback with
wider figures is the realistic degradation), and it is what keeps `10:00`–`99:59` rows pixel-stable
against the ~1 px of ceiling gpui applies to each shaped run
(`gpui-0.2.2/src/elements/text.rs:417`). 40 is also the same number as `COVER`
(`track_row.rs:19`), which reads well — a fixed 40 box, an elastic middle, a fixed 40 box — but the
test pins the constant to the **font's own advances**, not to `COVER`, because the two agreeing is a
coincidence and a test asserting the coincidence would fail for the wrong reason if the cover ever
resized.

*Alternatives rejected.* **34 px, the bound exactly**: no headroom for a substituted font, and every
`44:44` row would sit flush against the control with no optical gap. **32 px**: narrower than
`99:59` (32.90) and `44:44`, so ordinary long tracks would push the control — which is the defect,
merely rarer. **48 px, wide enough for `444:44` (42.22)**: 13.5 px of dead gutter on every row in the
app for content the catalogue does not contain, and it still bounds nothing, because
`format_duration` (`track_row.rs:195-198`) has no upper limit at all — it just keeps counting
minutes, so no finite reservation is a cap and pretending one is buys only gutter. **Deriving the
constant at runtime by shaping `"44:44"`**: `render` may not ask the text system to measure and then
lay out against the answer, and a per-row shaping call is exactly the per-frame cost
`render-performance` was opened over — the measurement belongs in a test, which is where task 2.2
puts it.

### 4. Past the reservation the slot **grows**; it does not truncate and does not clip

The slot is `min_w(DURATION_SLOT)`, not `w(DURATION_SLOT)`. The boundary is **not** `99:59` and not
even three-digit minutes: it is simply 40 px of shaped text. `99:59` is 32.90, `128:04` is 38.40 and
`100:00` is 38.62 — all inside the reservation, all pixel-stable. Growth begins only where a string
exceeds 40 px, which needs three-digit minutes made of wide figures: `888:88` at 40.58 barely does,
`444:44` at 42.22 clearly does. Such a row renders its duration in full and moves **its own** control
2.22 px left; every other row in the list is unaffected, because flex resolves each row
independently. In a music catalogue that boundary is effectively unreachable — a 7-hour-24-minute
track — which is the point: the reservation is exact for everything the app renders and degrades by
a couple of pixels for what it does not.

*Alternatives rejected.* **Fixed `w` with `overflow_hidden()`** — a clipped duration reads as a
different, wrong duration (`128:0`), which is worse than a moved heart and violates the row's own
rule that what it draws is what it was given. **Fixed `w` with overflow visible** — the text would
paint leftwards over the control, since later siblings paint over earlier ones and there is no
z-index to arbitrate with. **Truncating in `format_duration`** — same lie, further from the layout.
**Widening the reservation to whatever the longest string in the session needs** — that is a
per-list measurement passed down from the caller, which drags list state into a stateless widget
(`openspec/specs/home-feed/spec.md:151` forbids the widget holding any) and makes two lists of the
same tracks disagree.

The guarantee is therefore precisely stated, and the spec deltas state it that way: **every row whose
duration fits the reservation, and every row with no duration, shares one trailing *x*.** A duration
wider than 40 px of shaped text is the only exception, it costs a couple of pixels on that row alone,
and the reason for it is visible in the row itself.

### 5. Right alignment is `justify_end()`, because `text_right()` cannot work here

The slot is `h_flex().flex_none().min_w(DURATION_SLOT).justify_end()` with the duration text as its
child. Flex `justify-content: flex-end` positions the shrink-wrapped text box against the slot's
right edge, which is a box-level decision Taffy makes and which does not depend on how text
alignment is resolved.

`Styled::text_right()` was checked first and does exist — `gpui-0.2.2/src/styled.rs:117-119`, setting
`TextStyleRefinement::text_align` (`.../src/style.rs:339-349`) — but it is inert for this shape, for
the reason recorded in Context: the paint path aligns within the **text element's own** bounds
(`.../src/elements/text.rs:459-476` passing `Some(bounds)`, and `aligned_origin_x` at
`.../src/text_system/line.rs:569-590` computing `origin.x + align_width - line_width`), and a
measured leaf's bounds equal its glyph run (`.../src/elements/text.rs:346-430`). `align_width -
line_width` is zero and the alignment does nothing.

*Alternative considered:* a `v_flex` slot, where the horizontal axis is the **cross** axis and
Taffy's default `align-items: stretch` would widen the text node to the slot, at which point
`text_right()` would genuinely align. Rejected: it makes correct rendering depend on a cross-axis
stretch of a measured node — a subtle property, easily broken by anyone later adding `items_start`
for tidiness — where `justify_end()` states the intent directly. Task 2.3 verifies the rendered
result rather than the mechanism, so a future reader may swap them if the observation still holds.

### 6. The reservation is keyed on the row, not on the trailing control

`TrailingControl::Remove` rows get the slot too. The evidence is that the one surface using them
builds **both** kinds in a single list: `views/search.rs:390-420` maps `SearchHistoryEntry::Query`
to a row with no duration (`:398-400`) and `SearchHistoryEntry::Track` to one carrying
`duration_ms.map(Duration::from_millis)` (`:412`), and both then take
`.trailing(TrailingControl::Remove)` (`:421`). Keying the reservation on the control would leave
history the one list in the app where the trailing control still jumps — and it is the list where
jumping costs most, because the control there **deletes** the row under the pointer rather than
toggling a like.

The cost is an empty ~40 px gutter on a history whose entries happen to be all queries. That is
accepted: it is the same gutter the design already draws on every other list in the app, it makes a
history of mixed entries align, and the alternative trades a cosmetic gap for a destructive
mis-click. The `search` capability's sentence "the column is simply empty" stays true — it is now
empty *and reserved*, which the delta says explicitly.

### 7. The trailing control needs no box of its own, and that is a decision

It is already `flex_none()` around `svg().size(HEART)` with `HEART = px(16.)`
(`track_row.rs:20`, `:359-364`), the size is asserted (`track_row.rs:421`), and both `TrailingControl`
variants render the same 16 px glyph (`track_row.rs:207-220`). Its width cannot vary, so wrapping it
in a declared box would add a constraint that can never bind and a second number that could disagree
with the first. Recorded here rather than left unsaid, because "pin the trailing block" reads like an
instruction to pin both children and only one of them is loose.

### 8. Heart and duration stay siblings; they are not wrapped into one trailing block

A single `h_flex` of declared width holding both children was considered, and it is the tidier
statement of "the trailing block has a width". Rejected on two counts. It changes the row's flex
structure and therefore its gap arithmetic — the `SPACE_M` between control and duration would become
an inner gap and the outer `gap(SPACE_M)` would apply once instead of twice, moving pixels this
change is not authorised to move. And it rewrites `track_row.rs:359-377` wholesale, which is exactly
the region `add-track-like-button` edits (its tasks 4.1–4.2), turning an adjacent-line conflict into
an overlapping one. Reserving the duration alone achieves the same *x* stability with a diff of a few
lines.

## Risks / Trade-offs

- **Every row with a duration moves left, by between 5.53 px (`44:44`) and 19.03 px (`4:11`), and a
  durationless row by the reservation plus a gap, 54 px.** → That is the fix — the drift was
  previously spread across rows and is now collected into one alignment. It is recorded in
  `proposal.md` and in the observation tasks so it is not later reported as a regression.
- **A history of only query rows shows an empty gutter.** → Accepted, decision 6.
- **A duration wider than 40 px still moves its own control.** → Accepted and bounded, decision 4;
  it takes three-digit minutes of wide figures (`444:44`, 42.22 px) to reach, and costs 2.22 px on
  that row. Task 2.3 states the boundary as an assertion on the string rather than leaving it to be
  rediscovered by eye if a podcast surface ever lands.
- **The advances could stop being true** if the bundled Inter is replaced, or if a fallback font is
  substituted when the embedded family fails to load. → Task 2.2 makes the unit test read the
  *shipped* font's own `hmtx` rather than hard-coding a width, so replacing the file moves the
  assertion with it; and a substituted system font with wider figures degrades to the same graceful
  growth decision 4 already accepts, which is what the 16% headroom in decision 3 is for.
- **`debug_selector` is a test-only affordance compiled into a production file.** → It is a no-op
  outside `cfg(any(test, feature = "test-support"))` (`gpui-0.2.2/src/elements/div.rs:713-721`), it
  is one line, and the alternative is a geometry test that cannot exist. `packages/ui` builds it as
  the no-op branch because it never enables the feature.
- **Textual conflict with `add-track-like-button`.** → Adjacent lines in one `render`, resolved by
  landing this change first; the reasoning is in `proposal.md`.

## Migration Plan

Nothing persists, nothing is serialised, no public signature changes, so every step compiles and the
app is coherent at each one:

1. `packages/ui`: the constant and its two unit tests. At this point nothing renders differently.
2. `packages/ui`: the trailing block, plus the `debug_selector`.
3. `packages/desktop`: the headless geometry test.
4. The three spec deltas and the observation pass.

Rollback is reverting the commit.

## Open Questions

- **Should the reservation eventually become a shared right-hand column across surfaces?** The player
  bar draws its own duration from its own code path (`features/player/player_view.rs:219`) and the
  queue panel builds `TrackRow`s (`player_view.rs:730-738`), so two conventions coexist. This change
  deliberately does not unify them: the player bar's geometry is fixed by a different design section
  and touching it would exceed the defect. Worth revisiting if a third surface grows a duration.
