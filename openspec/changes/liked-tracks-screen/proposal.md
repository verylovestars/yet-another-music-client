## Why

The user's decision removes the `Треки` tab from Collection entirely: the four tabs become `Обзор`,
`Альбомы`, `Плейлисты`, `Артисты`, and the liked tracks get a screen of their own —
`Screen - Liked` (`Jl2FO`) — reached from the Overview's `Мне нравится` card. Nothing about that
list is a *tab*: the design draws it with a 152 px hero, a kicker, a description, an owner-and-count
metadata line, `Слушать` and Shuffle actions, its own filter field and a genre chip row. A tab body
can carry none of that.

The list itself already exists and works. `CollectionVm` owns the whole of it today — the
`LibraryState`, the batched metadata hydration, the filter and its memo, the unlike notice and the
two `LikesVm` subscriptions that follow a like made anywhere in the app
(`packages/desktop/src/viewmodel/collection_vm.rs:25-367`). This change **moves** that ViewModel's
liked-tracks half onto a new `LikedVm` behind a new route, leaving `CollectionVm` holding the
selected tab and nothing else. The sibling change `collection-overview-tab` then removes the tab
and every `Треки` requirement from `collection-library`, with a migration pointing here.

## What Changes

- **`Route::Liked`** — the app's second route that is not a rail destination, and the first one that
  is not *about something* (it carries no identity: there is exactly one liked library per account).
  Reached from the Overview's Liked card, it lights the pill the user came from and returns there,
  through the `origin` machinery `Route::Context` already uses (`viewmodel/app_vm.rs:12-89`). No new
  navigation mechanism, no fifth pill, and `AppVm` is untouched.
- **`viewmodel/liked_vm.rs` — `LikedVm`, built by moving code out of `CollectionVm`.** It takes over
  `library`, `filter`, the `visible` memo, `notice`, `task`, `ids_watch`, `like_changed`,
  `like_refused` and `restores`, together with `load_tracks`/`hydrate`/`apply_batch`/`retry`/
  `clear`/`watch_likes`/`filter_changed`/`set_library` and the `BATCH` constant. `CollectionVm`
  keeps `tab` and `select_tab`. `model/library.rs` does not move: it is framework-free already and
  only its owner changes.
- **`views/liked.rs` — the designed screen.** `PageHeader` with a back control and the crumb
  `Коллекция`; a windowed list whose item 0 is the hero and the filter row, exactly as
  `views/playlist.rs:507-685` builds its own; `ui::TrackRow`s below it wired precisely as the
  `Треки` tab wires them today — liked heart, activate, and the full track menu.
- **`Слушать` plays the visible list in order** through the existing `PlayerVm::play_queue`
  (`viewmodel/player_vm.rs:393`), and a row plays it from that row. **Shuffle** calls
  `PlayerVm::play_queue_shuffled`, which the independent change `player-shuffle` adds; until that
  change applies the control is **absent**, not drawn inert.
- **The hero's metadata line is built only from what the app actually knows**: the account's display
  name from `SessionVm::account_label()` (`viewmodel/session_vm.rs:78`), the liked-id count through
  the existing three-form rule (`model/track_count.rs`), and a total duration summed from hydrated
  rows — omitted until every batch has landed rather than climbing while they arrive. The design's
  `Обновлён сегодня` is **omitted entirely**: its only source is
  `CollectionSnapshot::liked_tracks_updated_at`, which `collection-sync-library` adds, and this
  change invents no date.
- **The filter moves with the list**, at the design's own geometry — 280 × 34, radius 18, `bg-sunken`
  — with the placeholder `"Поиск в любимых треках"`. The chip row beside it is a **slot this change
  leaves empty**; `liked-genre-chips` fills it.
- **The `Треки` tab keeps working while this change stands alone.** `LikedVm` is built once in
  `AppLayout::new` and handed to both the new screen and, transitionally, to `views/collection.rs`,
  so the tab renders from the moved state rather than from a second copy of it.
  `collection-overview-tab` deletes the tab and that handle together.
- **`duration_line` moves into the model layer** from `views/playlist.rs:715`, so two screens state
  a total the same way instead of two views spelling `5 ч 32 мин` separately.

## Capabilities

### New Capabilities

- `liked-screen`: the Liked route — its identity and its way back, the hero and its metadata, the
  play and shuffle actions, the track list and its wiring, the filter, the windowing, and the
  loading / empty / failed / anonymous states. The list, hydration, filter and like-removal
  requirements are carried over — adapted to a screen rather than a tab — from
  `collection-library`, which `collection-overview-tab` removes with a migration pointing here.
  The sibling changes `liked-genre-chips` and `liked-more-menu` add to this same capability.

### Modified Capabilities

- `app-shell`: MODIFIED — `### Requirement: The rail offers four destinations, with Search second`.
  Its non-rail-route paragraph and its `A non-rail route is showing` scenario are written around
  "a playlist or album screen"; the Liked screen is a second such route and the rule is generalised
  to cover any of them.

`page-header` is **not** modified. `### Requirement: The header may carry a back control before its
title` already states the control generally — "a route whose screen is reached from content rather
than from the rail" — and `playlist-screen` established the precedent of using it without a further
delta. This screen fills no `below` slot, so the composition requirement is untouched too.

## Impact

- `packages/desktop`: `model/route.rs` (`Route::Liked`, `Route::title`), `model/duration.rs` (moved
  from `views/playlist.rs`), `model/mod.rs`, `viewmodel/liked_vm.rs` (new — moved code),
  `viewmodel/collection_vm.rs` (loses everything but the tab), `viewmodel/mod.rs`,
  `views/liked.rs` (new), `views/collection.rs` (reads the moved state through the shared handle),
  `views/playlist.rs` (uses the moved `duration_line`), `main.rs` (`route_outlet`, `navbar_id`,
  `navbar_icon`, `AppLayout::new`), `headless.rs`.
- `packages/ui`: **untouched.** `PageHeader::back`, `FilterField`, `TrackRow`, `EmptyState`,
  `SkeletonList` and `AppIcon::Heart` all exist; the filter's placeholder lives in the caller's
  `InputState`, not in the widget (`packages/ui/src/filter_field.rs:44-56`).
- `packages/ymapi`: **untouched.** Every request this screen issues — `liked_track_ids` through
  `LikesVm`, and `YMApi::tracks` in batches (`packages/ymapi/src/client.rs:293`, `:323`) — is one the
  `Треки` tab already issues.
- Depends on nothing new. `player-shuffle` is a **soft** dependency: it supplies
  `PlayerVm::play_queue_shuffled` and `AppIcon::Shuffle`, and the Shuffle control is drawn only once
  it has landed. `collection-overview-tab` depends on this change for the Liked card's destination
  and for the migration target of every removed `Треки` requirement.
