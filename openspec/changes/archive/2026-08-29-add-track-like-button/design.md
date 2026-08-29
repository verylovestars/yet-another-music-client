## Context

The heart already exists in five places and works in one. `ui::TrackRow` has carried `liked: bool`
and `on_toggle_like` since `home-feed` (`packages/ui/src/track_row.rs:46,57`), and Collection's
`Треки` tab is the only caller that wires the callback
(`packages/desktop/src/views/collection.rs:372-375`). What is missing is not a widget — it is an
answer to *"is this track id liked"* that any surface can read.

Today that answer is structural: a track is liked iff its id is in `LibraryState::Loaded { ids, .. }`
on `CollectionVm` (`packages/desktop/src/model/library.rs:12-25`). That works only inside Collection,
where the answer is always *yes*. `ymapi::TrackSummary` (`packages/ymapi/src/track.rs:9-16`) carries
no liked flag, and no endpoint answers "is this one track liked" — the only read is
`liked_track_ids()` (`packages/ymapi/src/client.rs:245`), which returns the whole ordered list. So a
toggle on search results or in the player bar needs that list held somewhere both of them can reach.

Constraints that shape everything below:

- **GPUI has no reactivity graph.** Mutating state paints nothing; the mutating method must call
  `cx.notify()` (`openspec/specs/app-state/spec.md:107`). Reading an entity in `render` *is* the
  subscription; an extra `cx.observe` next to such a read is dead code (`spec.md:45`).
- **Globals are not auto-tracked** (`spec.md:74`). A view that reads a global in `render` does not
  re-render when it changes. The project's existing globals dodge this by holding an `Entity<T>`
  inside the global newtype — `SessionVm::global(cx)` returns the entity, and reading *that* is
  tracked (`packages/desktop/src/viewmodel/session_vm.rs:414-420`). The new global follows the same
  shape exactly; a bare `Global` holding the id set would silently fail to repaint.
- **`svg()` rasterises to an alpha mask.** Colour in the file is discarded and the element's own
  `text_color` tints the result; an svg with no colour set on itself paints nothing
  (`packages/ui/src/navbar.rs:76-82`). So the liked/unliked distinction is one glyph swap plus one
  `text_color` branch, and it must be set on the `svg()` chain, never on an ancestor.
- **No z-index, no `position: sticky`, no backdrop filter.** Nothing here needs them: the like
  control is an inline sibling in a flex row, not an overlay. Later siblings paint on top of earlier
  ones, which is why the heart stays a *sibling* of `TrackRow`'s activate target rather than a child
  of it (`track_row.rs:143-146`) — nesting it inside the clickable region is what would make the two
  intents inseparable.
- **A notify repaints the window's view tree**, not one entity (`spec.md:151`), so there is no
  redraw-scope argument for splitting or not splitting the new ViewModel. The split is decided by
  ownership alone.
- **`packages/ui` may not know about ViewModels** (`spec.md:255`). `TrackRow` therefore keeps taking
  `liked` as a plain `bool` through its builder; the lookup happens at the call site in
  `packages/desktop`.
- **`ymapi` futures must be wrapped in `run(..)`** or they panic with no reactor
  (`packages/ymapi/src/runtime.rs:41`).

## Goals / Non-Goals

**Goals:**

- One place that knows which track ids are liked, populated by one request per session.
- A like control that reads as liked or not liked at a glance, on every surface that offers it.
- Both directions of the mutation, through wrappers over methods the vendored crate already has.
- A toggle that answers the click in the same frame and reverts only itself when the service refuses.
- No control that looks clickable and is not.

**Non-Goals:**

- Dislike. The crate exposes `add_disliked_tracks` and friends; no surface in the design asks for it.
- Liking albums, artists or playlists.
- A like control on Home's placeholder rows or in the player's queue panel.
- Any geometry change: the heart stays 16 in a row and 17 in the bar, with no padded hit target.
  A padded target would move `TRACK_ROW_HEIGHT`, which the windowed list declares per item — a row
  whose real height disagrees corrupts the scroll extent silently.
- A new notice, toast or undo surface.
- Queueing a like made while offline.

## Decisions

### 1. A new global ViewModel owns the liked set; `CollectionVm` reads from it

`LikesVm` (`packages/desktop/src/viewmodel/likes_vm.rs`) is a non-`Render` entity installed as a
global the way `SessionVm`, `ThemeVm` and `PreferencesVm` are (`main.rs:109,120,137`). It owns the
fetch, the set, and both mutations. `model/likes.rs` holds the framework-free half — a `LikedTracks`
state enum plus a removal record, mirroring `model/library.rs:104-186` so the restore-at-index logic
has one shape in this codebase, not two.

The state carries **both** `ids: Rc<[String]>` in service order and `set: Rc<HashSet<String>>` for
lookup, derived from the same fetch. Order matters because Collection renders in it; a set alone
would lose it, and a `Vec::contains` per row is O(n) per row and quadratic per frame on a
1370-track library — the exact class of defect `render-performance` was opened for.

*Alternatives considered.* **A `liked` field on `TrackSummary`** — rejected: the DTO is built from a
vendor type that has no such field, so it would have to be hydrated after the fact at every call
site, and the same track appearing in two lists could disagree with itself. **Hanging the set off
`SessionVm`** — rejected: `SessionVm` owns identity and tokens, and it is already the most-read
entity in the app; likes are a different concern with a different lifetime. **Leaving
`CollectionVm::unlike` alone and adding a second, separate set for search and the player** —
rejected outright: two sources of truth for one boolean, so unliking in Collection would leave the
same track filled red in the search results behind it.

### 2. `CollectionVm` loses its id fetch and its `unlike` command

`CollectionVm::load_tracks` currently does account → `liked_track_ids` → metadata batches
(`collection_vm.rs:80`). The first two steps move to `LikesVm`; Collection asks it to load and then
hydrates metadata for the ids it publishes. One fetch instead of two on every Collection open.

`CollectionVm::unlike` (`collection_vm.rs:185-217`) goes away as a mutation. The heart in `Треки`
calls `LikesVm::toggle`, and `CollectionVm` subscribes to `LikesVm`'s typed events to remove the row
and restore it on refusal. `cx.subscribe` with a typed event is what the project prefers over
`cx.observe` for a one-shot reaction, and the reaction here is exactly that — a row removal, not a
recomputation of derived state.

The events are `LikeChanged { id, liked }` and `LikeRefused { id, attempted }`. `CollectionVm` acts
on `LikeChanged { liked: false }` by calling its existing `library.without(id)` and on the matching
`LikeRefused` by calling `library.restoring(&removed)` and setting the existing `UNLIKE_FAILED`
notice — so the whole restore-at-index behaviour and its Russian string survive verbatim, only their
trigger changes. The `Subscription` is stored in a named field on `CollectionVm`; binding it to `_`
drops it immediately and delivery stops with no error
(`openspec/specs/app-state/spec.md:211`).

*Alternative considered:* having `LikesVm` own the row list too. Rejected — it would drag metadata
hydration, batching, the count and the play-all queue into a ViewModel whose job is a set of ids.

### 3. The mutation is optimistic, per id, latest-wins

`LikesVm` holds `tasks: HashMap<String, Task<()>>`. `toggle(id)` flips membership, calls
`cx.notify()`, emits `LikeChanged`, then inserts a task keyed by that id — which drops any previous
task for the same id, and dropping a GPUI `Task` cancels the work. That is what makes a double-click
latest-wins for free rather than needing a generation counter. On refusal the task flips that one id
back, emits `LikeRefused`, and notifies.

The whole mutation happens before the first `await`, following `CollectionVm::unlike`'s shape
(`collection_vm.rs:185-217`): state, notify, *then* spawn. The uid is read first with
`api.account()`, because every likes endpoint is uid-addressed and `Auth::Account { uid: None }`
returns `RequiresAccount` before any request goes out (`packages/ymapi/src/client.rs:113,305`).

*Alternative considered:* a pessimistic toggle that waits for the response. Rejected — a heart that
lags a round trip reads as broken, and the failure path is a revert either way.

### 4. Failure outside Collection is reported by the revert alone

Collection has a notice slot and keeps using it. Search results and the player bar have none, and
the player bar's one pill slot belongs to playback notices and faults with a defined precedence
(`player_view.rs:198`) — putting a like failure there would make a library error look like a
playback restriction. Adding a third notice surface for a two-state glyph is not worth its design.
So on those surfaces the heart snapping back *is* the report. This is the same judgement the
archived `collection-library` design made about undo: *"a disabled undo is worse than none"*.

### 5. `heart-filled` is derived from `heart`, not taken from the Yandex sprite

`tools/icons/sprite.svg` contains a whole filled family (`liked_xxs`, `liked_xs`, `liked_m`), and
one dict entry in `extract.py:24-37` would pull one in. Rejected anyway: `heart.svg` comes from
gravity-ui at `viewBox 0 0 16 16` (`tools/icons/gravity_ui.rs:42-46`), the sprite's hearts are a
different family at 20 and 24, and a toggle between two different silhouettes visibly jumps.

Instead `heart-filled` is generated from `heart`'s own outer contour with the inner cut dropped —
the gravity path has exactly two subpaths, the outer silhouette and the inner hole, so removing the
second yields a solid heart with a pixel-identical outline. It is emitted by `extract.py` like every
other glyph, and a check asserts the two files' outer contours still match, so a future icon
regeneration cannot silently desynchronise them.

`heart` keeps its current job as well: the nav rail's Коллекция glyph (`main.rs:225`) and the
unliked state are the same file. `AppIcon::HeartFilled` follows the existing `PlayFilled` /
`PauseFilled` naming, and `icon.rs`'s three tests make the enum arm, the `ALL` entry, the `path()`
arm and the file a package deal — `every_embedded_file_has_a_name` fails on an unnamed file and
`no_two_icons_share_a_file` forbids aliasing `heart.svg` (`icon.rs:97-129`).

### 6. The liked colour is a new theme-independent token, not `accent`

`accent` `#FED42B` already means transport and active: the play button, the active tab pill, the
progress fill, the volume fill. Reusing it for *liked* — which is what `track_row.rs:218-219` does
today for want of anything better — makes a liked row look like a selected one.

`like-active` `#E5342A` is added to `Tokens` with the same value in both palettes, which puts it in
the `shared` array of `the_two_palettes_agree_only_where_the_design_says_they_do`
(`theme.rs:220-226`) and in `design-system`'s closed list of theme-independent tokens. One value is
correct rather than lazy: the heart is drawn on `bg-surface` (`#FFFFFF` / `#1C1B19`), on `bg-sunken`
(`#F4F4F4` / `#232220`) and on `bg-player` (`#1F1D1A` / `#0F0E0D`), and `#E5342A` clears 3:1 on all
six — 4.32:1 on white, 3.93:1 on `#F4F4F4`, 3.98:1 on `#1C1B19`, 3.68:1 on `#232220`, 3.89:1 on
`#1F1D1A`, 4.46:1 on `#0F0E0D`. A themed pair would need a second value with no surface asking for one.

`design/ym-app-design.md` is updated to name the token and the glyph, because `design-system`'s first
requirement checks the code against the design, and a token the design does not name has nowhere to
be checked from.

### 7. `TrackRow`'s heart earns its cursor

`track_row.rs:207-227` applies `.cursor_pointer()` unconditionally, so Home's and search's
unwired hearts already advertise a click that never happens. Both the cursor and the hover response
move inside the `when_some(self.on_toggle_like, ..)` that already wraps the click handler, so a
control is clickable exactly when it does something. The glyph is chosen by the same `liked` flag
that chooses the colour, so there is one branch, not two that can disagree.

### 8. The player bar's `now_playing` takes the flag and a listener

`now_playing(track, tokens)` (`player_view.rs:306-309`) is a free function with no context, and
`.when(track.is_some(), ..)` currently guards an inert `svg()`. It gains the liked flag and
`&mut Context<Player>`, and the guard becomes "a track *and* an authenticated session". The control
itself is the existing `control(id, icon, size, colour)` helper (`player_view.rs:164-176`), which
already produces a hit target with a cursor, a hover opacity ramp and a tinted glyph — the same
builder the repeat toggle uses for exactly this two-colour job (`player_view.rs:492-496`).

## Risks / Trade-offs

- **A stale set after an external change.** Liking a track in the phone app will not be reflected
  until the next sign-in, because there is no push channel and the ids are fetched once. → Accepted.
  The alternative is polling a whole-library endpoint, which is worse. The set reloads on every
  session transition, which covers the common case of returning to the app.
- **Collection now depends on `LikesVm` for its ids, so a failed id fetch fails Collection too.**
  → That is already true today, only in one ViewModel instead of two; the failure surfaces through
  Collection's existing failed state and retry, which now retries through `LikesVm`.
- **Two entities update in one flow — `LikesVm` mutates, `CollectionVm` reacts.** Re-entrant entity
  access panics with `cannot update <T> while it is already being updated`. → The reaction runs in
  `cx.subscribe`'s callback with its own context, which is the documented safe shape; the event is
  emitted after `LikesVm`'s own mutation completes, and `CollectionVm` never reads `LikesVm` from
  inside a `LikesVm` update.
- **A refused like on the player bar is reported by a glyph the user may not be looking at.**
  → Accepted, per decision 4. The alternative is a third notice surface.
- **`#E5342A` at 16 px is a small red mark on a light surface.** → It clears 3:1 on every surface it
  is drawn on, and the glyph swap carries the state as well as the colour, so the distinction does
  not rest on colour alone — which also makes it legible to a red-green colour-blind user.
- **Regenerating icons could desynchronise the two hearts.** → The extraction derives one from the
  other and a check compares their outer contours, so drift fails a test rather than shipping a
  jumping toggle.
- **The guard from `collection-library` that `add_liked_tracks` stay unwrapped is deliberately
  broken.** → It was conditional on no surface reaching it; this change is that surface. The guard
  test is updated to assert the wrapper exists and is account-gated, rather than deleted.

## Migration Plan

Nothing persists and nothing is serialised, so there is no data migration and no rollback step
beyond reverting the commit. The order that keeps the workspace compiling at every step:

1. `packages/ymapi`: `like_track`, plus the guard test.
2. `packages/ui`: the glyph, the token, then `TrackRow`'s two-state heart and its conditional
   cursor. At this point `liked(false)` renders the outlined heart and Collection still passes
   `liked(true)`, so the app is coherent with no desktop changes.
3. `packages/desktop`: `model/likes.rs`, then `LikesVm`, then `main.rs` installs it.
4. Move Collection's id fetch and unlike onto `LikesVm`, keeping the notice and the restore.
5. Wire search results and the player bar.
6. `design/ym-app-design.md`.

## Open Questions

- **Should liking a track from search or the player insert it into an open Collection list?** The
  liked-id order is newest-first, so the honest answer is "at the top". This design leaves the list
  alone: the row would appear with no metadata loaded, and hydrating one track to splice it in is a
  new request path for a case the user cannot see unless Collection is already open behind the
  search overlay. The set is correct either way, and re-entering Collection reloads. Worth revisiting
  if it reads as a bug in use.
