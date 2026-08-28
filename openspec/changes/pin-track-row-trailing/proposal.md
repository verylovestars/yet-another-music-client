## Why

`ui::TrackRow` declares its height and leaves its trailing edge to chance. `ROW_HEIGHT`
(`packages/ui/src/track_row.rs:35`) is stated rather than derived, with fourteen lines of comment
explaining that a windowed list is told each item's height in advance and that a row disagreeing with
its declared size corrupts the scroll extent "with no panic and no warning"
(`track_row.rs:22-34`). The same file then builds the row's trailing edge with no such discipline:
`h_flex` at `gap(SPACE_M)` (`track_row.rs:234`), the activate target at `flex_1().min_w_0()`
(`track_row.rs:246-248`), a `flex_none` 16 px control (`track_row.rs:359-368`), and then
`.when_some(self.duration, ..)` — a duration element that exists only when there is a duration
(`track_row.rs:369-377`). The heart's *x* is therefore whatever is left over, and what is left over
differs from row to row in a list the user scrolls past.

**The duration slot is conditional, and `None` is reachable on every surface that renders the row.**
`duration: Option<Duration>` (`track_row.rs:77`) is fed from `ymapi::TrackSummary::duration`, itself
an `Option` (`packages/ymapi/src/track.rs:24`), at `views/collection.rs:349`, `views/search.rs:482`
and `features/player/player_view.rs:737`; search history goes further and passes
`duration_ms.map(Duration::from_millis)` (`views/search.rs:412`), where a query entry has no
duration at all by design (`openspec/specs/search/spec.md:355`). A row whose duration is `None`
draws no duration element, so its trailing control sits further right by the duration's width **plus
one `SPACE_M`** — between 35 and 48 px of displacement between two adjacent rows.

**The duration text has no fixed width, and Inter's figures are proportional.** An earlier revision
of this document claimed the opposite in bold — that every digit and the colon advance 1344/2048 em,
so `"0:09"` and `"1:24"` were the same width. **That claim was wrong**, and it is recorded here
rather than deleted, because it was wrong in the direction that would have removed a real cause from
the diagnosis. It came from a hand-rolled `cmap` format-4 walk whose `idRangeOffset` arithmetic
returned one constant glyph id for every character, so eleven lookups reported one glyph's advance
eleven times. Read correctly — `packages/ui/assets/fonts/Inter-Regular.ttf`, the family named at
`packages/ui/src/theme.rs:15` and installed at `packages/desktop/src/main.rs:334`, `unitsPerEm`
2048, advances from `hmtx` through the best `cmap` — the figures are:

| glyph | `0` | `1` | `2` | `3` | `4` | `5` | `6` | `7` | `8` | `9` | `:` |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| advance | 1292 | 833 | 1249 | 1265 | 1323 | 1215 | 1270 | 1159 | 1267 | 1270 | 590 |

A span of 833 to 1323 — `1` is 63% the width of `4`. Inter does carry a `tnum` feature in `GSUB`,
but it is opt-in and nothing in `packages/` requests it: `font_features`, `FontFeatures` and `tnum`
all grep to nothing, so the proportional defaults are what render.

So **both** original causes are real. At `TEXT_SMALL`'s 12 px (`theme.rs:85`) the strings measure
`4:11` 20.97, `1:24` 23.41, `3:41` 23.50, `9:59` 25.46, `0:09` 26.04, `0:00` 26.17, `10:00` 31.05,
`99:59` 32.90, `44:44` 34.47, `128:04` 38.40 — so **5.20 px of drift between two four-glyph
durations** (`0:00` against `4:11`) before glyph count enters into it at all, and 13.50 px between
`4:11` and `44:44`. The duration is right-anchored by the row's edge, so every one of those
differences lands on its **left** edge, which is exactly where the trailing control sits. The
few-pixel cases are invisible until pointed out; the durationless case is a control the user misses.

## What Changes

- **The duration becomes a reserved slot rather than a conditional child.** `TrackRow` gains
  `DURATION_SLOT`, a declared trailing width in the same spirit as `ROW_HEIGHT` — a windowed list is
  told the row's height in advance so nothing may move it vertically, and the same argument says a
  control the user aims at may not move horizontally. The slot is rendered on **every** row,
  duration or not, so the trailing control's *x* is a constant within a list.
- **The slot is a minimum, not a cap.** Forty px is the widest `mm:ss` the shipped font can draw
  (`44:44`, 34.47 px) plus ~16% headroom, so it holds every duration the app renders; a string wider
  than that widens its own row's slot rather than being truncated or clipped. `design.md` records
  why, with the alternatives that were rejected.
- **The reservation is keyed on the row, not on the trailing control.** `TrailingControl::Remove`
  rows get it too, because search history mixes duration-carrying track rows with durationless query
  rows in one list (`views/search.rs:390-420`) — the `x` drifts exactly as the heart does.
- **The trailing control itself is not touched.** It is already a 16 px `flex_none` `svg`
  (`track_row.rs:359-364`, `HEART` at `track_row.rs:20`) pinned by an existing assertion
  (`track_row.rs:421`); a second constraint on it would be redundant, and saying so is the decision.
- **Two tests pin the new constant** in `track_row.rs`'s existing `mod tests`
  (`track_row.rs:381-522`), in the shape of `the_declared_row_height_is_the_designed_geometry`
  (`track_row.rs:398`) — one deriving the bound from the **shipped font's own advances** rather than
  from a hard-coded width, so the constant cannot drift from the file it was measured against, and
  one pinning `format_duration`'s output length so a change there fails beside the constant it would
  invalidate.
- **One headless test asserts the geometry rather than the constant.** `gpui::VisualTestContext`
  exposes `debug_bounds(selector)` (`gpui-0.2.2/src/app/test_context.rs:809`) fed by
  `InteractiveElement::debug_selector` (`gpui-0.2.2/src/elements/div.rs:704-711`, recorded during
  paint at `.../div.rs:1799-1805`), and `packages/desktop` already enables `gpui/test-support` as a
  dev dependency (`packages/desktop/Cargo.toml`). So a test in `packages/desktop/src/headless.rs`,
  beside `the_like_control_does_not_activate_the_row` (`headless.rs:3126`), can render a
  duration-carrying row and a durationless row and assert their trailing controls share an *x*. That
  is a test that would actually catch drift; the `-p ui` unit tests cannot, because `packages/ui`
  has no window.

Non-goals, stated because each is a plausible reading of the above and none of them is intended: no
change to `ROW_HEIGHT`, to `COVER`, to the hover treatment, to either callback, or to the like
control's behaviour or colour. No call site changes — `duration(None)` keeps meaning "this row has no
duration", and no caller invents one.

### Conflicts and landing order

`openspec/changes/add-track-like-button/` is in flight and edits the same region. The overlap is
precise:

- **`track_row.rs`, the trailing tail.** That change rewrites the glyph and colour branch and moves
  `.cursor_pointer()` inside the `when_some` (its tasks 4.1 and 4.2, against `track_row.rs:207-227`);
  this change rewrites the `when_some(self.duration, ..)` block immediately below it
  (`track_row.rs:369-377`). Adjacent lines in one `render`, not the same statement — a textual
  conflict, not a semantic one.
- **`specs/home-feed/spec.md`.** Both changes carry a `## MODIFIED Requirements` entry for
  *"ShelfCard and TrackRow are stateless shared widgets that report intent"*
  (`openspec/specs/home-feed/spec.md:151`). Whichever lands second must rebase its delta onto the
  other's text; the two edits are additive and do not contradict.
- **`add-track-like-button`'s own non-goal is this change's guarantee.** It declares "Any geometry
  change" out of scope and its task 4.5 verifies the row's geometry did not move — which is a check
  against a trailing edge that is not yet pinned.

**This change should land first.** It is smaller, confined to one file in `packages/ui` plus one
test in `packages/desktop`, and it removes no requirement. `add-track-like-button`'s tasks are
already stale against the current code — they cite `liked: bool` and `on_toggle_like` at
`track_row.rs:46,57` and a heart at `track_row.rs:207-227`, while the shipped row has
`trailing: TrailingControl` (`track_row.rs:78`), `on_trailing_click` (`track_row.rs:98,180`) and a
control at `track_row.rs:359-368` — so that change needs a rebase pass regardless, and doing it once
against a pinned trailing edge is cheaper than twice. Nothing in this proposal edits that change's
files.

## Impact

**Packages touched:** `packages/ui` and `packages/desktop`. `packages/ymapi` and `packages/audio` are
untouched — no endpoint, no DTO, no audio path.

- **`packages/ui`** — `src/track_row.rs` only: one new `pub const`, one rewritten trailing block, two
  new unit tests, one `debug_selector` on the trailing control. No new token, no new icon, no new
  asset, no builder-API change, so every call site compiles unmodified.
- **`packages/desktop`** — `src/headless.rs` only: one new `#[gpui::test]`. `views/collection.rs`,
  `views/search.rs` and `features/player/player_view.rs` are read for the `None` audit and are not
  edited.
- **Visible change, stated so it is not mistaken for a regression:** every trailing control moves
  **left**, by 5.53 px on a `44:44` row up to 19.03 px on a `4:11` row, and by 54 px on a row with no
  duration. The drift that was spread across the list is collected into one alignment; that is the
  fix, not a side effect.
- **Depends on** nothing unlanded. It modifies three shipped capabilities and adds none.
- **Out of scope:** the row's vertical geometry, the like mutation, cover loading, virtualisation
  (`render-performance` owns it), and any new user-visible string — this change introduces none.
