## Context

`Артисты` is the last of the Collection tabs that still draws `"Раздел ещё не готов"`
(`packages/desktop/src/views/collection.rs:788-797`, gated by `CollectionTab::is_implemented`,
`packages/desktop/src/model/collection.rs:42-44`). The placeholder was accurate: `yandex-music`
0.7.0 has no liked-artists endpoint at all, only `collection/sync` returning bare ids and a per-id
`artists/{id}` with no batch form. `collection-sync-library` supplies both halves — the ordered
`liked_artist_ids` and one `ArtistSummary { id, name, cover_uri }` per id — so the only thing left
for this change is the body.

There is a second, harder constraint. The design draws the tab's content as a *grid* of the same
142-wide artist card the Overview shelf uses, and the number of those liked artists is a service
response, which `render-performance` says must be windowed. But a grid is not a list: windowing it
means knowing the column count, and the column count is a function of a width nobody has measured
yet at the moment the item sizes must be handed to `v_virtual_list`. Most of the decisions below
are about that.

### Evidence: the design's canvas and the app's shell are the same width

The design draws `Screen - Collection` in a 1100 × 720 window with a 1001-wide Content Card, and
draws the Liked card inside it at 959. The shell's own numbers reproduce both exactly:

| Term | Source | Value |
|---|---|---|
| Window | `packages/desktop/src/main.rs:68` | 1100 |
| Shell left inset | `main.rs:370`, `theme::SPACE_XS` | 7 |
| Nav rail | `packages/ui/src/theme.rs:49` `NAVBAR_WIDTH` | 72 |
| Rail → outlet gap | `main.rs:381`, `theme::SPACE_S` | 10 |
| Shell right inset | `main.rs:371`, `theme::SPACE_S` | 10 |
| **Chrome total** | | **99** |
| **Content card** | 1100 − 99 | **1001** — the design's Content Card |
| Scroll-area inset ×2 | `packages/ui/src/page.rs:32` `BODY_PADDING_X` = 21 | 42 |
| **Body width** | 1001 − 42 | **959** — the design's Liked Card |

At 959, six 142-wide cards at `space-l` gaps occupy 6 × 142 + 5 × 21 = 957; seven would need 1120.
Six columns is therefore not a number copied off the canvas — it is what the app's own tokens
produce at the design's window size, and the same formula narrows the grid honestly when the window
does.

## Goals / Non-Goals

**Goals.** Fill the `Артисты` tab with the account's liked artists in the designed card and the
designed grid; window it by row so per-frame work does not grow with the collection; give it the
four non-grid states the rest of the app already has; and leave the card inert, visibly and
structurally, because there is nowhere for it to go.

**Non-Goals.** An artist screen, and therefore any activation, hover or cursor on the card — that is
a future `artist-screen` change. Following or unfollowing an artist from the grid (no wrapped
endpoint, and `add-track-like-button`'s rule is that a control is drawn exactly when it does
something). A filter field or a sort order: the design draws neither on this tab. Paging — the
snapshot returns every liked id in one response, so there is no next page to ask for. Fetching the
ids or the summaries: this change issues no request at all.

## Decisions

### 1. The grid reads `LibraryVm` and owns no state of its own

`Collection` gains a `LibraryVm` handle beside its `CollectionVm`, reads it in `render` — which is
what subscribes the page to it — and calls `ensure_loaded` when the tab becomes `Артисты`.
`ensure_loaded` is idempotent by `collection-sync-library`'s own requirement, so a tab switch back
and forth costs nothing, and the Overview tab having already loaded the snapshot means this tab is
populated on its first frame.

*Alternative rejected — proxy the artists through `CollectionVm`.* `CollectionVm` is the liked-track
list's ViewModel and `liked-tracks-screen` is in the middle of moving that logic out of it; adding a
second, unrelated state machine to it now would be adding to a type that is being emptied. Two
ViewModels read by one view is the shape `Collection` already has for `SessionVm` and `LikesVm`.

*Alternative rejected — the grid fetches its own artists.* The Overview shelf and this tab would
then hydrate the same ids twice, on two schedules, and disagree for a frame. One owner, two readers.

The grid needs to answer "the summary for id *x*", not "the *n*th summary", because ids and
summaries arrive on different schedules and a per-id `artists/{id}` fan-out completes out of order.
`collection-sync-library`'s `artists: HydrationState<ArtistSummary>` is the interface this change
relies on; if it exposes only a parallel `Vec`, the grid needs a by-id lookup added there rather
than an index map rebuilt here every frame.

### 2. The column count is a pure function in the model layer

`packages/desktop/src/model/grid.rs`, framework-free:

```
columns(available: Pixels, card: Pixels, gap: Pixels) -> usize   // ((available + gap) / (card + gap)).floor().max(1)  — shared with the albums/playlists tabs
rows(ids: &[u64], columns: usize) -> ...     // the ordered partition, no id dropped or duplicated
```

Both are unit-testable with no `App`, no `Window` and no `Context`, which is where the six-at-1100
and the three-at-760 checks live. `max(1)` is not defensive padding: at the 760 minimum window the
formula gives 3, but a future narrower minimum must degrade to a one-card row rather than to a
division producing zero rows and a grid that renders nothing.

### 3. The available width comes from the viewport minus a declared chrome, not from measurement

`v_virtual_list` derives its item count from the size vector it is handed, so the row partition must
be known *before* the element tree is built. GPUI resolves layout after `render` returns; there is
no measured width available at that moment.

So `Collection::render` takes its `window` (today `_window`, `collection.rs:339`) and reads
`window.viewport_size().width`, subtracting a `SHELL_CHROME_WIDTH` constant declared in `main.rs`
next to the layout that produces it, plus `2 × BODY_PADDING_X`. The constant is pinned by a test
that recomputes it from `SPACE_XS + NAVBAR_WIDTH + SPACE_S + SPACE_S`, so moving any shell token
without moving the constant fails a test rather than silently mis-columning the grid.

*Alternative rejected — `canvas` or a deferred measurement.* Both give the true width, one frame
late; the first frame after every resize would lay out at the previous column count and visibly
reflow. The arithmetic above is exact, and the test is what keeps it exact.

*Alternative rejected — `flex_wrap`.* A wrapping flex would compute the columns for free and would
also lay out every card in the collection, which is the thing `render-performance` forbids. Wrapping
and windowing are mutually exclusive here, and windowing is the requirement.

### 4. The windowed item is a row, and the row gap lives in the item heights

One `v_virtual_list` whose items are rows of up to `columns` cards, inside `windowed_route_page`
(`packages/desktop/src/views/page.rs:44-56`) — the framing variant that exists so a self-scrolling
body is not nested in a scrolling one, which in GPUI would apply one wheel delta twice.

A windowed list has no flex `gap`, so the 21 px between rows goes into the declared heights. The
existing memo takes exactly the shape this needs (`packages/desktop/src/windowed.rs:60-92`):

```
item_sizes.get(&[ARTIST_CARD_HEIGHT], rows.len().saturating_sub(1), ARTIST_CARD_HEIGHT + SPACE_L, &[])
```

— the first row as a leading item at the bare card height, every later row one card plus the gap it
carries above itself, and the row element applying that gap as its own top padding. The horizontal
inset and bottom padding go on the list (`.px(BODY_PADDING_X).pb(BODY_PADDING_BOTTOM)`), as
Collection's track list already does (`collection.rs:432-434`), so the list's scrollbar sits at the
card's edge rather than inside the inset.

`ARTIST_CARD_HEIGHT` is 115: an 88 px cover, `SPACE_S` = 10, and a 12/1.35 name line whose 16.2 is
declared as the next whole pixel, 17. It is a constant pinned by a test against those three, for the
same reason `TOOLBAR_HEIGHT` is (`collection.rs:47-55`): a windowed list is told its item heights in
advance, and a two-pixel disagreement is a grid that drifts as it scrolls.

### 5. `ArtistCard` has no activation API, rather than an unused one

`ShelfCard` takes an optional `on_activate` and draws a cursor and a hover response exactly when one
is set (`packages/ui/src/shelf_card.rs:96-125`). That is the right rule when *some* callers activate
the card. Here no caller can: `Route` has no artist variant (`packages/desktop/src/model/route.rs:8-30`)
and `ContextRef` is `Playlist | Album` (`packages/ymapi/src/recent.rs:15-21`). So `ArtistCard` is a
separate `RenderOnce` with no handler field at all — not `ShelfCard` with the handler left `None`.
An unused parameter is an invitation; an absent one is a statement. `artist-screen` adds
`on_activate` to this widget when it has a route to hand it, and every call site gains the behaviour
at once.

`collection-overview-tab` also creates `packages/ui/src/artist_card.rs`, for the Overview shelf's
row of six, and draws the identical card — 142 wide, 88 px cover at radius 44, name 12/500 centred.
It is one widget with two callers, so whichever change lands first writes the file and the second
reuses it unchanged rather than adding a near-duplicate.

### 6. Two GPUI traps the card inherits from `ShelfCard`, both already paid for once

*The circle needs a clip, and the clip is square.* `ObjectFit::Cover` returns bounds larger than the
box on one axis for non-square artwork and `Img::paint` paints at exactly those bounds, so without
`overflow_hidden()` a wide cover is drawn over the neighbouring card. GPUI's `ContentMask` is one
`Bounds` and nothing else, so the mask stops the bleed and rounds nothing — the radius on the `img`
itself is what rounds it. `shelf_card.rs:127-198` records the whole finding; the only difference
here is that the radius is 44 on an 88 px box, which is a circle.

*The text column must state an absolute width.* `w_full()` is `relative(1.)`, and a percentage under
a loaded image's aspect ratio collapses the column to one glyph per line
(`shelf_card.rs:200-240`, established by experiment against the running app). The name column takes
`.w(CARD_WIDTH)` and `.truncate()` — the same one-line clip `TrackRow` uses at `track_row.rs:595`.

There is no `with_loading` and no `with_fallback`: an errored `Img` paints nothing, so the
`cover_placeholder` fill behind it already *is* the empty, loading and failed state, all three at
once and with no branch.

### 7. `CoverSize::Artist`, even though it resolves to the same `WxH` as `Bar`

`cover.rs`'s doctrine is one variant per slot that draws a cover, each naming the smallest offered
size that covers that slot at 2× (`packages/ymapi/src/cover.rs:20-60`). An 88 px circle is 176
device px, and the smallest named size over it is `200x200` — which is what `Bar` also resolves to.
Adding `Artist` therefore changes no byte on the wire and no cache key, and is purely a naming
decision: reusing `Bar` would mean an artist grid resolving its covers through a variant documented
as "the 52 px square the player bar draws", and the next person to retune the player bar's size
would silently retune this grid. A variant costs one match arm.

`collection-overview-tab` says it adds nothing to `ymapi`; its shelf should adopt `CoverSize::Artist`
once this change lands, so the same card in two places asks for one URL and shares one decoded
bitmap in the cover cache.

### 8. `TEXT_SMALL_MEDIUM`, because 12/500 is not in the ramp

The design's artist name is 12/500. `theme.rs:107-109` has `TEXT_SMALL_STRONG` (12/600) and
`TEXT_SMALL` (12/400) and nothing between. Rounding to either would be picking a weight the design
did not, on the app's most repeated small label; adding the scale is one line and the ramp is
already this granular at 13 (`TEXT_BODY_STRONG` / `TEXT_BODY_MEDIUM` / `TEXT_BODY`).

### 9. The skeleton is one row of circles, and it is the first caller §12.3 ever had

`skeleton.rs:180-192` records that the board's shelf skeleton was deliberately *not* built, because
Home — the app's only card shelf — is forbidden from rendering one. This grid is the first surface
with no designed content to draw while it waits, so `SkeletonArtistRow` gets built now, for a real
caller, out of the `Skeleton` and `pulse` primitives that were left for exactly this.

One row, at the grid's own column count, in the place the first row of cards will land: an 88 px
round block over a name bar per column, the whole row under a single `pulse` so neighbouring blocks
cannot drift out of phase. It claims one row and not a viewport-full, for the same reason
`SKELETON_ROWS` is six and not "as many as fit": the answer may be two artists, and a skeleton that
filled the body would be claiming a length nobody knows yet.

### 10. The body moves to its own module; `collection.rs` does not grow

`views/collection.rs` is already 1013 lines and three sibling changes are editing it. The grid's row
builder, the card mapping and the four states go in `packages/desktop/src/views/artists_grid.rs`,
and `collection.rs`'s `body` (`:779`) gains one arm that delegates to it — the same split
`views/track_menu.rs` already is.

The tab also needs its own scroll handle. `reset_scroll` (`collection.rs:324-335`) is deliberately
the only place any offset is written, so that a hydration batch or an unlike cannot move a list; the
grid's `VirtualListScrollHandle` joins the two already there and inherits that property, and its
four callers stay a tab switch, a session change, a retry and a filter change.

### 11. Ordering against the sibling changes

This change is written to apply after `collection-overview-tab`, which decides where the tab row
lives and removes `Треки`. If it lands first instead, the only adjustment is that its `Артисты` arm
sits beside the existing `Треки` one and `render`'s `has_rows` guard — which hardcodes
`CollectionTab::Tracks` on purpose (`collection.rs:353-362`) — is left exactly as it is, because a
second implemented tab must not silently inherit the track list's toolbar and filter field. That
hardcoding is what makes the two orders both safe.

The delta is ADDED-only. `collection-overview-tab` rewrites the tab set and modifies the
`An unimplemented tab is never presented as an empty collection` requirement; this change modifying
it too would produce two conflicting deltas against one requirement in changes that must be
independently applicable. Its `Артисты` clause is superseded by this change's requirements once both
have landed, and the archiving step drops that tab from it.

## Risks / Trade-offs

- **The column count is computed from a constant that could drift out of step with the shell.** →
  `SHELL_CHROME_WIDTH` is pinned by a test that recomputes it from the four tokens that produce it,
  so the drift is a red test rather than a right-clipped card.
- **Hydration is one `artists/{id}` request per liked artist — there is no batch endpoint.** A large
  collection is a long fan-out. → That cost belongs to `collection-sync-library`, and the grid is
  built not to wait on it: cells hold their place from the moment the ids land and fill in
  individually, so the grid is usable while the tail is still arriving and nothing reflows when it
  does.
- **An inert card may still read as clickable to someone who expects it to be.** → It is inert
  *visibly*: no cursor change, no hover fill, nothing that responds to the pointer. The affordance is
  absent rather than dead, which is the same line `playlist-screen` took with its `More` button and
  its like count.
- **`packages/ui/src/artist_card.rs` is created by two changes.** → Identical card, one file;
  whichever lands first writes it and the second reuses it. Named here and in
  `collection-overview-tab`'s proposal so the collision is expected rather than discovered in a
  merge.
- **A resize re-partitions the rows, so the scroll offset now points at a different artist.** → Kept
  deliberately: the offset is in pixels on a handle the view owns, and the alternative — anchoring on
  the first visible id across a re-partition — is bookkeeping for a case a desktop user hits by
  dragging a window edge. The grid stays where it was in pixels, which is what every other list in
  the app does.
- **Windowing a six-across grid buys less than windowing a list.** A 300-artist collection is 50
  rows, not 300 items. → The rule is not about the saving in the median case: the length is a service
  response, and `render-performance` applies to every such length rather than to the ones that turn
  out large. The row partition is also what makes the skeleton, the empty row and the loaded row
  agree on their geometry, which a wrapping flex would not.

## Open Questions

- Does `collection-sync-library`'s `artists: HydrationState<ArtistSummary>` answer a lookup **by
  id**? The grid needs it (decision 1). If it exposes only an ordered `Vec` of what has arrived, the
  lookup belongs there, not rebuilt per frame here.
- Does `LibraryVm` report snapshot failure and artist-hydration failure as one state or two? The
  spec's failure state covers both with one copy line and one `"Повторить"`; if the ViewModel
  distinguishes them, `retry` must still be the single command that recovers either.
