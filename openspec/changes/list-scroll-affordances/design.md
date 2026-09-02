## Context

Every route body is built by `ui::PageContent` (`packages/ui/src/page.rs`), in one of two forms:
`new(id, &ScrollHandle)` is the scrolling column, `framed(id)` is a frame around one self-scrolling
`v_virtual_list`. The two are never nested — GPUI's scroll listener is bubble-phase with no
`stop_propagation`, so a scroller inside a scroller applies one wheel delta twice — and that rule
is pinned by `only_the_scrolling_form_scrolls_itself`. Nothing anywhere draws a scrollbar.

`gpui_component` 0.5.1 ships a `Scrollbar` element (`src/scroll/scrollbar.rs`) and a
`ScrollableElement::vertical_scrollbar(&handle)` helper that lays it as an absolute layer over the
element it is called on. It takes any `ScrollbarHandle + Clone`; `VirtualListScrollHandle`
implements that by delegating every call to its base `ScrollHandle` (`virtual_list.rs:60-72`), and
`Deref`s to it. Thumb colours come from `cx.theme().scrollbar_thumb` / `scrollbar_thumb_hover`;
show mode from `Theme::scrollbar_show`, which `gpui_component::init` syncs to the OS's
auto-hide setting. During paint it compares the handle's offset with the last one it saw and calls
`cx.notify(window.current_view())` on a change (`scrollbar.rs:753`).

GPUI constraints that shape this: no `z-index` (paint order is child order, so an overlay is a
later sibling); no `position: sticky`; an SVG rasterises to an alpha mask tinted by `text_color`.

## Goals / Non-Goals

**Goals.** One implementation, in `PageContent`, that every route gets by construction. A
scrollbar that reads in both appearances in the design's colours. A return-to-top control that is
absent until it is useful and gone again at the top. No second scroll listener anywhere.

**Non-Goals.** A horizontal scrollbar (nothing scrolls horizontally but the Home rail, which is a
shelf, not a list). Smooth scrolling on the return. Keyboard bindings. A scrollbar on the player's
queue panel or on menus.

## Decisions

### 1. The overlays live in `PageContent`, and the framing form takes the handle

`PageContent` gains a third child position: after the body it draws the scrollbar layer and the
button, absolutely positioned inside a `relative()` wrapper. `PageContent::framed(id)` becomes
`framed(id, &ScrollHandle)`: the child still owns its scroll listener — the frame installs none —
but the frame needs the child's offset to draw a thumb and decide the button. Every framed caller
has that handle already; `VirtualListScrollHandle::base_handle()` hands it over.

*Rejected — a `ScrollOverlay` widget each route composes itself.* Six call sites, and the next
route forgets. The point of `PageContent` is that a route cannot build a body that is wrong.

*Rejected — generic `PageContent<H: ScrollbarHandle>`.* The virtual-list handle delegates to the
base handle for all three trait calls, so the base handle is the whole truth and a type parameter
would buy nothing but a longer signature.

### 2. The scrollbar is `gpui_component::Scrollbar`, recoloured, not a new element

`Scrollbar` already handles thumb sizing, drag, hover, fade and the OS auto-hide preference. Its
geometry (6 px thumb, 4 px inset, 8 px when active) is close enough to the design's 6 × radius 3
thumb at inset 4 that redrawing it would be a duplication for a 2 px difference on hover. Its
colours are the theme's, and `ThemeVm::apply` — the single place that already publishes our
palette into `gpui_component::Theme` — sets `scrollbar_thumb`, `scrollbar_thumb_hover` from the
two new tokens and `scrollbar` (the track) to `transparent` after every `Theme::change`, which
would otherwise reset them to the library defaults.

### 3. The button appears after one viewport, and is a pure predicate

`to_top_visible(offset_y, viewport_height)` is `viewport_height > 0 && -offset_y >= viewport_height`.
One viewport is the point at which the top is no longer a flick away and the reader has lost the
header context; it is also a threshold that needs no constant to tune. The handle knows both
numbers — `offset()` and `bounds().size.height` — so the predicate takes pixels and is tested in
`ui` without a window.

*Rejected — a fixed pixel threshold.* Depends on window height; wrong on a short window.

*Rejected — always visible once scrolled at all.* Flickers on every wheel notch at the top.

### 4. Visibility follows the offset because the scrollbar notifies the view

`Scrollbar` notifies the current view on any offset change. That repaints the route on every
scroll frame, which the windowed lists did not need before — they re-window in prepaint. This
change accepts it: it is what every gpui-component app pays for a scrollbar, and it is what lets
the button appear and disappear with no scroll listener of ours. The click handler writes
`set_offset(point(x, 0))` and calls `window.refresh()`, because a `RenderOnce` has no entity to
notify and the write alone schedules nothing.

### 5. The button is the design's `ScrollToTop`, drawn from tokens

40 × 40, radius 20, `bg_surface`, 1 px `border_hairline`, the menu's shadow (`menu_shadow`,
offset 10, blur 28 — `theme.rs` already names both), `ArrowUp` 18 px in `text_primary`. Hover is
`bg_sunken` under the same glyph — a flat fill change like every other hover in this package, no
transition. It sits `SPACE_L` from the body's right and bottom edges, which is the body's own
padding and puts the button over the row inset rather than over row content. Nothing else is a
token gap: the shadow is the one the context menu already draws, so it is not promoted twice.

### 6. `ArrowUp` is hand-authored

No `arrowUp` in the sprite (`arrowLeft_xxs`, `arrowRight_xxs`, `arrowDown_*` only). It joins
`INLINE_ICONS` in `tools/icons/extract.py` as a 16-viewbox filled path — stem plus head — in the
gravity-ui weight the other hand-authored glyphs match, and `AppIcon::ALL` grows by one so the
existing file-resolution tests cover it.

## Risks / Trade-offs

- **Per-scroll route repaint** (decision 4). A route whose `render` is expensive would show it as
  scroll jank. Today every route reads memoised ViewModel state in `render`, and the windowed lists
  build only visible rows; the cost is a rebuild of the header and frame per frame.
- **Auto-hide is the OS's choice.** With "show scroll bars: when scrolling", the thumb fades after
  idle and the design's always-visible thumb is what a reader sees only while moving. That is the
  platform convention and is left alone.
- **Loading skeletons** in the framing form (Playlist) hand over the same handle; with content
  shorter than the viewport the scrollbar draws nothing and the predicate is false, so nothing
  changes there.
