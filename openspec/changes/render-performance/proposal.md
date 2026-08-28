## Why

**The cause is now known, and it was one line.** A per-frame allocation defect on the Collection render path cost **32.70 ms per frame in an optimised build**, from a single `Vec<String>` copy inside the loop that builds rows. It has been found, measured, fixed and landed separately — see "Already fixed" below. This change is what remains after that, and what remains is smaller and better-evidenced than the first three drafts of this document claimed.

Getting here took four measurement passes, three of which contradicted the previous one. The corrections matter more than the conclusions, so they are recorded rather than quietly overwritten.

### What was measured, and what each pass established

A `sample` profile of a scroll-wheel burst over the Collection `Треки` tab, signed in, 1370 liked tracks:

| build | main-thread samples | prepaint+layout | taffy `compute_layout` | footprint |
| --- | --- | --- | --- | --- |
| debug (`cargo run -p desktop`) | 3705 | 2757 (74%) | 2314 (62%) | 444 MB, peak 598 MB |
| release | 4040 | see note | 36 (0.9%) | 180 MB |

**Note on the release row: `prepaint+layout` is *not* zero.** An earlier draft recorded 0 and reasoned from it. That zero was a **symbolisation artifact**: `prepaint_as_root` is inlined at `opt-level = 3`, so the work surfaces under other names — `layout_as_root` (242 samples) and `TaffyLayoutEngine::compute_layout` (204). Layout in release is small, not absent, and no conclusion may rest on the zero.

**Note on every percentage: `sample`'s per-thread totals include parked time.** The release main thread on a Home scroll showed 4081 samples, of which **3714 were blocked** — 3244 in `CAMetalLayer nextDrawable`, 465 in `mach_msg` — leaving **367 running, 9.0%**. An earlier draft read the thread total as "~80% busy" and built an open question on it. That reading was meaningless. Every share in these documents is a **running** share.

Real frame times, from gpui's own instrumentation (`ZED_MEASUREMENTS=1`, which prints per-frame draw duration):

| scenario | frames | mean | p95 | draw occupancy |
| --- | --- | --- | --- | --- |
| Home scroll, debug | 297 | 10.05 ms | 14.06 ms | 70.5% |
| Home scroll, release | 365 | 2.34 ms | 4.65 ms | 20.3% |

The dev profile multiplies frame cost about **4.3×** — and Home still keeps up at 10 ms.

### Element count explains almost none of the layout cost

Home lays out on the order of 100 nodes and spent 1299 debug taffy samples; Collection lays out roughly 12,330 (1370 rows × the 9 nodes `packages/ui/src/track_row.rs` builds per row) and spent 2314. A **123× difference in nodes produced a 1.78× difference in samples**. Taking Home's 1299 as the ceiling on the fixed cost, at most `(2314 − 1299) / 2314 ≈ 44%` of Collection's debug layout time is attributable to list length, and the rest is paid whatever the list holds.

### The memory figures are resolved and benign

The footprint was **reproduced with zero rows loaded**, so it was never evidence about list length. It has since been identified: **transient GPU/Metal surface memory, fully reclaimed on idle** (185.6 → 77.3 MB, region count roughly halved), while the Rust heap's `MALLOC_SMALL` *decreased* across the same route churn. Not a leak, not the rows, not a font atlas.

The original +236 MB first-visit / +326 MB total magnitude also **did not reproduce**: both surviving binaries now show **+0.5 MB RSS** over twelve Home↔Collection round trips, with ~+96 MB of benign graphics growth — the same +0.5 MB Home↔Settings showed all along. That discrepancy is **unexplained session variance**, and it is **not** credited to the allocation fix, which at zero rows loaded is a no-op.

So virtualisation is **not** justified on memory, and this change **claims no memory win it cannot prove**.

### Already fixed, separately

`PlayerVm::play_queue` took its id list as an owned `Vec<String>`, so all four call sites in `views/collection.rs` deep-copied the `Rc<[String]>` the model already held — and one of them sat **inside the loop over rows**. At 1370 rows that was 1373 copies of a 1370-element `Vec<String>`, about **1.88 million `String` allocations per frame**, on every frame `render` ran. A fifth site, `features/player/player_view.rs`, deep-copied every queued `TrackSummary` per frame whether the queue panel was open or not.

A standalone benchmark of exactly that pattern — 1370 rows, 1,879,640 allocations per render, 40 frames, `black_box`, warmed up:

| variant | `-O3` | `-O0` |
| --- | --- | --- |
| deep copy, as shipped | **32.70 ms/frame** | 44.58 ms/frame |
| refcount, the fix | **0.003 ms/frame** | — |
| per-row `format!` calls, for scale | 0.289 ms | — |

Roughly **13,000×**, at 17.4 ns per `String` allocation. And it is **quadratic in row count**: 100 rows → 0.258 ms, 700 → 8.56 ms, 1370 → 32.70 ms, 2000 → 69.69 ms. A 32.7 ms floor per frame in an optimised build, from one line, before anything else costs anything — against a release Home frame of 2.34 ms.

That defect is fixed and landed on its own, because it is a bug and not a design change. It is recorded here so this change does not claim it as future work. Two consequences for the rest of this document:

- **The per-row `format!` calls are 113× cheaper than the id copying and are not worth touching.** Stated explicitly so nobody optimises them later believing they matter.
- **`views/collection.rs`'s `library.clone()` is cheap** — `LibraryState` derives `Clone` over two `Rc`, so it is two refcount bumps, not a copy of 1370 tracks. No task may propose changing it.

### Element count is now measured, and it is the remaining cost

With the allocation defect gone, the Collection route was profiled again on the debug build, signed in, 1369 rows loaded:

| screen | rows | mean frame | fps |
| --- | --- | --- | --- |
| Collection | 1369 | **830.70 ms** | **1.2** |
| Home | 4 | 10.08 ms | 99.2 |

The first frame after opening Collection was a single **941 ms**. `sample` over the main thread, 4482 samples: 50.3% blocked in `mach_msg2_trap`, ~49% running. Of the 2099 samples inside gpui's own frame-duration measure, **`prepaint` / `layout_as_root` account for 1897 = 90.4% of the frame** and **`taffy::compute_layout` for 1668 = 79.5%**; paint is 78 = 3.7%.

So roughly **80% of a Collection frame is Taffy laying out the full tree**, the allocation cost has vanished from the profile entirely, and Home at 4 rows is unchanged at ~10 ms. That is element count, measured — and it is precisely what windowing removes.

**Caveat, stated because it bounds the claim:** gpui's `measure` wraps draw *and* present, so 830.70 ms is not pure CPU. That is why the `sample` running/blocked split is quoted beside it rather than instead of it: the 90.4% and 79.5% shares are of the measured frame, and the thread was about half blocked.

Two earlier revisions of this document guessed at this and guessed wrong — first that the 62% debug layout share was the cause, then that a build profile was. Both were withdrawn. This is the first layout claim in the document backed by a measurement taken *after* the confounding defect was removed, which is the only condition under which it means anything.

### What this change is now

- **Virtualisation**, on three merits, one of them now measured: **830.70 ms per frame at 1369 rows against 10.08 ms at 4**, with 90.4% of the frame in prepaint/layout; a per-frame element count bounded by the viewport instead of by the library; and headroom for accounts larger than 1370. **Not** on the original 62%, and **not** on memory.
- **A live correctness defect.** The player's queue panel renders a `TrackRow` for **every** upcoming track inside a fixed-width absolutely positioned panel with `overflow_hidden()` and no scroll container. Play-all over 1370 liked tracks, open the queue, and it fetches 1369 titles and lays out 1369 rows of which only the first handful are reachable — the rest are laid out and clipped away with no way to scroll to them. Wrong on its own terms, whatever a profiler says.
- **A diagnosis discipline**, kept as a requirement because this change is the case study for why it is needed.

**The `[profile.dev]` section is not a fix and is no longer offered as one.** It buys 4.3× on a page that already keeps up, and it did nothing whatever to the 32.7 ms. It is retained only as a developer-comfort note.

## What Changes

- **A diagnosis discipline, kept as a requirement.** A performance remedy must be preceded by a measurement that names its cause, must state its build profile, must report running shares rather than thread totals, and must not reason from a subsystem that symbolisation has inlined away. This change is the case study: four passes, three reversals, and a one-line cause that none of the first three found.
- **A declared per-frame element budget.** The number of layout nodes a route builds becomes a function of its viewport, not of the data behind it. Any list whose length is decided by a service response is windowed; any list whose length is decided by the design is not.
- **The Collection `Треки` list is windowed** through `gpui_component::v_virtual_list`, chosen over `gpui::uniform_list` and over `gpui_component::list::List` for reasons recorded in `design.md`. The toolbar becomes item 0 of the windowed list rather than a sibling above it, which is what keeps the shipped requirement that the toolbar scrolls out of view with the content — and is only possible because the chosen element admits per-item sizes.
- **`PageContent` gains a second mode.** A virtualised list owns its own scroll-wheel handling, and GPUI's scroll listeners are bubble-phase with no `stop_propagation`, so nesting one inside `PageContent`'s `overflow_y_scroll` makes both apply the same delta — a double-scroll. `PageContent` therefore becomes either the scrolling column it is today or a non-scrolling frame hosting a self-scrolling child. The contract it owes `page-header` — gap 19, padding [0,21,21,21], clipped to its own bounds, one scroll position per route, preserved across navigation — is unchanged in both modes.
- **The queue panel is bounded and scrollable.** It stops laying out rows it cannot show. The metadata fetch behind it stops asking for a whole library's worth of titles to fill a panel a few rows tall. This is the one remedy here that is a correctness fix rather than a performance one.
- **Search results are measured and deliberately left alone.** Their length is a service response, so the rule points at windowing — but the response is a single un-paged page, measured at roughly 20 tracks against the live service, which is ~180 layout nodes and fewer than Home builds. Windowing it would require moving the search surface onto the framing form for every route, which is exactly the nesting that produces a double-scroll. The measurement is recorded so the decision can be revisited if the page ever grows or paginates.
- **The per-item size vector** the windowed list needs is cached behind an `Rc` rather than rebuilt each frame — the one allocation item left, and it exists only because windowing introduces it.
- **A `[profile.dev]` note, not a remedy.** `opt-level = 1` for workspace crates plus `opt-level = 3` for dependencies is the standard configuration for GPUI/Bevy-class applications and is worth adopting for developer comfort. It is **not** offered as a fix for the freeze: it buys about 4.3× on a page that already keeps up at 10 ms, and it does nothing to the 32.7 ms that was the actual cause. The measurement and cost tasks remain so the adoption is evidence-led, but the framing is comfort, not remedy.

**The per-frame allocation work is already done** and is not part of this change. It landed separately as a bug fix: `PlayerVm::play_queue` and `Queue` now take the id list as `Rc<[String]>`, `LibraryState::queue_ids()` hands out a shared handle, `PlayerVm::queue()` shares the queue rows instead of copying them, and all five call sites are refcount bumps. Six tests pin the contract on `Rc::ptr_eq` and `Rc::strong_count`, because a copying accessor is behaviourally identical and differs only in cost. Nothing in `tasks.md` re-proposes it.

Virtualisation and the queue-panel fix are **separable on purpose**. A reader may land either without the other, and neither depends on the diagnosis discipline that precedes them.

## Capabilities

### New Capabilities

- `render-performance`: the per-frame cost discipline — the element budget and which lists it binds, the rule that a performance remedy is preceded by a measurement that names its cause, the measurement hygiene that rule requires (running shares not thread totals; no reasoning from an inlined subsystem; the build profile always stated), the per-frame allocation rules the landed fix now satisfies, and the profiling method and targets that verify all of it.

### Modified Capabilities

- `page-header`: one requirement. *"The scroll area owns the page body"* is restated so the contract it states — spacing, clipping, filling the remaining height, a stable per-route scroll identity that two routes never share — is expressed independently of whether the body is one `overflow_y_scroll` column or a self-scrolling windowed list. Nothing about the header changes; the requirement is widened at the mechanism and unchanged at the guarantee.
- `collection-library`: two requirements. The toolbar requirement gains the constraint that the toolbar keeps scrolling away with the content, which is now a statement about the windowed list's first item rather than about a sibling in a scrolling column. The tab-and-scroll requirement gains the rule that the list's per-frame element count is bounded by the viewport, and its existing scroll scenarios — reset on tab switch, undisturbed by a batch or an unlike, reset on reload — are restated against a scroll handle that is no longer a plain `ScrollHandle`.
- `player-bar`: one requirement on the queue panel. It SHALL NOT lay out rows outside its own bounds, and it SHALL be reachable by scrolling rather than clipped. The current rendering is a defect against the restated requirement, not merely slow.
- `search`: one requirement. The results list is stated as bounded by the response rather than by a window, with the measured page size recorded and the condition under which windowing becomes required — the page size, not the presence of a service call.
- `app-state`: one requirement. *"Render stays cheap"* currently says to avoid expensive computation and unnecessary allocation, which is unfalsifiable. It gains teeth: no per-item clone of a whole-collection container, shared collections crossing into a command by refcount rather than by deep copy, and derived per-frame data proportional to the collection cached rather than rebuilt.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`, and optionally the root `Cargo.toml`. `packages/ymapi` and `packages/audio` are untouched — no endpoint is added, removed or rewrapped, and no audio path is entered.

- **root `Cargo.toml`** — optionally a `[profile.dev]` and `[profile.dev.package."*"]`, for developer comfort only. Verified to have no `[profile.*]` section today; so is every crate in `packages/`. Cargo ignores `[profile.*]` in a non-root manifest, so the root is the only place one can go.
- **`packages/ui`** —
  - `page.rs`: `PageContent` gains the non-scrolling mode described above. Its scrolling mode is byte-for-byte what it is today, so every route that does not opt in is unaffected.
  - `track_row.rs`: the row's height becomes explicit and its title and artist lines become non-wrapping. The row is already uniform in practice — a fixed 40 px cover over two fixed type scales — but nothing pins it, and a title long enough to wrap would silently corrupt a windowed list's scroll extent. No visual change is intended, and the tasks verify none occurred.
  - No widget gains a ViewModel, and no widget gains a `Render` entity. That rules out `gpui_component::list::List`, whose `ListState<D>` implements `Render`; the reasoning is in `design.md`.
- **`packages/desktop`** —
  - `views/collection.rs`: the toolbar and the track list move into one windowed list. The id-copying defect here is **already fixed** and is not this change's work.
  - `views/page.rs`: `route_page` gains the variant that lets a route own its own scrolling.
  - `features/player/player_view.rs`: the queue panel is bounded and scrollable.
  - `features/search/search_bar.rs`: **unchanged.** It was audited for a whole-collection copy on the render path and was already correct — `SearchState::Results` holds `Rc<[TrackSummary]>`.
  - `viewmodel/player_vm.rs`: `load_queue_metadata` stops fetching a whole library to fill a panel. `play_queue` already takes the id list by refcount — landed separately.
  - `viewmodel/collection_vm.rs`: caches the per-item size vector behind an `Rc` so it is not rebuilt per frame.
  - `model/library.rs`: unchanged by this change. `ids` and `rows` are already `Rc<[..]>`, and `queue_ids()` — the shared accessor the landed fix added — is what the row loop uses. **`library.clone()` in `render` is two refcount bumps and no task may propose changing it.**
  - `headless.rs`: new `#[gpui::test]` cases for the windowed lists' bounds and for the scroll-position contract.
- **Its `search` delta was retired on 2026-08-28, when `search-screen` archived.** This change originally
  carried `specs/search/spec.md`, a single `## MODIFIED Requirements` entry restating `### Requirement:
  Results replace the page body while a query is active and the body is restored when it is cleared`
  with the un-paged bound and the no-nested-scroll rule added. `search-screen` **removes** that
  requirement — search became a route with a body of its own, so there is no other route's body to
  replace — and a `MODIFIED` entry for a requirement that no longer exists fails at archive time with
  `search MODIFIED failed for header "…" - not found`. `openspec validate --strict` does **not** catch
  it, so the delta was deleted rather than left as a trap for whoever archives this change. Nothing is
  lost, which is the union rule `search-screen`'s proposal wrote down for whichever change archived
  second: both guarantees now live in `openspec/specs/search/spec.md`, `### Requirement: The route's
  body is one scrolling column and the results list is neither paged nor windowed` — the results list
  stays un-paged and un-windowed on the same ~20-track, ~180-node measurement, the route introduces no
  scroll container of its own, the `"A larger page would change the decision"` scenario keeps the page
  size as the trigger rather than the presence of a service call, and activating a row from any scroll
  position still starts that row's track. The three scenarios that did not survive — `"Body is
  replaced, not pushed down"`, `"Clearing restores the original body"` and `"Leaving the route discards
  the search"` — are the ones `search-screen` deliberately retired, and its `## REMOVED Requirements`
  entry records why. This change's other five deltas are untouched.
- **Depends on** nothing unlanded. It modifies four shipped capabilities and adds one; a fifth,
  `search`, was in that list until its delta was retired above.
- **Out of scope:** remote image loading (still unowned), audio work, any redesign, any new feature, any new Russian copy. This change should introduce no user-visible string at all; `design.md` records that it introduces none, and a task verifies it.
