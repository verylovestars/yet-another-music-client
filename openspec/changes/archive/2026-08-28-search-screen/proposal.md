## Why

Search is currently a field that every route carries and a body that every route surrenders.
`views/page.rs::route_page` puts `SearchBar::field()` into `PageHeader::trailing(..)` on all three
routes (`views/page.rs:26`, `:48`) and, whenever the query is non-empty, replaces the route's own
children with `search.body(cx)` (`views/page.rs:19-23`, `:51-57`). Four consequences make that the
wrong shape:

1. **Three ViewModels answer one question.** Home, Collection and Settings each construct their own
   `SearchBar` (`views/home.rs:103`, `views/collection.rs:171`, `views/settings.rs:99`), so three
   `SearchVm`s, three `InputState`s, three 250 ms debounce timers and three lazily-built anonymous
   `YMApi` clients (`viewmodel/search_vm.rs:38-65`) exist at once. Typing the same query on two
   routes issues two requests and produces two independent answers.
2. **Results have to squat in someone else's page.** The search surface has no place of its own, so
   it evicts the route the user was on. Searching from Settings replaces the settings groups; leaving
   the route destroys the query with the view (`openspec/specs/search/spec.md:102-106`). The
   eviction also forces Collection's windowed `Треки` body down to the plain scrolling form while a
   query is active (`views/page.rs:51-59`), which is a second layout path that exists only because
   search has nowhere else to live.
3. **The header pays for a slot two routes do not want.** `page-header` requires the field on all
   three routes (`openspec/specs/page-header/spec.md:73-81`), so the one requirement that describes
   header composition is really a requirement about search.
4. **The screen the design draws does not exist.** `Screen - Search` in `ym-app-design.pen`
   (`G847ny`) is a full route: its own rail destination, a header whose search field spans its full
   width on a line beneath the title and advertises a keyboard shortcut, a type-filter chip row, a
   search-history section, and a `"Часто ищут"` section. None of it has anywhere to render today.
   The same design pass **removed** the search field from the `Home`, `Collection`, `Settings`,
   `Account Menu` and `Home (Dark)` headers — each of those `Header` frames now holds a page title
   and nothing else.

## What Changes

- **Search becomes the app's fourth route.** `Route` gains a `Search` variant, the rail offers four
  destinations in the design's order — `Главное`, `Поиск`, `Коллекция`, `Настройки` — drawn with
  `house`, `search`, `heart`, `settings`, and `AppLayout` owns one `Search` view the way it owns the
  other three. Because the view is root-owned, the query, the results and the chip selection survive
  leaving and re-entering the route.
- **BREAKING for `page-header`: the slot beneath the title empties on every other route, and the
  header becomes a column.** `route_page` and `windowed_route_page` lose their `search: &SearchBar`
  parameter and their body-replacement branch; Home, Collection and Settings lose their `search`
  field, their `SearchBar` construction and their `focus_search` forwarder. The slot survives as an
  optional one with exactly one filler, renamed `PageHeader::trailing` → `PageHeader::below`: the
  designer restacked `Screen - Search` (`G847ny`) on 2026-08-28 so the field sits *under* the title
  rather than beside it, so `PageHeader` becomes `v_flex gap 12` and `trailing` stops naming where
  the slot draws. The axis is unconditional — no variant, no branch on whether the slot is filled —
  because a title-only header renders identically either way and no screen in the design draws a
  horizontal title-plus-trailing header any more. Collection's windowed body stops being downgraded
  to a scrolling column, so the route has one layout path again.
- **`features/search/search_bar.rs` is deleted** and replaced by a route view, `views/search.rs`.
  The five copy constants, the four state renderings and the result-row wiring move with it; nothing
  is duplicated and no compatibility shim is left behind.
- **The field takes the design's new chrome and becomes the only one in the app.** `ui::SearchField`
  stops being `260×32` with a 15 px `text-tertiary` glyph and becomes a row that spans the header's
  full width on its own line beneath the title at height `36`, radius-m 8, fill `bg-sunken`, gap 10,
  padding [0,12], with the `search` glyph at 16 in `text-secondary`, the query at 13/normal, and a
  trailing keyboard-shortcut chip (h 20, `chip-surface`, radius-s 6, padding [0,6], 11/normal
  `text-tertiary`). The old geometry is removed rather than kept as a variant, because after this
  change it has no caller.
- **The shortcut opens the route instead of hunting for a field.** `FocusSearch` and its `cmd-f` /
  `ctrl-f` bindings (`main.rs:33-39`, `:60-63`) are replaced by `OpenSearch` on `cmd-k` / `ctrl-k`,
  which navigates to `Route::Search` and focuses the field. The chip in the field renders the
  binding that actually fires on the running platform — `⌘K` on macOS, `Ctrl+K` elsewhere — rather
  than the mac glyph the design draws unconditionally.
- **The idle body becomes a real screen instead of nothing.** `SearchState::Idle` renders the chip
  row, the search-history section and `"Часто ищут"` instead of an empty `Vec` (`search_bar.rs:102`).
  Emptying the query returns to that body; it no longer returns another route's content.
- **The type chips promise exactly what the wrapper can answer.** `Всё` and `Треки` issue real
  requests — `SearchType::All` and `SearchType::Tracks` — through a new scope argument on
  `YMApi::search`. `Исполнители`, `Альбомы`, `Плейлисты` and `Подкасты` are selectable and render an
  explicitly provisional body naming the chip: the wrapper projects only `TrackSummary`
  (`packages/ymapi/src/client.rs:235-239`), the vendored `SearchType` has **no `Playlists` variant**
  (`yandex-music-0.7.0/src/model/search/mod.rs:39-45`), and there is no album, artist or playlist
  route for a result to open into. No chip is disabled, hidden or silently inert.
- **Search history is recorded, persisted, removable and clearable.** A history entry is created
  only when the user *commits* — presses Enter, or activates a result — so typing `кино` cannot
  leave `к`, `ки`, `кин` behind. Two kinds exist, because two are reachable: a query
  (`"Запрос"`, re-runs the search) and an activated track (`"Трек"`, hands the track to the player).
  Entries are capped, de-duplicated to the top, removed one at a time through the row's `x` control,
  and cleared in one action by `"Очистить"`. The list lives in its own JSON file next to
  `preferences.json` and a bad file degrades to an empty history rather than losing the theme.
- **`"Часто ищут"` is designed placeholder content, visibly marked.** The vendored crate exposes
  `get_search` and `get_search_suggestion` and nothing else
  (`yandex-music-0.7.0/src/api/search/mod.rs:1-2`) — there is no trending, popular-queries or
  top-searches endpoint anywhere in it. The section therefore renders the six designed cards with
  the existing provisional treatment and issues no request, the way `"Недавно прослушанное"` does
  (`openspec/specs/home-feed/spec.md:134-136`).
- **The query is percent-encoded before it reaches the URL.** `SearchOptions::path` interpolates the
  raw text into `search/?text={}` with no escaping
  (`yandex-music-0.7.0/src/api/search/get_search.rs:46-50`), so a query containing `&` or `#`
  silently truncates or corrupts the request today. The wrapper encodes it.
- **Two new pieces of shared vocabulary.** `ui::FilterChip` (h 28, radius 14, padding [0,14]; active
  filled `accent` with a 12/600 label, idle filled `bg-sunken` with a 12/normal `text-secondary`
  label) and `AppIcon::X` with its `x.svg`, which the history row's remove control needs and which
  `icon.rs:127` forces to be a real enum variant rather than a loose file.

Out of scope: search suggestions from `get_search_suggestion`, result paging, an album, artist or
playlist route, and any change to what activating a track does — the player contract is untouched.

## Capabilities

### New Capabilities

None. Search already has a capability; this change moves it onto a route rather than introducing a
second search vocabulary.

### Modified Capabilities

- `search`: the capability changes shape from *a field in every header* to *a route*. The requirement
  **"Results replace the page body while a query is active and the body is restored when it is
  cleared"** is removed — there is no other route's body to replace, and its `"Leaving the route
  discards the search"` scenario is contradicted by a root-owned view. The field's chrome
  requirement is restated at the design's new geometry; the debounce requirement gains the chip
  scope as part of the request; the four-state requirement gains the idle discovery body as a fifth
  observable state; and the keyboard requirement gains `⌘K` and loses the per-route focus dispatch.
  New requirements cover the route and its single field, the chips' honesty rule, query encoding,
  what history may record, where it persists, how it is removed, and `"Часто ищут"`'s provisional
  status.
- `page-header`: the requirement **"The header carries the search field in its trailing slot"** —
  *"The field SHALL be present on all three routes"* — is removed and replaced by one that describes
  what the design now draws: the slot beneath the title is optional, the Search route is its only
  filler, and a route that supplies nothing for it renders a header of just its title. The
  requirement **"Header layout and typography match the design"** is removed and replaced in the same
  delta by **"The header is a column whose height its children derive"**, because the designer's
  2026-08-28 restack makes the header a column at gap 12 where that requirement fixes a horizontal
  row at gap 21 with `justify space_between` and `items center` and the title as the row's leading
  child. Replacing rather than modifying is deliberate: the axis is the requirement's whole subject,
  and its `"A long title yields rather than pushing the trailing slot"` scenario is retired rather
  than carried, because a title and a sibling cannot compete for one row's width on a column. Its
  height rule generalises from "padding plus tallest child" to "padding plus children plus gaps" and
  stays derived, so no header height constant appears.
- `app-shell`: the requirement **"Settings is a rail destination"** pins the rail at *three*
  destinations in a fixed order. It is replaced by a four-destination requirement that keeps every
  guarantee it made about Settings and adds Search between Home and Collection.

## Impact

**Packages touched:** `packages/desktop`, `packages/ui`, `packages/ymapi`.

- **`packages/ymapi`** — `search` gains a scope argument and percent-encodes the query. A small
  `SearchScope` enum is exported carrying only `All` and `Tracks`, so a chip the wrapper cannot
  answer is not expressible at the API boundary. `TrackSummary` is unchanged; no album, artist or
  playlist DTO is added. Two vendored-crate hazards are recorded rather than worked around here:
  `BestResult`'s hand-written `Deserialize` hard-errors on an unrecognised `type`
  (`best_result.rs:58`), and `Playlist` has ten non-`Option` fields
  (`playlist/mod.rs:18-52`) — either can fail the *whole* `Search` deserialisation, which is a second
  reason the unwired chips stay unwired.
- **`packages/ui`** — `SearchField` is re-shaped and gains a shortcut slot; `FilterChip` is added;
  `TrackRow` gains a trailing-control choice so a row can carry `x` instead of `heart`, which
  `track_row.rs:296-316` currently hard-codes; `AppIcon::X` and `assets/icons/x.svg` are added
  through `tools/icons/extract.py`; the `Navbar` doc note about "three items of 38 px with two 6 px
  gaps" (`navbar.rs:19-24`) is corrected. No new colour token is needed — the active chip's label
  follows the existing idiom for content on `accent`, `theme::Tokens::light().text_primary`
  (`views/home.rs:221-223`, `features/player/player_view.rs:471-474`).
- **`packages/desktop`** — `Route::Search` and its pinned order test (`model/route.rs:17`, `:34-39`);
  `model/search.rs` gains the idle-body distinction; new `model/search_scope.rs`,
  `model/search_history.rs` and the history store modelled on `model/preferences.rs:78-158`; new
  `viewmodel/search_history_vm.rs` modelled on `viewmodel/preferences_vm.rs:12-142`; `SearchVm`
  gains the scope, a public `query()` and a commit command; new `views/search.rs`;
  `features/search/` is deleted; `views/page.rs`, `views/home.rs`, `views/collection.rs`,
  `views/settings.rs` and `main.rs` all shed their search wiring. `Settings` loses its
  `player: Entity<PlayerVm>` field, which existed only to build the `SearchBar`.
- **Reconciliation with `render-performance`, which is unarchived and 74/84 tasks done.** That change
  also modifies `search`'s *"Results replace the page body…"* requirement
  (`openspec/changes/render-performance/specs/search/spec.md:3-11`) — the requirement this change
  removes. The guarantees it added there are preserved: the results list stays un-paged and
  unwindowed because the response is a single page of roughly 20 tracks, and it introduces no scroll
  container of its own inside the route's scrolling body. Whichever change archives second must
  carry that union rather than overwrite the other. This change *helps* the same capability in one
  place: deleting the search branch from `windowed_route_page` removes the path that downgraded
  Collection's windowed list to a scrolling column.
- **`design/ym-app-design.md`** is the repo's extracted reference for the `.pen` file, and three of
  its sections are now wrong: §2 draws `NavRailItem ×3`, §3 says every header carries a 260×32
  field, and §10's icon inventory has no `x`. It gains a Search-screen section and loses the claim
  that the field is shared.
- **Two deliberate deviations from the `.pen` file**, recorded so they are not read as defects: the
  section titles render at the app's existing 15/700 `TEXT_SECTION_TITLE` rather than the 15/600 the
  Search screen draws, because Home's shelf titles are 15/700 and one section-title weight is worth
  more than fidelity to a one-screen inconsistency; and the `"Все"` link the design draws beside
  `"Часто ищут"` is not rendered, because unlike Home's `"Все"` it heads a section with no source
  behind it at all.
- **`gpui-component`** — unchanged as a dependency. `InputState` still owns the text buffer, the
  caret and `clean_on_escape`. One binding risk to verify rather than assume: the library binds its
  own actions inside the `Input` key context (`main.rs:56-59` records that this is why `cmd-f` was
  awkward), so `cmd-k` must be confirmed to fire both while the field has focus and while it does
  not.
