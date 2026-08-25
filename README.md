# Development

A desktop music client built with [GPUI](https://gpui.rs) and
[gpui-component](https://longbridge.github.io/gpui-component).

```
your_project/
├─ README.md
├─ AGENTS.md          # GPUI cheat sheet for coding agents
├─ Cargo.toml
├─ packages/
│  ├─ desktop/        # The application binary
│  ├─ ui/             # Shared widgets, design tokens and embedded assets
│  └─ ymapi/          # Yandex Music API client
└─ tools/
   └─ icons/          # Sprite sheet and the script that flattens it
```

## Running

```bash
cargo run -p desktop
```

## Crates

### `desktop`

Owns the window and the app shell: the navbar rail, the route outlet and the
player bar. GPUI has no router, so the active screen is a `Route` field on
`AppLayout` rather than a URL. Screens live in `src/views`, and self-contained
features (the player, the favorites section) live in `src/features`.

### `ui`

Everything shared between screens: the design tokens in `ui::theme` (ported from
the project's original stylesheet, with the source `rem` value kept in a comment
next to each one), the `Navbar`/`Avatar`/`PageHeader` widgets, and the embedded
`AssetSource`.

Assets are compiled into the binary with `rust-embed` from `packages/ui/assets`
and addressed by path, e.g. `svg().path("icons/heart.svg")`.

### `ymapi`

The Yandex Music HTTP client. It has no UI dependencies.

## Icons

GPUI loads one SVG file per glyph and has no equivalent of
`<use href="sprite.svg#id">`, so the icons the app needs are flattened out of
`tools/icons/sprite.svg` ahead of time:

```bash
python3 tools/icons/extract.py
```

Add the icon to `SPRITE_ICONS` (or `GRAVITY_ICONS`) in that script and to
`ui::AppIcon`, then rerun it.
