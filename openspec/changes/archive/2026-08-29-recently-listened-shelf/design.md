## Context

Home's third section is the last invented surface in the app. This change replaces it with the
account's real listening history and turns it into a horizontally scrolling rail of covered cards.

Everything below rests on a live probe run against the signed-in account on 2026-08-29, not on
inference from the vendor crate.

## Evidence: what `landing3?blocks=play_contexts` actually returns

`GET https://api.music.yandex.net/landing3?blocks=play_contexts` with the app's own
`Authorization: OAuth …` and `X-Yandex-Music-Client` headers answered **HTTP 200, 8850 bytes**, one
block, `"type": "play-contexts"`, **8 entities**, ordered newest-first. Each entity is

```json
{"id":"zJ7xL2JJ","type":"play-context",
 "data":{"client":"web","context":"album","contextItem":"43481949",
         "payload":{"id":43481949,"title":"Robotboy","coverUri":"avatars.yandex.net/…/%%",
                    "artists":[{"name":"Yung Lean"}],"trackCount":1}}}
```

for an album, and for a playlist

```json
{"data":{"context":"playlist","contextItem":"1000000001:3",
         "payload":{"uid":1000000001,"kind":3,"title":"Мне нравится",
                    "owner":{"name":"Анна"},"trackCount":1367,
                    "cover":{"type":"pic","uri":"avatars.yandex.net/…/%%"}}}}
```

Five facts follow, and each one shapes a decision below.

1. The unit of history is a **context** — an album or a playlist — not a track. The heading
   `"Недавно прослушанное"` is therefore literally true of what the service returns: these are the
   things the account opened.
2. `contextItem` is the identity: `"43481949"` for an album, `"uid:kind"` for a playlist. That is
   exactly the pair the next change needs to open the entity, so it is carried, not discarded.
3. The cover lives in **two different places** depending on the context: `payload.coverUri` for an
   album, `payload.cover.uri` for a playlist. Both are size-templated `%%` paths of the same shape
   `ymapi::cover_url` already resolves.
4. The **second line differs by kind**: an album's is its artists, a playlist's is its owner. There
   is one subtitle slot, so the reduction picks per kind rather than inventing a compound line.
5. The **count is the service's**, not ours. 8 for this account; a heavier account returns more, a
   fresh one returns none.

## Goals / Non-Goals

**Goals.** Real history on Home; a rail that scrolls to the returned length; an activation that
names which playlist or album was activated; the designed rows kept as the anonymous/failed form.

**Non-Goals.** Opening the entity — that is `playlist-screen`, which replaces this rail's callback
body and nothing else. Play-from-the-card. A track-level history (`/users/{uid}/likes`-style
endpoints do not carry play history, and the service exposes none this app can reach). Persisting
history locally.

## Decisions

### 1. A hand-written wire model, in `ymapi`, beside the one that already exists

`yandex-music` 0.7.0 cannot deserialise this body for the same two reasons it cannot deserialise
`landing3?blocks=personalplaylists`, written down at length in `packages/ymapi/src/shelf.rs:64-108`:
`BlockData` is `#[serde(untagged)]` over two **unit** variants, and the real block carries an object
there. Nothing about `play_contexts` escapes that — it is the same envelope, the same `LandingBlock`.

So this change does what the last one did: a private, fully-optional, non-untagged model in `ymapi`,
read through the same raw `http()` client so the request is authenticated and identified exactly as
every other request is. Every field is `Option` or `#[serde(default)]`, and an entity that cannot be
read is **skipped**, never fatal — one unfamiliar `context` (`artist`, `radio`, a kind added next
year) must cost one card, not the rail.

*Alternative rejected — reuse `LandingResponse`.* Its `into_entries` reduces to `ShelfEntry`, which
has no context kind and no `uid:kind`, and widening `ShelfEntry` would put an album/playlist
discriminant on the type the personal-playlists shelf uses, where it is always the same value. Two
reductions over one shared envelope shape is the smaller cost; the envelope itself (`{result,
error}`, error-wins, `MissingResult`) is shared by generalising the existing `LandingResponse` over
its reduction rather than by copying it.

### 2. `ContextRef` is a value type, not a string

`RecentContext` carries `ContextRef::Playlist { uid: u64, kind: u64 }` or `ContextRef::Album { id:
u64 }`, parsed from `contextItem` at the edge. Parsing at the edge is what makes the next change's
route a `Copy` enum variant instead of a string that has to be re-parsed on navigation, and it means
a malformed `contextItem` is one skipped card rather than a request to a URL built from garbage.

### 3. The rail scrolls horizontally, and it must opt out of GPUI's axis hijack

GPUI has no `position: sticky`; the heading stays put simply because it is a **sibling above** the
rail, not a layer over it — the same relationship `page-header` already fixes between the header and
the scroll area. Only the card row scrolls.

The hazard is GPUI's wheel handling, and it is not hypothetical. In `gpui-0.2.2`
(`src/elements/div.rs:2424-2437`), an element with `overflow.x == Scroll` and `overflow.y != Scroll`
converts a **vertical** wheel delta into horizontal scroll unless `restrict_scroll_to_axis` is set —
and `Style::default()` sets it to `false` (`src/style.rs:741`). The listener is bubble-phase and does
not stop propagation, so a wheel over the rail would scroll the rail sideways *and* the page down at
the same time. GPUI's own comment calls this "hijacked" (`src/style.rs:172-179`).

`gpui-0.2.2` ships no fluent setter for it, so the rail sets the refinement directly through
`Styled::style()`. The rule this change adds: **a horizontal scroller nested in the page body
restricts scrolling to its own axis.** A trackpad's horizontal gesture scrolls the rail; a wheel
scrolls the page past it.

*Alternative rejected — wrap in a second line / show a fixed six.* The service decides the count.
Wrapping makes the section's height depend on the response, and truncating throws away history the
user has. Both were already rejected for the shelf when it stopped being six cards
(`views/home.rs:389-410`).

### 4. `RecentState` is `ShelfState` again, deliberately

Four states — `Placeholder`, `Loading`, `Loaded`, `Failed` — with `RequiresAccount` resolving to
`Placeholder` rather than to a failure, because signing in is what fixes it and a retry button that
can never succeed is a dead end. This is the third state machine of this shape in the app
(`ShelfState`, `LibraryState`), and they are kept as separate types rather than generified: they
differ in payload and in what falls back, and a generic `Section<T>` would earn nothing but a type
parameter at every call site.

### 5. The designed rows stay, as rows

When the rail has no real entities — anonymous, in flight, failed — the section renders the four
`DESIGNED_ROWS` exactly as it does today, marked provisional. They are **not** re-shaped into
placeholder cards: a rail of four fake covered cards reads as real history at a glance, whereas the
existing two-column rows already read as the app's own filler and are already marked. Nothing
invented gains a cover.

### 6. The card knows its identity before anything can open it

`RecentContext` carries its `ContextRef` from the first commit of this change, and the rail renders
each card with a stable element id derived from it — but this change attaches **no** activation
callback. `ui::ShelfCard` already renders without a pointer cursor and without a hover affordance
when no callback is attached (`packages/ui/src/shelf_card.rs`), which is the rule
`add-track-like-button` established: a control is clickable exactly when it does something.

So the rail is inert here, and visibly so, rather than clickable-and-silent. `playlist-screen` adds
the callback and the destination in one step, changing no wire model, no state machine and no
layout. Splitting here keeps the API change and the route change independently reviewable and
independently revertable.
