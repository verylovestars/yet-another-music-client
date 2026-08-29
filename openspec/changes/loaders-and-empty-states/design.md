## Context

Six surfaces, three loading forms and one empty form, drawn in a framework with no CSS: no
keyframes, no `position: sticky`, no `backdrop-filter`, no z-index, and an SVG pipeline that
keeps only the alpha channel. Every decision below follows from one of those.

## Decisions

### 1. The spinner is a rotated glyph, not drawn geometry

§12.2 specifies a ring: `innerRadius 0.8`, `sweepAngle 270`, `accent`. GPUI's element tree has
no arc primitive — a ring would have to be a rounded div with a border and a masked quadrant,
which cannot express "0.8 of the outer radius" and cannot be one element.

So the arc is an **SVG file** (`icons/loader-arc.svg`), a filled annulus sector, rotated by
`Animation` + `Transformation::rotate(percentage(delta))` — the same construction
`gpui_component::Spinner` uses. Filled, not stroked: `tools/icons/extract.py`'s header records
that GPUI rasterises an SVG into an alpha mask and tints it with the element's text colour, so
a `stroke` with no `fill` rasterises to nothing. The annulus is therefore written as an
outer arc and an inner arc closed into one evenodd path.

**Rejected**: `gpui_component::Spinner` itself. It draws `IconName::Loader`, which resolves
against gpui-component's own asset paths — `ui::Assets` embeds `packages/ui/assets` only
(`assets.rs:9-14`), so that path loads nothing and the spinner would be an empty box. Its
colour would also come from `cx.theme()`, gpui-component's palette, not from `Tokens::accent`.

### 2. The skeleton pulses; it does not shimmer

A shimmer is a gradient translated across a mask. GPUI has no mask and no repeating gradient,
so a shimmer would be an absolutely positioned overlay per bar, and the board's own hint
(`od460`, named "Shimmer Hint") is in fact a spinner and a label, not a shimmer.

The animation is therefore opacity: `Animation::new(2s).repeat().with_easing(bounce(ease_in_out))`
driving `opacity(1.0 - delta * 0.4)`, written **once** in `Skeleton` so no call site can pick a
different period and put two skeletons out of phase on one screen.

### 3. A skeleton row is the row it replaces, to the pixel

`SkeletonList` uses `TrackRow`'s `ROW_HEIGHT` (54), its `SPACE_S` horizontal padding, its
`SPACE_M` gap, its 40 px `radius-s` cover and its `DURATION_SLOT`, **not** the board's card
metrics (`h_flex gap 12, padding [8,0]`, height 56). The board draws its specimen in a 365 px
card with no real rows to agree with; the app draws it in the exact place the real rows will
land, and a skeleton that is 2 px taller than its row makes the list jump on arrival.

This is also why the skeleton is not fed to the windowed lists as items: a windowed list is
told each item's height in advance (`track_row.rs:56-67`), and both `views/search.rs` and
`views/collection.rs` route a *loaded, non-empty* list to the windowed form and every other
state to the plain scrolling column. Loading is one of those other states, so the skeleton
renders in the column and the windowed path is untouched.

### 4. The loading-more footer keeps its declared height

`FOOTER_HEIGHT` is `px(55.)` (`search.rs:110`) and the footer is the windowed list's last item,
so its height is declared, not measured. §12.2's footer is `padding [14,0]` around an 18 px
spinner — 46 px — which fits inside 55 with the row's own centring. The constant does not move,
and the footer's content changes from a bare label to `LoadingLine`.

### 5. The empty state centres itself in a body that is not centred

Every route body is a left-aligned `v_flex` under a header. §12.4's specimen is centred on both
axes inside a 300 px card. `EmptyState` therefore declares `w_full`, `items_center`,
`justify_center` and a **minimum height** of its own rather than `h_full`: `h_full` inside a
`flex_1` scroll column resolves against a parent that is itself sized by content, which
collapses it. The detail line keeps the board's 260 px wrap width, since a detail line that
stretches to a 1100 px window is not the designed shape.

### 6. Home does not get a skeleton, only a spinner

§12.3 draws a shelf skeleton, and the app does not build one. Home is the only card shelf
there is, and `home-feed`'s first requirement says Home "SHALL NOT render an empty, blank or
skeleton-only screen while it waits for data" (`openspec/specs/home-feed/spec.md:8`), with
six designed cards behind that rule — a skeleton would replace real, valid content with its
outline, and an anonymous session would sit on it forever.

So Home keeps its cards and adopts the *other* half of §12.3: the in-flight hint becomes the
spinner beside the words it already had. The skeleton shelf is not built at all rather than
built and left uncalled, and the reason is written where the component would have gone
(`packages/ui/src/skeleton.rs`), so the next person to want one finds the argument instead of
the corpse.

### 7. Three renderings of a failure, and none of them is the empty state

The board gives failure its own icon (`cloud-off`), its own copy and a retry action. The app's
enums already separate the two, so the mapping is mechanical — but two failures are
deliberately **not** promoted to a full-screen empty state:

- `MoreState::Failed` — page *n* failed with pages 1..n-1 on screen. `search.rs:653` already
  documents that this "is emphatically not the whole-screen failure body". It stays a footer.
- `ShelfState::Failed` / `RecentState::Failed` — Home keeps drawing the designed placeholder
  cards behind a notice (`home.rs:408, 625`). Replacing that with an empty state would delete
  content that is still valid.

### 8. Copy is not taken from the board

The board is English and the app is Russian. Every string the six surfaces need already exists
as a `const` beside it, and the copy audit (`views/*::COPY`) enumerates them. Adopting the
components must leave those constants — and the audit lists — intact. Two new strings are
needed and only one is new: `search.rs` gains `"Очистить запрос"` for the empty state's clear
action, and the failure detail `"Проверьте подключение и попробуйте ещё раз"` moves from
`search.rs` into `copy.rs` as `CONNECTION_HINT`, because Collection and Playlist now draw the
same sentence and `copy.rs` is where a string more than one surface renders lives.
