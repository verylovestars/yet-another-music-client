## Context

Collection is today one tab with content and three without. `CollectionVm`
(`packages/desktop/src/viewmodel/collection_vm.rs`) is a 414-line entity that owns the selected tab
(`:26`), a `LibraryState` of liked tracks (`:27`), a filter string (`:33`), a `(rows, ids)` memo
recomputed on every library replacement (`:44`), an unlike notice, a hydration `Task`, an ids watch
and two like subscriptions with a `HashMap` of optimistic-removal undos (`:64`). `views/collection.rs`
is 1013 lines: a toolbar of four tabs plus a count and `Слушать всё` (`:647-776`), a filter field, a
windowed `v_virtual_list` whose header item packs the toolbar, the field, the notice and the
no-match block into one measured height (`:126-152`, `:385-441`), and five declared pixel constants
that exist only because a windowed list must be told an item's height before it is built (`:48-66`).

Almost none of that survives. `liked-tracks-screen` **moves** the library, the hydration, the
filter, the memo, the notice and the like-watchers to `LikedVm` on `Route::Liked`; this change
removes the `Треки` tab that was their only reason to be here. What is left on Collection is a tab
row that now lives in the page header, and a new first tab, `Обзор`, whose body is three things:
a `Мне нравится` card, a `Любимые исполнители` shelf and a `Мои плейлисты` shelf.

Three interfaces this change consumes are built elsewhere and must be named exactly:

| From | Interface |
|---|---|
| `collection-sync-library` | `LibraryVm` with `ensure_loaded` / `retry` / `clear` / `watch_session`, `LibrarySnapshotState`, and `artists: HydrationState<ArtistSummary>`, `albums`, `own_playlists: HydrationState<PlaylistSummary>` |
| `liked-tracks-screen` | `Route::Liked`, and the removal of the moved logic from `CollectionVm` |
| `player-shuffle` | `PlayerVm::play_queue_shuffled(ids: Rc<[String]>, cx)` and `AppIcon::Shuffle` |

The liked *ids* are not among them: `LikesVm` already owns that answer for the whole app
(`viewmodel/likes_vm.rs:134`, `:151`), and `LikedTracks::shared_ids` (`model/likes.rs:80`) and
`count` (`:94`) are what the card reads.

## Goals / Non-Goals

**Goals.** Move the tabs into the header without giving `PageHeader` a second geometry. Reduce
`CollectionVm` to the two things Collection still owns — which tab, and six tracks' metadata.
Render the Overview from data that already exists or that a named dependency provides. Keep the
three unbuilt tabs honestly provisional.

**Non-Goals.** The `Альбомы`, `Плейлисты` and `Артисты` bodies (their own three changes). The
`Создать плейлист` card (decision 9). The header search field (dropped by decision). A shuffle
*mode* — `player-shuffle` deliberately makes it an action. The liked-track list itself, which is
now a different route. Any artist screen: there is none, which is why an artist card is not a
control.

## Decisions

### 1. Collection builds its own header, the way Search already does

`route_page(id, title, scroll_handle, cx, body)` (`packages/desktop/src/views/page.rs:10-20`) builds
a bare `PageHeader::new(title)`. Collection's header now carries a tab row with a click listener per
tab, so it stops calling `route_page` and composes `PageContainer` / `PageHeader` / `PageContent`
itself.

That is not a new pattern. `views/page.rs:38-44` already records it for Search: *"It builds both
forms in its own `render` rather than calling either function here, because its header carries the
search field and these two build a bare title; what it does with `PageContent` is exactly what they
do."* Collection is the second such route, for the same reason, and the shared scaffold keeps
serving the two routes — Home and Settings — whose header genuinely is a title.

*Alternative rejected — a sixth `beside: Option<AnyElement>` parameter on `route_page`.* Four
callers, one of which would ever pass `Some`. A parameter that is `None` at three call sites is a
worse seam than the composition it hides, and the composition is four lines.

*Alternative rejected — `PageHeader` growing a `tabs(..)` constructor that knows about
`CollectionTab`.* `packages/ui` may not depend on `packages/desktop`, and a UI widget that knows a
feature's enum is the layering violation AGENTS.md exists to prevent. The slot takes an
`AnyElement`; the tab row is built in the view.

### 2. `PageHeader::beside`, and the title stops being full-width when it is filled

`PageHeader` gains a second optional slot beside `below`. The title line already has a conditional
row form — `back` builds one (`packages/ui/src/page.rs:170-200`) — so `beside` extends that branch
rather than inventing one: the line is a bare `div` title when nothing accompanies it, and an
`h_flex().items_center()` when a back control, a `beside` slot, or both are present.

One thing must change inside that branch. The title is `w_full()` today (`page.rs:172-177`), which
is right on a column — width is the cross axis, so `w_full` means "the header's width" — and wrong
on a line that has a sibling, where width is the *main* axis and `w_full` would consume it, pushing
the tabs out. With `beside` filled, the title is `flex_none()` with `overflow_hidden()`: it takes
its own width, the tabs start immediately after it at gap 21, and an over-long title clips instead
of displacing them. The existing full-width behaviour is kept exactly for the two cases that have
it today — no `beside` at all — so Search, Home, Settings and the playlist screen render
byte-identically.

The line's gap is 21 (`Header` on `WkRkf` puts the `Tabs` frame 21 after the `Page Title`), and it
is `theme::SPACE_L`, not `HEADER_GAP`. `HEADER_GAP` is 12 and is the *column's* gap
(`page.rs:78-80`); borrowing it here would tie two measurements from two different design frames
together and move one when the other changed. The back control's own gap stays `SPACE_S`
(`page.rs:18`).

### 3. `CollectionTab` loses `Tracks`; `Overview` becomes the default and the only implemented tab

`packages/desktop/src/model/collection.rs` becomes
`CollectionTab { Overview, Albums, Playlists, Artists }` with `#[default] Overview`, `ALL` in that
order, and `label()` gaining `"Обзор"`. The two predicates keep their names and their meanings and
merely change which variant satisfies them: `requires_account()` and `is_implemented()` both become
`matches!(self, Self::Overview)`. `provisional_subtitle()` returns `None` for `Overview` and the
three existing strings unchanged.

Every one of the file's six unit tests names `Tracks` and is rewritten rather than deleted: the
labels test gains `"Обзор"`, the order test gains `Overview` first, the predicate test's
`is_tracks` becomes `is_overview`, and `the_default_tab_is_the_one_with_content` keeps its name and
asserts `Overview`. Keeping the *shape* of the tests is what makes the diff readable as a rename of
the tab that has content rather than as a rewrite of the model.

The doc comments referring to `Треки` — including the `is_implemented` note about
`get_liked_albums` — stay accurate for the three unbuilt tabs and are amended only where they name
the removed variant.

### 4. `CollectionVm` keeps a tab and a cache; the preview is derived, never stored as a list

After `liked-tracks-screen` takes `library`, `filter`, `visible`, `notice`, `restores`,
`like_changed` and `like_refused`, `CollectionVm` is:

```rust
pub struct CollectionVm {
    tab: CollectionTab,
    /// Metadata for ids the preview has asked about, keyed by id.
    preview_meta: HashMap<String, TrackSummary>,
    /// Ids already requested, so a re-derive does not re-request them.
    requested: HashSet<String>,
    task: Option<Task<()>>,
    likes_watch: Option<Subscription>,
}
```

`preview()` is derived on demand: take the first `PREVIEW_ROWS` (6) ids from
`LikesVm::state().shared_ids()` and map each through `preview_meta`, stopping at the first miss.
Nothing about the preview is stored as a *sequence*, which is what makes every one of the spec's
liked-set scenarios fall out rather than being handled:

- an unlike anywhere removes the id from `LikesVm` → the next derive skips it and the seventh id
  becomes the sixth, with no `RemovedTrack` bookkeeping and no `restores` map;
- a refused unlike puts the id back in `LikesVm` → the next derive draws it again, still cached;
- the count is `LikedTracks::count()` (`model/likes.rs:94`) — the id list's length, never the number
  of hydrated rows — so it is right on the frame the ids land and does not climb (the same property
  `collection_vm.rs:229-231` records for the list it replaces).

`refresh(cx)` runs on every `LikesVm` notify through one `cx.observe`: it computes the first six
ids, collects those in neither `preview_meta` nor `requested`, and if that set is non-empty issues
**one** `YMApi::tracks(missing)` for it. That is the "exactly one metadata request" the spec
requires in the ordinary case, and the only case that issues a second is the one that must: an
unlike promoted an id nobody had asked about. `BATCH` and its chunking go with the list — six ids
never need splitting.

*Alternative rejected — keeping `LibraryState` here and slicing six rows off it.* That is the
414-line ViewModel this change exists to shrink, and it would hydrate the whole library to draw
six rows.

*Alternative rejected — `CollectionVm` reading `LibraryVm` and republishing the shelves.* A second
copy of state that a third entity owns, kept in sync by hand. The view reads `LibraryVm` directly
(decision 7).

### 5. The count is `LikesVm`'s; the duration is nobody's, so it is omitted

The design's meta line is `"128 треков · 7 ч 44 мин"`. The count comes from
`track_count(count)` (`model/track_count.rs:9`), the shipped three-form Russian rule, applied to
`LikedTracks::count()`.

The duration does not exist. It is the sum of `TrackSummary::duration` over the *whole* liked set,
and this change hydrates six tracks. The options were to hydrate all of them here (which is the
Liked screen's job, and would make opening Collection fourteen requests for a 1370-track library),
to sum the six and label it as though it were the total (false), or to leave it out. It is left
out. `liked-tracks-screen` states the duration on its hero, where the whole set *is* hydrated, and
says the same thing there: omitted until every batch has landed. Nothing on this card is a
placeholder for it — no `·`, no ellipsis, no reserved width.

### 6. The card's activate target is a sibling of its actions, not their ancestor

The card both navigates (activate → `Route::Liked`) and holds two buttons. GPUI's click listeners
are bubble-phase, so a play pill nested inside a clickable card fires both handlers on one press.

`ui::TrackRow` solved this already and its comment is the rule (`track_row.rs:444-448`): *"The
activate target is the cover and the text, not the whole row: nesting the like control inside a
clickable row would fire both handlers on one click."* The Liked card follows it exactly. The
`on_click` that navigates goes on the cover, on the title/kicker/meta column and on each preview
row — never on the card. The actions row sits outside every one of those, as a sibling. Nothing
calls `cx.stop_propagation()`, because nothing needs to: the two regions do not overlap. The
consequence is that padding between the regions navigates nowhere, which is what the design draws
anyway (the card's own fill is not a button).

### 7. The shelves are read-only views of `LibraryVm`

Collection's view holds `Entity<LibraryVm>` and reads it in `render`; reading an entity subscribes
this view to its notifies, so a snapshot landing repaints the shelves with no wiring of its own.
`Collection::new` gains the parameter and `main.rs:243` passes the entity it already constructs for
`collection-sync-library`. `Collection`'s existing session subscription calls
`LibraryVm::ensure_loaded` alongside `CollectionVm::load`, and `LibraryVm::clear` on the way out —
the same two-command shape the page already uses for the library it is losing
(`collection_vm.rs:176`, `:308`).

The shelves issue nothing. `Показать все` is `CollectionVm::select_tab(Artists | Playlists)`
through the view's existing `Collection::select_tab` (`views/collection.rs:316-321`), which is what
also resets the scroll offset — so "show all" and a tab press are indistinguishable downstream,
which is the property the spec asks for.

### 8. `ui::ArtistCard`, and the two GPUI cover traps it must not step in

A new `packages/ui/src/artist_card.rs`: `v_flex gap 10`, width 142, `items_center`, an 88 px cover
above a 12/500 name. Built here rather than in the view because `collection-artists-tab` renders a
grid of the same card; a widget shared by two changes belongs in the shared package, and `ui` needs
nothing from `desktop` to draw it (it takes a resolved cover address, exactly as `ShelfCard::cover`
does — `shelf_card.rs:74-80`).

Two hazards are already documented in `ShelfCard` and both apply verbatim:

- **The text column must be `w(self.width)`, not `w_full()`.** `w_full()` is `relative(1.)`, and a
  loaded `Img` writes its bitmap's aspect ratio into `style.aspect_ratio`
  (`gpui-0.2.2/src/elements/img.rs:335-336`), after which a percentage cross-axis width collapses
  the column to a single glyph. `shelf_card.rs:220-260` records the three-way experiment that
  established this. An artist name stacked one letter per line is exactly the failure it describes.
- **The round cover needs `overflow_hidden()` on the box *and* the radius on the `img`.** A box's
  `rounded()` shapes its quad and clips nothing; GPUI installs a clip only through
  `style.overflow_mask` (`gpui-0.2.2/src/style.rs:559-563`), and that mask is a plain rectangle
  (`window.rs:1283-1286`). So the rectangle stops a wide cover bleeding over the neighbouring card
  and the radius on the image is what rounds it. `ObjectFit::Cover` on a square box makes the fitted
  bounds equal the box for the service's square `WxH` artwork, so the circle closes; genuinely
  non-square artwork keeps square corners on the overflowing axis, because GPUI has no rounded
  content mask to ask for. This is a known and accepted limit, identical to `ShelfCard`'s.

The card takes no `on_activate`. Following `ShelfCard`'s own rule (`shelf_card.rs:118-121`): *"Only
a card that actually does something claims to be a button"* — no handler, so no `cursor_pointer` and
no hover. There is no artist screen to open, and the constructor offering a handler would invite one
to be wired to nothing. When `artist-screen` exists, adding the builder method is a two-line change
to this file.

### 9. The type scale gains nothing, and neither does the icon set

The design draws the card title at 24/700 and the section titles at 16/700. The shipped scale has
`TEXT_HERO` 26/700/1.15 and `TEXT_SECTION_TITLE` 15/700/1.2 (`theme.rs:88`, `:92`). The playlist
screen already took this trade — its hero is drawn at 28/700 and rendered with `TEXT_HERO`, its
11/600 kicker with `TEXT_MICRO` (`views/playlist.rs:556`, `:564`) — and two more one-off rows on a
scale that is meant to be closed would be worse than a one-pixel difference at two places. The
kicker is `TEXT_MICRO`, the card title `TEXT_HERO`, the section titles `TEXT_SECTION_TITLE`, the
preview title `TEXT_SMALL` at medium, the preview artist and duration `TEXT_MICRO`.

Every glyph exists: `AppIcon::HeartFilled` for the card cover (`icon.rs:108`), `AppIcon::Play` for
the pill (`:115`), `AppIcon::ArrowRight` for `Показать все` (`:97`) — the design draws
`chevron-right`, and `arrow-right` is the shipped member of that family, already used for the same
"go there" meaning. `AppIcon::Shuffle` arrives with `player-shuffle`; this change adds no icon and
extracts no sprite.

The `accent` fill is theme-independent, so anything drawn on it must be too: the heart and the play
glyph take `theme::Tokens::light().text_primary`, the same call the current play-all pill makes
(`views/collection.rs:759-770`), which is the app's spelling of the design's `#1A1A1A`.

### 10. No `Создать плейлист` card here

The design draws it first in the playlists row. This change has no create command — the endpoint,
the dialog and the provisional card are `collection-playlists-tab`'s — and a card that opens
nothing is the promise this codebase refuses to make (the same reason decision 8 gives an artist
card no handler, and the same reason `ShelfCard` withholds the cursor). The row is the four own
playlists and nothing else. `collection-playlists-tab` may add the card to this shelf when it can
make it work.

### 11. Collection leaves the windowed list, and six constants leave with it

The Overview's length is fixed by the design — one card, at most six artists, at most four
playlists — so `render-performance`'s windowing rule is not engaged: it governs lists whose length a
service response decides. `views/collection.rs` therefore drops `windowed_route_page`,
`v_virtual_list`, `VirtualListScrollHandle`, `ItemSizes`, the `built_rows` test cell, the
`header_height` function (`:126-152`) and the five constants that existed only to feed it —
`TOOLBAR_HEIGHT`, `NOTICE_HEIGHT`, `NO_MATCHES_HEIGHT`, and the `FILTER_HEIGHT` / `SKELETON_ROWS`
imports (`:48-66`). One scroll handle remains, and the page has exactly one scrolling surface in
every state.

This is a temporary simplification with a known end: `collection-albums-tab`,
`collection-playlists-tab` and `collection-artists-tab` render grids whose length is a service
response and will each bring windowing back for their own body. That is why `PageContent::framed`
and `windowed_route_page` are left in place rather than deleted — they have callers again shortly,
and Search uses them today.

### 12. Two sources, two states, no shared spinner

The card follows `LikesVm`; the shelves follow `LibraryVm`. Each renders its own loading, failed and
loaded form, and neither gates the other — a snapshot failure must not blank a perfectly good Liked
card, which is what one page-level `is_loading` would do. Loading is `ui::Skeleton` in the shape the
content will take (`skeleton.rs:81`, `:90`): the card's cover block and text bars, six 88 px blocks
at radius 44, four 128 px blocks at radius 12. `ui::SkeletonList` is not used — it draws rows.

Failure is `ui::EmptyState` (`empty_state.rs:47-65`) with a `PillButton` action: the card's retry
goes to `LikesVm::ensure_loaded`, a shelf's to `LibraryVm::retry`, and both go through
`Collection::reset_scroll` (`views/collection.rs:333`) for the same reason a tab switch does. A
partially failed hydration is not a failed shelf: the artists that arrived are drawn, because
`HydrationState` distinguishes "the snapshot failed" from "one of the ids did not resolve", and
only the first is a state the user can retry into.

## GPUI constraints that shape this

- **No `position: sticky`, no z-index.** The tabs are fixed because they are in the header, which is
  a *sibling* of the scroll area (`page-header`), not because anything is pinned. This is the whole
  mechanism: there is no other one available.
- **Bubble-phase clicks with no automatic stop.** Decision 6. The card's two clickable regions are
  siblings, never nested.
- **Alpha-mask SVG tinting.** `svg()` keeps only the alpha channel, so every glyph takes its colour
  from `text_color` on its own element and a glyph with no colour set paints nothing. The heart and
  the play glyph on `accent` take `Tokens::light().text_primary` (decision 9).
- **No backdrop filter.** Nothing here is translucent; the card is a flat `bg-sunken` fill on the
  card surface, and the header still paints no background of its own.
- **Aspect-ratio-driven layout collapse and rectangle-only content masks.** Decision 8, both
  inherited from `ShelfCard`'s written-down experiments.
- **Mutation requires `cx.notify()`.** `CollectionVm::refresh` notifies after a batch lands;
  reading `LibraryVm` in `render` is what subscribes the view to its notifies. No state is written
  during `render` — `preview()` is a pure derive over a `HashMap` and an `Rc<[String]>`, six lookups.

## Risks / Trade-offs

- [This change is written against three interfaces that do not exist yet — `LibraryVm`,
  `Route::Liked`, `play_queue_shuffled`] → each is named exactly as its own change defines it, and
  the tasks are ordered so the three land first. If a name moves, the fix is mechanical and local to
  three call sites.
- [Three sibling changes — albums, playlists, artists — edit the same three files] → they touch
  disjoint regions (`body()`'s match arms) and rebase on whichever lands first. This change lands
  the shared scaffolding they all need, so it goes first among the four.
- [The preview issues a second small request when an unlike promotes an unhydrated id] → bounded by
  one id per unlike, and only while Collection is open on `Обзор`. The alternative — pre-fetching a
  buffer of ten — spends a larger request on every open to save a rare small one.
- [`preview_meta` grows for the life of the route as ids are promoted] → it is bounded by the
  number of unlikes performed in one visit, each entry a `TrackSummary`, and `clear()` drops the map
  on sign-out. Not worth an eviction policy.
- [Omitting the duration diverges visibly from the design] → deliberate and specified. A number the
  app has not computed is left out rather than estimated; the Liked screen shows it where the data
  exists.
- [`PageHeader` now has two optional slots, and a third would be a smell] → the capability names
  both fillers exhaustively (Search below, Collection beside) and forbids a second geometry, so a
  third slot is a conversation the spec forces rather than a change someone can slip in.

## Migration Plan

No data, no persistence, no schema. The migration is of *requirements*: eight `collection-library`
requirements about the `Треки` tab are removed here and restated on `liked-screen` by
`liked-tracks-screen`, each with a `**Migration**` naming its destination. The two changes must land
in that order — `liked-tracks-screen` first, so the logic has somewhere to be before this change
takes its call sites away — and the delta files say so.

Rollback is `git revert`: the Overview is additive to the shell and removes no interface any other
route uses. `route_page` and `windowed_route_page` keep their remaining callers throughout.

## Open Questions

- Does `LibraryVm` expose the snapshot's artist order, or only the hydrated set? The spec says
  "the snapshot's order", which assumes `liked_artist_ids` is the order and hydration fills it in.
  If `collection-sync-library` publishes hydrated artists in completion order instead, the shelf
  must sort by the id list itself — a three-line change here, and worth confirming when that change
  lands rather than guessing now.
- The design draws the artist row as six cards at 142 px inside a 959 px card. Six × 142 + five ×
  21 = 957, so the row exactly fits at the designed window width and will overflow on a narrower
  one. Whether the row clips, wraps or scrolls horizontally at small widths is left to
  `collection-artists-tab`, which owns the grid; the Overview draws at most six and lets the row
  clip, which is what the shelves on Home already do.
