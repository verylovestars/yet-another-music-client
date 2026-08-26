## Context

`packages/desktop/src/views/home.rs` is nine lines long and renders `div().size_full()`. The app's first screen is blank. Everything else — the rail, the content card, the player bar — exists around a hole.

`design/ym-app-design.md` §4 fills that hole with three sections in a scroll area at gap 19: a 126 px wave hero, a shelf of six cards under `"Собрано для вас"`, and `"Недавно прослушанное"` as two columns of two track rows. Two of those pieces — `ShelfCard` and `TrackRow` — are reused by `collection-library` (eight full-width rows) and by `page-header-and-search` (search results), so they belong in `packages/ui`, not in the Home view.

What "real data" can mean here is tightly constrained by facts already on record:

- `GET /landing3` returns **HTTP 400** for a token-less client (`eitherUserId: Parameter with custom binder is not bound`). Landing, feed and charts require a bound account. `ymapi::YMApi::require_account` already refuses these before they reach the network, returning `ApiError::RequiresAccount`.
- `GET /account/status` succeeds anonymously and reports `permissions: ["landing-play", "feed-play", "mix-play"]`. That the permission is *listed* for a token-less client has not been shown to mean the corresponding endpoint answers one.
- `ymapi` wraps nine methods today. The only landing-shaped one, `landing_block_count()`, requests `landing3` with `PersonalPlaylists`, `NewReleases` and `Chart` and then throws the payload away — it returns `blocks.len()`. Nothing in `ymapi` touches rotor.
- The vendored `yandex-music` 0.7.0 (`~/.cargo/registry/.../yandex-music-0.7.0`) exposes roughly 69 async methods across account, album, artist, landing, playlist, queue, rotor, search and track. Landing blocks and rotor are therefore reachable for an authenticated user; `ymapi` has simply not wrapped them. Wrapping what Home needs is in scope. **Inventing an endpoint the crate does not expose is not.** What the crate actually has, checked against its source:
  - **Landing** — `get_landing(&GetLandingOptions) -> Landing`, `get_landing_block(&GetLandingBlockOptions) -> LandingItem`, `get_waves() -> Vec<LandingWave>`. There are no per-block shortcuts: no `get_chart`, no `get_new_releases`, no `get_new_playlists`. `Landing { blocks: Vec<LandingBlock> }`, `LandingBlock { title: Option<String>, entities: Vec<BlockEntity>, .. }`, `BlockEntity { id, item_type, data: EntityData }`, and `EntityData` is an untagged enum whose first variant is `PersonalPlaylist(PersonalPlaylist)` — which itself carries `data: Option<Playlist>`. A `Playlist` has `title: String`, `description: Option<String>` and `cover: Cover`. So a landing entity does carry everything a card needs.
  - **Rotor** — eight methods, and the names differ from the obvious guesses: `get_all_stations`, `get_station` (returns `Vec<Rotor>`), `get_station_tracks(&GetStationTracksOptions) -> StationTracks`, `get_stations_dashboard`, `get_station_account_status`, `send_station_feedback`, `create_session`, `get_session_tracks`. `StationTracks { batch_id: String, sequence: Vec<Sequence>, .. }` and `Sequence { track: Track, liked: bool, .. }`, so `get_station_tracks` on station id `user:onyourwave` yields playable tracks directly.
  - **Play history — nothing.** There is no `get_play_history`, no `get_recently_played`, no `/play-history` path, and `play_audio` is write-only reporting. The two nearest things are both something else: `get_queues`/`get_queue` is device queue *sync* (and needs an `X-Yandex-Music-Device` header supplied as `device_id`, returning `TrackId` only), and `LandingType::PlayContexts` is a landing block yielding `PlayContext { tracks: Vec<IncompleteTrack> }` where `IncompleteTrack` is `{ track_id, timestamp }` — ids and timestamps, needing a second request each to become renderable.
- `TrackSummary { id, title, artists: String, cover_uri: Option<String>, duration: Option<Duration> }` is what a track reduces to. `cover_uri` is a string carrying a literal `%%` size placeholder, and the crate ships **no** substitution helper — no `%%` appears anywhere in its source. A playlist's cover is a different shape again: `Cover { uri: Option<String>, items_uri: Vec<String>, .. }`, where a mosaic cover leaves `uri` empty and puts four URIs in `items_uri`. Nothing in the app renders a remote image — `Avatar::src` is never populated.
- `packages/desktop/src/headless.rs` runs `#[gpui::test]` cases against `TestAppContext` with a repaint-counting `Probe`. There is no snapshot testing and no pixel testing, so no automated test can assert that a gap is 20 px.

GPUI constraints that shape this design, restated because they decide the layout rather than merely decorating it:

- **No CSS grid.** The shelf is an `h_flex` with `gap 20` and `justify space_between`; `"Недавно прослушанное"` is an `h_flex gap 21` of two `v_flex` columns. There is no `repeat(6, 1fr)` to lean on, so the six-up row is six siblings and the remainder is absorbed by `space_between`.
- **A flex child that must shrink needs `min_w_0()`.** Both widgets have a text column between a fixed-size cover and fixed trailing elements. Without `min_w_0` a long Russian title pushes the duration out of the row instead of shrinking.
- **`svg()` rasterises to an alpha mask** tinted by the element's own computed `text_color`; colour inside the file is discarded and an `svg` with no `text_color` *on itself* paints nothing. The hero glyph `audio-lines` at `#1A1A1ACC` is one flat tint, which suits an alpha mask exactly. The hero art's `#FFD02B → #FFEFA8` gradient is therefore a background gradient on the containing `div`, not an SVG.
- **No z-index, no `position: sticky`, no backdrop filter.** Home needs none of the three: the hero is clipped by its own `overflow_hidden`, the header row above it is fixed rather than sticky (owned by `page-header-and-search`), and hover is a flat fill change.
- **No transitions or animations** (`MOTION_INTENSITY 2`). Hover and active states only.
- **Interactivity needs a stable `.id(..)`.** Six cards and four rows on one screen means ids derived from the item, not from the loop index, or activating a card after the list changes activates the wrong one.

## Goals / Non-Goals

**Goals:**

- Home stops being blank. Every section of the designed screen renders on first paint, in every session state.
- One declared precedence for shelf content, so "is this the user's data or ours?" has a single answer that the UI states rather than implies.
- `ShelfCard` and `TrackRow` land in `packages/ui` in the shape `collection-library` and `page-header-and-search` need, so neither has to re-cut them.
- Wire the rotor and landing endpoints Home actually needs, and no more.
- Loading, failure and anonymous each have a designed form. This is the first screen a user sees; a spinner that never resolves and a blank screen look the same.

**Non-Goals:**

- Audio decode and output. Activating anything sets player state. It produces no sound. Unchanged from the archived change.
- Remote image loading. Covers are flat tints in this change; see the decision below.
- The shell, the rail, the header row, the search field, the player bar and Collection. Those are `app-shell-redesign`, `page-header-and-search`, `player-bar-redesign` and `collection-library`.
- Functional mood and genre pickers behind the two hero chips.
- Play history, local or remote.
- Infinite scroll, pagination or a second shelf. The design shows one shelf of exactly six.

## Decisions

### Placeholder content is the baseline; real landing blocks replace it wholesale

Precedence, in order: **authenticated and the landing fetch succeeded → the landing entities' own titles, subtitles and covers. Everything else → the six designed placeholder cards.** "Everything else" covers anonymous, in-flight and failed alike. There is no third rendering.

The designed six are the placeholders, verbatim from §4.2 — title / subtitle / cover tint:

| title | subtitle | tint |
| --- | --- | --- |
| `Плейлист дня` | `Обновлён сегодня` | `#C9CFD3` |
| `Дежавю` | `Треки, которые вы любили` | `#DCD3C2` |
| `Премьера` | `Новое у ваших артистов` | `#CBD2C8` |
| `Тайник` | `Редко слушаете` | `#D5CBD2` |
| `Кинопоиск` | `Саундтреки недели` | `#D2D6DC` |
| `Ночь` | `Спокойный вечер` | `#CFD4CB` |

Placeholders are marked provisional where the user can see it. Three of those six subtitles — `Треки, которые вы любили`, `Новое у ваших артистов`, `Редко слушаете` — are first-person claims about the user's listening. Rendering them unmarked to an anonymous user with no listening history is a lie the UI tells about itself. The archived change set the precedent for how to handle this: its stub pickers carry "a visible provisional indication that does not read as a failure". The same rule applies here, and for the same reason.

*Alternative considered — render nothing until real data arrives.* Rejected: it makes the app's first screen blank in exactly the state most first-run users are in, which is the defect this change exists to fix.

*Alternative considered — a skeleton/shimmer while anonymous.* Rejected on two counts. `MOTION_INTENSITY 2` forbids the animation, and a skeleton promises content that is never coming for an anonymous user — the landing request will not be issued at all.

*Alternative considered — mix real entities with designed cards to always reach six.* Rejected: a row where cards one to four are the user's real playlists and cards five and six are ours is the worst of both. The spec forbids topping up.

*Alternative considered — drop the placeholders and show an "sign in to see recommendations" empty state.* Rejected against the `guest-mode` requirement that "anonymous state is never a dead end" and that Collections renders "the same structure" in both states. An empty state is a dead end wearing a label.

### Recently played is placeholder content, and no history is recorded

`"Недавно прослушанное"` renders the four designed rows in both session states, marked provisional: `Хмурый`/`Лауд` 1:24, `Кассета`/`Скриптонит` 4:11, `Тлеет`/`Мукка` 2:52, `Полночь`/`Три дня дождя` 3:07.

The first reason is not that the endpoint is missing — it is that **with audio output a non-goal, nothing has been played.** Whatever source we wired, the section would be labelled `"Недавно прослушанное"` above content nobody in this app has listened to. That is the same dishonesty as an unmarked placeholder, with a network request attached.

The second reason is what the crate actually offers, which was checked rather than assumed: there is no play-history endpoint in `yandex-music` 0.7.0 at all.

*Alternative considered — `LandingType::PlayContexts`.* This is the nearest real thing and deserves the most careful rejection, because it does carry timestamps. Three counts against it. It arrives through `landing3`, which 400s anonymously, so half of our users would see nothing from it. It yields `IncompleteTrack { track_id, timestamp }` — ids only — so four rows cost a landing request plus a track hydration round, for four rows we can draw for free. And it reaches us through `EntityData`, an untagged serde enum whose first variant is tried first; `PlayContext` is the sixth of seven, so a payload that any earlier variant tolerates deserialises into the wrong thing silently. Recorded as the identified future source, not used now.

*Alternative considered — `get_queues` + `get_queue`.* Rejected. A queue is what is about to play; history is what has played. It also needs an `X-Yandex-Music-Device` header we do not send, and returns `TrackId` only, so it has the same hydration cost as `PlayContexts` while being semantically further from the label.

*Alternative considered — record an in-session local history in a `Model` type, seeded empty.* Rejected: a history built from "the user clicked a row" records intent, not listening, and would be wrong the moment audio lands and a skipped track stops counting. Writing it now means writing it twice. A cold start would also render the section empty, contradicting the requirement that an anonymous user sees a complete screen.

*Alternative considered — a chart or a search result as filler.* Rejected: it would issue a request whose result nobody asked for, and label its answer as this user's listening.

*Alternative considered — hide the section when there is no history.* Rejected: it is one of three sections in the design, and its absence would leave the screen visibly short.

The forward path is recorded rather than built: when audio output lands, a real play-history source replaces the placeholders behind the same `TrackRow` API. Nothing about the widget changes.

### `"Слушать"` starts the rotor wave for an account and routes to sign-in for a guest

`landing3` 400s anonymously, and the rotor endpoints are account-bound in `ymapi` by the same rule. So:

- **Authenticated** — `"Слушать"` calls the new rotor wrapper, which asks `get_station_tracks` for station `user:onyourwave` with `settings2` set, takes the first track out of `StationTracks.sequence`, and sets it as the player's current track through the player ViewModel. The request is in-flight-visible on the hero.

`get_station_tracks` is chosen over the three alternative rotor entry points on a deserialisation argument, not a preference. `get_all_stations`, `get_station` and `get_stations_dashboard` all return `Rotor`, whose `ad_params`, `settings`, `settings2`, `rup_title` and `rup_description` fields are **not** `Option` in 0.7.0 — a response missing any one of them fails to deserialise and the wave never starts. `get_waves() -> Vec<LandingWave>` has the same shape problem, with every field a required `String`. `StationTracks` is the one rotor payload on the path that does not carry those required-field landmines, and it is also the only one that returns tracks. Station id `user:onyourwave` is the well-known constant for Моя волна; it is passed as a string and needs no station list to discover.

`create_session` / `get_session_tracks` (the seed-based rotor session, which returns a richer `Session` with a wave model and supports feedback) is the better long-term path once playback reporting matters. It is not needed to put one track in the transport, so it is out of scope here.
- **Anonymous** — no request is issued. `"Слушать"` offers the sign-in route the `guest-mode` spec already requires, with the one-sentence reason that requirement mandates. The control is **not disabled**: a disabled primary action on the app's first screen is precisely the dead end that spec forbids.

Guarding at the client layer, not the call site, matches the existing `require_account()` pattern: the anonymous path never issues a request that would 400, so no 400 ever reaches the user reading as a bug in this app.

*Alternative considered — try rotor anonymously because `/account/status` lists `mix-play`.* Rejected as unverified. The permission is listed for a token-less client, but `landing-play` is listed too and `landing3` still 400s. Issuing a request on the strength of that inference is how a 400 ends up on the first screen. Recorded as an open question instead, testable in one command once someone has a live session.

*Alternative considered — disable the button while anonymous.* Rejected against `guest-mode`: "the UI explains why in one sentence and offers sign-in as the resolution".

### The two chips are provisional and change nothing

`"Под настроение"` and `"По жанру"` render, are visibly provisional, and do nothing. This is the archived change's stub-picker treatment applied unchanged, and the same test applies: selecting one changes nothing and raises no error.

They are not stubbed because the data is unreachable — rotor stations are grouped by mood and genre — but because the picker surface they open is a screen this change does not design. §4 gives the chips' pill geometry and nothing about what they present. Shipping an invented picker would be worse than shipping a marked stub.

### `ShelfCard` and `TrackRow` live in `packages/ui`, take data, and report intent

The `app-state` spec is explicit: `packages/ui` "SHALL contain stateless widgets and design tokens only" and "SHALL NOT depend on, import, or reference any ViewModel type"; a widget "reports intent through a callback" and "the caller in `packages/desktop` routes that callback to a ViewModel command". Both widgets are therefore `RenderOnce` structs deriving `IntoElement`, following `Avatar` and `IconButton`.

**`ShelfCard`** — `v_flex gap 10`, `w 140` in the Home row (the component's own width is 158; §4.2 states the Home-row value). Cover: a square, `radius-l 12`, filled with the card's tint or `cover-placeholder`. Text: `v_flex gap 2` — title 13/600 `text-primary`, subtitle 12/normal `text-tertiary`. Data in: title, subtitle, tint, provisional flag, stable id. Intent out: one activation callback.

**`TrackRow`** — `h_flex gap 14, padding [7, 10], radius-m 8, items center`, fill `transparent`, hover fill `hover-overlay`. Cover 40×40 `radius-s`; meta `v_flex gap 1` (title 13/500 `text-primary`, artist 12/normal `text-tertiary`) with `min_w_0` and `flex_1`; then the `heart` icon 16 `text-tertiary`; then duration 12/normal `text-tertiary`. Data in: title, artist, duration, liked, tint, stable id. Intent out: **two** callbacks — activate the row, and toggle the like. One callback for both would make the heart un-clickable without also starting the track.

`min_w_0` sits on the meta column only. The cover and the trailing elements are fixed and must not shrink; the design's own note is "a flex child that must shrink needs `min_w_0`. Every text row accounts for this."

*Alternative considered — build them in `packages/desktop` and lift them when `collection-library` needs them.* Rejected: `collection-library` and `page-header-and-search` are siblings of this change, not successors. Lifting later means two changes editing the same file to move it.

*Alternative considered — one widget with a `variant` for card and row.* Rejected: they share no layout axis, no element sizes and no callback set. The only thing they have in common is "cover plus text".

### Covers are flat tints; remote image loading is a change of its own

Every cover on Home is a flat fill or a gradient the app draws. `cover_uri` is carried through `TrackSummary` and the shelf's data type without being resolved into a request.

The design already works this way: `ShelfCard`'s cover fill is the `cover-placeholder` token, and the six designed cards each specify a tint rather than artwork. Nothing is lost visually by not fetching.

What loading would cost is not small, and the crate does none of it for us. A Yandex `cover_uri` is a size-templated path carrying a literal `%%`, not a URL — it needs a scheme, a host and a size substituted before it is fetchable, and `yandex-music` 0.7.0 contains no helper for that (the string `%%` does not appear in its source). A playlist cover is a second shape on top: `Cover { uri: Option<String>, items_uri: Vec<String> }`, where a mosaic cover leaves `uri` empty and hands back four URIs to composite. On the GPUI side, a remote source needs an HTTP-backed image loader registered on the `App`, plus a cache, plus a decode-failure path, plus a per-item placeholder for the window between layout and load. That is a coherent unit of work with its own failure states, and it applies to the player bar's 52 px cover and Collection's rows as much as to Home. Doing it here would either be the smaller half of it or would swallow this change.

*Alternative considered — load covers only for real landing entities.* Rejected: it makes cover loading conditional on the source, so the two shelf renderings would differ in more than their text, and the loader would still need every piece listed above.

*Alternative considered — embed the six designed covers as assets.* Rejected: they are flat tints in the design, so an asset would be a solid-colour image. `bg()` is the same picture with no bytes.

### Home gets a route-scoped ViewModel

`HomeVm` in `packages/desktop/src/viewmodel/`, holding: the shelf source state, the hero's wave-request state, and the retained task handles. Per `app-state`, state meaningful only while one route is open "is owned by that route's ViewModel and is not promoted to root scope" — Home's fetch state qualifies. The session and the player are already root-scoped and are read, not duplicated.

Each fetchable section is a small state enum — placeholder / loading / loaded / failed — rather than a `bool` plus an `Option` plus an error field, so "loading and failed at the same time" is unrepresentable. The command starts the task, stores the handle (a dropped `Task` cancels the work), and applies the result back onto the ViewModel with a `cx.notify()`. Views never `await`. Failure is assigned to the state, never unwrapped.

`ApiError::RequiresAccount` is deliberately **not** a failure state. It resolves to the placeholder state, because the anonymous form is the correct rendering and offering a retry for something only signing in fixes is a dead end.

### `ymapi` gains two wrappers, and nothing speculative

Landing is extended from a count to the entities behind it, and rotor is wrapped for the first time:

- `YMApi::shelf_entries() -> Result<Vec<ShelfEntry>, ApiError>` — `get_landing` with `[LandingType::PersonalPlaylists]`, walking `Landing.blocks[].entities[].data` and reducing each to a new `ymapi`-owned `ShelfEntry { id, title, subtitle: Option<String>, cover_uri: Option<String> }`. `PersonalPlaylists` is chosen over `NewReleases` or `Chart` on two grounds: it is the block that means what `"Собрано для вас"` means, and `EntityData::PersonalPlaylist` is the **first** variant of that untagged enum, so it is the one arm that cannot be shadowed by an earlier variant matching first.
- `YMApi::wave_tracks() -> Result<Vec<TrackSummary>, ApiError>` — `get_station_tracks` for `user:onyourwave`, mapping `StationTracks.sequence[].track` through the existing `TrackSummary` conversion.

Both sit behind the existing `require_account()` guard, so neither is issued while anonymous. Both reduce the vendor's models to `ymapi`-owned types, so `yandex_music` stays out of `packages/desktop` — the invariant the archived change established in its task 1.5 and that a grep enforces. `ShelfEntry` keeps `cover_uri` as an unresolved string; carrying it costs nothing and the change that adds image loading will want it.

`landing_block_count()` is superseded by `shelf_entries()` and deleted rather than deprecated. It exists only because the archived change needed to prove the endpoint answers; nothing renders a count, and leaving it invites use.

*Alternative considered — return the vendor's `Landing` and let `packages/desktop` walk it.* Rejected: it puts `yandex_music::model` in the desktop crate and breaks the one-crate-changes-when-the-API-changes property that `ymapi` exists for.

*Alternative considered — `get_landing_block(LandingBlockType::NewPlaylists)` instead.* Rejected: `LandingBlockType` has only four variants and no personal-playlists arm, and `LandingItem` — the type that endpoint returns — carries `new_playlists: Vec<PlaylistId>`, i.e. `{uid, kind}` pairs with no title and no cover. Every card would then cost a `get_playlist` of its own.

## Risks / Trade-offs

- **The rotor endpoints are unexercised against a live account.** The crate exposes them; no response has been seen. → The wave request has a designed failure form, and the failure keeps the hero usable. If rotor turns out to need a shape we cannot build, `"Слушать"` degrades to the anonymous treatment for everyone, which is a visible but not broken screen.
- **`yandex-music` 0.7.0 models several required fields that the service may omit.** `Rotor` has no `Option` on `ad_params`, `settings`, `settings2`, `rup_title` or `rup_description`; `LandingWave` items are all required `String`s. Any of these missing is a deserialisation failure, not a missing field. → The design routes around them: neither wrapper touches `Rotor` or `LandingWave`. This is a constraint on *which* rotor call we make, and it will bite anything that later reaches for the station list.
- **`EntityData` is an untagged enum with seven arms.** Untagged means serde tries them in order and takes the first that fits, silently. A landing payload that an earlier arm tolerates deserialises into the wrong variant with no error. → Mitigated by reading only `PersonalPlaylists`, whose arm is first. It is not mitigated for anything that later reads a different block, and `BlockData` is worse — two untagged *unit* variants with no payload, so it can never distinguish anything. Do not build on `BlockData`.
- **A signed-in user loses the designed six entirely.** Real landing entities carry their own titles, so `Плейлист дня` and the rest vanish the moment the fetch succeeds. That is intended and it is also a large visual change between two sessions of the same app. → Stated in the spec so it is not discovered as a bug.
- **Landing entities may not carry a natural subtitle.** `Playlist.description` is `Option<String>`, so the 12/normal second line may simply be absent. → An empty second line is a layout change, so `ShelfCard` takes an optional subtitle rather than assuming one. Open question below.
- **The provisional marking is a design surface this change does not have a spec for.** §4 gives no badge, no tint, no label for "this is placeholder content". → The requirement mandates that it is visible and does not read as a failure, and leaves the form to implementation. Getting this wrong in the loud direction spoils the design; getting it wrong in the quiet direction is dishonest.
- **No automated test can check a single designed value.** There is no snapshot or pixel testing, so 26/700, gap 20, `h 126` and `#FFD02B → #FFEFA8` are verified by a person looking at the running app. → Tasks name the manual check explicitly rather than implying it. Headless tests cover behaviour: which source the shelf chose, that a failure is a state, that the hero branches on session.
- **Six cards at gap 20 inside a 1100 px window is tight.** The content card is roughly 959 px wide inside its padding; six 140 px cards plus five 20 px gaps is 940. There are 19 px of slack. A narrower window overflows. → `justify space_between` absorbs the remainder and the row does not wrap, so a narrow window compresses rather than reflows. Window resizing is not designed in this change.
- **`ShelfCard` and `TrackRow` are being specified by one change and consumed by two siblings.** If `collection-library` needs a shape this change did not anticipate, it edits `packages/ui`. → The callback-per-intent split and the optional subtitle are the two places most likely to be extended, and both are additive.
- **Marking placeholders can read as "this app is unfinished".** It is. That is the honest reading, and it is better than a user believing `Редко слушаете` describes their own listening.

## Open Questions

- **Does `GET /rotor/station/user:onyourwave/tracks` answer a token-less client?** `/account/status` lists `mix-play` for one. `landing-play` is listed too and `landing3` still 400s, so the listing is not evidence. One live request settles it. If rotor does answer anonymously, `"Слушать"` becomes real for guests and the sign-in branch becomes a fallback rather than the anonymous path.
- **Is `Playlist.description` populated in practice?** It is `Option<String>` on the model, so the second line may be absent for real cards while every placeholder card has one — a visible inconsistency the design does not cover. If it is usually empty, the shelf needs a derived subtitle (track count? owner?) and that is a design question, not an implementation one.
- **How many entities does the `PersonalPlaylists` block return?** The shelf shows six. Whether that block yields at least six for an ordinary account is unverified, and the spec deliberately forbids topping up from placeholders, so a block of four renders four cards.
- **Does `Playlist.cover` resolve at all for a personal playlist?** `Cover.uri` is `Option<String>` and a mosaic cover leaves it empty in favour of four `items_uri`. It does not block this change, because covers are tints here — but it decides how much work the image-loading change is.
- **Where does `"Все"` go?** §4.2 gives the link and no destination. There is no "all recommendations" route in the design's six screens. It renders in this change; what it opens is undecided.
- **Which change owns remote cover loading?** It is needed by Home, the player bar and Collection. Deferred here, and not claimed by any of the eight sibling changes as written.
- **Does `"Слушать"` set only the current track, or also flip the transport to playing?** With no audio, "playing" is a state with no referent. The spec says the transport state changes; which state is an implementation choice this change does not force.
