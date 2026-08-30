## Why

`Board - TrackRow States` in `ym-app-design.pen` draws three states for the row the app renders
more than any other widget — DEFAULT, HOVER and MENU OPEN — and the app draws only the first two,
partially. Hover today is a fill change and nothing else: the cover gets no play affordance, the
heart does not brighten, and there is no `⋯` control at all, so the row advertises no way to reach
the per-track actions the design specifies (Нравится / Не нравится · Слушать далее / Добавить в
плейлист · Перейти к альбому / Перейти к исполнителю · Поделиться).

The second reason is spec hygiene, and it is why this change is worth doing as a spec change rather
than a patch. **`TrackRow` has no spec of its own.** Its anatomy is written down three times, in
three capabilities that are not about it: `home-feed` owns the widget requirement
(`openspec/specs/home-feed/spec.md:134-189`), `collection-library` re-states the full anatomy
pixel-for-pixel and then asserts the two must be identical
(`collection-library/spec.md:186-215`), and `search` twice has to say it "defines no second track
row of its own" (`search/spec.md:128`, `search/spec.md:357`) because there was nowhere else to point.
Three copies of one widget's geometry drift independently; the correct fix is one capability that
owns the row, with the three consumers pointing at it.

## What Changes

- **New `track-row` capability.** The row's anatomy, its three states, its trailing cell and its
  context menu move into one spec that owns them. Extracted from `home-feed`,
  `collection-library`, `search` and `track-likes` — the requirement text does not change meaning
  where it moves, so this extraction is behaviour-preserving on its own.
- **Hover gains the cover play affordance.** The 40 px cover draws a `#00000059` scrim with a
  white 20 px `play` glyph centred, on hover only. Activating the cover is the same intent as
  activating the row; it is an affordance, not a second control.
- **Hover brightens the like control** from `text-tertiary` to `text-secondary`. The liked form
  (`heart-filled` in `like-active`) does not change on hover — it is already at full strength.
- **The trailing cell swaps duration for `⋯` on hover**, in place, in the slot
  `pin-track-row-trailing` reserves. A row that was given no menu keeps its duration on hover, so
  search history's remove control and Home's placeholder rows are untouched.
- **New `TrackRowMenu`: an anchored popup** — 240 wide, `bg-surface`, `radius-xl`, hairline
  stroke, shadow 0/10/28, four groups separated by dividers, eight items. Anchored under the `⋯`
  by its right edge. Closes on outside click or Esc. While open, the row holds its hover form and
  the `⋯` goes `text-primary`.
- **Row hover becomes observable state**, not just a CSS-ish fill: three states — Default, Hover,
  MenuOpen — because MenuOpen must hold the hover form while the pointer is over the menu.
- **NOT in scope:** the artist-card, playlist-card and hero menus on `Board - Context Menus`.
  Those reuse this popup and are a follow-up change.

## Capabilities

### New Capabilities
- `track-row`: the shared `ui::TrackRow` widget — anatomy, geometry, the Default/Hover/MenuOpen
  state machine, the cover play affordance, the trailing cell, and the per-track context menu it
  opens.

### Modified Capabilities
- `home-feed`: the `ShelfCard`/`TrackRow` widget requirement is split — `ShelfCard` stays,
  `TrackRow`'s anatomy and intents move to `track-row`, and Home keeps only what is true of Home
  (which rows it builds, and that its placeholder rows wire no intents).
- `collection-library`: the re-stated row anatomy is replaced by a delegation to `track-row`, plus
  the one thing that is genuinely Collection's — that every row in the `Треки` tab is liked by
  construction, so the filled heart is its resting state.
- `track-likes`: the like control gains its hover colour, and the statement of where the control's
  size and resting colour come from moves to `track-row`.

## Impact

- **`packages/ui`** — `src/track_row.rs` (state, cover overlay, trailing cell, menu trigger); a new
  `src/track_row_menu.rs`; `src/icon.rs` and `assets/icons/` for the seven glyphs; `src/theme.rs`
  for the cover scrim, which has no token today.
- **`packages/desktop`** — every `TrackRow` call site gains menu-action callbacks it chooses to
  wire or leave unwired: `views/collection.rs`, `views/search.rs`, `views/home.rs`,
  `views/playlist.rs`, `features/player/player_view.rs`.
- **Builds on the `pin-track-row-trailing` change**, whose `DURATION_SLOT` (`track_row.rs:54`) is
  already in the code: the `⋯` swaps into that reserved slot, which is why the swap cannot move the
  like control.
- **Seven new icons**, none of which the app has today (`packages/ui/assets/icons/` holds 28 and no
  three-dot glyph): `ellipsis`, `heart-off`, `list-start`, `list-plus`, `disc-3`, `mic-vocal`,
  `share-2`. Each needs an `AppIcon` variant, because `every_embedded_file_has_a_name`
  (`packages/ui/src/icon.rs:150`) fails on an unnamed asset.
- No `packages/ymapi` change: every menu action is either local or routed to an existing command.
