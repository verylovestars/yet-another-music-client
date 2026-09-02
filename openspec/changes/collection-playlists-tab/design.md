## Context

`Плейлисты` is the third of the four Collection tabs to get a body, and the only one whose design
draws a control that **writes**. The other two tab changes (`collection-albums-tab`,
`collection-artists-tab`) are pure reads over ids that `collection-sync-library` already publishes;
this one has to answer three questions those do not:

1. the liked refs span many owners, but the endpoint that hydrates them is addressed to one owner;
2. the first card in the row is not a playlist at all — it is a button drawn to card proportions;
3. creating a playlist is an async write whose result *is* a new card, so the grid has to hold an
   entry that does not exist on the service yet.

### Evidence: what the crate actually exposes

| Need | Crate method | Path | Shape |
|---|---|---|---|
| Own playlists | `get_all_playlists` (`api/playlist/get_all_playlists.rs:22-26`) | `GET users/{uid}/playlists/list` | `Vec<Playlist>` — wrapped by `collection-sync-library` as `own_playlists()` |
| Liked playlists | `get_playlists` (`api/playlist/get_playlists.rs:69-80`) | `GET users/{uid}/playlists?kinds=k1,k2&mixed=&withTracks=&richTracks=` | `Vec<Playlist>`, **one uid, many kinds** |
| Create | `create_playlist` (`api/playlist/create_playlist.rs:35-42`) | `POST users/{uid}/playlists/create`, form `title` + `visibility` | `Playlist` |
| The refs themselves | `collection/sync` | — | `liked_playlists: Vec<PlaylistRef { uid, kind }>` from `collection-sync-library` |

Two consequences are load-bearing.

**The hydration is a fan-out over owners, not over refs.** A liked playlist belongs to whoever made
it, so `Vec<PlaylistRef>` is a set of `(uid, kind)` pairs with many distinct `uid`s. One request per
ref would be the same mistake `YMApi::tracks` was written to avoid; one request for all of them is not
expressible. The grouping is therefore by `uid`, with that owner's `kind`s joined into the one query
parameter — `n` requests for `n` owners, not for `n` playlists, and typically far fewer than the ref
count.

**None of the crate's `Playlist` model can be used.** `Playlist` requires `playlist_uuid: String`,
`cover: Cover`, `owner: User`, `created`/`modified: DateTime<Utc>`, `og_image: String`, `revision` and
`snapshot: u32`, none of them `Option` (`model/playlist/mod.rs:18-52`), and `User::login: String` is
required too (`model/user/mod.rs:5-15`). A playlist created seconds ago has no cover; a service that
drops one field fails the whole list. `packages/ymapi/src/detail.rs:73-126` already records this
analysis and answers it with private, fully-optional wire models read through `self.http()`. Same
answer here, for the list response and for the create response.

## Goals / Non-Goals

**Goals.** Render the designed Playlists row as a full grid: Create card, own playlists, liked
playlists. Open one. Create one, and show it as a card before the service has confirmed it. Keep the
four read states distinct and recoverable.

**Non-Goals.** Renaming, deleting, reordering or re-scoping a playlist — the crate exposes all four,
the design draws no control for any of them, and a control the design does not draw is not invented
here. Liking a playlist. Adding a track to a playlist. A filter field or a play-all for this tab. The
Create card on the Overview shelf (`collection-overview-tab` places it; it calls this change's
command).

## Decisions

### 1. `liked_playlists` joins `LibraryVm`, rather than becoming a fourth ViewModel

`collection-sync-library` defines `LibraryVm` as the owner of the snapshot plus three
`HydrationState` fields — `artists`, `albums`, `own_playlists` — driven by one `ensure_loaded`, one
`retry`, one `clear` and one `watch_session`. A fourth field, `liked_playlists:
HydrationState<PlaylistSummary>`, is the smallest possible addition: it is filled from the same
snapshot, cleared by the same sign-out, and retried by the same command. `LibraryBackend` gains one
method so the headless tests can drive it.

*Alternative rejected — a `PlaylistsVm` of its own.* It would need its own copy of the snapshot
gate, the session watch and the clear-on-sign-out, and two ViewModels observing one snapshot can
disagree about whether it has loaded. That is three copies of a state machine to save one field.

**Interface note.** This field and `YMApi::liked_playlists` are additions to the interfaces the change
graph names for `collection-sync-library`. They are named here so the two changes agree; they can land
in either change without either spec becoming wrong, because nothing else reads them.

### 2. One grid, three sources, one fixed order, and a dedup rule

The tab renders one list of cells in exactly this order and re-sorts none of it:

```
[ Create ] [ own playlists, service order ] [ liked playlists, snapshot ref order ]
```

Two dedup rules apply before rendering, both because the same playlist reaching the grid twice is two
doors into one room:

* an entry whose `(uid, kind)` already appeared is dropped, keeping the first — so a playlist the
  account both owns and has liked shows once, in the owned group;
* an entry that is the account's own `kind == 3` is dropped outright. That identity is the liked-tracks
  playlist, which `liked-tracks-screen` gives its own route and `collection-overview-tab` gives its own
  card; a third door to it here would be a card whose meaning changes with the screen it is on.

### 3. The Create card is a new `ui` widget, not a `ShelfCard` mode

The design's Create card is 128 wide like a `ShelfCard`, and that is where the resemblance stops: its
square is `bg-sunken` behind a hairline border with a `plus` glyph at 26 in `text-secondary`, not a
cropped image; its second line is a permanent instruction (`"Соберите свою подборку"`), not an optional
subtitle; and it is always a button, where `ShelfCard::is_activatable` is deliberately conditional
(`packages/ui/src/shelf_card.rs:104-109`). So `ui::CreateCard` — a `RenderOnce` struct with a title, a
detail line and an `on_activate`, taking its width like `ShelfCard` does.

It declares the same total height as a `ShelfCard` of the same width, because both sit in one windowed
row and a row whose height depends on its contents cannot be windowed (`render-performance`). That
means `ShelfCard::height(width)` — the same helper `collection-albums-tab` adds, named identically so
whichever change lands second finds it.

The `plus` glyph does not exist: `packages/ui/assets/icons` has 35 files and no `plus.svg`, and
`AppIcon` has no `Plus` variant (`packages/ui/src/icon.rs:13-47`). GPUI cannot resolve
`<use href="sprite.svg#id">`, so it is extracted to its own file through `tools/icons/extract.py` and
added to the enum, `ALL` and `path()` — the three places `icon.rs`'s own tests require.

### 4. The grid is windowed, in rows of cards

The number of cards is a service response, so `render-performance` requires windowing, and the
windowing unit is a **row of cards** — a `uniform_list` over rows, each row an `h_flex` of up to *n*
cells at `space-l`. `n` comes from a pure function in the model layer (`model/grid.rs`): available
width and card width in, cards per row out, no `App`, `Window` or `Context`. `collection-albums-tab`
and `collection-artists-tab` need the same function; it is named identically in all three so the
second and third to land reuse it.

The Create card is cell 0 of row 0, not a separate element above the grid: the design draws it inline
with the playlists, and lifting it out would make row 0 one card narrower than every other row.

### 5. Creation is its own ViewModel and its own capability

`PlaylistCreateVm` holds only what creating a playlist needs: whether the dialog is open, the title
that was last typed, and the in-flight task. It is not part of `CollectionVm`, because the same
command is called from the Overview shelf (`collection-overview-tab`) and, later, from an
"add to playlist" flow; and it is not part of `LibraryVm`, because `LibraryVm` is a cache of what the
service says and a create is a write.

The write itself follows the house async shape verbatim (AGENTS.md, "Async: command spawns, task
applies, ViewModel notifies"): the command inserts the provisional entry and notifies **before**
anything awaits, the task applies the result on the main thread, and a failure is a state rather than
an unwrap.

### 6. The provisional card is `LibraryVm` state, and `ShelfCard` already draws it

A playlist the service has not confirmed has no `(uid, kind)`, so it cannot be a `PlaylistSummary`.
`LibraryVm` therefore holds it as a distinct entry — a title and a client-side token — inserted at the
head of the own-playlists group, and `ShelfCard::provisional(true)`
(`packages/ui/src/shelf_card.rs:41-44,91-94`) is the rendering that already exists for "stands in for
content that does not exist yet, drawn as information, never as a fault". It carries no `on_activate`,
so `is_activatable` is false and the card draws no pointer cursor and no hover fill — the widget's own
rule, not a special case.

Two commands on `LibraryVm` bracket the write: one inserts the provisional entry and returns its
token, one resolves that token into a real `PlaylistSummary` **or** drops it. The token is what makes
two creations in flight at once unambiguous.

*Alternative rejected — reloading `own_playlists` after a successful create.* It is a second round
trip for data the create response already returned, and it makes the new card appear a beat after the
dialog closes rather than with it.

### 7. The dialog is gpui-component's `Dialog`, with a house-styled footer

gpui-component 0.5.1 has no `Modal` type; the modal layer is `dialog::Dialog`, opened through
`WindowExt::open_dialog(&mut self, cx, build)` where `build: Fn(Dialog, &mut Window, &mut App) ->
Dialog` (`gpui-component-0.5.1/src/root.rs:44-53`, `dialog.rs:80`). It renders into the window's
`Root` layer, which `main.rs:79` already installs — `Root::update` panics with
`"BUG: window first layer should be a gpui_component::Root."` (`root.rs:259`) if it is not, so the
dependency is enforced rather than assumed. This is the app's first dialog.

The title field is `input::InputState` + `input::Input`, the same pair `views/collection.rs:163-183`,
`views/playlist.rs:133-138` and `account_menu.rs:91-95` already use, with the placeholder
`"Название плейлиста"`. The `InputState` entity is created when the dialog opens, never during
`render` — `render` must not mutate state (AGENTS.md, "Failures that are silent").

The footer is `Dialog::footer` (`dialog.rs:151-163`) rather than `Dialog::confirm` (`dialog.rs:168`),
for two reasons: the default buttons are gpui-component's `Button`, styled by *its* theme rather than
`ui::theme`, while every other button in this app is `ui::PillButton` / `ui::BorderedButton`; and the
footer closure runs at render with `&mut App` in hand, so it can read the title's current value and
**omit** the primary action while that value is blank. That is the same rule the toolbar already
follows — "no dimmed, greyed or otherwise disabled variant is drawn" — applied to a dialog.

`Dialog::keyboard` is on by default and binds `escape` → `Cancel` and `enter` → `Confirm` in the
`"Dialog"` key context (`dialog.rs:23-26`, `438-467`), and overlay-click dismissal is on by default
(`dialog.rs:402-421`). Both are kept. Because `enter` fires `on_ok` regardless of what the footer
drew, `on_ok` also returns `false` for a blank title — belt and braces, and `on_ok`'s contract is
exactly that (`dialog.rs:199-209`: return `false` and the dialog stays open).

### 8. `visibility` is `"public"`

`create_playlist` requires a visibility and the design draws no control for it, so the app picks one
and the pick is a promise. `"public"` is chosen for parity with the service's own clients — a playlist
created here behaves like a playlist created anywhere else, and the share link `liked-more-menu`
copies for a playlist would 404 for its recipient if this app quietly made private ones.

*Alternative considered — `"private"`.* Safer in the abstract, but it makes this app's playlists
silently different from the same account's other playlists, which is a worse surprise than a default
that matches everywhere else.

### 9. The failure surface is Collection's existing notice line

`CollectionVm::notice: Option<&'static str>` (`packages/desktop/src/viewmodel/collection_vm.rs:47,97`)
already renders one line above the body, and the windowed header item already reserves height for it
(`packages/desktop/src/views/collection.rs:141-146`). A create failure is exactly that shape — one
static Russian sentence, cleared by the next successful action — so it reuses the line rather than
introducing a toast layer the app does not have.

### GPUI constraints that shaped the above

* **No z-index.** The dialog is on top because `Root` paints its dialog layer after the view tree, not
  because anything is raised. That is also why `Root` must remain the window's outermost view.
* **No backdrop filter.** The dialog's overlay is a flat translucent fill; nothing behind it blurs.
* **No `position: sticky`.** The Create card scrolls with the grid, like the toolbar above it.
* **`svg()` is an alpha mask** tinted by the element's own `text_color`, which is not inherited — the
  `plus` glyph paints nothing without one set on the `svg` itself.
* **A redraw requested during the draw phase is discarded**, so the footer closure and the grid's row
  builder read state and never write it; the dialog is opened from a click handler.
* **`Task` drop cancels.** The create task is stored on `PlaylistCreateVm`; a second create replaces
  the field only if the design ever allows two at once — today it does not, so the field is set once
  and cleared on completion.

## Risks / Trade-offs

* **A liked-playlist fan-out over many owners is many requests.** → It is one per *owner*, not per
  playlist, and the whole set is fetched once per session behind `ensure_loaded`. A partial failure
  fails the hydration as a whole rather than rendering a grid with silent holes, which is what
  `HydrationState`'s failed state already means for albums and artists.
* **An owner who deleted a liked playlist returns fewer entries than kinds requested.** → The reorder
  step drops refs with no answer instead of leaving a blank cell. The grid is then shorter than the
  snapshot said, and nothing reports an error, because nothing failed.
* **`Playlist.kind` is `u32` in the crate but `u64` in `ContextRef::Playlist`** (`model/playlist/mod.rs:36`,
  `packages/ymapi/src/recent.rs:18`). → The reduction widens; the app's own wire model reads it as
  `Option<u64>` and skips an entry with no kind, which cannot be addressed.
* **The provisional card can outlive a tab switch or a sign-out.** → `LibraryVm::clear` drops it with
  everything else, and the in-flight task's `this.update(..)` is a no-op once the entry is gone. The
  playlist may still be created on the service; the next `ensure_loaded` shows it. Nothing is lost, and
  nothing is claimed that is not true.
* **The first dialog in the codebase means the first `Root` dependency at runtime.** → `main.rs:79`
  already builds one, and `Root::update`'s panic message names the requirement, so a regression is loud
  rather than silent. The dialog is exercised by a manual run, not by a headless test: `open_dialog`
  needs a `Window`.
* **`"public"` publishes a playlist the user did not explicitly publish.** → It is the service's own
  default and matches every other client the account uses; a visibility control belongs to a change that
  designs one.

## Open Questions

* Whether `GET users/{uid}/playlists/list` includes the account's own `kind == 3`. The dedup rule in
  decision 2 makes the answer not matter, but it is worth confirming against a live account when the
  tab is built.
* Whether the create response carries a usable `cover` for a playlist with no tracks. If it does not —
  the likely case — the new card draws `ShelfCard`'s own placeholder fill, which is already its
  "no artwork" state and needs nothing added.
