## Context

Collection today is one bold English word. `views/collection.rs` renders `PageContainer[PageContent(sections), PageHeader::Text.sticky(..).child("Collection")]`; `sections` comes from `CollectionVm::sections(signed_in)`, a unit struct filtering `CollectionSection::ALL = &[Favorites]` by `requires_account()`. `features/favorites/mod.rs` is 21 lines and renders a heading with no content. That was `guest-mode`'s deliberate freeze, and this change thaws it.

`design/ym-app-design.md` §5 specifies the replacement: a toolbar (`h_flex gap 21, justify space_between`) of four tabs and an actions cluster, then a `v_flex` of full-width TrackRows. §4.3 specifies the TrackRow component. §1 supplies every token. §3 supplies the header row — which belongs to the sibling `page-header-and-search` change, not this one.

What the API can actually serve, verified against the vendored crate at `~/.cargo/registry/.../yandex-music-0.7.0`:

- `YMApi::liked_track_ids()` wraps `get_liked_tracks` → `GET /users/{uid}/likes/tracks`, and returns **ids only**. It is account-bound twice over: it calls `require_account()`, and it returns `ApiError::RequiresAccount` when `Auth::Account { uid: None }` — the uid is learned only by `YMApi::account()`. So the load sequence is necessarily `account()` → `liked_track_ids()` → metadata.
- `YMApi::track(id)` returns one `TrackSummary { id, title, artists, cover_uri, duration }`. The crate also exposes `get_tracks` (`POST /tracks`, `GetTracksOptions::new(ids)`), which is a batch of the same thing. One request per liked track is not viable for a library of hundreds; the batch is.
- The crate exposes `add_liked_tracks` and `remove_liked_tracks`, both `POST /users/{uid}/likes/tracks/{add-multiple,remove}` with a comma-joined `track-ids` form field, both returning a revision `u64`.
- The crate exposes **no** `get_liked_albums`, `get_liked_artists` or `get_liked_playlists`. The only reachable route to those is `collection_sync` (`POST /collection/sync`), returning `Collection { liked_albums, liked_artists, liked_clips, liked_playlists, liked_tracks }` where every entry is a bare id and a timestamp (`LikedAlbum { album_id: u64, timestamp }`, `LikedArtist { artist_id: u64, .. }`, `LikedPlaylist { composite_data: { uid, kind }, .. }`). Rendering any of them needs a second fan-out through `get_albums`, `get_artist` (no batch form) or `get_playlists`.
- Nothing in the app renders a remote image today. `TrackSummary::cover_uri` reaches no view.

GPUI constraints that shape this design:

- **No `position: sticky`.** §5 makes the toolbar a child of the scroll area, so it scrolls with the list. There is no sticky mode to fall back on and none is wanted — §9 records that the sticky header was already painting a flat `content_background` substitute because there is no backdrop filter.
- **No backdrop filter.** Every surface here is flat: the active tab is a filled `surface-raise` rectangle, the pill is a filled `accent` rectangle, the row hover is a filled `hover-overlay` rectangle.
- **No z-index.** Nothing in this surface overlaps anything, so nothing depends on paint order. If a future confirm-dialog for unliking is wanted, it must go through `gpui_component::Root`'s overlay layer, not a sibling.
- **No CSS grid.** The tab row, the actions cluster and the track list are `h_flex` / `v_flex` with `gap`, per §9.
- **`svg()` rasterises to an alpha mask** tinted by the element's own computed `text_color`; colour in the file is discarded and an svg with no `text_color` on itself paints nothing. The `play` glyph inside the accent pill and the `heart` on every row must each set their own colour.
- **A flex child that must shrink needs `min_w_0()`.** A TrackRow's meta column sits between a fixed 40 px cover and a fixed like/duration cluster; a long Russian title will otherwise push the duration off the row.
- **No transitions or animations** (`MOTION_INTENSITY 2`, §9). State changes are instant; a loading state is a different rendering, never a fade.
- **Reading an entity in `render` is the subscription**, and mutation without `cx.notify()` is silent. Every command below notifies.

## Goals / Non-Goals

**Goals:**

- The Collection route matches §5 exactly, in both themes, with every token and type value quoted from the design.
- `Треки` shows the signed-in account's real liked tracks, fetched through `ymapi`, with in-flight work, emptiness and failure each representable and each distinguishable on screen.
- The count is derived from what was loaded and reads as correct Russian for every number.
- Activating a row or `"Слушать всё"` puts the player into a defined state, deterministically, with no audio.
- An anonymous user gets a coherent, non-dead-end screen, and signing in fills it without re-navigating.
- No endpoint is invented. Every request maps to a method that exists in `yandex-music` 0.7.0 today.

**Non-Goals:**

- Audio decode and output. Unchanged from `guest-mode`: "playback" here means player *state*, verified by the UI state reached, not by sound.
- The header/search row (`page-header-and-search`), the shell and content card (`app-shell-redesign`), the player bar's internals (`player-bar-redesign`).
- Defining the `TrackRow` widget. `home-feed` owns it; this change consumes it and requires that Collection not diverge from Home's rendering of it.
- Album, playlist and artist libraries as real content. Explicitly deferred, explicitly labelled on screen.
- Sorting, filtering, search-within-collection, multi-select, drag reordering, playlist creation. None appears in §5.
- Pagination controls. The list is one continuous scroll; batching is a fetch strategy, not a UI.
- Liking a track that is not already liked from this surface.

## Decisions

### The three non-track tabs render a provisional placeholder, not an empty list

`Альбомы`, `Плейлисты` and `Артисты` render a two-line block: a title `"Раздел ещё не готов"` (13/500 `text-primary`) and a subtitle (12/normal `text-tertiary`) naming the tab — `"Альбомы появятся позже"`, `"Плейлисты появятся позже"`, `"Артисты появятся позже"`. No request is issued for these tabs in any session state.

Two reasons, both load-bearing:

1. **The design specifies no card for them.** §5 gives Collection a toolbar and a track list, and nothing else. The only card component in the whole design is the Home ShelfCard (§4.2), which is sized and spaced for a Home shelf row of six. Reusing it as a Collection grid would be inventing a layout the designer did not draw — and there is no CSS grid in GPUI, so "a grid" would additionally mean inventing a wrapping strategy out of nested `h_flex`es.
2. **The data is two round trips away.** `collection_sync` yields ids only. Albums would then need `get_albums`, playlists `get_playlists` keyed by `uid:kind`, and artists `get_artist` **one at a time** — the crate has no batch artist endpoint. That is three more `ymapi` wrappers and three more loading state machines, for content with no approved rendering.

*Alternative considered — wrap `collection_sync` and ship all four tabs.* Rejected on both counts above. It is recorded here rather than dropped, because it is the correct next step: `collection_sync` is the endpoint, it exists, and the follow-up change does not have to rediscover it.

*Alternative considered — render the three tabs as an empty list ("no albums yet").* Rejected outright, and the spec forbids it. It is a lie: it reports the user's library as empty when the truth is that we did not implement the tab. A user with 200 saved albums would be told they have none.

*Alternative considered — hide the three tabs until they work.* Rejected: §5 draws four tabs, the tab row is the structural skeleton of the screen, and hiding three of four would make the toolbar diverge from the design for every user forever. A visible tab that says it is not ready is honest; an absent tab is a silent deletion of designed structure.

### Only `remove_liked_tracks` is wrapped; `add_liked_tracks` is not

Every row in `Треки` is, by construction, a liked track. The only transition reachable from this surface is unliking. So `ymapi` gains exactly one mutation wrapper, `YMApi::unlike_track`, and `add_liked_tracks` stays unwrapped until a surface exists that can reach it (Home's rows — `home-feed`'s concern).

Activating the heart removes the row from the list immediately and decrements the count; on failure the row is restored at its original index and `"Не удалось убрать трек из коллекции"` is shown. There is no undo affordance: re-liking would need the wrapper we just declined to add, and a disabled "undo" is worse than none.

*Alternative considered — leave the heart inert, as guest-mode left everything.* Rejected. The endpoint exists in the crate; the project rule is to wire real calls where they exist or are cheap to add, and this one is cheap — it reuses the `uid` the client already caches for `liked_track_ids()`, and the guard is a copy of that method's.

*Alternative considered — wrap both, and keep an unliked row in place with a hollow heart so it can be re-liked.* Rejected: it makes the list contain tracks that are not in the collection, which breaks the count, breaks the `"Слушать всё"` queue definition, and requires a rule for what happens to the hollow row on the next load. Removal is the simpler invariant.

*Alternative considered — confirm before unliking.* Rejected: a modal needs the `Root` overlay layer (no z-index) and appears nowhere in the design.

### The count is derived from the id list, and pluralised by the standard Russian rule

The design shows `"128 треков"`. The number is `n` = the length of the loaded liked-track **id** list — not the number of rows whose metadata has arrived, so the count is correct and stable from the first frame after the ids land, while metadata is still hydrating. Before the ids land, and in every state that is not a loaded non-empty `Треки`, no count is rendered at all.

The noun agrees with `n` by the standard three-form rule:

```
last_two = n % 100
last     = n % 10

if 11 <= last_two <= 14        -> "треков"   // 11, 12, 13, 14, 111, 112 …
else if last == 1              -> "трек"     // 1, 21, 101 …
else if 2 <= last <= 4         -> "трека"    // 2, 3, 4, 22, 103 …
else                           -> "треков"   // 0, 5..9, 25, 130 …
```

The teens exception is checked **before** the last-digit cases, which is the whole difficulty of the rule: `11` and `111` end in `1` but take `треков`, not `трек`. The design's own `128` exercises the default branch (`28` is not in `11..=14`, `8` is not in `1..=4` → `треков`), so the design value is reproduced exactly. This lives in `model/`, framework-free, and is unit-tested over `0..=200` plus `1000..=1015` — no `App`, no `Window`, no `Context`.

*Alternative considered — always `"треков"`, matching the one number the design shows.* Rejected: it is correct for 128 and wrong for a user with 1, 2, 3, 4, 21 or 22 tracks — a very common case for a new account, and exactly the case a first-run user sees. The design shows one sample, not a rule.

*Alternative considered — sidestep grammar with `"Треков: 128"`.* Rejected: it is not the string in the design, and the design's copy is authoritative.

*Alternative considered — pull in a pluralisation crate, or route it through `rust_i18n` (already in the graph via `gpui_component::set_locale`).* Rejected as disproportionate: one Russian noun, one rule, twelve lines and a table-driven test. A dependency would also put the string outside `model/`, where it is trivially testable.

*Alternative considered — count the hydrated rows instead of the ids.* Rejected: the number would climb visibly while batches arrive, which reads as a bug.

### One `LibraryState` enum, not a bag of booleans

```
LibraryState::Idle                              // never loaded (anonymous, or route not yet opened)
LibraryState::Loading                           // ids and/or the first metadata batch in flight
LibraryState::Loaded { ids, rows }              // ids is the count; rows hydrate into it
LibraryState::Failed { reason }                 // typed, retryable
```

`Loaded { ids: [], rows: [] }` is a genuinely empty collection and reads `"В коллекции пока нет треков"`. `Failed` reads `"Не удалось загрузить коллекцию"` with a `"Повторить"` action. They are different variants because they mean different things and must never render alike — a `is_loading: bool` + `Vec<Row>` pair makes "failed" and "empty" the same value, which is how a network outage ends up telling a user their library is empty.

`Loading` is a distinct variant rather than an overlay on stale data: the list is either the account's or it is not.

### Ids in one request, metadata in batches of 100, count immediately

`liked_track_ids()` returns the whole id list in one response. Metadata is then fetched with the new `YMApi::tracks(&[String])` batch wrapper, 100 ids per request, appended in order as each batch resolves. The count is live from the moment the ids arrive.

The batch endpoint does not promise response order, so the wrapper reorders results to the requested id order before returning. Ids the service does not answer for are dropped rather than rendered as blank rows; the count still counts them, because they are in the collection.

*Alternative considered — `YMApi::track(id)` once per id.* Rejected: a 500-track library is 500 requests. `get_tracks` is already in the crate.
*Alternative considered — one request for the whole list.* Rejected: an unbounded POST body against an undocumented endpoint with no stated limit. Batching is the conservative read.
*Alternative considered — fetch only the visible window and hydrate on scroll.* Rejected as premature: it needs viewport plumbing out of `ScrollHandle` that nothing else in the app has, and 100-at-a-time already puts the first screen up immediately.

### Switching a tab scrolls the page back to the top

There is one `ScrollHandle`, render-local on the view. Selecting a tab resets its offset to 0.

This is a consequence of the design, not a preference: §5 places the toolbar *inside* the scroll area, so the tab row scrolls away with the list, and GPUI has no `position: sticky` to pin it. If the offset were preserved across a switch, a user 900 px down `Треки` who clicks `Альбомы` would land in the middle of a short placeholder with the tabs they just clicked scrolled out of view — or, worse, past the end of the new body. Resetting means the tab row is always visible immediately after the interaction that used it.

Within a tab the offset is untouched: scrolling, unliking a row, a metadata batch arriving and a re-render all leave the position alone. Reloading the tracks list — retry, sign-in, sign-out — resets to the top, because the content is a different list. The handle stays render-local: a scroll position is meaningless once the view is gone, so it does not go on the ViewModel (`app-state`'s "View layer holds no domain state" cuts the other way here — the handle is exactly the render-local state that requirement permits).

*Alternative considered — a `ScrollHandle` per tab, restoring each tab's own offset.* Rejected for the toolbar-scrolls-away reason above; it also makes three of the four handles permanently 0, since the placeholder bodies do not scroll.
*Alternative considered — pin the toolbar above the scroll area.* Rejected: it contradicts §5, and it re-creates the sticky-substitute the designer explicitly removed in §9.

### `"Слушать всё"` and row activation are the same command

Both call one new `PlayerVm` command taking the ordered track ids and a start index: the pill passes index 0, a row passes its own index. The queue is the current list order — the liked-track id order as the service returned it, including ids whose metadata has not arrived yet, so the queue does not change shape as batches land.

The command sets the player's current track and puts the transport into the playing state. **No audio is produced**; this is the same non-goal `guest-mode` recorded. Row activation additionally calls `SessionVm::evaluate_playback(track_id)`, so the guest preview constraint appears on the player surface before the preview would run out — `guest-mode` requires that, and a row that sets a track without it would break a shipped requirement.

When the visible tab has no playable rows — loading, failed, empty, anonymous, or one of the three provisional tabs — the actions cluster (count **and** pill) is **not rendered**. The `h_flex gap 21, justify space_between` toolbar then holds only the tab row, which is a legal layout for it.

*Alternative considered — render the pill disabled/dimmed.* Rejected: §1 defines no disabled variant of `accent` and no disabled text token. Picking an opacity would be inventing design. Absence needs no token.
*Alternative considered — keep the pill live and let it no-op.* Rejected: a button that looks live and does nothing is indistinguishable from a broken one.
*Alternative considered — start playback of the first *hydrated* row rather than the first id.* Rejected: the queue would then differ depending on how far hydration got, so the same click would do different things a second apart.

### The anonymous form is an invitation, not an error and not an empty list

The toolbar renders identically in both session states — four tabs, same labels, same active styling. What differs is the `Треки` body: for an anonymous session it is `"Войдите, чтобы увидеть свою коллекцию"` (13/500 `text-primary`) plus a `"Войти"` action, and the actions cluster is absent. No request is issued — `liked_track_ids()` would return `ApiError::RequiresAccount` anyway, and `guest-mode` forbids issuing it.

Signing in from that action, or anywhere else in the app, moves `SessionVm` to `Authenticated` and notifies; Collection reads the session in `render`, so it re-renders, and the load command runs on the transition — the list fills with no manual refresh and no re-navigation. Signing out runs the clear command: `LibraryState` returns to `Idle`, the ids and rows are dropped, and the anonymous invitation replaces them on the same frame. Account-bound content is never left on screen after the account goes away.

`Альбомы`, `Плейлисты` and `Артисты` show the same provisional block in both states — they are not implemented for anyone, and a guest must not be told that a missing feature is a missing account.

### Covers stay `cover-placeholder`; no remote image loading in this change

TrackRow covers render the flat `cover-placeholder` token (light `#DCDCDC`, dark `#2A2926`). `TrackSummary::cover_uri` is carried into the row's data but not painted.

Nothing in the app loads a remote image today. Yandex cover uris are size-templated (`…/%%`) and need a size substituted, a fetch, a decode, a cache and a failure rendering — that is an image-loading capability, not a line in a row widget, and it belongs in `packages/ui` alongside the widget that needs it.

The binding constraint is consistency: `TrackRow` is one widget, defined by `home-feed`, rendered on both screens. **Collection renders covers exactly as Home does.** The sibling `home-feed` change reaches the same conclusion independently and for the same reasons — its decision *"Covers are flat tints; remote image loading is a change of its own"* records that a Yandex `cover_uri` carries a literal `%%` size placeholder for which `yandex-music` 0.7.0 ships no substitution helper, and that a GPUI remote-image path needs an HTTP-backed loader, a cache, a decode-failure path and a per-item placeholder. That work applies to the player bar's 52 px cover and to Collection's rows as much as to Home, which is exactly why it is its own change.

If a later change lands cover loading, Collection gets it for free through the shared widget and this decision costs nothing. What is forbidden is divergence — a Home row and a Collection row must not look different. The spec states the constraint that way so it stays true under either outcome.

*Alternative considered — load covers here only.* Rejected: it would fork the widget or push a per-call-site flag into it, and the two screens would visibly disagree.

### New Russian copy is an extension beyond the design — recorded here

`design/ym-app-design.md` §5 supplies exactly four strings for this screen: `Треки`, `Альбомы`, `Плейлисты`, `Артисты`, plus the count `"128 треков"` and the pill `"Слушать всё"`. It draws only the loaded, populated, signed-in state. Every string below is **new copy this change introduces**, not extracted from the design, and should be reviewed as such:

| state | copy |
| --- | --- |
| loading `Треки` | `"Загружаем треки"` |
| empty collection | `"В коллекции пока нет треков"` / `"Отмечайте треки сердечком, чтобы они появились здесь"` |
| load failed | `"Не удалось загрузить коллекцию"` + action `"Повторить"` |
| anonymous | `"Войдите, чтобы увидеть свою коллекцию"` + action `"Войти"` |
| unimplemented tab | `"Раздел ещё не готов"` / `"Альбомы появятся позже"` · `"Плейлисты появятся позже"` · `"Артисты появятся позже"` |
| unlike failed | `"Не удалось убрать трек из коллекции"` |
| count noun | `"трек"` / `"трека"` / `"треков"` |

All of it is Russian, and uses `ё` where Russian does (`Раздел ещё не готов`, `сердечком`). All of it reuses type and colour roles the design already defines (13/500 `text-primary` for a title line, 12/normal `text-tertiary` for a subtitle, per §1) rather than introducing new ones. None of it is worded as a crash: `guest-mode` set the precedent that a limit is not an error, and `model/playback.rs` already has a test asserting no notice contains "error"/"failed"/"crash" — the same discipline applies here, with the one deliberate exception that a genuine fetch failure *is* reported as a failure, because it is one.

If the designer later supplies real copy for any of these, it replaces ours verbatim.

## Risks / Trade-offs

- **`liked_track_ids()` needs a uid that only `account()` sets.** A load that skips `account()` returns `RequiresAccount` and would be rendered as a failure — a wrong, confusing message for a signed-in user. → The load command calls `account()` first, every time, and the task ordering is spelled out in `tasks.md`. The headless test for the signed-in path fails if the order is wrong.
- **A large library means many batch requests.** 1000 liked tracks is 10 `tracks` calls after the id call. → Rows render as batches land; the count is right from the first. Accepted: no virtualisation in this change, and the design's list is a plain `v_flex`.
- **A very large library means a very long `v_flex`.** GPUI rebuilds elements every frame and there is no list virtualisation here. → Accepted for now and recorded as an open question; `gpui_component::list` exists if it bites.
- **Three of four tabs ship unimplemented.** This is a visible hole in a shipped screen. → Mitigated by mandatory provisional copy that names the tab and says "позже", never "пусто". The alternative — shipping nothing — leaves the entire screen as the word "Favorites".
- **Optimistic unlike can disagree with the server.** The row leaves before the request resolves. → Failure restores the row at its original index and says so. The next load is authoritative.
- **`remove_liked_tracks` is a real, destructive account mutation with no undo**, exercised by a single click on a 16 px heart with no confirmation. → Accepted: it mirrors the vendor client's own behaviour, it is reversible in any other Yandex Music client, and a confirm dialog appears nowhere in the design. Called out here so the decision is visible rather than implied.
- **The whole API is unofficial.** `POST /tracks` and `POST /users/{uid}/likes/tracks/remove` can change shape without notice. → Both stay behind `ymapi`; one crate changes. Unchanged from `guest-mode`'s standing risk.
- **Nothing here can be verified by a snapshot.** There is no pixel testing in the repo. → Layout and copy are verified by a named manual check in `cargo run -p desktop`; state transitions, tab selection, count text and session clearing are verified headlessly by `#[gpui::test]` and by framework-free unit tests on `model/`.
- **Four sibling changes must land first or in step.** Tokens, shell, header and `TrackRow` all come from elsewhere. → Ordering stated in `proposal.md`; the task list starts with the parts that depend on none of them (`ymapi`, `model/`, `viewmodel/`) so work is not blocked.
- **`"Слушать всё"` produces no sound.** A user may read the pill as broken. → Same standing non-goal as `guest-mode`; the pill's effect is visible in the player bar's now-playing block, which is the honest extent of what this app does today.

## Open Questions

- **Does `GET /users/{uid}/likes/tracks` paginate?** The wrapped call returns `library.tracks` in one response and the crate exposes no page parameter. Whether a very large library is truncated server-side is **not verified** — no live account with thousands of likes was tested. If it truncates, the count is wrong and the fix is upstream in `ymapi`, not in the view.
- **Is there a real cap on `POST /tracks` ids per request?** 100 is a conservative guess, not a documented limit. If the service accepts more, the batch size is a one-line change; if it accepts fewer, the first batch fails loudly and we lower it.
- **Should the liked list be ordered by like-timestamp, newest first?** `collection_sync`'s `LikedTrack` carries a `timestamp`; the `likes/tracks` response wrapped by `liked_track_ids()` discards everything but the id. The design shows no sort control and no stated order, so this change renders service order. If service order turns out to be arbitrary, ordering needs `collection_sync` after all.
- **Does the count belong to the visible tab or to the whole library?** §5 shows `"128 треков"` beside the tabs with `Треки` active. This change reads it as the visible tab's count, which is the only reading that survives the other three tabs existing — but with three tabs unimplemented, the question is untestable until they ship.
- **Does `home-feed` load covers?** Decided here as "whatever Home does, identically". If `home-feed` lands remote covers, the placeholder decision in this document is superseded without changing this change's spec, which is why the requirement is written as a consistency constraint rather than a pinned value.
- **What is the right rendering for a liked track the service will not return metadata for?** Currently dropped from the list but counted. Whether a ghost row would be better is unresolved; dropping is the safer default because a row with no title is unreadable.
