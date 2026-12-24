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
│  └─ ui/             # Shared widgets, design tokens and embedded assets
└─ tools/
   └─ icons/          # Sprite sheet and the script that flattens it
```

## Running

```bash
cargo run -p desktop
```

## Running a downloaded build

CI publishes one artifact per platform:

- macOS: `YaMusic.app` inside `yet-another-music-client-macOS-ARM64.zip`
- Windows: `yet-another-music-client-Windows-X64.exe`
- Linux: `yet-another-music-client-Linux-X64`

### macOS

The bundle carries only an ad-hoc signature, not a Developer ID, and is not
notarized. macOS quarantines anything downloaded from a browser, so the first
launch is refused with "cannot be opened because the developer cannot be
verified". Unzip, then strip the quarantine flag:

```bash
xattr -cr YaMusic.app
```

If you would rather re-sign it yourself, an ad-hoc signature is enough:

```bash
codesign --force --deep --sign - YaMusic.app
```

The first sign-in stores the session token in the login keychain. macOS then
asks whether the app may read that item the next time it starts. Choose
**Always Allow**: the keychain remembers the choice for this signature, so the
prompt does not come back until you replace the bundle with a new build, which
carries a new signature.

### Windows

The executable is unsigned, so SmartScreen shows "Windows protected your PC" on
first launch. Choose **More info**, then **Run anyway**. Release builds open no
console window.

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

### Our crates on crates.io

- [`ya-music`](https://crates.io/crates/ya-music): the Yandex Music client.
- [`rodio-http-player`](https://crates.io/crates/rodio-http-player): plays audio
  from an HTTP URL.

## Icons

GPUI loads one SVG file per glyph and has no equivalent of
`<use href="sprite.svg#id">`, so the icons the app needs are flattened out of
`tools/icons/sprite.svg` ahead of time:

```bash
python3 tools/icons/extract.py
```

Add the icon to `SPRITE_ICONS` (or `GRAVITY_ICONS`) in that script and to
`ui::AppIcon`, then rerun it.
