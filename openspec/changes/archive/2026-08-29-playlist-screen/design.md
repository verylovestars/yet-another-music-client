## Context

This change adds the app's first route that is *about something*: a playlist or album screen opened
from a card. Everything before it was a rail destination — a singleton view, no argument, no way
back, reachable from one fixed list.

## Evidence: the two endpoints, probed live on 2026-08-29

| Request | Authenticated | Anonymous | Payload |
|---|---|---|---|
| `GET /users/{uid}/playlists/{kind}` | 200, 486 880 B | **200** | `title`, `description`, `owner.name`, `trackCount`, `durationMs`, `likesCount`, `modified`, `cover.uri`, `tracks[].track` |
| `GET /albums/{id}/with-tracks` | 200, 4 228 B | **200** | `title`, `artists[].name`, `trackCount`, `coverUri`, `likesCount`, `year`, `volumes[][]` |
| `GET /landing3?blocks=play_contexts` | 200 | **400** | the rail's source, account-bound |

Two consequences are load-bearing.

1. **Both detail endpoints answer without a token.** So the screen is not account-gated: an anonymous
   user who somehow reaches one — today only by signing out with it open — sees the real playlist
   rather than a sign-in wall. `guest-mode` requires exactly this, and requires no request that
   needs an account to be issued while anonymous. The screen issues none.
2. **A playlist body is half a megabyte and carries every track inline.** 162 tracks arrived in one
   response. No second round trip resolves the list, and the list must be windowed, not laid out in
   full — `render-performance` already requires that of any list whose length a service decides.

## Goals / Non-Goals

**Goals.** Open a playlist or an album from Home's recent rail; render the designed screen from real
data; play the whole thing in order; go back where you came from.

**Non-Goals.** Liking a playlist (no wrapped endpoint, and the design's heart there is a *count*, see
decision 6). A context menu behind `More`. Deep links or a URL scheme. An artist or radio context —
neither is in the rail's reduced set. Paging: the service already sent every track.

## Decisions

### 1. `Route` gains a parameterised variant, and stays `Copy`

`Route::Context(ContextRef)` where `ContextRef` is the `Copy` two-variant enum
`recently-listened-shelf` already parses at the API boundary — `Playlist { uid: u64, kind: u64 }` or
`Album { id: u64 }`. `Route` stays `Copy` and `PartialEq`, so `AppVm::navigate`'s "notify only on a
real change" test still holds and re-activating the same playlist is still inert.

`IN_NAVBAR` is untouched: this route is not a rail destination and must not become a fifth pill.

*Alternative rejected — a separate `detail: Option<ContextRef>` field beside `route`.* Two fields
that must not disagree is a state machine with an unrepresentable-but-constructible middle
("Settings *and* a playlist"). One enum makes it unrepresentable.

### 2. The rail lights where you came from

The design draws `Screen - Playlist` with the **Home** pill lit (`bXRDE`, `fill: $surface-raise`),
which is right but under-specifies: a playlist can be opened from Home today and from Collection or
Search later. So `AppVm` keeps the last rail destination as `origin`, and the rail lights `origin`
whenever the showing route is not itself a rail destination. Opened from Home, that is Home — the
design's own rendering — and it stays correct when a second entry point appears.

`origin` is also the back control's destination, so "back" means *the route you were on*, never a
hardcoded Home. There is no history stack: one level of detail is all this app has, and a stack
whose depth is always one is a stack in name only.

### 3. One view entity, told which context to show

Views are singletons built in `AppLayout::new`. `Playlist` follows: constructed once, subscribed to
`RouteChanged`, and told to load when the route it is handed is a `Context`. This is the same shape
`Search` uses for focus-on-arrival (`main.rs:200-215`) and it means navigating between two playlists
reuses one view and one ViewModel rather than leaking an entity per visit.

The ViewModel resets to `Loading` on every arrival, including an arrival at a context it has shown
before: showing the previous playlist's tracks under the new playlist's title for one frame is the
defect a cache without a key would produce.

### 4. Hand-written wire models again, for the reason already on the record

`yandex-music` 0.7.0's `Playlist` requires `playlistUuid` and its landing models are untagged unit
enums; `packages/ymapi/src/shelf.rs:64-108` records the whole analysis, and it applies unchanged
here. Both detail responses are read through `self.http()` into private, fully-optional models in
`ymapi`, and a track that cannot be read is skipped rather than failing the screen.

`ContextDetail` is one type for both kinds, with the kind kept as a field: the screen draws one
layout, and two types would mean two renderers for one design. The fields that differ by kind —
subtitle (owner vs artists), the kicker (`ПЛЕЙЛИСТ` vs `АЛЬБОМ`), the `modified` line vs the year —
are resolved at reduction time, where the wire shape is still in view.

### 5. The track list is windowed; the filter is local

`uniform_list` over the reduced tracks, inside `windowed_route_page` — the framing variant that
exists precisely so a self-scrolling body is not nested in a scrolling one
(`packages/desktop/src/views/page.rs:22-31`). Collection already does this; this screen copies it.

The design's `Поиск трека в плейлисте` field filters the tracks already in hand — case-insensitively
over title and artists — and issues **no request**. The whole list is local, so a network round trip
to filter it would be slower and would fail offline for no gain.

### 6. The heart is a count, not a control

The design's like pill shows `206 163` — the service's `likesCount`, which both endpoints return.
No playlist-like endpoint is wrapped, and `add-track-like-button` established the rule that a control
is clickable exactly when it does something. So the pill renders the real count with no pointer
cursor, no hover response and no callback: it is data, drawn as the design draws it. The `More`
button is **omitted** rather than drawn inert — the design gives its glyph and nothing about the menu
behind it, and an ellipsis that opens nothing is a promise the app cannot keep.

### 7. Play means the whole context, in order

`Слушать` hands every reduced track to `PlayerVm::play_queue(ids, 0)`, the same call `play_wave`
makes, so the transport advances through the playlist instead of stopping after one track.
Activating a row plays from that row's index, so the rest of the playlist follows it.

### 8. `PageHeader` gains a back control, and nothing else moves

The design's `Header Crumb` (`vNwhh`) is an `arrow-left` at 18 px, a 10 px gap, then the same
`Page Title` every other screen has, in the same 16/21 padded band. So `PageHeader::back(handler)`
adds a leading element inside the existing title row; the header stays a column whose height its
children derive, keeps its optional `below` slot, and gains no second geometry. The glyph comes from
the sprite's own `arrowLeft_xxs` symbol through `tools/icons/extract.py`, as every glyph does — it is
not a mirrored `arrow-right` and not a hand-authored path.
