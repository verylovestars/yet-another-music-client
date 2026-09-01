# Design

Twelve decisions. Each is a reading of the boards, a constraint the framework imposes, or a
capability boundary — and where a decision drops something the design draws, it says so in the same
breath.

## 1. The menu widget is renamed to what it is

`ui::TrackRowMenu` was written for one caller and named after it. `Board - Context Menus` draws the
same popup on a track row, an artist card, a playlist card and a playlist hero, and its note 1 says
so outright: «Попап единый: 240px … тот же, что у меню трека». The type becomes `ui::ContextMenu`
with `ui::ContextMenuItem`, in `packages/ui/src/context_menu.rs`.

Renamed rather than aliased: two names for one popup is the drift the `entity-card` capability was
extracted to stop. Behaviour is untouched — a flat list of items in numbered groups, dividers derived
from the group boundaries that survive, `is_empty()` when the caller could wire nothing.

## 2. Which menu is open is view state, keyed by a string

`views::TrackMenuState` already answers *at most one is open*, *opening a second closes the first*,
and it carries the dismissal stamp that keeps a press on an open menu's own trigger from closing and
reopening it. It is keyed by `SharedString`, which is not track-shaped. It becomes `views::MenuState`
and every card surface reuses it; a card's key is its `ContextRef` under the surface's own prefix,
exactly as its element id is.

A second state type for cards would duplicate the one non-obvious rule in the feature — the
dismissal stamp — into a place where it would be got wrong on the first attempt.

## 3. The hover cluster is three controls, not four

The design draws play, pin, «⋯» and a heart on a saved playlist. **Pin is not drawn**: no pin
endpoint exists here or in the vendored `yandex-music` 0.7.0, and a control reporting an intent
nobody can perform is what `entity-card`'s existing requirement forbids.

The other three keep the design's geometry: play 36 px lower-left, «⋯» 28 px lower-right, and — where
a like intent is wired — a 28 px heart 4 px right of the «⋯», all inset 8 px from the cover's edges.

## 4. The pill controls take a new token; the play control keeps `cover_scrim`

The design fills «⋯», pin and heart with `#1A1A1AE6` — a fill over artwork, not a surface, so no
existing token means it. `card_control` is added, theme-independent like `cover_scrim`, with
`card_control_open` the same colour at full opacity for decision 5.

The play control is left as it is. The design gives it `#00000012` *plus a background blur*, GPUI has
no backdrop filter, and `cover_scrim` already carries the 4.5:1 argument for white glyphs over
artwork. This change does not reopen that.

## 5. An open menu pins its own trigger visible

`Board - Context Menus` note 2: while the menu is open the card's «⋯» stays fully visible and loses
its transparency. Without it the popup would hang off a control that vanished the moment the pointer
moved into the popup — and the pointer must move into the popup, because that is where the items are.

So the cluster's opacity is `0` at rest, `1` under `group_hover`, and `1` unconditionally while this
card's menu is open. The card learns that from a `menu_open` flag its caller passes, for the reason
`pending` is passed rather than remembered: a `RenderOnce` struct is rebuilt every frame, and a
widget that kept the flag would disagree with the surface that owns it.

## 6. The heart is drawn only where its state is known

The design's heart is on a *saved* playlist — one already in the library. Collection's `Альбомы` and
`Плейлисты` tabs know that absolutely: an entry is in the tab *because* it is liked, so the heart is
filled and the action is «Убрать из любимых».

Home and Search do not know it. Nothing in `ShelfEntry` or a search result says whether the account
likes that album, and this change does not add a request per card to find out. Home and Search
therefore wire no heart and offer no like item. A heart whose filled state is a guess reports the
user's own library back to them, wrongly, which is worse than no heart.

## 7. Four actions, and what each actually does

- **«Слушать далее»** — the entity's tracks are fetched (`context_detail`, the call the play control
  already makes) and queued after the current track. `PlayerVm::play_next` takes one track; it grows
  a plural form rather than being called in a loop, because a loop inserts each track directly after
  the current one and plays the entity backwards.
- **«Перемешать»** — the same fetch, ids permuted, then the existing `play_queue(ids, 0)`.
- **«Убрать из любимых»** — the new album/playlist unlike, then the tab reloads so the card leaves
  the grid. Collection only (decision 6).
- **«Поделиться»** — the public URL is written to the clipboard and the surface's existing `notice`
  channel says so. Not a share sheet: the app has none, and the design's item does not promise one.

## 8. The shuffle is a seeded permutation, not a random number generator

The workspace has no `rand` dependency and this change does not add one for a menu item. «Перемешать»
is Fisher–Yates driven by a `u64` seed through a small xorshift; production seeds from `SystemTime`
nanoseconds, and the tests pass a fixed seed and assert the two properties that matter — every track
survives exactly once, and the permutation is not the identity for a seed that should move things.

## 9. The public URL is built, not fetched

There is no share-link endpoint. `music.yandex.ru/album/{id}` and
`music.yandex.ru/users/{uid}/playlists/{kind}` are the addresses the service's own web client uses,
and both components are already inside `ContextRef`. This lives in `ymapi::share_url`, next to the
identity it formats — a URL assembled inside `render` is a URL nobody can test.

## 10. The entity like is `ymapi`'s to perform and Collection's to own

`ymapi` gains `set_album_liked` / `set_playlist_liked` beside `like_track`, because they are the same
request against a different noun.

The *app-side* owner is not `LikesVm`, and the first draft of this decision was wrong to say it
would be. `LikesVm` exists because a track's like state is a set the whole app reads — the row, the
player bar and the menu all ask it the same question, so one answer has to exist. No surface in this
app ever asks whether an album is liked: the two Collection tabs know it by construction, and Home
and Search deliberately do not know it at all (decision 6). A global entity-like set would be a
cache with exactly one writer and no readers. So the mutation goes on `LibraryBackend`, next to the
requests whose answers it invalidates, and `track-likes` is left alone.

## 11. Ownership comes from the request that already knows it

«Удалить плейлист» is not wired (proposal: no confirmation surface). `LibraryEntry` still gains
`owned: bool`, because `playlists()` already issues two requests — own playlists, then saved — and
this is the only place in the app where the answer is free. A later change that adds a confirmation
dialog should not have to re-derive it.

## 12. Selectors

`{card}-more`, `{card}-like`, `{card}-menu` for the popup; menu items keep `ContextMenu`'s rule of
being selected by their own element id. The hero's control is `playlist-hero-more`. Painted geometry
— that the cluster sits inside the cover, that the popup is anchored to the «⋯» — is asserted through
`cx.debug_bounds`, the only way this codebase can observe what it actually drew.
