## Context

The liked-tracks list is the app's oldest real list and it currently lives inside a tab.
`CollectionVm` (`packages/desktop/src/viewmodel/collection_vm.rs`) is 414 lines of which roughly 330
are about liked tracks: the `LibraryState`, the batched hydration task, the filter and its `visible`
memo, the unlike notice, the two `LikesVm` subscriptions and the `restores` map. Only `tab`,
`select_tab` and one `self.notice = None` line are about the Collection route as such.

The user's decision removes the `Треки` tab, and `Screen - Liked` (`Jl2FO`) gives the list a screen
with a hero, a description, an owner-and-count metadata line, two hero actions, its own filter field
and a chip row. So the work is not "add a screen that also has a list": it is **move an owner**, then
draw the design around what moved.

Two constraints fix the shape of the move.

1. **The changes must be independently applicable in dependency order.** This change lands before
   `collection-overview-tab` removes the tab. So the `Треки` tab has to keep working across the gap,
   from the state that just moved — not from a second copy of it, which would fetch the same 1300 ids
   twice and let two lists disagree after an unlike.
2. **Nothing may be duplicated.** The brief is explicit that the hydration, the filter and the notice
   *move*. A copy would be two implementations of the merge-into-the-current-library rule
   (`model/library.rs:224-297`), which is the exact defect that rule exists to prevent, and the
   second copy is the one that would not get the next fix.

## Goals / Non-Goals

**Goals.** A `Route::Liked` screen drawn as designed, from the state that already backs the `Треки`
tab, reached from the Overview's card and returning to where the user came from; `CollectionVm`
reduced to its tab; the `Треки` tab still working until its own change removes it.

**Non-Goals.** The genre chips (`liked-genre-chips`), the `⋯` menu (`liked-more-menu`), the shuffle
*command* (`player-shuffle` — this change draws its button and nothing else), the `Обновлён …`
timestamp (`collection-sync-library`), and every other Collection tab. No new endpoint, no new
`packages/ui` widget, no new icon.

## Decisions

### 1. `Route::Liked` is a unit variant, and `AppVm` does not change

`Route::Context(ContextRef)` carries an identity because there are many playlists. There is exactly
**one** liked library per account, so `Route::Liked` carries nothing: a parameter with one possible
value is a field that can be constructed wrong for no benefit.

It is deliberately not added to `Route::IN_NAVBAR` (`model/route.rs:44-46`), so
`is_rail_destination()` answers `false` and every consequence follows with no new code:
`AppVm::navigate` records the origin only for rail destinations (`app_vm.rs:70-72`),
`AppVm::rail_route()` returns that origin (`:49-55`), and `AppVm::back()` goes there (`:83-89`).
`AppVm` and `back` are untouched by this change; the app-shell delta generalises the *rule* from "a
playlist or album screen" to "any non-rail route", which is what the code already implements.

`main.rs` gains three arms — `route_outlet` (`:285-289`), `navbar_id` (`:316-319`) and `navbar_icon`
(`:326-329`) — because those matches are exhaustive over `Route`. `Route::Liked` joins
`Route::Context(_)` in the last two, which are unreachable for a non-rail route and exist only to
keep the match total.

*Alternative rejected — reusing `Route::Context` with a synthetic `ContextRef::Playlist { uid, kind: 3 }`.*
The liked playlist really is `users/{uid}/playlists/3` at the service, and `liked-more-menu` copies
exactly that URL. But routing it as a context would send it to `views/playlist.rs`, fetch a
half-megabyte playlist body the app already has the ids for, and lose the `LikesVm` following that
makes an unlike anywhere take the row out here. The share identity is a *string this app builds*, not
the route it navigates.

### 2. The crumb names where back goes, so it cannot lie

The design draws the header as `Header Crumb`: back glyph, then `Коллекция` at 18/700 — that is,
the header's title is the **origin's** name, not the screen's. Today the only entry point is the
Overview card, so origin is always Collection and a literal `"Коллекция"` would be indistinguishable
from a derived one. It would also be a control that lies the moment a second entry point is added,
and this codebase already refuses that: *"never light a destination the back control disagrees with"*
(`openspec/specs/app-shell/spec.md`).

So `model/route.rs` gains `Route::title(self) -> &'static str` — `Главное`, `Поиск`, `Коллекция`,
`Настройки` for the rail destinations — and the screen's header is
`PageHeader::new(app.rail_route().title()).back(..)`. Pure, `Copy`-in/`&'static str`-out, unit-testable
with no `App`, and it removes a second place the same four strings would otherwise be written.
`PageHeader::new` already takes `impl Into<SharedString>` (`packages/ui/src/page.rs:117`), so nothing
in `packages/ui` changes.

The header's own geometry falls out of the design for free: `PageHeader` is padding `[16,21]` with a
derived height, so a title-only header measures `16 + 21.6 + 16 = 53.6` → the design's `h 54`.

### 3. `LikedVm` is a shell-owned entity handed to both views, not a `Global` and not per-view

Constructed once in `AppLayout::new` and passed by handle to `Liked` and — transitionally — to
`Collection`, exactly as `Entity<PlayerVm>` and `Entity<AppVm>` already are. That is the codebase's
existing sharing mechanism and it needs no new one.

*Not per-view.* Two instances would each run the batch hydration for the same ids, and an unlike
applied to one would leave the other's list holding a row whose heart disagrees with the shared set.

*Not a `Global` like `LikesVm` and `SessionVm`.* Those are genuinely app-wide facts. This holds
route-scoped things — a filter string, a scroll-resetting memo, a one-row notice — and a global
would invite any future surface to write into them.

**What moves out of `collection_vm.rs` (verbatim, then adapted):** the `BATCH` const (`:14`); the
fields `library`, `filter`, `visible`, `notice`, `task`, `ids_watch`, `like_changed`, `like_refused`,
`restores` (`:27-64`); the accessors `library`, `notice`, `filter`, `is_filtered`, `visible_rows`,
`visible_ids` (`:93-125`); `set_library` (`:133`); the commands `filter_changed` (`:157`),
`load_tracks` (`:176`), `retry` (`:297`), `clear` (`:307`); the private `hydrate` (`:223`),
`apply_batch` (`:287`) and `watch_likes` (`:326`); the `UNLIKE_FAILED` constant (`:370`); and the
four `#[cfg(test)]` seams (`:373-413`).

**What stays:** `tab`, `tab()`, `select_tab` — minus its `self.notice = None` line, which had no
meaning once the notice moved. `CollectionVm` loses its `Default` gymnastics and becomes a two-field
struct until `collection-overview-tab` grows it again.

**What does not move at all:** `model/library.rs`. `LibraryState`, `fold`, `row_matches`,
`filtered`, `without`, `restoring`, `with_rows` and their 20-odd unit tests are framework-free and
say nothing about who owns them. Moving the file would produce a diff nobody could review for a
change of ownership that the file cannot observe.

`load_tracks` is renamed `load` and gains no new logic: it still arms `watch_likes`, branches on
`SessionVm::global(cx).read(cx).account_token()`, calls `LikesVm::ensure_loaded`, and hydrates from
whatever `LikesVm` publishes — one request for the ids for the whole app, then `YMApi::tracks` in
batches of 100.

### 4. The hero and the filter row are item 0 of the windowed list

`render-performance` requires a windowed list for any list whose length is a service response, and
`views/page.rs:44-56` records why a windowed list may not be nested in a scrolling one: GPUI's scroll
listeners are bubble-phase without `stop_propagation`, so one wheel notch would be applied twice. The
design's `Scroll Area` scrolls the hero away with the list, so the hero cannot live above the list in
a second scroller.

`views/playlist.rs:73` already solved this exactly: item 0 is the hero plus the filter, with a
**declared** height, because `v_virtual_list` is told every item's height before it builds any of
them. This screen copies the shape and its consequences:

```
HEADER_HEIGHT = 152 (hero) + 19 (body gap) + 34 (filter row) + 19 (gap before row 1)
```

Everything inside it therefore has a height it cannot exceed. That is why the design's description is
**one line that ellipses**, not a wrapping paragraph — a second line would silently overflow the size
the list was promised. The unlike notice, when present, adds its own declared 17 px exactly as
`views/collection.rs:60` already declares it, and `crate::windowed::ItemSizes` memoises the vector so
`render` does not allocate one `Size` per row per frame.

The five row-less states — loading, failed, empty, no-matches and anonymous — are a fixed amount of
content, so they take `route_page` with the ordinary scrolling column, as Collection's do today
(`views/collection.rs:458`). `render-performance` requires windowing for exactly the surfaces whose
length a service decides, and no more.

### 5. The metadata line drops parts it has no source for

`views/playlist.rs:694` already builds `Яндекс Музыка · 100 треков · 5 ч 32 мин` by pushing only the
parts the response actually stated and joining with `" · "`. The Liked hero uses the same
construction with four candidate parts:

| Part | Source | When it is absent |
|---|---|---|
| `Анна` | `SessionVm::account_label()` (`session_vm.rs:78`) | the service named neither display name nor login |
| `128 треков` | `track_count(visible_ids.len())` (`model/track_count.rs`) | never — a loaded screen always has a count |
| `7 ч 44 мин` | sum of hydrated `TrackSummary::duration` | **any** id is unhydrated or has no duration |
| `Обновлён сегодня` | `CollectionSnapshot::liked_tracks_updated_at` | **always, in this change** |

The duration rule is the load-bearing one. Summing what has arrived would show `1 ч 12 мин` on the
first frame and climb for the next twelve batches — a number that is wrong every time it is read
except the last. All-or-nothing is the only honest option, and it costs one `Option` fold over the
rows plus a length comparison against the ids.

`Обновлён` has no source at all until `collection-sync-library` lands. The design draws it; the app
omits it, by the same rule that omitted the playlist hero's `More`
(`openspec/specs/playlist-screen/spec.md`, *no control promises what the app cannot do*). Inventing
it from the newest liked track or from the clock would be a fabricated fact rendered as a service
fact.

`duration_line` moves from `views/playlist.rs:715` into `model/duration.rs` so both heroes format
`5 ч 32 мин` the same way. It is already a pure function with its own tests; the move is one file and
two imports.

### 6. Shuffle is drawn only when the player can shuffle

`player-shuffle` states outright that it ships nothing clickable and that *"which surfaces call the
command … is specified by `collection-overview-tab` and `liked-tracks-screen`"*. So the button's
geometry, placement and behaviour are specified here — 34 round, `bg-sunken`, `shuffle` at 15 in
`text-primary`, calling `PlayerVm::play_queue_shuffled(visible_ids, cx)` — while the command and
`AppIcon::Shuffle` come from there.

If this change is applied first, the control is **absent**. Not dimmed, not handler-less: a control
is drawn exactly when it does something. In practice that is one task in `tasks.md` (§5.3) gated on
the sibling change, and a hero with `Слушать` alone until it lands.

The same rule keeps the `⋯` off the hero entirely: `liked-more-menu` adds it once it has two things
to do.

### 7. The chips slot is empty, and the row's geometry does not depend on it

The design's Filter Row is `h_flex gap space-m, h 34` holding a **280-wide** field — not the
full-width field Collection draws — and then the chips. This change builds the row and the field and
puts nothing after them.

That is why the field is given an explicit width rather than `flex_1`: a field that grew to fill the
row would have to *shrink* when `liked-genre-chips` adds the chips, changing a designed geometry as a
side effect of another change. 280 is the design's number and it stays 280.

`ui::FilterField` needs no change — its placeholder lives in the caller's `InputState`
(`packages/ui/src/filter_field.rs:44-56`, and `views/playlist.rs:133-139` already sets a different
one) — so `"Поиск в любимых треках"` is a `const` in `views/liked.rs` and `ui::FILTER_PLACEHOLDER`
stays Collection's.

### 8. The filter clears on arrival; everything else about it is unchanged

`PlaylistVm::open` clears its query on every arrival (`playlist_vm.rs:80`) and `Playlist::open`
clears the field's buffer to match (`views/playlist.rs:177-179`), because a query left over from the
previous entity would hide most of the new one. The Liked screen has one entity, but the same
argument holds across a visit: returning to a screen that silently shows 3 of 128 rows is a screen
that looks broken.

Everything else the `Треки` tab's filter did is preserved exactly, because it is the same code:
one-way flow from `InputEvent::Change` into `filter_changed` and never back into the buffer; no
debounce, since nothing is scheduled; the `visible` memo recomputed in `set_library` and
`filter_changed` and never in `render`; and an empty query handing back the library's own `Rc`s
(`model/library.rs:150-157`) so the common, unfiltered frame allocates nothing.

Scroll resets follow the same split the tab had: a filter change resets the offset (the list about to
render is a different list), while a hydration batch and an unlike do not (the user is somewhere in a
list that is still theirs).

### GPUI constraints that shaped this

- **No `position: sticky` and no z-index.** The hero cannot be pinned while the list scrolls under
  it, and nothing can be layered over the list to fake it. It is item 0 of the list or it is fixed in
  the header band — and the design scrolls it, so it is item 0.
- **A windowed list is told item heights before it builds items**, so the header item's height is
  declared and every child is bounded by it (decision 4).
- **A windowed list must not nest in a scroller** (bubble-phase wheel events), so the row-bearing
  state and the row-less states use different page scaffolds (`route_page` vs
  `windowed_route_page`).
- **`svg()` rasterises to an alpha mask tinted by the element's own `text_color`.** The hero's
  `heart` on the `accent` square and the `play` glyph in the `accent` pill both get
  `theme::Tokens::light().text_primary` explicitly, because `accent` is theme-independent and an
  `svg` inherits no colour (`views/playlist.rs:616-621`).
- **Mutation without `cx.notify()` is silent.** Every command on `LikedVm` notifies in the same
  method, and `set_library` stays the only writer of `library` so the memo cannot be forgotten by the
  next writer added.
- **A dropped `Subscription` or `Task` fails silently.** `ids_watch`, `like_changed`, `like_refused`
  and `task` move as named fields, not bound to `_`.

## Risks / Trade-offs

- **The interim double consumer.** Between this change and `collection-overview-tab`, both
  `views/collection.rs` and `views/liked.rs` render rows from one `LikedVm`, so a filter typed on one
  is in force on the other. → Accepted and short-lived: the two are never visible at once, the state
  is one library either way, and `collection-overview-tab` deletes the tab and the handle in the same
  commit. The alternative — a second instance — is two hydrations and two lists that can disagree.
- **`CollectionVm` shrinks to almost nothing.** A reviewer could reasonably ask why it survives. →
  It survives because `collection-overview-tab` immediately grows it again with four tabs and two
  shelves; deleting and re-creating it would make that change's diff unreadable.
- **The moved code arrives with no new tests of its own.** → Its existing tests move with it: the
  `#[cfg(test)]` seams (`load_for_test`, `fail_for_test`, `has_task`, `apply_batch_for_test`) and the
  headless tests that drive them are re-pointed at `LikedVm`, so the batch-after-unlike, restore-at-
  index and shared-`Rc` guarantees stay pinned across the move rather than being re-proved later.
- **The duration part will be absent on a slow connection for as long as hydration takes.** On 1300
  liked tracks that is thirteen batches. → Correct behaviour, not a defect: the alternative is a
  wrong number for thirteen frames. If it proves annoying, the fix is a pending affordance, not a
  climbing total.
- **A second entry point could make the crumb read something other than `Коллекция`.** → That is the
  point of decision 2: the crumb, the lit pill and back all read one origin value, so they cannot
  disagree. The design's own rendering is reproduced exactly for the entry point that exists.

## Migration Plan

1. `Route::Liked` and `Route::title` with their unit tests; the three `main.rs` match arms. The app
   compiles and the route is unreachable.
2. `viewmodel/liked_vm.rs` by moving the code named in decision 3; `CollectionVm` reduced;
   `views/collection.rs` re-pointed at the shared handle. **Nothing on screen changes**, which is the
   checkpoint: `cargo test --workspace` green with the moved tests re-pointed.
3. `views/liked.rs`, built in `AppLayout::new`, and the `Route::Liked` outlet arm.
4. The Overview card's navigation arrives with `collection-overview-tab`; until then the route is
   reached in a test and by a temporary call, and the screen is verified through
   `cargo test -p desktop`.

**Rollback** is step 2 in reverse: the move is mechanical and the model layer is untouched, so
reverting restores the `Треки` tab exactly as it stands today.

## Open Questions

- Does the hero's metadata line keep the owner's name when a filter narrows the count? Specified as
  **yes** — the owner describes the library, not the query — but it reads slightly oddly as
  `Анна · 3 трека`. Worth a look in the running app before the change is archived.
- `SessionVm::account_label()` falls back from display name to login (`account.rs:26-33`), so an
  account that never set a name shows its login in the hero. Acceptable; a nicer fallback would need
  copy the design does not provide.
