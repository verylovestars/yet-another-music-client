## Why

Every long list in the app — `Мне нравится`, a playlist body, the Collection grids, Search results —
scrolls with nothing on screen saying *where* the reader is or *how far* there is to go, and nothing
brings them back once they are a thousand rows down. GPUI paints no native scrollbar; the wheel is
the only way to move, and the only way back is to wheel all the way. The design had no answer
either: `ym-app-design.pen` drew every `Scroll Area` frame as a bare clipped column.

This change draws the answer into the design first — a `ScrollToTop` component (`UbeiB`) and a
`Screen - Liked (Scrolled)` screen (`Zd9CE`) showing a thumb at the card's right edge and the
button in the body's bottom-right corner, with two new themed tokens `scrollbar-thumb` and
`scrollbar-thumb-hover` — and then builds it once, in the one place every route's body already goes
through.

## What Changes

- **`packages/ui` — `PageContent` grows two overlays.** Both forms — the scrolling column and the
  frame around a self-scrolling child — draw a vertical scrollbar at the body's right edge and a
  floating `Наверх` button in the body's bottom-right corner, which appears only once the reader has
  scrolled at least one viewport down and returns them to the top on click. The framing form now
  takes the child's `ScrollHandle` for the purpose; the scroll listener still belongs to the child
  and the frame installs none of its own.
- **`packages/ui` — two tokens and one icon.** `Tokens` gains `scrollbar_thumb` and
  `scrollbar_thumb_hover` (light `#00000033` / `#00000059`, dark `#FFFFFF33` / `#FFFFFF59`);
  `AppIcon` gains `ArrowUp`, hand-authored in `tools/icons/extract.py` like the other glyphs with
  no sprite source.
- **`packages/desktop` — the theme publishes the thumb colours to `gpui_component`** in the one
  `ThemeVm::apply` that already publishes ours, so the library's `Scrollbar` draws the design's
  colours rather than its defaults; and every framed route hands its list's handle to the frame:
  Liked, Playlist, Search results, the Collection `Артисты`, `Альбомы` and `Плейлисты` grids.
- **`design/ym-app-design.md`** records the tokens, the component and the placement rule.

## Capabilities

### New Capabilities

- `scroll-affordances`: a scrollbar and a return-to-top control on every route body, their
  visibility rule, their placement and their colours.

### Modified Capabilities

- (none — `page-header`'s *scroll area owns the page body* requirement is unchanged: the overlays
  sit **on** the body, not in its column, so its gap, padding and clipping hold.)

## Impact

- `packages/ui/src/page.rs` — `PageContent::framed` signature gains a `&ScrollHandle`; two overlay
  elements; one pure visibility predicate with unit tests.
- `packages/ui/src/theme.rs`, `packages/ui/src/icon.rs`, `packages/ui/assets/icons/arrow-up.svg`,
  `tools/icons/extract.py`.
- `packages/desktop/src/viewmodel/theme_vm.rs` — three field writes after `Theme::change`.
- `packages/desktop/src/views/{page,liked,playlist,search,collection,collection_albums,collection_playlists}.rs`
  — one argument each; `collection_playlists` exposes its handle.
- `packages/desktop/src/headless.rs` — the two `PageContent::framed` assertions gain the argument.
- Dependency: `gpui_component::Scrollbar` (already a dependency), which **notifies the route view
  on every offset change** — so a scroll now repaints the route. That is what makes the button's
  visibility follow the offset without a listener of our own, and it is the cost this change
  accepts; see `design.md` decision 4.
