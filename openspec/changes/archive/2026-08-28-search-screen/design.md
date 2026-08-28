## Context

Search is the only feature in this app that is a *parameter of every route*. `route_page` takes
`search: &SearchBar` and does two things with it: it puts `search.field()` into
`PageHeader::trailing(..)` (`packages/desktop/src/views/page.rs:26`) and it swaps the route's own
children for `search.body(cx)` when the query is non-empty (`views/page.rs:19-23`). The same shape is
repeated in `windowed_route_page` (`views/page.rs:48`, `:51-59`), which additionally abandons
Collection's windowed list for a plain scrolling column while a query is active.

That coupling is what the new design deletes. `Screen - Search` (`ym-app-design.pen`, node `G847ny`)
is a route: rail item `search` in the second slot, header `"Поиск"` with a field that fills the row,
a chip row, `"История поиска"`, `"Часто ищут"`. Every other screen's `Header` frame in the same file
now holds a `Page Title` and nothing else — verified across `Screen - Home` (`CKst2`),
`Screen - Collection` (`kqt1d`), `Screen - Settings` (`S1y4l`), `Screen - Account Menu` (`y1PH9`) and
`Screen - Home (Dark)` (`nabzi`).

What already exists and is kept:

- `SearchVm` (`viewmodel/search_vm.rs:80`) — query, `SearchState`, `SearchBackend`, one
  `task: Option<Task<()>>` whose reassignment *is* the cancellation, and a 250 ms debounce
  (`search_vm.rs:18`). The state machine is correct; it is instantiated three times and rendered in
  the wrong place.
- `SearchState` (`model/search.rs:12-31`) — `Idle`, `Pending`, `Results`, `Empty`, `Failed`, plus
  `is_query` (`model/search.rs:51`) treating whitespace as empty.
- The five copy constants and the four state renderings in `features/search/search_bar.rs:17-22`,
  `:98-190`, including the `"Повторить"` control wired to `SearchVm::retry`.
- `ui::TrackRow` and `ui::ShelfCard`, which the history rows and the `"Часто ищут"` cards reuse. This
  change defines no second row and no second card.
- `PreferencesStore` / `PreferencesVm` (`model/preferences.rs:78-158`,
  `viewmodel/preferences_vm.rs:12-142`) — the exact shape the history store copies: serde JSON under
  `dirs::config_dir()/dev.lovestars.music/`, one blocking load, best-effort background save, every
  failure degrading to defaults.

Constraints that shape everything below:

- **GPUI has no router.** The showing screen is a value: `Route` (`model/route.rs:6-13`) owned by
  `AppVm` (`viewmodel/app_vm.rs:10`) and read by `AppLayout::render` (`main.rs:258`). Adding a route
  is an enum variant plus five lookups, not a routing table.
- **`render` may not mutate or request a redraw** (`openspec/specs/app-state/spec.md:129-132`), so
  focusing the field on arrival cannot happen in `route_outlet`. It happens on the navigate path,
  which is an event handler.
- **A notify repaints the whole window's view tree** (`app-state/spec.md:151-153`), so splitting a
  ViewModel buys no redraw narrowing. Every split below is justified by ownership alone.
- **`packages/ui` may not know about ViewModels** (`app-state/spec.md:255-257`). `FilterChip` takes
  `active: bool` and a callback; `TrackRow` keeps taking plain values.
- **`svg()` rasterises to an alpha mask** and is tinted by the element's own `text_color`; an svg with
  no colour set on itself paints nothing (`packages/ui/src/navbar.rs:76-82`). The `x` control sets its
  own colour.
- **Icons are 1:1 with enum variants by test.** `icon.rs:127` iterates `Assets.list("icons/")` and
  fails on any embedded file no `AppIcon` variant reaches, so `x.svg` cannot be added alone.
- **The vendored crate bounds what a chip can mean.** `SearchType`
  (`yandex-music-0.7.0/src/model/search/mod.rs:39-56`) is exactly `Artists | Albums | Tracks |
  Podcasts | All`; there is no `Playlists` and no `Best`, and the enum derives nothing at all — no
  `Debug`, `Clone`, `Copy` or `PartialEq` — so it cannot be stored or compared and needs a local
  mirror. `SearchOptions` (`get_search.rs:10-40`) offers `page`, `item_type` and `nocorrect`; there is
  no limit or offset, and page size is the server's choice reported back as `per_page`.
- **The crate does not escape the query.** `SearchOptions::path` builds
  `format!("search/?text={}&page={}&type={}&nocorrect={}")` (`get_search.rs:46-50`). Non-ASCII
  survives `Url::parse`, but `&` and `#` in a query terminate the parameter — a real defect today,
  not a hypothetical one.
- **Nothing in the crate knows about popular searches or history.** `api/search/mod.rs:1-2` is
  `get_search` and `get_search_suggestion`, full stop.

## Goals / Non-Goals

**Goals:**

- One search field, one `SearchVm`, one debounce timer, one client, in one place the user navigates
  to.
- Every other route's header reduced to what the design draws: a title.
- An idle Search screen that is worth arriving at before a single character is typed.
- A chip row that states what it can answer and does not pretend about the rest.
- A history the user can trust: only committed queries, removable one at a time, clearable in one
  action, surviving a restart, and surviving a corrupt file without taking anything else down.
- A keyboard route to search that works from anywhere, and a shortcut hint that tells the truth on
  the platform it renders on.

**Non-Goals:**

- Suggestions from `get_search_suggestion`. The design draws no suggestion list, and adding one would
  add a second debounced request per keystroke.
- Paging. The response is a single page; `"load more"` needs a measurement this change does not have.
- Album, artist, playlist or podcast **results**. Not because the endpoint refuses — `SearchType`
  reaches four of the five — but because there is no route for such a result to open into, and
  `Playlist`'s ten non-`Option` fields (`playlist/mod.rs:18-52`) plus `BestResult`'s
  error-on-unknown-type (`best_result.rs:58`) make reading those branches a way to fail the whole
  response.
- A second track row, a second card, a second chip vocabulary for Home's hero chips, or a windowed
  results list.
- Any change to what activating a track does. `PlayerVm::play_track` is called exactly as
  `search_bar.rs:162` calls it today.
- Cross-device history. The list is local; the crate has no history endpoint.

## Decisions

### 1. `Route::Search` sits second, and the pinned order test is amended rather than deleted

`Route` becomes `{ Home, Search, Collection, Settings }` with `IN_NAVBAR` in that order
(`model/route.rs:17`), matching `Links` in the design (`bsJKD`: Home, Search, Collection, Settings).
`navbar_id` gains `"search"` and `navbar_icon` gains `AppIcon::Search`, which already exists and
already resolves to `icons/search.svg` (`packages/ui/src/icon.rs:27`, `:82`) — the glyph is currently
reachable only from `SearchField`.

`the_rail_offers_three_destinations_in_the_designed_order` (`model/route.rs:34-39`) asserts the
three-element slice verbatim and must fail. It is **renamed and re-asserted** at four elements, not
loosened: the value of that test is that the order is pinned, and a test that stops checking the
order to accommodate a new item is worth nothing.

The rail's own doc note — "three items of 38 px with two 6 px gaps" (`navbar.rs:19-24`) — becomes
false and is corrected in the same commit. Geometry does not change: four 38 px pills with three 6 px
gaps still fit between `NAVBAR_TOP_INSET` 42 and the avatar, because `justify_between` distributes
the slack rather than clipping.

### 2. The Search view is root-owned, so the query survives navigation

`AppLayout` gains `search: Entity<Search>` beside `home`, `collection` and `settings`
(`main.rs:88-118`), built once in `AppLayout::new`. That single decision replaces the
`"Leaving the route discards the search"` scenario (`openspec/specs/search/spec.md:102-106`): the
view is not dropped on navigation, so the query, the chip and the results are still there when the
user comes back.

This is the behaviour the new design implies rather than a free choice. The idle body is a
destination — history and `"Часто ищут"` are things you go *look at* — and a screen that erases what
you typed the moment you check something on Home is a screen you cannot use to compare two things.

*Alternative considered.* **Constructing the view lazily on first navigation and dropping it on
leave** — rejected: it reintroduces the discard, and it would put a `SearchVm` construction on the
navigation path where a debounce timer could be spawned during a redraw.

### 3. `SearchVm` stays one entity; history gets its own

`SearchVm` keeps the query, the `SearchState`, the backend and the task, and gains:

- `scope: SearchScope` — the selected chip,
- `scope_changed(SearchScope, cx)` — records the chip and, when a query is active, re-issues through
  the same debounce path so the two knobs cannot race,
- `committed_query(&self) -> Option<&str>` — the trimmed query when it is a query at all, and the
  accessor the route actually reads: a history entry is seeded from it on Enter and on an
  activation.

`query(&self)` was going to become public here and did not. It stays `#[cfg(test)]`
(`search_vm.rs:116-119`), because `committed_query()` trims and is what a commit needs, so the raw
form has no caller outside the tests that pin the field and the ViewModel staying in step. Making it
public to match this plan would have shipped unused public API to satisfy a sentence.

History goes on a **separate** `SearchHistoryVm`, owned by the `Search` view, not a global. The split
is by ownership and by failure story, not by redraw scope (which a split cannot narrow anyway,
`app-state/spec.md:151`): the history has a different lifetime from a query (it outlives the process),
a different mutation cadence (a commit, a removal, a clear), a persistence path with its own
corruption story, and it is the only part of this screen that is testable with no `SearchBackend` at
all. It is not a global because nothing outside the Search route reads it — the app's globals exist
for state several routes share (`main.rs:96-137`), and adding a fourth for one reader would be
noise.

*Alternative considered.* **Folding history onto `SearchVm`** — rejected: it would make the one
entity that owns an in-flight network task also own a file, so a search test would carry a store and
a history test would carry a backend.

### 4. Chips are a local enum, and only the two wired ones can cross the API boundary

`model/search_scope.rs` holds `SearchScope { All, Tracks, Artists, Albums, Playlists, Podcasts }` —
`Copy`, `PartialEq`, framework-free — with `label()` returning the design's chip text and
`ALL: &[Self]` fixing the row's order. It exists because the vendored `SearchType` derives nothing
(`model/search/mod.rs:39`) and cannot be held in state or compared.

The wrapper's own enum is deliberately *smaller*: `ymapi::SearchScope` has exactly `All` and
`Tracks`, and `YMApi::search(&self, text: &str, scope: SearchScope)` takes it. An unwired chip is
therefore **unrepresentable at the call site** — the honesty rule is enforced by the type system
rather than by a branch somebody can forget. `SearchVm` only issues a request when
`model::SearchScope::wired()` yields `Some(ymapi::SearchScope)`; otherwise it sets the provisional
state and issues nothing.

*Alternatives considered.* **Mapping all six chips onto `SearchType` and rendering whatever comes
back** — rejected twice over: `Плейлисты` has no variant to map to, and reading `albums`, `artists`
or `playlists` from a response means deserialising `Playlist` (ten required fields) and `BestResult`
(errors on an unknown `type`), so one unfamiliar payload would turn a working track search into a
failed one. **Hiding the four unwired chips** — rejected: the design draws six, and this codebase
already has the pattern for a surface that is drawn but not ready — Collection's three unimplemented
tabs (`openspec/specs/collection-library/spec.md:231-233`) and Home's two hero chips
(`home-feed/spec.md:56-58`). Consistency with those beats a shorter row.

### 5. A commit — not a keystroke — writes history

The debounce means a search happens without any user gesture, so "record what was searched" would
record prefixes: typing `кино` would leave `к`, `ки`, `кин`, `кино`. A history full of prefixes is
worse than no history, and de-duplication cannot fix it because the prefixes are genuinely different
strings.

So a history write has exactly two triggers:

1. **Enter in the field** — `InputEvent::PressEnter { secondary }`
   (`gpui-component-0.5.1/src/input/state.rs:93-98`), emitted from the library's own `enter`
   binding inside the `Input` key context (`state.rs:118`, `:1168-1171`) — records the trimmed query
   as `SearchHistoryEntry::Query`. It does **not** issue a request: the debounced search for that
   exact text has already run or is already scheduled, and `SearchVm::query_changed` early-returns on
   an identical query (`search_vm.rs:120`). Enter is a commit, not a submit. The `secondary` flag is
   ignored; there is no second Enter behaviour on this screen.
2. **Activating a result row** — records the track as `SearchHistoryEntry::Track` *and* the query
   that produced it as a `Query` entry, because an activation is the strongest possible evidence that
   the query was the one the user meant.

De-duplication is *move-to-top*, keyed by trimmed case-insensitive text for a query and by track id
for a track, so re-running yesterday's search reorders the list instead of growing it. The cap is 20
entries, oldest dropped — the design draws four, the section is not scrollable on its own (it is a
child of the route's scrolling body), and 20 rows is 20 × `ui::TRACK_ROW_HEIGHT`, well inside the
per-frame budget `render-performance` sets for a design-length list
(`openspec/changes/render-performance/specs/render-performance/spec.md:65-68`).

### 6. History rows are `TrackRow`s with a chosen trailing control

The design's history rows are the `TrackRow` component (`MfHEW`) with the heart slot overridden to
`x` (`XceoA`, `cSF8G`, `b6DFAm`, `QArmk` all set `DwoZZ` to `icon: "x"`). Today that slot is
hard-coded to `AppIcon::Heart` inside `RenderOnce` (`track_row.rs:296-316`) with only `liked(bool)`
and `on_toggle_like` as knobs.

`TrackRow` therefore gains a trailing-control choice rather than a free-form `trailing(AnyElement)`
slot: a small `TrailingControl { Like { liked: bool }, Remove }` value chosen by builder. A free-form
slot would let a caller put arbitrary content — including something taller than
`TRACK_ROW_HEIGHT` — into a row whose declared height a windowed list depends on
(`render-performance/specs/render-performance/spec.md:159-161`). Two named controls at 16 px cannot
do that.

Row content follows the design exactly, which means the second line carries the entry **kind**, not
an artist: title is the query text for a `Query` entry and `"<artist> — <title>"` for a `Track`
entry, and the subtitle is `"Запрос"` or `"Трек"`. The duration column is populated only for a
`Track` entry — `TrackRow::duration` already takes `Option<Duration>`, so a query row simply has
none. The design draws `2:58` next to a `"Запрос"` row; that is mock-up filler and rendering it would
mean inventing a duration for a string.

Activating a `Query` row writes the text into the `InputState` and lets the ordinary change path run
the search — one code path for "the query became X", whatever caused it. Activating a `Track` row
calls `PlayerVm::play_track` with the stored summary, which is why the entry persists
`id`, `title`, `artist`, `cover_uri` and `duration_ms` rather than an id alone: a history row must
render and be playable with no network round trip.

### 7. History lives in its own file, against `preferences.rs`'s stated one-file rule

`model/preferences.rs:21-25` argues for one file: "Two files would mean two load paths, two
corruption stories, and a user who changes the theme from one surface and a playback preference from
another ending up with two files that disagree." That argument is about *preferences*, and search
history is not one. Three properties separate them:

- **It grows.** Preferences are four scalars; history is a capped list of records with track
  metadata. Rewriting the theme file on every committed query is a much larger write on a much hotter
  path.
- **Its corruption story is different.** A malformed history must cost the user their history and
  nothing else. In one file, a truncated write during a history save takes the theme and the three
  playback preferences with it.
- **Nothing can disagree.** The two files share no field, so the "two files that disagree" failure the
  comment warns about cannot occur between them.

So: `search-history.json` in the same `APP_DIR`, a `SearchHistoryStore` that is a near-copy of
`PreferencesStore` (`load()` → empty history on any failure, `save()` → best-effort, `at()` and
`nowhere()` behind `#[cfg(test)]`), and the same background-save-cancels-previous-save pattern
(`preferences_vm.rs:110-120`), which is correct because each save writes the whole file.

The rationale comment in `preferences.rs` is amended in the same commit to say *why* this second file
is not the case it warns against. Leaving it as an unqualified rule with a counter-example next door
is how a codebase teaches the wrong thing.

### 8. `"Часто ищут"` is placeholder content, and `"Все"` is not drawn

There is no endpoint. `api/search/mod.rs:1-2` exposes `get_search` and `get_search_suggestion`; a
grep of the crate for `popular|trending|top_quer` finds only `Artist.popular_tracks`. So the section
renders the six designed cards — `Скриптонит`/`Исполнитель`, `Хиты 2020-х`/`Плейлист`,
`Земфира`/`Исполнитель`, `Инди-волна`/`Плейлист`, `Aigel`/`Исполнитель`,
`Новинки недели`/`Плейлист` — through `ShelfCard::provisional(true)`, which already dims the cover
and carries `ui::PROVISIONAL_NOTE` (`"Пример данных"`), exactly as `"Недавно прослушанное"` does.
The cards are not activatable, because there is nothing to activate.

The `"Все"` link the design draws in the section head (`w3Aaxk`) is **not** rendered. Home's `"Все"`
is specified as always present (`openspec/specs/home-feed/spec.md:100-102`) and heads a shelf with a
real source behind it in an authenticated session; this section has no source in any session state, so
a second inert affordance on top of six provisional cards adds a dead end and no information.

*Alternative considered.* **Deriving `"Часто ищут"` from the user's own history by frequency** —
rejected: it would be a second, differently-sorted view of the list directly above it, and it cannot
produce the kinds the design shows (`Исполнитель`, `Плейлист`), only queries and tracks.

Cards keep Home's fixed width rather than the design's `fill_container`. `ShelfCard`'s text column is
laid out at an absolute width on purpose — `shelf_card.rs:200-245` documents a taffy aspect-ratio
collapse that `w_full()` triggers — so the row is `h_flex gap 19, justify space_between` with
`width(px(140.))`, the value Home already passes.

### 9. The field is re-shaped in place, and the shortcut chip is platform-derived

`SearchField` (`packages/ui/src/search_field.rs:37-66`) has exactly one caller after this change, so
its 260×32 form is **replaced**, not joined by a variant: `w_full()` instead of
`flex_none().w(px(260.))`, `h(px(36.))`, `gap(px(10.))`, `px(px(12.))`, glyph
`size(px(16.))` in `text_secondary`, and the input at `TEXT_BODY` 13/normal. `bg_sunken`, `RADIUS_M`
and `SEARCH_PLACEHOLDER` are unchanged.

**Amended 2026-08-28, after the designer restacked `Screen - Search` (`G847ny`).** The field's width
was first written here as `flex_1().min_w_0()`, which was right while the header was a horizontal row
and the field had to take the width the title left. The header is now a column — `Header` (`g60Hz`)
carries `layout: vertical`, `gap: 12` — so the field has a line of its own and takes all of it:
`w_full()`. `flex_1().min_w_0()` is not merely redundant there but wrong, because on a column
`flex_1` governs *vertical* growth. Nothing else about the field moved; every other number in the
paragraph above stood up to the restack unchanged, which is the useful signal that the chrome was
specified against the widget rather than against its container.

The interior needs no compensating change. `Input` is `size_full` internally
(`gpui-component-0.5.1/src/input/input.rs:355`, editor at `:199`) and the chip is `flex_none`, so the
input column still absorbs whatever the glyph, the two gaps and the chip leave. What changes is only
*what makes the field narrow*: the window, no longer the title's length.

**The "replaced, not a variant" principle now applies twice, and the second application is the
load-bearing one.** It was written here about `SearchField`'s geometry; it is also the reason
`PageHeader` becomes a column **unconditionally** rather than gaining a vertical variant or branching
on whether its slot is filled. After the restack no screen in the design draws a horizontal
title-plus-trailing header — `CKst2`, `kqt1d`, `S1y4l`, `y1PH9` and `nabzi` hold a title alone, and
`g60Hz` is a column — and a title-only header renders identically under either axis, because a gap
separates siblings and there is one child. A horizontal variant would therefore have no screen and no
caller: the same dead weight this decision refused for the field. The slot is renamed `trailing` →
`below` for the same reason the geometry changed: `trailing` names a position along a main axis that
no longer runs that way.

The trailing chip renders the binding that is actually installed on the running platform:
`if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" }`. The design draws `⌘K` because it was drawn
on a Mac; a hint that names a key combination the platform does not have is worse than no hint. The
chip is `flex_none` so the input column, not the hint, is what shrinks.

The chip is always drawn, including while the field is focused. Hiding it on focus would be a
render-time branch on focus state to remove information at the exact moment the field is being used,
and it would make the field's content width jump.

### 10. `OpenSearch` on `cmd-k` replaces `FocusSearch` on `cmd-f`

`FocusSearch` (`main.rs:33-39`) exists to find the showing route's field and focus it — a dispatch
over three routes (`main.rs:189-201`) that has no meaning once there is one field on one route. It is
replaced by `OpenSearch`, bound to `cmd-k` and `ctrl-k`, which navigates to `Route::Search` and then
focuses the field. Both `focus_search` forwarders in the three route views
(`views/home.rs:110-112`, `views/collection.rs:201-203`, `views/settings.rs:105-107`) are deleted with
it.

`cmd-f` and `ctrl-f` are **removed**, not kept as aliases. The chip advertises one binding and it must
be the one that fires; a second undocumented binding is a thing that silently rots. The comment at
`main.rs:56-59` — recording that `gpui_component`'s own `Search` action wins inside the `Input` key
context — is the reason `cmd-f` was awkward, and it goes away with the binding. `cmd-k` itself is
free: `gpui-component-0.5.1` installs no binding on any `-k` chord in any context, so the collision
that made `cmd-f` awkward has no counterpart here. That is a source reading, not a guess, and the
running app still has to confirm it fires both while the field owns focus and while it does not.

Focus on arrival is applied on the navigate path (`AppLayout::navigate`), where an event is being
handled, and never from `route_outlet` or `render` — a redraw or focus request issued during the draw
phase is discarded (`app-state/spec.md:129-132`). Every entry point gets it: the rail item, `⌘K`, and
any future caller of `navigate(Route::Search)`.

### 11. The query is percent-encoded in the wrapper, not in the caller

`ymapi::search` encodes the text before handing it to `SearchOptions::new`. The wrapper is the only
place that knows a URL is involved; `SearchVm` deals in strings a human typed. The encoding set is
the query-component set — `&`, `#`, `=`, `+`, `%`, space and everything non-ASCII — and the test that
proves it asserts on the built request rather than on a live response, so it runs offline.

This is a defect fix riding along, and it is in scope because the chip row makes it worse: `Всё` and
`Треки` now append `&type=` after the interpolated text, so an unescaped `&` in a query no longer
merely truncates the text — it can inject a parameter the caller did not choose.

### 12. `FilterChip` is a new widget; Home's hero chips are left alone

The search chips (h 28, radius 14, padding [0,14]; active `accent` + 12/600, idle `bg-sunken` +
12/normal `text-secondary`) and Home's hero chips (radius 20, padding [8,13], `chip-surface` + 1 px
`border-hairline`, 12/normal, plus a `"Скоро"` badge, `views/home.rs:273-294`) share a word and
nothing else — different height, radius, padding, fill, border and states. One widget with a variant
enum covering both would be a parameter for every one of those differences.

So `ui::FilterChip` is added for the search row, `home.rs`'s private `fn chip` stays exactly where it
is, and the active label uses the established idiom for a foreground on `accent`:
`theme::Tokens::light().text_primary`, with the comment those two existing sites carry
(`views/home.rs:221-223`, `features/player/player_view.rs:471-474`). No new token: `accent` is
theme-independent, so its foreground must be, and `#1A1A1A` is already reachable as
`Tokens::light().text_primary`.

### 13. The route's body is one scrolling column, and the results list stays un-windowed

The Search route uses `PageContent::new(id, handle)` — the scrolling-column form — for every state.
The idle body (chips + up to 20 history rows + one card row) is design-length. The results body is
service-length, but the response is a single un-paged page measured at roughly 20 tracks, which is
the exception `render-performance` already states and justifies
(`openspec/changes/render-performance/specs/search/spec.md:7-11`). Nothing here introduces a
self-scrolling child inside a scrolling ancestor, which that capability forbids because GPUI's
bubble-phase scroll listener would apply one gesture twice.

The chip row scrolls with the body rather than being pinned above it. There is no `position: sticky`
and no backdrop filter in GPUI, so pinning it would mean an absolutely positioned element with an
opaque fill over scrolling content — the exact substitute `page-header` was created to delete
(`openspec/specs/page-header/spec.md:24-38`).

## Risks / Trade-offs

- **A user who expects `⌘F` loses it.** → Accepted. The design puts the hint in the field, and the
  hint has to match a real binding. A `⌘F` that opens a search screen is also the wrong idiom;
  `⌘F` means *find in this page*.
- **`cmd-k` behaving differently inside the `Input` context.** → Checked rather than assumed:
  `gpui-component-0.5.1` binds nothing on a `-k` chord, so nothing shadows it. If the running app
  disagrees, the remedy is an explicit binding in the `Input` context, never a silent fallback to
  `cmd-f`.
- **Four chips that render a provisional body may read as broken.** → Accepted, with the same
  treatment the three unimplemented Collection tabs already carry. The alternative — drawing two
  chips where the design draws six — hides that the app knows about the other four.
- **History leaks what the user searched into a plain file.** → Accepted and bounded: the file holds
  queries and track metadata, never a credential, and it sits beside `preferences.json` in the user's
  own configuration directory. `"Очистить"` deletes the contents; the removal path must actually
  rewrite the file, not just the in-memory list.
- **Two files instead of one, against the recorded rationale.** → Accepted with the argument in
  decision 7 written into the code comment, so the next reader sees the qualification rather than a
  contradiction.
- **The search state now outlives navigation, so a stale result can be shown.** A result fetched ten
  minutes ago is still on screen when the user returns. → Accepted. The alternative is re-issuing on
  arrival, which would fire a request every time the rail is clicked, including when the user came
  back only to read their history.
- **`TrackRow` grows a second trailing mode.** → Accepted; two named 16 px controls cannot break the
  declared row height, which is the property the windowed list depends on.

## Migration Plan

Nothing user-visible persists today, so there is no data migration: the first run after this change
finds no `search-history.json`, `load()` returns an empty history, and the section is simply absent
until the first commit. Rollback is reverting the commit; a stale `search-history.json` left behind
is inert.

The order that keeps the workspace compiling at every step:

1. `packages/ymapi` — `SearchScope`, the scope argument, percent-encoding, and their offline tests.
   Nothing depends on it yet, so `cargo test -p ymapi` is green on its own.
2. `packages/ui` — `AppIcon::X` + `x.svg`, `FilterChip`, `TrackRow`'s trailing control, the re-shaped
   `SearchField`. `TrackRow`'s existing callers keep compiling because the like control stays the
   default.
3. `packages/desktop` model layer — `SearchScope`, `SearchHistory`, `SearchHistoryStore`. Framework
   free, unit-testable with no `App`.
4. `packages/desktop` ViewModels — `SearchHistoryVm`, then `SearchVm`'s scope and commit.
5. `views/search.rs` — the route view, built from `search_bar.rs`'s renderings.
6. The cutover in one step, because it is not separable: `Route::Search`, `AppLayout`'s field,
   `navbar_id`/`navbar_icon`/`route_outlet`, `OpenSearch`, and the removal of `search` from
   `route_page`, `windowed_route_page` and the three route views. Between step 5 and step 6 the app
   has two search fields; it must not be left there.
7. Delete `features/search/`, then the docs: `design/ym-app-design.md` §2, §3, §10 and a new Search
   section, and `navbar.rs`'s three-item note.

## Open Questions

- **Should a `Track` history entry show that it is no longer available?** The stored summary is a
  snapshot; a track can be delisted. This design plays the stored summary and lets the player report
  a failure, because checking availability would mean a request per history row on a screen that
  currently issues none.
- **Should `"Очистить"` ask for confirmation?** This design says no — the app has no confirmation
  dialog anywhere, and one for a list of search queries would be the first. If it turns out users
  destroy long histories by accident, undo is the better answer than a modal.
- **Is 20 the right cap?** It is a judgement, not a measurement: enough that the section is useful,
  small enough that it is a design-length list. The number lives in one `const` in the model layer.
