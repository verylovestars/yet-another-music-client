## Why

`Screen - Liked` (`Jl2FO`) draws three actions under the hero's metadata: `Слушать`, a round
Shuffle and a round More (`⋯`). `liked-tracks-screen` wires the first, `player-shuffle` the second,
and the third is left out by the rule every screen in this app follows — a control is drawn exactly
when it does something (`openspec/specs/playlist-screen/spec.md:94-112`, where the playlist hero's
own `More` is omitted for the same reason). The user's decision is that the Liked hero gets a
*working* More menu, so this change gives the `⋯` two things it can actually do and draws it only
once it has them.

The app already has the popup: the per-track context menu `ui::TrackRowMenu`
(`packages/ui/src/track_row_menu.rs`) is a stateless list of `TrackMenuItem`s, and the anchoring,
deferral, focus and dismissal around it live inline in `TrackRow`'s trailing cell
(`packages/ui/src/track_row.rs:755-815`). That wrapper is the reusable part and it is the part
that is not reusable today — it is welded to a row. Nothing about "a popup hangs below a trigger,
paints above everything, closes on outside click and Esc" is about tracks.

## What Changes

- **`packages/ui`: `track_row_menu.rs` becomes `action_menu.rs`.** `TrackRowMenu` → `ActionMenu`,
  `TrackMenuItem` → `MenuItem`. `ActionMenu` absorbs the `deferred(anchored(..))` block, the focus
  tracking, the outside-click and Esc dismissal that `TrackRow` currently builds around it, and
  gains a builder for which corner it hangs from. `TrackRow` becomes the first consumer of the
  widget instead of the owner of its scaffolding; every row's menu is pixel-unchanged.
- **`packages/ui`: `AppIcon::Link`** from the sprite's `link_xxs` symbol through
  `tools/icons/extract.py` (`tools/icons/sprite.svg` carries `id="link_xxs"`), for
  `Копировать ссылку`.
- **`packages/desktop`: the Liked hero draws the designed More button** (34 round, `bg-sunken`,
  `ellipsis` 16) and it opens an `ActionMenu` with, in order:
  - `Слушать далее` (`play-next`) — every liked track, in the screen's order, queued immediately
    after whatever is playing. Needs a primitive the player does not have: `play_next`
    (`viewmodel/player_vm.rs:432`) inserts *one* `TrackSummary`, and `extend_queue` (`:528`) is the
    queue panel's metadata pager, not an append. This change adds `Queue::insert_next_all` and
    `PlayerVm::play_next_all(ids: Rc<[String]>, cx)`.
  - `Копировать ссылку` (`link`) — writes `https://music.yandex.ru/users/{login}/playlists/3` to
    the system clipboard through `App::write_to_clipboard` (`gpui-0.2.2/src/app.rs:1041`), where
    `login` is the signed-in account's `AccountSummary::login` (`packages/ymapi/src/account.rs:12`)
    exposed through a new `SessionVm::account_login()`. The web address takes the *login* where the
    API path takes the uid (`packages/ymapi/src/client.rs:479`); the uid is private to the client's
    `Auth` enum (`client.rs:51-55`) and reaches no view, so the login is both the correct segment and
    the only reachable one.
- **`TrackMenuState` (`views/track_menu.rs:62`) is renamed `MenuState`** and keeps its shape: it is
  already keyed by an arbitrary `SharedString`, and the hero's menu shares the Liked view's instance
  under the key `liked-hero`, so "at most one menu open on a surface" now covers the hero and the
  rows together with no second state.
- **Items the app cannot perform are not drawn.** `Поделиться` (no share sheet — the link copy *is*
  the share), `Добавить в плейлист`, `Скачать`, `Удалить` and anything else a reference client puts
  on a playlist's menu have no wrapped endpoint or no surface and are absent, per the same rule the
  track menu already follows (`views/track_menu.rs:36-49`). When neither item is available — likes
  not yet loaded and no login — the `⋯` itself is absent, because a trigger that opens an empty
  popup is the defect this codebase keeps removing.

Not a breaking change for users; a rename inside the workspace for developers (`TrackRowMenu`,
`TrackMenuItem`, `TrackMenuState` have no external consumers).

## Capabilities

### New Capabilities

_None._ The Liked screen's capability `liked-screen` is created by the sibling change
`liked-tracks-screen`; this change adds requirements to it.

### Modified Capabilities

- `liked-screen`: ADDED — the hero's More control, the `Слушать далее` and `Копировать ссылку`
  actions, the absence rule for everything else. Delta only; the base spec is
  `liked-tracks-screen`'s and this change applies after it.
- `design-system`: ADDED — one anchored action menu widget (`ui::ActionMenu`) owns the popup's
  chrome, item shape, deferred painting and dismissal for every `⋯` in the app.
- `track-row`: MODIFIED — the two menu requirements stop stating the popup's chrome and dismissal
  themselves and point at the shared widget, keeping only what is the row's: the trigger, the
  right-edge alignment, the four groups and their glyphs, and the "painted above the list" claim.

## Impact

- `packages/ui`: `src/track_row_menu.rs` → `src/action_menu.rs` (`ActionMenu`, `MenuItem`,
  `MENU_WIDTH`), `src/track_row.rs` (consumes `ActionMenu`, loses the inline anchoring block),
  `src/lib.rs` exports, `src/icon.rs` (`Link`), `assets/icons/link.svg`, `tools/icons/extract.py`.
- `packages/desktop`: `model/queue.rs` (`insert_next_all`), `viewmodel/player_vm.rs`
  (`play_next_all`), `viewmodel/session_vm.rs` (`account_login`), `model/share.rs` (the URL, pure),
  `copy.rs` (`Слушать далее` becomes a string two surfaces draw, which is what that module is for —
  it holds shared *copy*, not a clipboard helper; the clipboard is GPUI's own),
  `views/track_menu.rs` (`MenuState` rename, `MenuItem` rename), `views/liked.rs` and
  `viewmodel/liked_vm.rs` from `liked-tracks-screen` (the button and the items), the three existing
  menu consumers `views/collection.rs`, `views/playlist.rs`, `views/search.rs` (rename only),
  `headless.rs` (renames, new tests).
- `packages/ymapi`: untouched — no request is issued by either item.
- Depends on `liked-tracks-screen` (the screen, `LikedVm`, the hero, the `MenuState` the rows
  already hold). Independent of `player-shuffle` and `liked-genre-chips`; the button sits after
  Shuffle when Shuffle is there and after `Слушать` when it is not.
