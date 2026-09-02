## Why

Two design boards specify behaviour the app does not have.

**`Board - Collection Hover States`.** A hovered card is drawn with a *cluster* of controls, not one:
play 36 px lower-left, pin 28 px upper-right, «⋯» 28 px lower-right, and — on a playlist that is not
the account's own — a heart beside the «⋯». The shipped card
(`packages/ui/src/shelf_card.rs:364-425`) draws the play control alone. The archived
`open-albums-and-playlists` change says why in as many words: pin, «⋯» and the heart were omitted
*because nothing backed them*, and the house rule is to omit rather than draw a control that
silently does nothing. That was the right call then. It is a debt now, and this change pays the part
of it that is payable.

**`Board - Context Menus`.** Three menus are drawn — artist card, own playlist card, playlist hero —
all of them the same 240 px popup the track menu already ships as `ui::TrackRowMenu`
(`packages/ui/src/track_row_menu.rs`). None of the three exists. The hero's «⋯» control is drawn in
two states on the hover board (`$bg-sunken` → `$surface-raise`) and does not exist either: the
playlist screen has no ellipsis at all.

The widget half of this is nearly free — `TrackRowMenu` already takes a caller-assembled flat list of
actions and derives its own dividers, so a second and third caller cost nothing but their items. The
expensive half is the *actions*, and that is where the honest boundary of this change is: an action
is drawn only where the service backs it.

## What Changes

- **`ymapi` learns four things.** Like and unlike an **album**; like and unlike a **playlist**
  (`users/{uid}/likes/{albums,playlists}/{add,remove}-multiple`, present in the vendored crate,
  absent here); whether a playlist in `playlists()` is the account's **own** or merely saved; and how
  to address an album or a playlist as a **public URL**, which is what «Поделиться» copies.
- **`ui::ShelfCard` grows the rest of its hover cluster.** A «⋯» control that reports a menu intent,
  a heart that reports a like intent, and the anchored popup itself. All three follow the play
  control's existing rules: built every frame, opacity-only between rest and hover, siblings of the
  activate target so one click fires one intent.
- **`ui::TrackRowMenu` gains a destructive item form** and is documented as what it already is — the
  app's one context menu, not the track row's.
- **Collection, Home and Search wire the card menu**; the playlist screen wires the hero «⋯».
- **Four actions are wired**: `Слушать далее`, `Перемешать`, `Добавить в любимые`/`Убрать из
  любимых`, `Поделиться`. Two need the player to learn one thing each — a queue handed over
  *shuffled*, and a whole entity queued *next* rather than one track.
- **A `danger` colour token** is added, because the design names one.

## What Is Deliberately Not Built

Named here rather than left to be discovered as a bug:

- **Pin («Закрепить»)** — no endpoint exists, in this crate or in the vendored one. The control is
  not drawn and the menu item is not offered.
- **Артисты — the whole artist column of both boards.** There is no `ContextRef::Artist`, no artist
  route, no artist screen, and no `GET .../likes/artists` in the vendored crate. `Перейти к
  исполнителю` is unwired in the *track* menu today for the same reason. An artist card cannot have
  hover states before an artist tab exists; that is its own change.
- **`Скачать`, `Добавить в плейлист`, `Не рекомендовать`, `Редактировать плейлист`** — no offline
  subsystem, no playlist picker, no dislike model for a container, no editor.
- **`Удалить плейлист`** — the endpoint *does* exist (`users/{uid}/playlists/{kind}/delete`), and it
  is the one omission here that is a judgement rather than a missing capability: the design draws a
  one-click irreversible deletion of a user's own playlist with no confirmation step, and this app
  has no confirmation surface to put in front of it. Wiring it would be the only action in the
  product that destroys data without asking. It is left out until there is something to ask with.

## Impact

- `packages/ymapi`: `client.rs`, `library.rs`, `lib.rs`, new `share.rs`.
- `packages/ui`: `shelf_card.rs`, `track_row_menu.rs`, `theme.rs`, `icon.rs`, `assets/icons`.
- `packages/desktop`: `views/{collection,home,search,playlist,track_menu}.rs`,
  `viewmodel/{collection_vm,player_vm,likes_vm}.rs`, `model/`.
- Specs: `entity-card` (the card's controls and its menu), `collection-library`, `playlist-screen`,
  `track-likes` (renamed in scope: likes are no longer tracks-only).
