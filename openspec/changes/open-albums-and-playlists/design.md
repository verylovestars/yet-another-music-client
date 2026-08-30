## Context

Three surfaces draw an album or a playlist and none of them opens one. The route that would receive
the click already exists and already carries the entity's identity inside its own value
(`packages/desktop/src/model/route.rs:29`), the screen it opens is shipped, and the widget that draws
the card is shared (`packages/ui/src/shelf_card.rs`). So this is not an architecture problem. It is
three data paths that stop one field short, plus one widget with one state.

Constraints that shape every decision below. All of them are GPUI's or this codebase's, not the
design's:

- **There is no backdrop filter.** `blur_radius` exists on `BoxShadow` and nowhere else
  (`gpui-0.2.2/src/style.rs:313-314`). The design's *"стекло"* — `#00000012` plus
  `background blur(12)` on the card's play control, and `blur(15)` on the artist circle
  (`Board - Collection Hover States`, notes 1-2) — is not expressible. 7% black over arbitrary
  artwork with no blur behind it is not a glass button, it is a smudge.
- **There are no transitions.** Nothing in `packages/ui` animates; `shelf_card.rs:171` says so in as
  many words — *"Hover is a flat fill change; there are no transitions"*. The design's
  `opacity 0→1` **plus** a 12 px Y-slide (note 3) has no mechanism. A `hover` refinement is a
  `StyleRefinement`, which can carry an `opacity` (`gpui-0.2.2/src/style.rs:260`) but cannot add,
  move or animate a child.
- **A style refinement cannot add a child.** So an element that appears on hover must be *built on
  every frame* and merely change opacity — the pattern `TrackRow` already uses for its cover play
  affordance (`packages/ui/src/track_row.rs:550-575`).
- **`group_hover` is how a child reacts to its ancestor's hover.** `TrackRow` groups on
  `TRACK_ROW_GROUP` and refines children from it (`track_row.rs:571`, `:649-652`, `:719`, `:749`).
  There is no CSS-like descendant selector; the group name is the whole mechanism.
- **`svg()` rasterises to an alpha mask** and paints nothing unless the element sets a colour
  (`track_row.rs:203-206`). Every glyph added here must set one.
- **No z-index.** Paint order is document order; an overlay is a later sibling or an `absolute()`
  child of a `relative()` parent, and nothing else.
- **GPUI has `flex_wrap()`** (`gpui-0.2.2/src/styled.rs:228-230`, `FlexWrap` at `style.rs:1110`).
  It is available; what it cannot do is report its own height to a windowed list in advance.
- **A windowed list is told each item's size before it builds it** (`packages/desktop/src/windowed.rs`,
  and the reasoning at `packages/ui/src/track_row.rs:22-34`). A list whose item disagrees with its
  declared size corrupts the scroll extent with no panic and no warning.
- **`packages/ui` has no window in its test build.** `cargo test -p ui` runs plain `#[test]`s, so a
  `-p ui` test can pin a constant but can never observe a laid-out box. Painted geometry has to be
  asserted from `packages/desktop`, which enables `gpui/test-support`.

## Goals / Non-Goals

**Goals**

1. Every card the app draws for an album or a playlist opens that entity's route.
2. Collection's `Альбомы` and `Плейлисты` tabs show the account's real library.
3. The card has the states the design draws for it, to the extent the framework can express them,
   and states plainly where it cannot.
4. One widget owns the card's anatomy; no screen restates it.

**Non-Goals**

1. `Артисты`. Not an album, not a playlist, and there is no batch artist endpoint.
2. Pin, the card's `«⋯»` menu, and liking an album or a playlist — no capability backs any of them.
3. Animation. Out of reach, and saying so is the decision.
4. A navigation history stack.
5. Any change to the playlist screen's own behaviour.

## Decisions

### 1. The landing identity is parsed, not reconstructed

`ShelfEntry` (`packages/ymapi/src/shelf.rs:12-27`) carries `id: String` — the landing block's own
entity id, `"kDIOy9a8"` in the fixture — which addresses nothing in the music API. The archived
reasoning treated that as the end of the road.

It is not. `packages/ymapi/fixtures/landing3_personal_playlists.json`, the fixture this crate's own
tests already load, carries on the same object:

```json
{"id": "kDIOy9a8", "type": "personal-playlist", "data": {"data": {
  "kind": 186618111, "uid": 692529388, "title": "Премьера", "trackCount": 20, ...}}}
```

`kind` and `uid` are exactly `ContextRef::Playlist`'s two fields (`packages/ymapi/src/recent.rs:14-21`).
`LandingPlaylist` (`shelf.rs:161-170`) parses `title`, `description` and `cover` from that object and
walks past the other two. So the fix is two `#[serde]` fields, not an endpoint.

**Decision: `ShelfEntry` gains `context: Option<ContextRef>`, reduced from the wire, and the opaque
landing `id` stays** — it is still the card's stable element key, and `element_key()` on a
`ContextRef` is not defined for an entry that resolved none.

*Why `Option`.* A landing block may carry an entity type this app has no route for. Dropping such an
entry would silently shorten a shelf the design draws at a fixed six cards; making the field
non-optional would force a fabricated identity. An entry with no context draws exactly as it draws
today: a card that shows something and opens nothing.

### 1b. The uid stays inside `ymapi`, and no accessor is added for it

The library endpoints are addressed by user id, and `AccountSummary` (`packages/ymapi/src/account.rs:7-18`)
does not carry one — it reduces `status.account.uid` away. The uid is already learned and already
held: `Auth::Account { uid: Option<u64> }` (`client.rs:47-61`), written by `YMApi::account`
(`client.rs:127-135`), private, with no accessor.

**Decision: the new endpoints read `self.auth` exactly as `liked_track_ids` does
(`client.rs:296-301`), returning `ApiError::RequiresAccount` when the uid is not yet known.** No uid
is added to `AccountSummary`, no accessor is added to `YMApi`, and no view ever sees a user id. The
alternative — publishing the uid so a ViewModel could build a request — would move a URL out of the
one crate that is allowed to know about URLs.

### 2. One reduced type for both library tabs — and one request each, not two

**The two-round-trip premise was wrong, and the correction is recorded here rather than quietly
applied.** The archived reasoning
(`openspec/changes/archive/2026-08-26-collection-library/design.md:12,56`) said the only route to a
liked album was `collection_sync`, which "returns bare ids needing a second fan-out through calls
that have no batch form". That was read from the *vendored crate's* surface, not from the service.
Probed against the live account (`client.rs`'s `probe_what_the_library_endpoints_answer`), the
service answers each tab whole, in **one** GET:

| request | answers |
| --- | --- |
| `users/{uid}/likes/albums?rich=true` | `result: [{ album: {id, title, artists[], coverUri, year, trackCount, likesCount, ..}, timestamp }]` |
| `users/{uid}/likes/albums` | `result: [{ id, timestamp }]` — the bare-id form the archive described |
| `users/{uid}/likes/playlists` | `result: [{ playlist: {uid, kind, title, trackCount, cover, owner{name,uid}, ..}, timestamp }]`, plus a `pager {page, perPage, total}` |
| `users/{uid}/playlists/list` | `result: [{uid, kind, title, trackCount, cover, owner, ..}]` — the account's own playlists, flat |
| `collection/sync` | **error** on GET; it is a POST, and it is no longer needed by anything here |

So `?rich=true` is the whole difference, and the bare-id form the archive found is the same endpoint
without it. **There is no fan-out, no batch-size question and no chunking.** Every task that existed
to size a second round trip is deleted rather than answered.

The `pager` on the liked-playlists response is the one thing this probe could not settle: the account
it ran against has one liked playlist, so `total: 1, perPage: 1` is consistent with both "paged" and
"not paged". Recorded as an open question rather than assumed away.

A card needs four things: an identity, a title, a subtitle and a cover URI. That is as true of an
album as of a playlist, so the two fan-outs reduce to one type:

```rust
pub struct LibraryEntry {
    pub context: ContextRef,
    pub title: String,
    pub subtitle: Option<String>,
    pub cover_uri: Option<String>,
}
```

**Decision: one `LibraryEntry`, two producers.** The alternative — `LibraryAlbum` and
`LibraryPlaylist` — gives two loading state machines, two renderers and two sets of tests that differ
only in which wire field became the subtitle. The tab is the only thing that differs, and the tab is
already a value (`CollectionTab`).

*The subtitle differs by kind, and that is the producer's decision, not the renderer's:* an album's
subtitle is its artists (`album.artists[].name`), a playlist's is its track count. The design draws
`24 трека` under a playlist card and `Плейлист друга` under someone else's
(`Board - Collection Hover States`, `qbDWe`/`VQtRy`), so the wording is settled per producer and the
card never asks what kind of thing it is holding.

*`Плейлисты` is two requests, not one, and that is a product decision rather than a technical one.*
`playlists/list` answers the account's **own** playlists — which is what «Мои плейлисты» means in the
design — and `likes/playlists` answers the ones it saved from other people. A user who saved a
playlist expects to find it under `Плейлисты`, so the tab is both lists, own first, with a playlist
that appears in both shown once. Two GETs, one state, one grid.

### 3. `ContextRef` is the element id, and identity is the only key

Home already keys its recent cards by identity rather than title, and says why
(`packages/desktop/src/views/home.rs:486-489`): *"two playlists may share a title, and GPUI keeps
hover and scroll state per element id"*. With hover now carrying a visible play control, a collision
is no longer a cosmetic problem — it is one card's play button lighting up over another card's
artwork. Every new card here is keyed by `ContextRef::element_key()` (`recent.rs:55-61`) with a
per-surface prefix.

### 4. The play control is `cover_scrim`, not glass

The design asks for `#00000012` with a background blur. There is no backdrop filter (see Context),
and 7% black with nothing blurred behind it fails on light artwork — a white glyph on 7% black over a
white cover is unreadable, and the design's own contrast is coming from the blur, not from the fill.

`Tokens::cover_scrim` already exists for precisely this problem and its doc comment already contains
the argument (`packages/ui/src/theme.rs:155-166`): theme-independent, because *"it does not darken a
surface, it darkens artwork"*, at 35% black — *"far enough down for white to clear 4.5:1 on it"*.
`TrackRow`'s cover play affordance uses it (`track_row.rs:558`).

**Decision: the card's play control fills with `cover_scrim` and its glyph is `white()`,** matching
`TrackRow` exactly. The one visible departure from the design is the fill's alpha, and it is a
departure that makes the control legible rather than decorative.

*Alternative considered — add a `cover_glass` token at `#00000012`.* Rejected: it would be a token
whose only purpose is to under-specify contrast, and the design's value depends on a filter this
framework does not have. Recorded because a future GPUI with a backdrop filter should revisit it.

### 5. The control appears flatly, at its final position

The design's entrance is `opacity 0→1` plus a 12 px slide (note 3, read from Yandex's DOM as a
`transform matrix`). This codebase has no transitions and `StyleRefinement` cannot move a child.

**Decision: the control is built on every frame at its final position and `group_hover` moves its
opacity from 0 to 1** — `TrackRow`'s exact pattern (`track_row.rs:568-573`), for `TrackRow`'s exact
reason, which is stated there: a `when(hovered)` branch would change the *element tree* at a hover
boundary, and in a list that is a repaint of everything. The slide is dropped, and dropped
explicitly: half of a two-part motion is worse than none.

### 6. Hover underlines the title because the design says the card is a link

`Board - Collection Hover States` notes 1 and 2 both end *«Название подчёркивается»* — for the artist
card and for the playlist card alike. It is the design's only non-overlay hover signal and it is the
one that says *this opens something*, which is this change's whole subject. It costs one
`group_hover` refinement on the title.

### 7. `flex_wrap` or explicit rows, decided by whether the tab is windowed

`Треки` is windowed because a service decides its length, and the windowed list must be told each
item's height before it builds it (`packages/desktop/src/windowed.rs`). A `flex_wrap()` line's height
is a *result* of layout, so a wrapped grid inside a virtual list would have to predict its own
reflow — the exact failure `track_row.rs:22-34` describes.

**Decision: the two library tabs render a plain scrolling column of explicit card rows, chunked at a
fixed cards-per-row, and are not windowed.** Two facts make that safe rather than lazy:

- A liked-albums or liked-playlists library is one to three orders of magnitude smaller than a liked
  *tracks* library. The `Треки` windowing was justified against 1370 rows
  (`shelf_card.rs`-adjacent note in `model/library.rs`); a card library is tens.
- The cards-per-row count is fixed rather than measured, because measuring it needs the content
  card's resolved width during `render`, which is the mutation-in-render the layering forbids
  (`openspec/specs/app-state/spec.md:129`).

*Alternative considered — `flex_wrap()` in one non-windowed column.* It is simpler and it is the
right answer if the row count is ever allowed to depend on the window width. It is rejected **only**
because a fixed chunk gives a stable element tree and therefore stable hover ids, and hover now
carries a control. Recorded so a future responsive pass starts here rather than rediscovering it.

*If a library turns out to be large enough to matter, the fix is to window by row, not to abandon the
chunk:* a row of cards has a fixed height, which is exactly what a virtual list wants.

### 8. Play from a card is a real queue, not a shortcut to the screen

The card's play control could navigate and then press play. It must not. `PlaylistVm::play_all`
already defines what playing an entity means (`packages/desktop/src/viewmodel/playlist_vm.rs:153`) —
the whole entity, in order, from the first track — and a card that navigated first would make
"play" mean "open, then play", which is a different action with a different visible result.

**Decision: the play control fetches the entity's detail and hands the ordered queue to `PlayerVm`,
leaving the route where it is.** The user stays in Collection with the entity playing, which is what
the design's card draws and what the real client does.

*Consequence, stated because it is a real cost:* play from a card is asynchronous with no screen to
host a spinner. The pending state belongs on the card's own control, and a failure must not be
silent — both are pinned in the delta specs.

### 8b. Search is widened by hand-modelling the response, not by asking the vendor for more

`ymapi::SearchScope` is deliberately two variants — `All` and `Tracks`
(`packages/ymapi/src/search.rs:17-21`) — and `SearchPage` projects only the vendor's `tracks`
section (`search.rs:53-64`). The reason is recorded at `client.rs:236-242` and it is a real hazard,
not conservatism: the vendored crate's `BestResult` has a hand-written `Deserialize` that **hard
errors on an unrecognised `type`**, and `Playlist` carries ten non-`Option` fields, so asking
`yandex_music`'s `search()` for albums or playlists can fail *the whole response* rather than the one
branch nobody asked for.

**Probed, and the vendored enum's gap is the crate's and not the service's.** The archived reason
`"Плейлисты"` could never be wired was that `SearchType` has no `Playlists` variant
(`openspec/specs/search/spec.md:249`). The service answers
`search/?text=..&page=0&type=playlist&nocorrect=false` with a full `result.playlists.results` array
carrying `uid`, `kind`, `title`, `trackCount`, `cover` and `owner` — so the chip was unwirable
because of the wrapper, not because of the API. `type=album` answers `result.albums.results` the same
way. Both verified against the live service by
`probe_what_the_library_endpoints_answer`.

**Decision: search stops going through the vendor's `search()` and issues its own GET, decoded by
this crate's own wire types** — the pattern `shelf_entries` (`client.rs:424-434`) and
`context_detail` (`client.rs:476-490`) already use: `format!("{}search/?text=…&page=…&type=…&nocorrect=false", yandex_music::API_PATH)`
through `self.fetch::<SearchResponse>(url)`, with every field `Option` and every unreadable item
skipped rather than fatal. That is what makes widening safe, and it is why the widening is a real
piece of work rather than a one-line enum addition.

**Decision: album and playlist results reduce to `LibraryEntry`,** the same type the Collection tabs
use (decision 2), so a search result card and a library card are the same card holding the same
shape. `SearchPage` gains one `entities: Vec<LibraryEntry>` field beside `tracks`; a scope answers
one or the other.

*Consequence for landing order:* `model::SearchScope::wired` (`packages/desktop/src/model/search_scope.rs:47-53`)
is what keeps the chips honest, and it may only start returning `Some` for `Albums` and `Playlists`
**in the same commit** that teaches the wrapper to answer them. `Артисты` and `Подкасты` stay
unwired and stay honest.

### 9. The card is its own capability

`track-row` exists as a capability because three screens draw a track and the row's anatomy must not
be restated by any of them (`openspec/specs/track-row/spec.md:6`). Exactly the same is now true of
the card: Home, Collection and Search all draw one, and `search.rs:72` already carries a comment
apologising for knowing about `ShelfCard`'s text column.

**Decision: add an `entity-card` capability.** `home-feed`'s requirement *"ShelfCard and TrackRow are
stateless shared widgets that report intent"* (`openspec/specs/home-feed/spec.md:134`) is where the
card's anatomy currently lives, which is the wrong place — it is a Home requirement describing a
shared widget. That requirement is narrowed to Home's use of the widget, and the anatomy moves.

### 10. The library load gets a backend seam, because `CollectionVm` has none

`CollectionVm::hydrate` builds `YMApi::authenticated(&token)` inline (`packages/desktop/src/viewmodel/collection_vm.rs:251`),
so no test can make a request return. Its own test seam admits it: `apply_batch_for_test` exists
*"because the batches themselves come from `YMApi::authenticated`, which no test has an account for"*.
That is a state seam standing in for a missing backend seam, and it means "the request failed" and
"the response arrived" are not reachable in a test for the tracks tab today.

Every other ViewModel that fetches does have one — `LikesBackend` (`viewmodel/likes_vm.rs:27`),
`PlayerBackend` (`viewmodel/player_vm.rs:44`), `SearchBackend` (`viewmodel/search_vm.rs:29`),
`CoverSource` (`cover/mod.rs:120`) — each exported `#[cfg(test)]`-only from `viewmodel/mod.rs`.

**Decision: the two library tabs load through a `LibraryBackend` trait injected into `CollectionVm`,
following `LikesBackend` exactly.** Every state this change adds — loading, loaded, empty, failed,
retry, sign-out clearing, and the card play control's fetch — is then reachable from `headless.rs`
with a fake. The tracks path is left alone: converting it is a separate change with its own risk, and
this one does not need it.

### 11. Three places name `Tracks` by name, and all three must be changed deliberately

`views/collection.rs:337-348` explains why `has_rows` hardcodes `tab == CollectionTab::Tracks`
rather than `tab.is_implemented()`: item 0 of the windowed list hardcodes `CollectionTab::Tracks`
for its toolbar and unconditionally draws the filter field, *"a second implemented tab would silently
inherit both."* The third site is the model test
`only_tracks_needs_an_account_and_only_tracks_is_implemented`.

**Decision: the card tabs take the non-windowed `route_page` path** (consistent with decision 7), so
`has_rows` keeps naming `Tracks` and the windowed header keeps its hardcode — both stay correct
rather than being generalised for one caller. The model test is updated to assert the new truth per
tab rather than to assert "only Tracks", and the filter field stays a `Треки` feature: the design
draws no filter over the card sections.

### 12. The card paints debug selectors, because that is how this codebase asserts geometry

`TrackRow` paints `{id}-trailing` and `{id}-trigger` (`packages/ui/src/track_row.rs:631,739`) and the
headless suite asserts real painted bounds through `cx.debug_bounds(..)` — including the assertion
that a row with no menu callback paints no trigger at all.

**Decision: `ShelfCard` paints `{id}-play` on its play control and nothing else.** One selector is
enough to assert every claim this change makes about the control: that it exists exactly when a play
intent was wired, that it does not exist when one was not, that it is inside the cover's lower-left,
and that hovering does not move it.

## Risks / Trade-offs

- **~~`collection_sync` is unwrapped and unverified~~ — retired.** It was verified, it is not the
  endpoint, and the risk it named does not exist. See decision 2. `collection/sync` stays unwrapped.
- **The liked-playlists response carries a `pager`.** Whether it paginates could not be settled from
  an account with one liked playlist. If it does, a large library silently renders short — which is a
  worse failure than an error, because nothing on screen says anything is missing. Mitigated by
  reading `pager.total` and comparing it against the number of entries decoded, and saying so when
  they disagree.
- **A card play that fails has nowhere obvious to say so.** Mitigated by an explicit requirement
  rather than by hoping.
- **Widening search costs the chip requirement its current guarantee.** The chips are specified to
  declare exactly what the wrapper can answer (`openspec/specs/search/spec.md:249`); this change
  keeps the guarantee true by widening the answer, which means the search delta must be landed
  together with the wrapper change, not before it.
- **The fixed cards-per-row is a magic number until the window is resizable in practice.** Recorded
  in decision 7 with the path out.

## Open Questions

- **~~Does `collection_sync` order its entries?~~ — answered.** Both liked lists carry a
  per-entry `timestamp` (an ISO-8601 string). The design shows no sort control, and the liked-*tracks*
  list renders service order for the same reason
  (`archive/2026-08-26-collection-library/design.md:203`), so these render service order too. The
  timestamp is parsed by nothing and carried by nothing: a field reduced away is a field that cannot
  drift.
- **Does `users/{uid}/likes/playlists` paginate?** Its response carries a `pager`, and the account it
  was probed against has one liked playlist — `total: 1, perPage: 1` is consistent with both answers.
  Until it is settled, the loader compares `pager.total` against what it decoded.
- **Is a personal-playlist landing card's `uid`/`kind` always present?** The fixture has it on a
  `personal-playlist`. Other landing block types in the same response may not. The `Option` in
  decision 1 is what makes that safe, but task 1 records which types actually resolve.
