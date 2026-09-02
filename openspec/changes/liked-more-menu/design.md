## Context

`Screen - Liked` (`Jl2FO`) draws three hero actions: `Слушать`, a round Shuffle and a round More
(`⋯`). The first two arrive with `liked-tracks-screen` and `player-shuffle`. This change is the
third, and the app's rule for it is unusually strict: `openspec/specs/playlist-screen/spec.md:94-112`
says a control whose action does not exist is omitted rather than drawn inert, which is why the
playlist hero ships with no `More` at all. So the work here is not "draw a button" — it is finding
the two things the `⋯` can honestly do and building them.

Three facts of the current code shape everything below.

1. **The popup exists; its scaffolding does not travel.** `ui::TrackRowMenu`
   (`packages/ui/src/track_row_menu.rs:1-190`) is a stateless list of `TrackMenuItem`s and knows
   nothing about tracks. But the parts that make it a *menu* rather than a `v_flex` — the
   `deferred(anchored(..).snap_to_window_with_margin(..))` block, the `track_focus`, the
   `on_mouse_down_out` and the Esc handler — are written inline in `TrackRow`'s trailing cell
   (`packages/ui/src/track_row.rs:775-815`). A second surface cannot open a menu without copying
   that block, and that block is exactly the part that is easy to get subtly wrong.
2. **The player has no "queue these N tracks next".** `PlayerVm::play_next`
   (`packages/desktop/src/viewmodel/player_vm.rs:432`) takes one `TrackSummary` and calls
   `Queue::insert_next` (`packages/desktop/src/model/queue.rs:112`), which inserts one id.
   `extend_queue` (`player_vm.rs:528`) is the queue *panel's* metadata pager — it fetches the next
   page of titles for the open panel and appends nothing to the queue. Neither is the primitive this
   menu needs.
3. **There is no clipboard helper and no notification surface.** `views/track_menu.rs:47` records
   that fact as the reason `Поделиться` is unwired on every track menu today. `grep -rn clipboard
   packages` returns that comment and nothing else; `grep -rn "Notification|Toast"` returns nothing.
   GPUI itself has `App::write_to_clipboard` (`gpui-0.2.2/src/app.rs:1041`), so the copy is one call;
   the *feedback* has nowhere to go.

Note on the brief: it points at `desktop/src/copy.rs` for the clipboard. That file is the shared
**copy** (strings) module — `RETRY`, `CONNECTION_HINT` — not a clipboard helper. It is still touched
here, and correctly: `Слушать далее` becomes a string two surfaces draw (the track menu and the hero),
which is precisely what that module's own doc comment says belongs in it.

## Goals / Non-Goals

**Goals.** One reusable anchored menu widget in `packages/ui`, with `TrackRow` as its first consumer
and the row's menu pixel-unchanged. A working `⋯` on the Liked hero with two real actions. A player
primitive for "queue this whole list next". A share URL for the liked playlist, composed from data
the app already holds.

**Non-Goals.** A general command palette or keyboard navigation inside the menu (the row's menu has
neither today; adding it here would change every existing menu's behaviour under a change about the
Liked hero). A share *sheet*, a URL opener, or opening the copied link. A toast system. A `More` menu
on the playlist screen — that hero's items are still unavailable and this change does not invent
them. Persisting or de-duplicating the inserted queue entries.

## Decisions

### 1. `track_row_menu.rs` → `action_menu.rs`, and the wrapper moves with it

`TrackRowMenu` → `ActionMenu`, `TrackMenuItem` → `MenuItem`, and `ActionMenu` absorbs the anchoring,
deferral, focus tracking and dismissal that `track_row.rs:775-815` builds around it. Its builder
takes the items, the corner to hang from (`Corner::TopRight` for both current consumers) and an
`on_dismiss` callback; it keeps `is_empty()`, which is how a caller knows to draw no trigger.

The rename is not cosmetic. The type's doc comment already says it "knows only how to draw a list of
actions" — the name was the only thing claiming otherwise, and a second consumer makes that claim
false in a way that invites a copy-paste. There are three call sites (`views/collection.rs`,
`views/playlist.rs`, `views/search.rs`) plus `views/track_menu.rs` and `headless.rs`, all inside the
workspace; nothing outside it names these types.

*GPUI constraints this decision is made of.* Paint order is tree order and there is no z-index, so a
popup painted where it is declared goes under every later sibling; `v_virtual_list` clips its items,
so it would also be cut at the viewport edge. `deferred` prepaints at the top level, after every
ancestor and outside their content masks (`gpui-0.2.2/src/window.rs:2157-2190`), which answers both.
`anchored()` with no explicit position anchors at the element's own rendered location, so no measured
bounds are recorded and nothing goes stale when the list scrolls, and
`snap_to_window_with_margin(SPACE_S)` keeps a menu opened near an edge on screen without the caller
computing flip-up geometry. Every one of those is a decision a second call site could get wrong, and
would get wrong only near an edge — which is why they belong in the widget.

*Alternative rejected — leave `TrackRowMenu` alone and copy the wrapper into the Liked view.* Two
popups that must agree on shadow, snap margin and focus restoration, diverging on the first change to
either. `design-system`'s existing rule ("shared widgets read tokens without depending on a
ViewModel") already puts this kind of thing in `packages/ui`.

*Alternative rejected — `gpui_component`'s own popup/menu.* The app draws none today; adopting one
here would change the shipped track menu's chrome under a change whose specs say it is unchanged.

### 2. `TrackMenuState` → `MenuState`, and the hero shares the screen's instance

`views/track_menu.rs:62` is already keyed by an arbitrary `SharedString` and already carries the
`just_dismissed` stamp and the focus `restore` handle. It needs no new field: the hero registers
under the key `liked-hero`, and "at most one menu open on this surface" then covers the hero and the
rows together for free — opening the hero's menu closes an open row's menu, which is what the user
expects and what a second state would have made impossible to guarantee.

The rename is for the same reason as decision 1: the type is about menus, not about tracks.

*Alternative rejected — a `bool` on `LikedVm` for the hero.* Two states that must not both be open is
the unrepresentable-but-constructible middle the `playlist-screen` design already argued against
(`archive/2026-08-29-playlist-screen/design.md`, decision 1).

### 3. `Слушать далее` is a new primitive, not a loop over `play_next`

`Queue::insert_next_all(ids: impl IntoIterator<Item = String>) -> bool` splices the whole slice in at
`index + 1` in one `Vec::splice`, and `PlayerVm::play_next_all(ids: Rc<[String]>, cx)` calls it.
Calling `play_next` N times would be O(N²) memmoves on a queue the size of a library, would need a
`TrackSummary` per track (the hero has ids, not summaries — hydration is paged), and would reverse
the order unless each call inserted one position further along.

Empty queue is the same exception `play_next` already makes and for the same reason: nothing is
playing, so there is no entry to be *next* after, and a menu item that reports success and changes
nothing is the defect this codebase keeps removing. `play_next_all` falls back to
`play_queue(ids, 0)`.

The queue panel's metadata cache is dropped (`queue_tracks = []`, `queue_requested = 0`) exactly as
`play_next` does: it is a page cache of `upcoming()`, and an insertion invalidates every entry after
it.

The list handed over is the same one the hero's `Слушать` plays, taken from `LikedVm` at activation
time — so the two hero actions can never disagree about what "the liked tracks" means, whatever
`liked-genre-chips` later does to the filter.

*Alternative rejected — reusing `extend_queue`.* Different thing entirely: it pages the open panel's
titles and touches no queue.

### 4. The share URL is composed from `login`, not from `uid`

`https://music.yandex.ru/users/{login}/playlists/3`. The brief's shared interfaces name the liked
playlist as `users/{uid}/playlists/3`, which is right for the *API* path
(`packages/ymapi/src/client.rs:479` builds exactly that) and wrong for the web address: the public
URL's path segment is the login. It is also the only one reachable — the uid is private to the
client's `Auth` enum (`client.rs:51-55`, `:131`) and `AccountSummary`
(`packages/ymapi/src/account.rs:8-18`) carries `display_name`, `login`, `has_plus`,
`service_available` and no uid. Exposing the uid to a view would mean widening the API boundary for a
string that would then be the wrong string.

`login` is already reachable (`SessionVm::session() → Session::account() → Account::summary().login`);
`SessionVm::account_login()` exists to trim it and reject the blank case in one place, because
`AccountSummary` documents that the service returns `""` for an account that never named itself, and
`users//playlists/3` is not a link. The composition itself goes in `model/share.rs` as a pure
function over `&str`, so the format is unit-tested with no window and no session.

`3` is a constant of the service, not a value this app can look up: every account's liked-tracks
playlist is kind 3. It is named once, in `model/share.rs`, with that fact in a comment.

### 5. Copying is silent, and that is a stated limitation rather than an invented banner

The app has no notification surface — no toast, no snackbar, no banner outside a screen's own notice
row. Building one under this change would be a new cross-cutting UI concern arriving as a side effect
of a menu item. So the item copies and the menu closes, which is the same feedback the platform's own
menus give for a copy, and the specs say so explicitly rather than leaving it as an omission a later
reader might treat as a bug.

### 6. `AppIcon::Link` from the sprite, like every other glyph

`tools/icons/sprite.svg:476` carries `id="link_xxs"` at the same `_xxs` size the whole menu-scale set
comes from, so `SPRITE_ICONS["link_xxs"] = "link"` in `tools/icons/extract.py` is the entire
addition, and `AppIcon::Link → "icons/link.svg"` follows the file. GPUI rasterises SVGs to an alpha
mask and tints them with the element's text colour, which is why the extractor rewrites
`currentColor` to black and why the menu item sets `text_secondary` on the glyph element itself —
a glyph that names no colour paints nothing.

### 7. The `⋯` is absent when its menu would be empty

Two availability conditions, evaluated at render: `Слушать далее` needs at least one id in the
screen's list; `Копировать ссылку` needs a signed-in account with a non-blank login. Neither
available — anonymous, or ids still loading with no account — and no trigger is drawn.
`ActionMenu::is_empty()` is what the hero asks, the same question `TrackRow` already asks.

## Risks / Trade-offs

- **A rename across five files touching the shipped track menu.** → The specs for `track-row` are
  MODIFIED to point at the shared widget but state no behaviour change, and the existing
  `headless.rs` menu tests (open, dismiss, Esc, one-at-a-time) are the regression net. The rename is
  mechanical and the compiler finds every site; the risky part is the *moved* wrapper, which is why
  the move is a separate task from the rename in `tasks.md`.
- **Inserting a whole library into the queue.** → `Queue` holds `Rc<[String]>` and clones the ids
  into a `Vec` to splice; a 10 000-id insert is one allocation and one memmove, not 10 000. Worth
  measuring once with a large fixture, which `tasks.md` asks for.
- **The copied link is only usable by someone who can see that account's likes.** → True of the
  service, not of this app: `users/{login}/playlists/3` is the address Yandex Music itself publishes,
  and its visibility is the account's own setting. The app does not claim otherwise, and copies
  nothing else.
- **A blank login silently removes an item.** → Deliberate, and specified: the alternative is a menu
  entry that copies a broken URL. The account's own screens still show the account.
- **`liked-tracks-screen` has not landed yet.** → This change depends on it and applies after it; the
  interfaces it consumes (`LikedVm`, the hero's actions row, the screen's `MenuState`) are named in
  the proposal exactly as the brief names them. If the hero's play list changes shape, decision 3's
  "same list as `Слушать`" is the single place that has to follow it.

## Open Questions

- Does the shipped `link_xxs` glyph read as a link at 16 px, or does it need the `_xs` size the
  sprite may also carry? Resolved by looking at the extracted file once, not by discussion.
- Should `Слушать далее` on the hero respect an active genre chip once `liked-genre-chips` lands?
  This change's answer is "it plays whatever `Слушать` plays", which defers the question to that
  change rather than answering it twice.
