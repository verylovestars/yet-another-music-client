## Context

Every fact in this section was read out of the tree or the vendored crates, and every one is checkable by the command or the citation beside it.

### The build configuration

- **There is no `[profile.*]` section anywhere in the workspace.** The root `Cargo.toml` is 20 lines: `[workspace]`, `[workspace.dependencies]`, nothing else. Neither `packages/desktop`, `packages/ui`, `packages/ymapi` nor `packages/audio` declares one. There is no `.cargo/` directory and so no `config.toml`. Verify: `grep -c '^\[profile' Cargo.toml packages/*/Cargo.toml` returns 0 for every file, and `ls .cargo` fails.
- So `cargo run -p desktop` is `opt-level = 0` for the workspace **and for `gpui`, `gpui-component` and `taffy`**. Cargo ignores `[profile.*]` in a non-root manifest, so the root manifest is the only place a profile can be declared.
- The workspace has a fourth member, `packages/audio`, which `openspec/config.yaml`'s context paragraph does not list. Nothing in this change touches it, but the profile change affects it like every other crate.

### The measurements, and the two traps that made three of them wrong

Same scenario unless stated: a scroll-wheel burst over the Collection `Треки` tab, signed in, 1370 liked tracks loaded, macOS `sample`.

| build | main-thread samples | prepaint+layout | taffy `compute_layout` | footprint |
| --- | --- | --- | --- | --- |
| debug | 3705 | 2757 (74%) | 2314 (62%) | 444 MB, peak 598 MB |
| release | 4040 | **not 0 — see trap 1** | 36 (0.9%) | 180 MB |

Debug Home, same burst, ~10 widgets: 2982 main-thread samples, 1530 (51%) prepaint+layout, 1299 (44%) taffy. Fewer than 100 debug samples were in painting on either route.

**Trap 1 — symbolisation. A subsystem reading zero may be inlined, not absent.** An earlier revision of this document recorded `prepaint+layout = 0` for release and reasoned from it that layout is free once optimised. It is not. `prepaint_as_root` is **inlined at `opt-level = 3`**, so its work surfaces under other symbols — `layout_as_root` (242 samples) and `TaffyLayoutEngine::compute_layout` (204). Layout in release is *small*, not *absent*. No conclusion in this document rests on that zero, and any future profile that reports a suspiciously round zero for a subsystem that must be doing work should be treated as a symbol-resolution question first.

**Trap 2 — `sample`'s per-thread totals include parked time.** The same revision read "4040 of ~5000 samples" as ~80% main-thread occupancy and built an open question around it. That is not what the number means. Broken out on a release Home scroll, the main thread showed 4081 samples of which **3714 were blocked** — 3244 in `CAMetalLayer nextDrawable` (waiting for a drawable, i.e. vsync back-pressure) and 465 in `mach_msg` — leaving **367 running, 9.0%**. A thread parked on the display link looks identical to a thread doing work if you only read the total.

**Every share quoted anywhere in these documents is therefore a running share.** A thread total is not an occupancy figure, and treating one as such invented a phantom problem that survived two revisions.

Real frame times, from gpui's own instrumentation rather than from a sampler — `ZED_MEASUREMENTS=1` makes gpui print per-frame draw duration:

| scenario | frames | mean | p95 | draw occupancy |
| --- | --- | --- | --- | --- |
| Home scroll, debug | 297 | 10.05 ms | 14.06 ms | 70.5% |
| Home scroll, release | 365 | 2.34 ms | 4.65 ms | 20.3% |

What all of this establishes:

- The dev profile multiplies frame cost by about **4.3×**, and Home still keeps up at 10.05 ms mean.
- Layout dominates the debug profile and is minor in release. The 62% is a fact about `opt-level = 0` builds of generic-heavy layout code, not about the shape of the element tree.
- The release main thread on Home is **9.0% running**, not 80% busy. There was never an unexplained 80%.

What it does **not** establish:

- That a build-profile change fixes anything a user complained about. 4.3× on a page already inside budget is comfort, not a remedy.
- Anything at all about the Collection route's frame time, which was measured separately and is where the real defect was — next section but one.

### Element count explains almost none of the debug layout cost

`packages/ui/src/track_row.rs:119-206` builds exactly nine layout nodes per row: the row `h_flex`, the activate `h_flex`, the cover `div`, the meta `v_flex`, the title `div`, the artist `div`, the like `h_flex`, the heart `svg`, and the duration `div`. At 1370 rows the `Треки` body is about 12,330 nodes, all of them laid out every frame including the ~1350 scrolled out of view.

Home builds on the order of 100 nodes — a hero, two chips, a shelf of six `ShelfCard`s, and a fixed `DESIGNED_ROWS` recent list.

A 123× difference in node count produced a 1.78× difference in taffy samples (2314 vs 1299). Taking Home's 1299 as an upper bound on the fixed per-frame cost, **at most `(2314 − 1299) / 2314 ≈ 44%` of Collection's debug layout time is attributable to list length**, and the remaining 56% is paid whatever the list contains. This is arithmetic on the numbers in the table, and it is why virtualisation cannot be sold on the 62%: even in the profile where layout dominates, list length is a minority of it.

This is also an open question rather than a solved one — see the last section. A large fixed per-frame layout cost on a ten-widget screen is itself unexplained.

### No virtualisation exists, and exactly one element scrolls

- `grep -rn 'uniform_list\|UniformList\|VirtualList\|virtual_list\|ListState' packages/` returns **zero hits**. Nothing in the workspace windows anything.
- `grep -rn 'overflow_y_scroll' packages/` returns **exactly one hit**: `packages/ui/src/page.rs:145`, inside `PageContent`. Every scrolling surface in the application is that one element, parameterised by a route id and a `ScrollHandle`.
- `PageContent` (`packages/ui/src/page.rs:138-153`) is `v_flex().id(..).flex_1().min_h_0().w_full().overflow_y_scroll().track_scroll(&handle).gap(BODY_GAP).px(SPACE_L).pb(SPACE_L)`. Its doc comment states the reason the handle is passed in rather than owned: GPUI drops the element state of an element it did not render last frame, so the route's own handle is where the offset lives across navigation.
- `route_page` (`packages/desktop/src/views/page.rs:11-28`) is the only constructor of it, and gives every route a `PageHeader` above a `PageContent`.

### The list inventory

Every site that builds children from an iterator, and what decides its length:

| site | length decided by | bounded? |
| --- | --- | --- |
| `views/collection.rs:320-348` — `Треки` rows | the account's liked tracks | **no** — 1370 today |
| `features/player/player_view.rs:635-645, 695` — queue panel | whatever was queued | **no** — 1369 after play-all |
| `features/search/search_bar.rs:126-154` — results | the service's search response | **no** — undeclared page size |
| `views/home.rs:265` — shelf cards | the landing response, sliced to a design row | yes |
| `views/home.rs:278, 382` — placeholder shelf and recent | `const` tables in the file | yes |
| `views/collection.rs:143` — tab row | `CollectionTab::ALL`, four | yes |
| `main.rs:188` — navbar | `Route::IN_NAVBAR` | yes |
| `views/settings.rs:409, 553` — setting rows, theme segments | `const` tables | yes |

Three unbounded lists, and the split is clean: a list is unbounded exactly when a service response decides its length.

### The queue panel is a defect, not just slow

`packages/desktop/src/features/player/player_view.rs:628-701`. The panel is `div().absolute().bottom(..).right(..)` around a `v_flex().id("queue-panel").w(QUEUE_PANEL_WIDTH).p(..).rounded(..).bg(..).border_1().overflow_hidden()` — and `.children(rows)` at line 695, where `rows` is built at 635-645 from **every** entry in `PlayerVm::queue()`. There is no scroll container, no `max_h`, and no cap.

`PlayerVm::load_queue_metadata` (`viewmodel/player_vm.rs:650-671`) fetches metadata for `self.queue.upcoming().to_vec()` — all of it, in one batch request, with no cap. So after `"Слушать всё"` over 1370 liked tracks, opening the panel requests 1369 titles and then lays out 1369 rows inside a panel clipped by `overflow_hidden()`. Rows past the clip are laid out, then discarded, and cannot be reached: `overflow_hidden` is not a scroller. Whatever the profile says, this is wrong on its own terms.

### The cause: 32.70 ms per frame from one line — found, measured, fixed

This was the whole problem, and no profile in the first three passes named it. It is recorded here in full because the *shape* of it is the lesson: a build-independent, quadratic, invisible cost that every percentage-based reading of a profiler missed.

`model/library.rs:16-23` already holds `ids: Rc<[String]>` and `rows: Rc<[TrackSummary]>`. So `views/collection.rs`'s `vm.library().clone()` in `render` is **two refcount bumps and is not a problem** — `LibraryState` derives `Clone` over two `Rc`, not over 1370 tracks. The model layer was written carefully. **No task may propose changing that line.**

The problem was at the call sites, and there were five:

- `views/collection.rs:136` — `let ids: Vec<String> = library.ids().to_vec();` in the toolbar, feeding the `"Слушать всё"` pill. One deep copy of 1370 `String`s per frame.
- `views/collection.rs:221` — `let ids = ids.clone();` in the pill's handler. One more.
- `views/collection.rs:308` — the same `to_vec()` again in the body, converting the shared `Rc<[String]>` into an owned `Vec<String>` and throwing away the sharing the model provides. One more.
- `views/collection.rs:326` — `let queue = ids.clone();` **inside the `.map` over rows**, so every row's activation closure captured its own full copy. 1370 more.
- `features/player/player_view.rs:208` — `let queue: Vec<_> = vm.queue().to_vec();` deep-copied every queued `TrackSummary` and all of its strings, every frame, **whether or not the queue panel was open**.

All five existed for one reason: `PlayerVm::play_queue` took `ids: Vec<String>` by value, so every call site had to own one. Total on the Collection path: **1373 copies of a 1370-element `Vec<String>` per frame ≈ 1.88 million `String` allocations**, on every frame `render` ran — which while scrolling is every frame.

A standalone benchmark of exactly that pattern — 1370 rows, 1,879,640 allocations per render, 40 frames, `black_box`, warmed up:

| variant | `-O3` | `-O0` |
| --- | --- | --- |
| deep copy, as shipped | **32.70 ms/frame** | 44.58 ms/frame |
| refcount, the fix | **0.003 ms/frame** | — |
| per-row `format!` calls, for scale | 0.289 ms | — |

Roughly **13,000×**, at 17.4 ns per `String` allocation. And **quadratic in row count**: 100 rows → 0.258 ms, 700 → 8.56 ms, 1370 → 32.70 ms, 2000 → 69.69 ms.

Three things about that table matter more than the headline number:

1. **It is build-independent.** 32.70 ms optimised against 44.58 ms unoptimised — a factor of 1.4, where layout differs by 60×. Every reading that framed the problem as "the debug profile is slow" was looking at the wrong axis. A 32.7 ms floor per frame in a *release* build, against a release Home frame of 2.34 ms.
2. **It is quadratic**, so it was invisible at small scale and catastrophic at the test account's size. A developer with 100 liked tracks would measure 0.258 ms and find nothing wrong.
3. **The per-row `format!` calls are 113× cheaper than the id copying** (0.289 ms against 32.70 ms) and are **not worth touching**. Stated explicitly so that nobody optimises `format!("liked-{}", track.id)` later believing it matters. It does not.

**This is fixed and landed separately**, as a bug fix rather than a design change: `Queue` and `PlayerVm::play_queue` take `Rc<[String]>`, `LibraryState::queue_ids()` hands out a shared handle beside the existing read-only `ids()`, `PlayerVm::queue()` returns `Rc<[TrackSummary]>` instead of a slice the caller had to own, and all five sites are refcount bumps. Six tests pin it on `Rc::ptr_eq` and `Rc::strong_count` rather than on behaviour, because a copying accessor renders identically and differs only in cost — which is precisely how this survived review in the first place.

`features/search/search_bar.rs` was audited for the same pattern and is **clean**: `SearchState::Results` already holds `Rc<[TrackSummary]>`, with a comment recording why.

### The memory figures are resolved and benign; no memory claim is made

An earlier revision justified virtualisation partly on footprint. **That justification is withdrawn, and the underlying figures turned out to be benign.**

Two separate findings, and neither supports a memory argument for anything:

1. **The growth is transient graphics memory, fully reclaimed.** The route-churn footprint is GPU/Metal surface memory, not Rust heap. It is returned on idle — 185.6 MB → 77.3 MB with the region count roughly halved — and across the same churn the Rust heap's `MALLOC_SMALL` actually **decreased**. So: not a leak, not the rows, not a font atlas, and nothing a view-layer change is responsible for.
2. **The original +236 MB / +326 MB magnitude did not reproduce.** Re-run on both surviving binaries, twelve Home↔Collection round trips now show **+0.5 MB RSS** with the same ~+96 MB of benign graphics growth — the same +0.5 MB that Home↔Settings showed all along. The discrepancy against the original measurement is recorded as **unexplained session variance** and is **explicitly not credited to the allocation fix**, which at zero rows loaded is a no-op: the fix removes copies proportional to row count, and the churn measurement had no rows.

The original figure was in any case taken with **zero rows loaded**, so it was never evidence about list length. This document therefore claims **no memory win it can prove**. Windowing rests on the measured frame time in the next section, on bounded node count, and on headroom.

### Element count, measured after the defect was removed

Every layout claim before this one was made while the allocation defect was still in the tree, which is why two of them were withdrawn. This is the first taken with it gone. Debug build, signed in, 1369 rows loaded:

| screen | rows | mean frame | fps |
| --- | --- | --- | --- |
| Collection | 1369 | **830.70 ms** | **1.2** |
| Home | 4 | 10.08 ms | 99.2 |

The first frame after opening Collection was a single **941 ms**. `sample` over the main thread, 4482 samples: **50.3% blocked** in `mach_msg2_trap`, **~49% running**. Of the 2099 samples inside gpui's own frame-duration measure:

| frame component | samples | share of frame |
| --- | --- | --- |
| `prepaint` / `layout_as_root` | 1897 | **90.4%** |
| `taffy::compute_layout` | 1668 | **79.5%** |
| paint | 78 | 3.7% |

So about **80% of a Collection frame is Taffy laying out the full tree**, the allocation cost has left the profile entirely, and Home at 4 rows is unchanged. That is element count, and it is what windowing removes.

**Caveat that bounds the claim:** gpui's `measure` wraps draw *and* present, so 830.70 ms is not pure CPU — a frame that waits on the display is inside that number. This is why the `sample` running/blocked split is quoted beside it rather than instead of it, and why the 90.4% and 79.5% figures are stated as shares *of the measured frame* rather than as shares of CPU. The 82× gap between 830.70 ms and Home's 10.08 ms is far larger than any present-wait could account for, so the direction is not in doubt; the magnitude is a frame-time figure and should be quoted as one.

Two things follow that are worth stating because earlier revisions got them wrong in both directions:

- **Windowing is now justified on measured frame time**, not only on a node count and a headroom argument. 830.70 ms against 10.08 ms, with 90.4% of the frame in prepaint/layout, is the number.
- **It was still right not to claim windowing would fix the original freeze.** It would not have: the original freeze was 32.70 ms per frame of allocation, build-independent, and windowing does not touch allocation. Two separate defects on one screen, and the profile could not see the second until the first was gone. That is the whole reason this document is structured as a diagnosis rather than a remedy.

### What `gpui` 0.2.2 and `gpui_component` 0.5.1 actually provide

Read out of `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`.

**`gpui::uniform_list`** — `gpui-0.2.2/src/elements/uniform_list.rs:21-27`:

```rust
pub fn uniform_list<R>(
    id: impl Into<ElementId>,
    item_count: usize,
    f: impl 'static + Fn(Range<usize>, &mut Window, &mut App) -> Vec<R>,
) -> UniformList where R: IntoElement
```

- Uniform height is a **hard precondition**. `measure_item` (:650-673) renders exactly one item — index 0 by default (:44) — and lays it out at `MinContent`. Content height is `item_height * item_count` (:346); each visible row is positioned at `item_height * ix` (:479) and force-laid-out at `AvailableSpace::Definite(item_height)` (:488). A row that wants a different height is squeezed or leaves a gap, and the scroll extent is silently wrong. There is no error.
- It sets its own `base_style.overflow.y = Overflow::Scroll` (:32) and so **owns its scrolling**.
- Its closure receives `&mut App`, not `&mut Context<V>`. `cx.listener` is therefore unavailable inside it. `gpui_component`'s own table works around this with `cx.processor(..)` (`gpui-component-0.5.1/src/table/state.rs:1325`).
- `UniformListScrollHandle`'s public API (:130-234) is **item-index only** — `scroll_to_item` and friends; `logical_scroll_top_index` is `#[cfg(any(test, feature = "test-support"))]`. Pixel offset is reachable only through the `pub` tuple field and `pub base_handle`. Worse, `ScrollHandle`'s index-based readers (`top_item`, `logical_scroll_top`, `bounds_for_item`, `children_count`) all read `child_bounds`, which only `Div::prepaint` populates (`div.rs:1373-1381`) and `uniform_list` never does — so they return index 0 / `px(0.)` / `None` / 0 for a uniform list.
- Default `ListSizingBehavior::Auto` requests layout with no children (:294-297): in a parent that does not grant a height it collapses to zero.

**`gpui::list`** — `gpui-0.2.2/src/elements/list.rs:24-27` — supports variable heights via a `SumTree` of measured items, but requires a retained `ListState` on the view that must be told about every mutation through `splice`, `splice_focusable` or `reset` (:244-278), and `measure_all` (:236) measures every item on first layout.

**`gpui_component::list::List`** — a full delegate-driven widget, not an element. Its sole constructor takes `&Entity<ListState<D>>` (`src/list/list.rs:681`), and `ListState<D>` **implements `Render`** (:570), `Focusable` (:557) and `EventEmitter<ListEvent>` (:569). It bundles selection state, `escape`/`enter`/`up`/`down` key bindings registered globally in `init()` (:28-36), right-click secondary selection (:479-485), click-to-confirm on every row (:465-477), an `Entity<InputState>` search field constructed unconditionally whether or not the list is searchable (:96-97), empty/initial/loading renderings, and `load_more` pagination. Despite sitting on a variable-size element it is uniform-height by construction: its `RowsCache` measures one item and replicates that size for every row (`src/list/cache.rs:15-19, 182-192`).

**`gpui_component::v_virtual_list`** — `gpui-component-0.5.1/src/virtual_list.rs:132-143`:

```rust
pub fn v_virtual_list<R, V>(
    view: Entity<V>,
    id: impl Into<ElementId>,
    item_sizes: Rc<Vec<Size<Pixels>>>,
    f: impl 'static + Fn(&mut V, Range<usize>, &mut Window, &mut Context<V>) -> Vec<R>,
) -> VirtualList where R: IntoElement, V: Render
```

- **Per-item sizes**, one `Size<Pixels>` per item, prefix-summed to origins (:405-415); each item is laid out at `AvailableSpace::Definite` on the scroll axis (:705-714). The cross-axis dimension is ignored and measured from the first item (:127-128).
- The closure receives **`&mut Context<V>`**, so `cx.listener` and `Entity::update` work inside it exactly as they do in an ordinary `render`.
- `VirtualListScrollHandle` (:41-44) has `From<ScrollHandle>` (:46), `AsRef<ScrollHandle>` (:54) and **`Deref<Target = ScrollHandle>`** (:74), so `offset()` and `set_offset()` — the pair `PageContent` already relies on — are directly available.
- Visible-range search is a linear cumulative scan over the size vector (:631-669), so it is O(n) per frame in item count, not O(log n).
- One axis, fixed at construction. `item_sizes.len()` **is** the item count (:196).

**`gpui_component::scroll::Scrollbar`** is generic over a `ScrollbarHandle` trait (`src/scroll/scrollbar.rs:58-68`) implemented for `ScrollHandle` (:71), `UniformListScrollHandle` (:85), `gpui::ListState` (:100) and `VirtualListScrollHandle` (`virtual_list.rs:60`). All four candidates can carry a scrollbar; nothing is lost either way.

### GPUI constraints that shape this design

- **Scroll listeners are bubble-phase and do not stop propagation.** `paint_scroll_listener` (`div.rs:2403-2453`) registers at `:2417`, guards on `phase == Bubble && hitbox.should_handle_scroll(window)` (:2418), and mutates the offset at `:2446`. Nothing between those lines calls `stop_propagation`. `should_handle_scroll` is a containment test. So a self-scrolling list nested inside an `overflow_y_scroll` ancestor gets **both** handlers applying the same delta on one event. This is the single hardest constraint in this change.
- **There is no `position: sticky`.** A toolbar cannot be pinned by the framework; it either scrolls with the content or is a sibling outside the scroller.
- **There is no z-index** — paint order is child order. The queue panel is a later sibling, which is the whole of why it paints above the bar; nothing in this change may reorder it.
- **There is no backdrop filter.** Every surface here stays a flat fill.
- **`svg()` rasterises to an alpha mask** tinted by the element's own computed `text_color`, and paints nothing without one. The heart inside `TrackRow` sets its own colour and must keep doing so when the row moves into a windowed list — the windowing element is not a style ancestor that would supply it.
- **A flex child that must shrink needs `min_w_0`.** `TrackRow`'s meta column has it (`track_row.rs:138, 160`). Pinning the row's height must not disturb that.
- **No transitions or animations.** Nothing here fades in as it enters the window; a row appears laid out or not at all.
- **Reading an entity in `render` is the subscription**, and mutation without `cx.notify()` is silent. A windowed list's row-builder closure runs during the frame and is subject to "render is a pure function of state" exactly as `render` is: it may not mutate or notify.
- **Element state is keyed by `ElementId`** (`div.rs:2568-2575`) and dropped when the element is not rendered. Any scroll offset that must survive navigation lives on a handle held by the view, never in element state.

## Goals / Non-Goals

**Goals:**

- Name where the release build's main-thread time goes, with evidence, before any remedy in this change is accepted as sufficient.
- Make each route's per-frame layout-node count a function of its viewport rather than of the data behind it, for every list whose length a service decides.
- Remove the counted per-frame allocations on the Collection row path.
- Decide the dev-profile question by measurement, and record both the benefit and the cost.
- Leave every user-visible pixel and every user-visible string exactly as it is. This change is invisible except in a profile.
- Keep the scroll-position guarantees `page-header` and `collection-library` already ship: one position per route, preserved across navigation, reset on tab switch, undisturbed by a metadata batch or an unlike.
- Keep the workspace's zero-warning baseline.

**Non-Goals:**

- Any redesign, any new feature, any new copy. If this change introduces a user-visible string it has gone wrong.
- Remote image loading. Still unowned, still out of scope; covers stay flat tints.
- Audio work. `packages/audio` is not entered.
- Any `ymapi` change. No endpoint is added, removed or rewrapped.
- Reducing `TrackRow`'s nine nodes by redesigning the row. The row matches design §4.3 and the design is authoritative; nine nodes for a row with a cover, two text lines, an icon and a duration is not extravagant.
- Incremental or cached element trees, retained-mode rendering, or any change to how GPUI rebuilds elements. Out of our hands.
- Threading work off the main thread beyond what the diagnosis section may reveal as necessary. If the diagnosis finds main-thread I/O, fixing it is a follow-up change with its own evidence, not a line item here.
- Making the debug build as fast as the release build. Not achievable and not the standard.

## Decisions

### The change names the cause before it prescribes the cure

This is the most useful entry in this document, and it is the only one that earned its place by being wrong three times.

`tasks.md` section 1 is diagnosis, it has acceptance criteria, and every remedy section states that it may not be marked complete while section 1 is open. Each diagnostic result carries a written implication: what it would mean, and which remedy it would license or invalidate.

The history, because the sequence is the argument:

| pass | what it said | what was wrong with it |
| --- | --- | --- |
| 1 | 62% of the main thread is in `taffy::compute_layout` on a 1370-row list ⇒ the element tree is too big, virtualise it | True of the debug profile only. Release puts taffy at 0.9%. |
| 2 | Release makes layout vanish ⇒ the fix is `[profile.dev]` | The vanishing was **symbolisation** (trap 1). And a profile tweak cannot fix a build-independent cost. |
| 3 | Release still shows ~80% main-thread occupancy ⇒ an unexplained cost dominates | The 80% was **parked time** (trap 2). Running share was 9.0%. The unexplained cost did not exist. |
| 4 | A `Vec<String>` copy inside the row loop costs 32.70 ms/frame, optimised, quadratic in row count | Held. It was the cause, and it was never visible as a *percentage* of anything. |

Four passes, three reversals, and the cause was one line that no percentage-based reading would ever have surfaced — because the allocation cost is spread across `malloc` and `memcpy` frames attributed nowhere interesting, is nearly build-independent, and only becomes dominant at a library size no developer's own account reaches.

Three transferable rules come out of that, and the spec delta states each as a requirement:

1. **State the build profile.** A share measured at `opt-level = 0` is a fact about that build, not about the code.
2. **Report running shares, not thread totals.** A thread parked on the display link is indistinguishable from a busy one in a total.
3. **Do not reason from a zero.** A subsystem that must be doing work and reports none has been inlined, not eliminated.

*Alternative considered — specify the remedies and treat profiling as a verification step at the end.* Rejected, because that is what nearly happened, twice. Verification at the end tells you whether what you built helped; it does not stop you building the wrong thing. Passes 1 and 2 would each have shipped a substantial, invisible-benefit change.

*Alternative considered — hold the whole change until the diagnosis lands, and write nothing.* Rejected at the time on the ground that some remedies were justified regardless, and vindicated: the queue panel is a correctness defect independent of any profile, and the allocation defect was counted rather than inferred — which is exactly why it was the one finding that survived. What was withheld was never the specification but the *claim of sufficiency*, and withholding it is what kept passes 2 and 3 from shipping.

### The dev profile is developer comfort, not a remedy

Two earlier revisions of this document made the profile section the headline. Both were wrong, and the correction is worth keeping because the reasoning that produced the error is seductive.

The workspace has no `[profile.dev]`, so `cargo run -p desktop` — the command in `openspec/config.yaml`, the command the user actually runs — builds `taffy`, `gpui` and `gpui-component` at `opt-level = 0`. Those crates are generic-heavy: layout is a tree walk over deeply monomorphised code with per-node closures, and unoptimised nothing inlines, every `Copy` wrapper round-trips through memory, and every iterator adaptor is a real call. The 62% is what that looks like in a profiler. The standard configuration for GPUI/Bevy-class applications keeps dependencies fast and workspace crates debuggable:

```toml
[profile.dev]
opt-level = 1

[profile.dev.package."*"]
opt-level = 3
```

**It is worth adopting, and it is not a fix for anything a user reported.** Measured: the dev profile multiplies frame cost about **4.3×** (Home scroll, 10.05 ms mean debug against 2.34 ms release), on a page that **already keeps up** at 10 ms. And it does essentially nothing to the cost that actually mattered — the allocation defect was 32.70 ms optimised against 44.58 ms unoptimised, a factor of **1.4**. A profile tweak applied to that would have taken a 44.58 ms frame to 32.70 ms and left the app just as broken, while appearing to be a 27% win.

That is the trap, stated plainly: **optimising the build makes every cost smaller, so it always looks like progress, and it never distinguishes a cost worth removing from one worth keeping.** It is the one remedy guaranteed to show an improvement no matter what is actually wrong.

So the section stays, framed as comfort, with its costs still measured because adopting it should still be evidence-led:

- **Clean-build time goes up.** Every dependency is built at `opt-level = 3` on a cold cache, including `gpui`, `gpui-component` and the whole `tokio`/`reqwest` graph. Paid once per dependency version rather than per edit, but the first build after adopting, and every `cargo clean`, is slower. The task measures cold and warm separately, because warm is the number that affects the working day.
- **Debuggability of dependency frames drops.** At `opt-level = 3`, frames inside `gpui` and `taffy` inline and variables optimise out. Workspace crates at `opt-level = 1` keep their own frames and line numbers but permit some inlining.
- **Tests run optimised.** `cargo test` uses the `test` profile, which inherits from `dev`. Normally an improvement, but a bug that only manifests unoptimised would hide. `overflow-checks` stays at the `dev` default of `true`.

*Alternative considered — `[profile.dev] opt-level = 0` with only `[profile.dev.package."*"] opt-level = 3`.* The conservative split: dependencies fast, our code maximally debuggable. A legitimate outcome, and the task is written so it can be chosen. `1` is proposed because `packages/ui` and `packages/desktop` hold the element-builder chains, which are the same deeply-generic code as the framework.
*Alternative considered — a separate `[profile.dev-fast]` and `cargo run --profile dev-fast`.* Rejected: it makes the fast path opt-in, and it fragments the build cache across two profiles, doubling `target/` for no benefit.
*Alternative considered — tell the user to run `cargo run --release`.* Rejected as a non-remedy. It costs the ability to debug the app, makes every edit a full optimised rebuild, and answers "the app I develop against stutters" with "stop developing against it". Note also that it would **not** have fixed the real defect: 32.70 ms per frame is a release number.
*Alternative considered — `debug = false` / `debug = 1` and `split-debuginfo` tuning.* Excluded from scope: a compile-time optimisation, not a runtime one. Recorded as the obvious follow-up.

### Virtualisation is justified by measured frame time, bounded node count and headroom — not by the 62%, and not by memory

What windowing buys, after two of the original justifications were withdrawn and a better one was measured:

1. **Measured frame time.** Collection at 1369 rows renders at **830.70 ms a frame (1.2 fps)** against Home's **10.08 ms (99.2 fps)** at 4 rows, with **90.4% of the frame in `prepaint`/`layout_as_root`** and **79.5% in `taffy::compute_layout`**. Paint is 3.7%. This was taken *after* the allocation defect was removed, so it is not confounded by it. It is the strongest justification in this document and the only one measured on the real screen.
2. **A per-frame element count bounded by the viewport.** The `Треки` body builds ~12,330 layout nodes, of which the ~180 in view are the only ones that can be seen. Windowed, the count is a function of window height. This holds in debug and release alike, because it is a statement about what is *built* rather than about what building costs — which is why it survived every reversal in the measurement history while the timing claims did not.
3. **Headroom.** 1370 is one test account. The node cost is linear in library size with no ceiling, and at 10,000 tracks the failure mode is not "slower" — it is 90,000 layout nodes per frame and a metadata fetch of 10,000 titles.

**Withdrawn — memory.** An earlier revision cited 444 MB debug / 180 MB release. That footprint reproduces with **zero rows loaded**, so it was never about list length, and it has since been identified as **transient GPU/Metal surface memory reclaimed on idle** while the Rust heap *shrank* across the same churn. The original churn magnitude did not reproduce either. Windowing has no memory claim, and this document makes none.

**Withdrawn — the 62%.** A property of the dev profile, and in any case node count explains at most 44% of even that. Note that the *replacement* figure, 79.5%, is a different measurement of a different thing: taken on the real screen, after the confounding defect was gone, and stated as a share of the measured frame rather than of a thread total.

What windowing does **not** buy, stated so it is never re-claimed: **it is not what unblocked the original freeze.** That was 32.70 ms a frame of allocation, build-independent, and windowing does not touch allocation. There were two defects on one screen, and the profiler could not see the second until the first was removed — which is the entire argument for structuring this as a diagnosis rather than a remedy, and the reason this decision was correct to hold its timing claim back until it had one.

*Alternative considered — do nothing about the lists and rely on the profile change.* Rejected on the headroom point and on the queue panel. A profile change makes an unbounded cost cheaper per unit; it does not bound it. And it does not make rows below `overflow_hidden` reachable.
*Alternative considered — cap the lists instead of windowing them: render the first 200 rows and a "show more" control.* Rejected. It is a user-visible change to a shipped screen, it needs copy this change has promised not to add, and it makes the count in the toolbar disagree with the list beneath it. Windowing is invisible; a cap is a feature.
*Alternative considered — reduce `TrackRow` from nine nodes to five by collapsing the nesting.* Rejected: it fights the design's own structure (§4.3), and the two nested `h_flex`es exist for a stated behavioural reason — `track_row.rs:131-134` records that a single clickable row would fire both the activate and the like handler on one click, and that occluding the heart would drop the row's hover fill. Undoing that to save four nodes trades a correct interaction for a fraction of a minority of a cost the measurements say was never the problem.

### `gpui_component::v_virtual_list`, not `gpui::uniform_list` and not `gpui_component::list::List`

Three candidates were read in full. `v_virtual_list` wins on three independent counts, and the first is decisive.

**1. Per-item sizes keep the toolbar inside the scroll area.** `collection-library` ships the requirement that the toolbar is the first child of the scroll area and *"scrolls out of view with the content above the list"*, and design §5 draws it that way. A uniform-height element cannot hold it: the toolbar is not row-height, and `uniform_list` force-lays every item at the one height it measured. Keeping the requirement with `uniform_list` would mean pinning the toolbar outside the scroller as a sibling — a visible behavioural change to a shipped screen, contradicting §5, and re-creating the pinned-header shape that §9 explicitly removed. `v_virtual_list` takes one `Size<Pixels>` per item, so the toolbar is item 0 with its own height and the requirement survives untouched.

**2. The closure receives `&mut Context<V>`.** `v_virtual_list`'s builder is `Fn(&mut V, Range<usize>, &mut Window, &mut Context<V>) -> Vec<R>`; `uniform_list`'s is `Fn(Range<usize>, &mut Window, &mut App)`. Collection's rows route two callbacks each through `cx.listener` today (`views/collection.rs:337, 342`). With a `Context<V>` they keep doing exactly that, and `app-state`'s "user interaction routes through a command" needs no restatement. With `&mut App` they cannot: the row builder would need `cx.processor(..)` — which is how `gpui_component`'s table does it (`src/table/state.rs:1325`) — or hand-rolled `Entity` captures. Workable, but it rewrites the callback plumbing on every windowed list for no gain.

**3. `VirtualListScrollHandle` dereferences to `ScrollHandle`.** It has `Deref<Target = ScrollHandle>` (`virtual_list.rs:74`) plus `From` and `AsRef`, so `offset()` and `set_offset()` are directly available — the same pair `PageContent` uses today, which is what makes the scroll-position decision below a small one. `UniformListScrollHandle` exposes only item indices publicly; pixel access needs its `pub` tuple field, and its inherited index readers are actively broken for a uniform list because `child_bounds` is never populated (`div.rs:1373-1381`).

*`gpui_component::list::List` rejected, and it is not close.* Its sole constructor requires an `Entity<ListState<D>>`, and `ListState<D>` implements `Render` (`src/list/list.rs:570`). `app-state` requires that a ViewModel not implement `Render` and that `packages/ui` contain no ViewModel; adopting `List` means introducing a `Render` entity that is neither a view nor a ViewModel, plus a delegate whose every method signature names `Context<ListState<Self>>` and which would have to hold the domain data. On top of that it arrives with behaviour nobody asked for: global `escape`/`enter`/`up`/`down` key bindings registered in `init()` (:28-36) that would collide with the app's own, selection state, right-click secondary selection, click-to-confirm on every row, an `Entity<InputState>` search field constructed unconditionally even when the list is not searchable (:96-97), and `load_more` pagination. And it does not even deliver the variable heights its underlying element supports — its `RowsCache` measures one item and replicates that size for every row (`src/list/cache.rs:182-192`), so it is uniform-height anyway. It is a picker widget; we need a windowing element.

*`gpui::uniform_list` rejected on point 1, not on quality.* It is the better-tested element, it is in the framework rather than the component library, and its visible-range maths is O(1) against `v_virtual_list`'s linear cumulative scan (`virtual_list.rs:631-669`). If `v_virtual_list` proves unsound in use, `uniform_list` is the fallback, and the price of falling back is written down: the toolbar leaves the scroll area, `collection-library`'s toolbar scenario changes, and the row callbacks move to `cx.processor`.

*`gpui::list` (the variable-height `SumTree` element) rejected.* It supports variable heights, which would also solve point 1, but it requires a retained `ListState` on the view that must be told about every mutation via `splice` / `reset` (`list.rs:244-278`). Every metadata batch, every unlike and every tab switch becomes a mutation that must be mirrored into list state, and forgetting one is a silent corruption of the scroll extent — exactly the class of failure `AGENTS.md` warns about. `measure_all` (:236) would additionally measure all 1370 items on first layout, which is the cost we are removing. `v_virtual_list` derives its item count from `item_sizes.len()` (:196), so the size vector *is* the state and there is nothing to keep in sync.

### Row height must be pinned and the text must stop wrapping, before anything is windowed

`v_virtual_list` lays each item out at `AvailableSpace::Definite` on the scroll axis from the size we declare (:705-714). If a row's real height disagrees with the declared one, the row is squeezed or gapped and the scroll extent is wrong — silently, with no error.

`TrackRow` is uniform in practice today: a `flex_none` 40 px cover sets the row's content height, the two text lines are fixed type scales, and the padding is `py(SPACE_XS)`. But **nothing pins it**, and one thing can break it: the title `div` (`track_row.rs:163-168`) and the artist `div` (:169-174) have no `truncate()`. The meta column has `overflow_hidden()` (:162), which clips but does not stop the text laying out on two lines first. A title long enough to wrap makes that row taller than every other, and a windowed list built on a single declared height would corrupt from that one row onward.

So the row's height becomes an explicit constant on the widget, and the title and artist lines become single-line and truncating. This is a precondition, sequenced before any windowing task, and it carries its own verification: a unit test asserting the declared constant equals the geometry the design specifies, and a manual check with a deliberately long Russian title.

*Alternative considered — declare each row's size by measuring it.* Rejected: measuring 1370 rows to find out how tall they are is the cost being removed. The point of a declared size is that it is declared.
*Alternative considered — leave the row alone and let `v_virtual_list` handle the variance by giving each row its own measured size.* Rejected for the same reason, and because it is not what the element does — it consumes sizes, it does not produce them.
*Alternative considered — `truncate()` only, without pinning the height.* Rejected as half a guarantee. Truncation removes the known way to break uniformity; an explicit height makes uniformity checkable and makes the next change that touches the row fail loudly instead of quietly.

### `PageContent` gains a non-scrolling mode; it is not replaced and not forked

This is the hardest constraint in the change, and it comes from `div.rs:2403-2453`: GPUI's scroll listener is bubble-phase, guards only on hitbox containment, and never calls `stop_propagation`. A self-scrolling list inside `PageContent`'s `overflow_y_scroll` would therefore receive one wheel event and apply the delta **twice** — once in the list, once in the ancestor. Nesting is not merely redundant; it is broken.

So `PageContent` becomes two modes on one widget:

- **Scrolling** — `overflow_y_scroll` + `track_scroll`, byte-for-byte what it is today. Home, Settings and every route with a design-bounded body keep it and are untouched by this change.
- **Framing** — the same `flex_1`, `min_h_0`, `w_full` and clipping, with no `overflow_y_scroll` and no `track_scroll`, hosting exactly one self-scrolling child that fills it.

The contract `page-header` states — gap 19, padding [0,21,21,21], clipped to its own bounds, filling the remaining height, a stable per-route scroll identity that two routes never share — holds in both modes. In framing mode the padding moves onto the windowed list (`v_virtual_list` has `.paddings(..)`, which is how `gpui_component::list` applies its own at `src/list/list.rs:544`) and the gap is carried in the declared item sizes rather than by a flex `gap`. That is a mechanism change, not a guarantee change, which is why `page-header`'s requirement is restated at the mechanism and left alone at the guarantee.

`route_page` gains the corresponding variant. Every existing caller keeps the current signature and the current behaviour.

*Alternative considered — nest the windowed list inside the existing scroller and give it `ListSizingBehavior::Infer` so it sizes to content.* Rejected twice. It double-scrolls, per the above. And `Infer` makes the element grow to its full content height, so the outer scroller scrolls a full-height list — which defeats windowing entirely, because the whole point is that the element is viewport-sized and paints a range.
*Alternative considered — replace `PageContent` outright with a windowing-only version and migrate every route.* Rejected: Home, Settings and the short bodies have design-bounded content, no need for windowing, and non-uniform children that a windowing element would need declared sizes for. Migrating them would mean declaring a size for every heterogeneous block on every screen — enormous work, new silent-corruption surface, zero benefit.
*Alternative considered — a separate `VirtualPageContent` widget beside `PageContent`.* Rejected: two widgets owing the same `page-header` contract is two places for that contract to drift. One widget with two modes has one place to check, and the mode is visible at the call site.
*Alternative considered — keep `overflow_y_scroll` on `PageContent` and have the windowed list not scroll, driven instead from the ancestor's `ScrollHandle` offset.* Rejected: `v_virtual_list` reads its own tracked handle to decide the visible range, and there is no supported way to drive its range from a foreign offset. It would mean reimplementing the element.

### The route's scroll position is a pixel offset, saved and restored exactly as today

`page-header` requires that two routes never share a scroll position and that each route's position is independent. `collection-library` requires the offset to reset on a tab switch, to survive a metadata batch and an unlike, and to reset on a reload.

All of that is preserved without inventing anything, because `VirtualListScrollHandle` derefs to `ScrollHandle` (`virtual_list.rs:74`): the view holds the handle, `offset()` reads the position and `set_offset(Point::default())` resets it — the same call `views/collection.rs:95` makes today. Clamping is applied on the following prepaint rather than at the call, and the y component is negative going down; neither is new.

What is deliberately **not** used is the index-based API. `scroll_to_item` on either handle is a different operation — it reveals an item, it does not restore a position — and for `uniform_list` the inherited index readers are broken outright because `child_bounds` is never populated. Pixels are the only representation that round-trips.

*Alternative considered — save and restore a `(item_index, offset_within_item)` pair, as `gpui::list`'s `ListOffset` does.* Rejected as a change with no motivation here. It is the better representation when item sizes change between save and restore, which for a fixed-height row list they do not. Pixels keep the existing code path.
*Alternative considered — promote the scroll offset onto `CollectionVm` so it survives the view being destroyed.* Rejected: it contradicts `app-state`'s "View layer holds no domain state" reading that a scroll handle is exactly the render-local state a view may hold, and `PageContent`'s doc comment already records why the handle lives on the view. It would also change observable behaviour — the offset would survive a sign-out that clears the library — which this change has no licence to do.

### The queue panel is bounded because it is wrong, not because it is slow

The panel lays out every upcoming row inside `overflow_hidden()` with no scroller (`player_view.rs:695`, container at :659-670). Rows past the clip are laid out, discarded and unreachable. `load_queue_metadata` (`player_vm.rs:650-671`) fetches every upcoming id with no cap to feed it.

The panel gets a bounded height and real scrolling, so every row it fetches is reachable and the rows it lays out are the ones it can show. The fetch gets a cap consistent with what the panel can present.

This is separable from the Collection work and stands on correctness alone: it would be worth doing if the app rendered at 1000 fps.

*Alternative considered — window the panel with `v_virtual_list` like Collection's list.* Held as the option, not the default. The panel's rows are `TrackRow`s and so will be uniform once the row is pinned, but a panel a few rows tall does not need windowing to be bounded — a `max_h` plus a scroller bounds it, and a cap on the fetch bounds the data. Windowing a surface that can only ever show a handful of rows is machinery without a payoff. If the cap turns out to be large, the element is already chosen.
*Alternative considered — leave the fetch uncapped and only fix the rendering.* Rejected: the fetch is a request for 1369 titles to populate a panel showing eight of them. The rendering defect and the fetch are the same mistake at two layers.

### Shared collections cross into commands by refcount — LANDED SEPARATELY

**This decision is implemented and is not this change's work.** It is retained because it is the cause the whole document was searching for, and because the rule it established binds every future row loop.

`PlayerVm::play_queue` took `Vec<String>` by value, so all five call sites had to own one — four in `views/collection.rs` (136, 221, 308, and the per-row 326) and one in `features/player/player_view.rs` (208, deep-copying every queued `TrackSummary` per frame whether the panel was open or not). Measured at **32.70 ms per frame optimised**, quadratic in row count, ~13,000× the refcount alternative.

What landed:

- `Queue` holds `ids: Rc<[String]>`; `Queue::new` takes it by handle.
- `PlayerVm::play_queue` takes `Rc<[String]>`.
- `LibraryState::queue_ids() -> Rc<[String]>` was added **beside** the existing `ids() -> &[String]`, not in place of it: reading a length or asserting membership should not need a handle, and handing the list to the player should not need a copy.
- `PlayerVm::queue()` returns `Rc<[TrackSummary]>` instead of a slice the caller had to own to end the borrow.
- `PlayerVm::queue_tracks` is `Rc<[TrackSummary]>`.

Six tests pin it, and they assert on `Rc::ptr_eq` and `Rc::strong_count` rather than on behaviour. That choice is the point: a copying accessor renders identically and differs only in cost, which is exactly how this shipped and survived review. One of them takes the handle 1000 times and asserts a strong count of 1002 — the shape of the per-row loop, proven to allocate nothing.

`features/search/search_bar.rs` was audited and is clean: `SearchState::Results` already holds `Rc<[TrackSummary]>` with a comment recording why.

**Not worth doing, measured:** the per-row `format!("liked-{}", track.id)`, `track.title.clone()` and `track.artists.clone()` cost 0.289 ms per frame against the id copying's 32.70 ms — **113× cheaper**. `TrackSummary`'s fields are `String` (`packages/ymapi/src/track.rs:9-16`) so they are real allocations, but they are not a problem and no task proposes touching them.

What remains for **this** change is one item, and it exists only because windowing introduces it: the size vector `v_virtual_list` consumes is `Rc<Vec<Size<Pixels>>>` with one entry per item, and rebuilt in `render` that is a 1370-element allocation per frame. It is derived from the row count and one constant height, so it is cached where the row count changes and cloned as an `Rc` per frame.

`app-state`'s "Render stays cheap" said to avoid "expensive computation and unnecessary allocation", which nothing can fail. It gains three falsifiable rules: no per-item clone of a whole-collection container, shared collections crossing a command boundary by refcount, and per-frame derived data proportional to the collection cached rather than rebuilt.

*Alternative considered — have each row capture only its own index and read the queue from the ViewModel at click time.* Cleaner still, and not rejected on merit — deferred, because it changes what the queue *is*: today it is the list as it was when the row was built, and reading at click time makes it the list as it is when clicked. Those differ if an unlike lands between. `collection-library` pins the queue to "the current list order" and changing which instant that means is a behavioural change. Recorded as the follow-up; a test now pins the build-time semantics so the change would be deliberate.
*Alternative considered — leave the copy and rely on the allocator.* Rejected, and the measurement is why: 17.4 ns per `String` allocation is what a good allocator already looks like. 1.88 million of them is 32.7 ms regardless.
*Alternative considered — make `TrackSummary`'s fields `SharedString` or `Rc<str>` so the per-row clones are free too.* Rejected on measurement: 0.289 ms, 113× smaller than the defect that mattered. It would touch `packages/ymapi`'s public shape for a cost nothing has shown to matter.

## Risks / Trade-offs

- **This change is no longer where the performance win is.** The win was the allocation defect, and it has landed. What remains is a bound against future growth plus one correctness fix. → Accepted and stated rather than disguised. The risk is that a reader skims the numbers in Context and concludes windowing delivered the 32.70 ms; every section that could be misread that way says otherwise explicitly.
- **`v_virtual_list` is `gpui_component`'s own element, not the framework's.** It is younger and less exercised than `gpui::uniform_list`, and its visible-range search is a linear cumulative scan (`virtual_list.rs:631-669`) rather than O(1) arithmetic. At 1370 items a linear scan per frame is nothing; at 100,000 it is a per-frame O(n) walk, which is a strange thing to introduce into a change about bounding per-frame cost. → Accepted at current scale, recorded here so it is not rediscovered. `uniform_list` is the named fallback and the price of falling back is written into the decision.
- **A declared row height that disagrees with the rendered row corrupts the list silently.** No panic, no warning: rows squeeze or gap and the scroll extent drifts. → Mitigated by pinning the height on the widget, truncating both text lines, sequencing that work before any windowing task, and a unit test that ties the declared constant to the design's geometry. It remains the most dangerous edit in the change.
- **Truncation is a visible change to a shipped widget, in a change that promises none.** A long Russian title that wraps today will end in an ellipsis instead. → Deliberate, and the honest reading is that it is a fix: the meta column already has `overflow_hidden()`, so a wrapped second line is clipped mid-glyph today. Truncation replaces an accidental clip with an intentional one. Called out because "no visual change" is claimed elsewhere and this is the exception.
- **Two scroll mechanisms will coexist.** Some routes scroll through `PageContent`, one scrolls through a windowed list. A future route author can pick the wrong one, and the failure mode for nesting them is a double-scroll that looks like a sensitivity bug rather than a structural error. → Mitigated by keeping both modes on one widget so the choice is a named argument at the call site, and by a spec requirement stating that a self-scrolling body is never nested inside a scrolling one.
- **The profile change makes the first build after adoption slower, and every `cargo clean` slower — for a comfort benefit only.** → Measured rather than asserted, and the warm incremental cycle measured separately because that is the number that affects the working day. The framing is now comfort, so a poor cold-build result is sufficient reason to drop it entirely.
- **Optimised dev builds hide bugs that only appear unoptimised, and flatter every performance measurement taken under them.** `cargo test` inherits from `dev`. → `overflow-checks` stays at the `dev` default of `true`. The measurement hazard is the more serious one and is stated as a requirement in the spec delta: optimising the build reduces every cost, so it always looks like progress and never discriminates.
- **Windowing changes what a `#[gpui::test]` can see.** A headless assertion that walks the rendered tree for a row now finds only the windowed range, so an existing test that assumes all rows are present would pass or fail for the wrong reason. → The tasks name the tests to re-express, and the new assertions are about the *bound* rather than about a specific row's presence.
- **Nothing here can be verified by a snapshot.** There is no pixel testing in the repo, and the whole change is supposed to be invisible. → Geometry and copy are verified by named manual checks in `cargo run -p desktop`; bounds, scroll semantics and allocation shape are verified headlessly and by `grep`; the performance claim is verified by re-running the profile with a stated target.
- **`packages/audio` and a live playback session are in the profiled scenarios but out of the change's scope.** If the diagnosis implicates the audio path, this change can name it and must not fix it. → Explicitly a non-goal; the finding would open its own change with its own evidence.

## Open Questions

- **Why does debug route-switching cost 61.2% running CPU with 2000 taffy samples?** Twelve route switches on the debug build: **61.2% running** — the largest genuine running-CPU figure left in the matrix — with 2000 `taffy::compute_layout` samples. Diagnosed as far as **whole-view reconstruction on every navigation**: the entire view tree is rebuilt and re-laid-out per switch. It is **unrelated to row count** — the Collection had **zero rows loaded** during the measurement — and it is therefore **unaffected by virtualisation**. Characterised as a **navigation hitch, not a sustained freeze**: the cost is one-off per switch rather than per frame while interacting. This is the one remaining CPU item worth attention, and nothing in this change addresses it.
- **Why does a ten-widget screen spend 1299 debug taffy samples?** Home's ~100 nodes cost 56% of what Collection's ~12,330 nodes cost. A large per-frame layout cost independent of how much there is to lay out. Candidates worth eliminating: a full-tree layout pass every frame regardless of what changed; layout running more than once per frame (`Root`'s overlay layer and the deferred-scroll paths each take second passes); text measurement or font shaping attributed into the layout tree. No remedy here addresses it. Note that this is a *debug* figure, and release Home is 2.34 ms a frame — so it may be entirely a dev-profile artifact and nothing more.
- **What is the actual page size of the search response?** `YMApi::search` (`packages/ymapi/src/client.rs:229-238`) wraps `SearchOptions::new(text)` and takes the tracks the response carries; no limit is passed and none is documented. Windowing search is correct by the rule whatever the number is, but whether it is 20 or 2000 decides whether it is a real improvement or a formality. Not verified against a live service.
- **What cap should the queue panel's metadata fetch take?** It currently asks for every upcoming id. Any cap beats none, but the right number depends on how much of the queue the panel is meant to be a view of — which the design does not answer, because it draws the button and no panel.
- **Does `v_virtual_list` interact correctly with `gpui_component::Root`'s overlay layer?** The queue panel and the account popover are absolutely positioned siblings and there is no z-index. Nothing in the read source suggests a conflict, but no windowed list with an open overlay was exercised.
- **Would `overflow-checks = false` on dependencies be worth it?** Left out deliberately: it trades a real safety property for an unmeasured gain. Recorded so the next person knows it was considered rather than missed.

**Closed, and how.** Recorded because four of these were load-bearing in earlier revisions, and the record of how they collapsed is the most reusable thing in this document:

- *"Where does the release build's main-thread time go?"* — **Closed.** It largely went nowhere: the "~80% busy" was parked time. Running share on a release Home scroll is 9.0%; 3244 of 4081 samples were in `CAMetalLayer nextDrawable` waiting on vsync. The genuine cost on Collection was the allocation defect, now fixed.
- *"Is the debug-vs-release gap uniform across routes, or worse on Collection?"* — **Closed.** Worse on Collection, and the reason was the allocation defect rather than list length: the defect is build-independent (32.70 ms optimised against 44.58 ms unoptimised) and quadratic in row count, so it dominated Collection at 1370 rows and was absent from Home entirely.
- *"What is the +236 MB on the first Collection visit?"* — **Closed, and benign.** It is transient GPU/Metal surface memory, fully reclaimed on idle (185.6 → 77.3 MB, region count roughly halved), while the Rust heap's `MALLOC_SMALL` **decreased** across the same churn. Not a leak, not the rows, not a font atlas. Separately, the original +236 MB / +326 MB magnitude **did not reproduce**: both surviving binaries now show +0.5 MB RSS with ~+96 MB of benign graphics growth. That discrepancy is **unexplained session variance** and is **not** credited to the allocation fix, which at zero rows loaded is a no-op. No memory claim is made anywhere in this change.
- *"Is 180 MB release footprint for a 1370-row list a problem?"* — **Closed by the above.** It was never "for a 1370-row list": it reproduces with zero rows, and what it is has now been identified as reclaimable graphics memory.
