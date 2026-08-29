## Why

**The design draws a search field on the Collection screen and the app does not render it.**
`ym-app-design.pen`, `Screen - Collection`, node `AQYDs` "Collection Search": a `fill_container`
frame filled `$bg-sunken` at `cornerRadius 18`, `padding [9,14]`, `gap $space-s`,
`alignItems center`, holding the lucide `search` glyph at 15 in `$text-tertiary` and the placeholder
`"Поиск в коллекции"` at 13/normal `$text-tertiary`. Resolved bounds put it at `y 51`, height 34,
between the toolbar (`y 0`, height 32) and the track list (`y 104`) — inside the scroll area, at the
same 21 px inset and the same `fill_container` width as both, separated from each by the scroll
area's own `gap 19`. It is the only element of that screen the app does not draw.

**Without it the Tracks tab is only navigable by scrolling.** The list is the account's whole liked
library — the render-performance measurements were taken at **1370 rows**
(`openspec/changes/render-performance/design.md`) — and the only ways to reach a known track today
are the scroll wheel and the Search route, which searches the *service catalogue*, not the library.
There is no way to answer "is this track in my collection".

**Nothing in the app can answer that with a request, either.** The liked-tracks endpoint takes no
query: the load reads the account, fetches the liked ids, then hydrates metadata in batches
(`openspec/specs/collection-library/spec.md`, "The Tracks tab reads and writes the account's liked
tracks through wrapped endpoints only"), and `LibraryState::Loaded { ids, rows }`
(`packages/desktop/src/model/library.rs:12-25`) already holds every row that has arrived. So the
filter is client-side over rows the app has, which is what the design's field describes — a field
inside the list's own scroll area, beneath that list's toolbar, with no submit affordance and no
result-count line of its own.

## What Changes

- **`packages/ui` gains `FilterField`**, a stateless `RenderOnce` drawing the design's box: `h 34`,
  radius 18, `bg-sunken`, `h_flex gap $space-s, padding [0,14]` (the design's vertical 9 is expressed
  as the declared height, so the row is `items_center` and the box cannot grow with the widget's own
  text metrics), the `search` glyph at 15 in `text-tertiary`, and a `gpui_component` `Input` with the
  buffer owned by the caller. **It is not `SearchField`.** That widget is the Search *route*'s field
  and its geometry is spec'd there — `h 36`, radius-m, glyph 16 `text-secondary`, plus the `⌘K`
  chip (`packages/ui/src/search_field.rs`, `openspec/specs/search/spec.md`). Every one of those
  differs here, and the chip names a chord that does not open this field, so parameterising the
  spec'd widget would put four branches inside it to serve two screens.
- **`CollectionVm` gains observable filter state and one command, `filter_changed`.** No debounce and
  no task: there is no request to schedule, so the 250 ms `SearchVm` pause
  (`packages/desktop/src/viewmodel/search_vm.rs:13-18`) would only delay a local recompute behind the
  keystroke that caused it.
- **The visible set is memoised on the ViewModel, never computed in `render`.** Filtering 1370 rows
  into a fresh `Vec` every frame is the shape this codebase has already measured and forbidden:
  `queue_ids` hands out an `Rc` precisely because copying it per row per frame cost 1.88 million
  string allocations a frame (`packages/desktop/src/model/library.rs:45-61`). The filtered rows and
  their queue ids are recomputed when the filter changes and when the library changes — a batch, an
  unlike, a load, a clear — and handed to `render` as `Rc` clones. With an empty filter the memo is
  the library's own handles, so the common case allocates nothing at all.
- **Matching is a pure model function.** Case-insensitive substring over the row's title and its
  artists, on a query that is trimmed, and with `ё` folded to `е` on both sides — a Russian catalogue
  where `Ёлка` is not reachable by typing `елка` fails at the one thing the field is for. It lives in
  `packages/desktop/src/model/`, so it is unit-testable with no `App`, `Window` or `Context`
  (`AGENTS.md`, "State layering").
- **A filter matches only rows whose metadata has arrived**, because a title that has not been
  fetched cannot be compared to anything. This is stated rather than hidden: the ids are known before
  the rows are, so during hydration the match set grows as batches land.
- **The count and the Play-All pill describe what is on screen when a filter is active.** The
  shipped requirement derives the count from the loaded *ids* and requires it to stay still while
  metadata hydrates. That rule is right with no filter and wrong with one: a pill labelled
  `"Слушать всё"` beside `"128 треков"` above three visible rows would queue 128 tracks the user
  cannot see. With a non-empty filter the count states the matched rows and the pill queues exactly
  those, in the displayed order.
- **A filter that matches nothing is its own state**, distinct from an empty collection and from a
  failure: `"Ничего не найдено"` over `"Попробуйте изменить запрос"`. The field stays rendered — it
  is the only way back — and no retry is offered, because nothing failed.
- **Changing the filter returns the list to the top**, for the reason a tab switch already does
  (`packages/desktop/src/views/collection.rs:181-186`): the list about to render is a different list,
  so the previous offset describes nothing.

## Capabilities

### Modified Capabilities

- `collection-library`: two requirements are **added** — the filter field's placement and geometry,
  and the filtering behaviour — and one is **modified**: *"The track count is derived from the loaded
  collection and agrees with it in Russian"* gains the filtered case. Its Russian agreement rule, its
  teens exception and its stability-during-hydration guarantee are unchanged and restated verbatim;
  what is added is which number the rule is applied to when a filter is active.

## Impact

**Packages touched:** `packages/ui` and `packages/desktop`. `packages/ymapi` is untouched — no
request is added, no endpoint is called and no wrapper changes.

- **`packages/ui`** — new `src/filter_field.rs` and one `lib.rs` re-export. No token, icon or
  geometry change: `AppIcon::Search`, `theme::SPACE_S` and `tokens.bg_sunken` all exist. `SearchField`
  is not edited.
- **`packages/desktop`** —
  - `model/library.rs`: `matches` (the pure predicate) and a `filtered` producing the visible rows and
    their ids from a query.
  - `viewmodel/collection_vm.rs`: a `filter: String`, the memo beside it, `filter_changed`, and the
    memo invalidation on every existing path that replaces the library.
  - `views/collection.rs`: an `Entity<InputState>` and its `InputEvent::Change` subscription, the
    field as part of the windowed list's header item, the visible rows in place of `library.rows()`,
    and the no-matches body. `Collection::new` gains a `&mut Window` parameter, which `main.rs:218`
    already has in scope.
  - `headless.rs`: the filter narrowing the list, the no-match state, the count and queue following
    the filter, and the filter surviving a hydration batch.

**Out of scope, explicitly:** no request is issued for a filter, no history is recorded (that is the
Search route's capability, and this field submits nothing), no keyboard shortcut is bound to it —
`⌘K` opens the Search route and is not re-pointed — the three unimplemented tabs gain nothing, and
the Search route, its field and its spec are not touched.
