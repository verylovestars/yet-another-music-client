## Context

`ui::TrackRow` (`packages/ui/src/track_row.rs`) is a `RenderOnce` struct with no state of its own. Its
only reaction to the pointer today is one line — `.hover(|this| this.bg(tokens.hover_overlay))`
(`track_row.rs:320`) — a style refinement applied by the paint pass, costing nothing and requiring no
entity to notify. `TRACK_ROW_GROUP` is declared and applied with `.group(..)` at `:307` but no
`group_hover` consumes it anywhere in the file.

The design asks for three things hover cannot express as a style refinement: a scrim **and a new child
element** over the cover, a **swap of one child for another** in the trailing cell, and a state
(`MenuOpen`) that outlives the pointer. The last one is unambiguously entity state. The first two look
like they need it too — and that is the central decision below, because the row is drawn by
`v_virtual_list` (`views/collection.rs:330`) over collections of thousands, where "repaint the list on
every pointer enter and leave" is a real cost the `render-performance` work exists to avoid.

Constraints that shape everything here:

- **No z-index.** Paint order is tree order. A menu drawn as a child of a row is painted before every
  row after it in the list and would appear underneath them.
- **Clipping is by ancestor.** `v_virtual_list` clips its items to the scroll viewport, so a menu that
  is a descendant of a list item is cut off at the viewport edge — which is exactly where a menu opened
  on the last visible row wants to go.
- **No backdrop filter.** The cover scrim is a flat `#00000059` fill over the artwork, not a blur.
- **`svg()` rasterises to an alpha mask**, so every glyph must set `text_color` on its own element or it
  paints nothing (`packages/ui/src/navbar.rs:76-82`).
- **`Pixels` arithmetic is not `const`**, so declared geometry is stated as literals and tied to its
  derivation by a test, as `ROW_HEIGHT` and `DURATION_SLOT` already are (`track_row.rs:54`, `:69`).
- **Icons are one embedded svg per `AppIcon` variant**, and `every_embedded_file_has_a_name`
  (`icon.rs:150-160`) fails on an asset with no variant.

## Goals / Non-Goals

**Goals:**

- Draw `Board - TrackRow States`' three states, on every surface that wires them.
- Add the hover affordances **without making hover a repaint**, so a windowed list of thousands is
  unaffected.
- Give `TrackRow` a spec of its own and leave `home-feed`, `collection-library`, `search` and
  `track-likes` pointing at it instead of restating it.
- Keep `TrackRow` a `RenderOnce` with no entity and no ViewModel, as `home-feed` requires.

**Non-Goals:**

- The artist-card, playlist-card and hero menus on `Board - Context Menus`. They reuse this popup;
  they are a separate change.
- Reworking `features/account/account_menu.rs`, which uses `gpui_component::popover::Popover`. It
  stays as it is; this change does not unify the two.
- Implementing the menu actions' destinations. `Слушать далее`, `Добавить в плейлист`,
  `Перейти к альбому`, `Перейти к исполнителю` and `Поделиться` are wired as callbacks; which of them
  a given surface wires, and what its command does, is scoped per surface in tasks — an action with no
  destination is left unwired, and the spec makes an unwired item absent rather than dead.

## Decisions

### 1. Hover stays paint-only; only `MenuOpen` is entity state

**Decision.** Keep the pointer's effect in the paint pass. Consume the `TRACK_ROW_GROUP` that already
exists with `group_hover`, and express both structural changes as **always-present children whose
opacity flips**, not as children that appear:

- The cover gets a permanent overlay child — an absolutely positioned `div` filling the cover box,
  `bg(#00000059)`, holding the white 20 px `play` glyph — built at `opacity(0.)` and raised to
  `opacity(1.)` by `group_hover(TRACK_ROW_GROUP, ..)`.
- The trailing cell becomes a `relative()` box of width `DURATION_SLOT` holding **both** the duration
  text and the `ellipsis` glyph, absolutely positioned on top of each other, right-aligned. The
  duration starts at `opacity(1.)` and the glyph at `opacity(0.)`; `group_hover` flips both.
- The heart's colour is already a style refinement, so `group_hover(.., |s| s.text_color(secondary))`
  covers it directly.

`gpui::StyleRefinement` carries `opacity` (`gpui-0.2.2/src/style.rs:260`, `styled.rs:652`), so all
three are legal inside a `group_hover` closure.

`MenuOpen` is different and cannot be paint-only: it must hold the hover form while the pointer is on
the menu and off the row. It becomes one field on the owning view — `menu: Option<TrackMenu>` — and one
`bool` passed into the row's builder. Where that `bool` is set, the row applies the same refinements
unconditionally instead of under `group_hover`.

**Alternatives considered.**

- *Make hover real state* (`on_hover` → callback → `cx.notify()`). Simplest to read and the only way to
  express affordances that opacity cannot reach. Rejected because it turns every pointer crossing of a
  row boundary into a full list repaint, in exactly the widget `render-performance` windowed to avoid
  that class of cost. If the opacity approach fails visual review, this is the fallback, and it is a
  contained change: the row's builder already takes `menu_open: bool`, and a `hovered: bool` beside it
  would drive the same code path.
- *Two row variants, one per state, chosen by the caller.* Rejected: it is the "second track row" the
  new spec's first requirement exists to forbid.

**Cost this accepts.** An `opacity(0.)` element still occupies layout and still hit-tests. That is
acceptable and in one case useful: the invisible scrim sits over the cover, inside the activate target,
so clicking it already means "activate the row" — which is what the spec asks the scrim to do. The
invisible `ellipsis` is only reachable when the pointer is over the row, which is when it is visible.
The invisible duration underneath a visible `ellipsis` is not interactive at all.

### 2. The menu is drawn from inside the row, and `deferred` is what makes that legal

**Decision.** The popup is a child of the row's own trailing cell, wrapped in
`deferred(anchored().anchor(Corner::TopRight).snap_to_window_with_margin(SPACE_S))` and placed at the
cell's bottom-right corner. The row takes the item list and a `menu_open: bool` from its caller and
draws the popup when both say so.

The two constraints that appear to forbid this are answered by `deferred` alone. Paint order is tree
order with no z-index, so a popup painted in place would go under every row after this one; and
`v_virtual_list` clips its items, so it would also be cut at the viewport edge. But a deferred child
is not painted in place: `Deferred::prepaint` hands it to `Window::defer_draw`
(`gpui-0.2.2/src/elements/deferred.rs:63`), and deferred draws are prepainted and painted at the top
level after every ancestor, with the element id and text style stacks restored but **no content mask**
(`gpui-0.2.2/src/window.rs:2157-2190`). It is therefore both above the later rows and outside their
clip.

What that buys, beyond correctness, is the anchor. `anchored()` with no explicit `position` anchors at
the element's own rendered location (`gpui-0.2.2/src/elements/anchored.rs:46-51`), and the location
here is the cell's bottom-right corner — which is the trigger's right edge, one `SPACE_XS` above the
row's bottom. That is the design's anchor (`Board - TrackRow States` puts the popup's right edge at
x 806 in a 1054 row, inset by `SPACE_S`, with its top at y 48 in a 54 row) reached without measuring
anything.

**Alternatives considered.**

- *Render the menu at the view's root from a recorded click position*, which is what an earlier
  revision of this document specified. It works, but it has to capture a point, and a captured point
  is stale the moment the list scrolls — so that design also had to dismiss the menu on scroll, and it
  could only place the popup at the pointer rather than at the trigger's right edge. Rejected once
  `deferred`'s content-mask behaviour was read rather than assumed. **The scroll-dismissal that
  followed from it is therefore not needed and is not implemented**: the row is rebuilt every frame by
  the windowed list, so the anchor follows the row.
- *`gpui_component::popover::Popover`*, which `account_menu.rs:130` uses. It owns its own
  `PopoverState` and wants to live where its trigger lives — inside a `RenderOnce` row rebuilt from
  scratch every frame by a windowed list, which has nowhere to keep that state. Rejected on that
  ground, not on quality.

**What still lives on the view.** Only the answer to *which row's menu is open*. The row cannot hold
it: it is a `RenderOnce` with no entity, and the state has to outlive the frame.

### 3. Dismissal: outside click by `on_mouse_down_out`, Esc by a named action

`.occlude()` on the popup stops clicks reaching what is behind it; a wrapper around it carries
`.on_mouse_down_out(..)`, which closes the menu and swallows that press, so the spec's "the click does
not activate whatever was under it" holds. Esc is a named action bound while the menu is open,
dispatched from a focus handle the view takes on open and returns on close — not an `on_key_down` on
the row, which is not focused and is rebuilt every frame.

Scroll is **not** a dismissal, because decision 2 removed the reason it would have been.

### 4. The menu's items are data, not eight hand-written blocks

`TrackRowMenu` takes a `Vec<TrackMenuItem>` where each item is `{ icon: AppIcon, label: SharedString,
group: u8, on_click: ClickHandler }`. Dividers are **derived** from the group boundaries present in the
list, not passed in. This is what makes the spec's "an unwired action is absent, and so is a divider
that no longer separates two groups" fall out of the data rather than needing a rule at each call site.

### 5. Seven new icons, and the scrim gets a token

`ellipsis`, `heart-off`, `list-start`, `list-plus`, `disc-3`, `mic-vocal`, `share-2` do not exist —
`packages/ui/assets/icons/` holds 28 files and no three-dot glyph. Each needs an svg and an `AppIcon`
variant in the same commit, because `every_embedded_file_has_a_name` fails otherwise. They come from
`tools/icons/sprite.svg` through `tools/icons/extract.py` where the sprite has them; where it does not,
the glyph is drawn to match the 24-box, 2 px stroke geometry of the existing set, and the source is
recorded next to the file.

The `#00000059` cover scrim gets a `cover_scrim` colour token rather than a literal, per the
`design-system` requirement that every value the design names has a token. It is theme-independent —
it darkens artwork, not a surface — like `like_active` already is (`theme.rs:118-130`).

The menu's shadow is `gpui::BoxShadow` (`gpui-0.2.2/src/style.rs:308`) at colour `#00000033`, offset
`(0, 10)`, blur 28, spread 0. `theme.rs` has no shadow token today and every floating surface in the
app uses `border_1() + border_hairline` instead. The menu takes **both**, as the design draws both, and
the shadow's three values become tokens beside the colour.

## Risks / Trade-offs

- **`group_hover` + `opacity` may not compose as expected** — no code in this repo drives opacity from
  a group today (`navbar.rs:181` and `icon_button.rs:68` are the only `group_hover` users, and both
  set colours). Statically it is sound: `opacity` is a field on `Style`
  (`gpui-0.2.2/src/style.rs:260`), `Style` is `Refineable` (`:143-144`) so `StyleRefinement` carries
  it, `Styled::opacity` writes to that refinement (`styled.rs:652`), `group_hover` takes exactly a
  `StyleRefinement` (`elements/div.rs:680-690`), and `Div::paint` applies the computed
  `style.opacity` through `with_element_opacity` (`elements/div.rs:1821`). → Still wants one look with
  human eyes, which task 1.1 is. If it fails, decision 1's fallback — `hovered: bool` on the builder,
  driven by `on_hover` — is a contained substitution, and the row's render already branches on a
  forced flag for `MenuOpen`.
- **An invisible element still hit-tests** → each of the three is either over its own click target or
  unreachable while invisible; a headless test asserts that clicking a resting row's trailing cell does
  not open a menu.
- **A deferred child escapes its ancestors' content mask, which is exactly what is wanted here and is
  also a foot-gun elsewhere** — nothing clips the popup, including the window, which is why
  `snap_to_window_with_margin` is not optional. → It is set, and a menu opened on the last visible row
  is checked by hand.
- **Row height must not move.** The trailing cell gains absolutely positioned children and the cover
  gains an overlay; both are inside boxes whose size is already declared. → The existing
  `the_declared_row_height_is_the_designed_geometry` and `the_cover_is_the_tallest_thing_in_the_row`
  tests are the guard, plus a new one asserting height is identical in all three states.
- ~~**Two glyphs the sprite may not carry**~~ — resolved during implementation. The design file names
  the menu's glyphs by their Lucide equivalents because the mock-up was drawn with Lucide loaded, but
  the sprite this app ships is Yandex's own and carries all seven at the same `_xxs` size the rest of
  the menu-scale icons come from: `more_xxs`, `dislike_xxs`, `playNext_xxs`, `addToPlaylist_xxs`,
  `album_xxs`, `artist_xxs`, `share_xxs`. Nothing was hand-drawn, and the shipped glyphs are the
  reference app's own rather than a lookalike of them. The spec's glyph names follow the files.
- **Eight menu items against five surfaces that wire different subsets** → the "absent, not inert" rule
  means five surfaces can each render a different menu, which is easy to get inconsistent. Mitigation:
  one constructor per surface in one place, not a builder chain repeated per call site.

## Migration Plan

Additive; no data, no persisted state, no API. Rows without menu callbacks behave exactly as today,
which is what keeps Home and search history unchanged while Collection gains the full form. Rollback is
reverting the commits — there is nothing to un-migrate.

## Open Questions

- **Does `Поделиться` have a destination?** There is no share sheet in the app. Until there is, it is an
  unwired item and therefore absent, which makes the menu seven items long on every surface. Confirm
  that is acceptable rather than shipping a stub.
- **`Перейти к альбому` / `Перейти к исполнителю`** need an album route and an artist route. The album
  screen is `views/playlist.rs`; there is **no artist screen**. Same treatment: unwired, therefore
  absent, until the route exists.
- **Does the queue panel's row get a menu?** It is the one surface where "Слушать далее" is nearly
  meaningless and where the panel itself is already a floating layer, so a menu inside it is a second
  layer over a first. Proposed answer: no menu in the queue panel for this change.
