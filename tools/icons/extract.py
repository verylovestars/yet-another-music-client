#!/usr/bin/env python3
"""Regenerate `packages/ui/assets/icons` from the source sprite sheet.

GPUI's `svg()` element loads one file per glyph and has no equivalent of
`<use href="sprite.svg#id">`, so every icon the app needs is flattened into a
standalone file here. `currentColor` is rewritten to black because GPUI
rasterises SVGs into an alpha mask and tints them with the element's text
colour -- only the alpha channel survives.

Run from the repository root:

    python3 tools/icons/extract.py
"""

import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[2]
SPRITE = ROOT / "tools/icons/sprite.svg"
OUT = ROOT / "packages/ui/assets/icons"

# sprite symbol id -> output file stem
SPRITE_ICONS = {
    "musicLogo": "music-logo",
    "play_filled_l": "play-filled",
    "pause_filled_l": "pause-filled",
    "previous_xxs": "previous",
    "next_xxs": "next",
}

# gravity-ui icons, taken from the iconify export the Dioxus build inlined
GRAVITY_ICONS = {
    "BackwardStep": "backward-step",
    "ForwardStep": "forward-step",
    "Heart": "heart",
    "MusicNote": "music-note",
    "Pause": "pause",
    "Play": "play",
}
GRAVITY_SOURCE = ROOT / "tools/icons/gravity_ui.rs"


def write(stem: str, view_box: str, body: str) -> None:
    svg = (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="%s" fill="none">%s</svg>'
        % (view_box, body)
    )
    (OUT / f"{stem}.svg").write_text(svg.replace("currentColor", "#000000"))
    print("wrote", f"{stem}.svg")


def from_sprite() -> None:
    sprite = SPRITE.read_text()

    symbols = {}
    for match in re.finditer(r"<symbol\b([^>]*)>(.*?)</symbol>", sprite, re.S):
        attrs, body = match.group(1), match.group(2)
        ident = re.search(r'id="([^"]+)"', attrs)
        view_box = re.search(r'viewBox="([^"]+)"', attrs)
        if ident:
            symbols[ident.group(1)] = (
                view_box.group(1) if view_box else "0 0 24 24",
                body,
            )

    clips = {}
    for match in re.finditer(r"<clipPath\b([^>]*)>(.*?)</clipPath>", sprite, re.S):
        ident = re.search(r'id="([^"]+)"', match.group(1))
        if ident:
            clips[ident.group(1)] = match.group(0)

    for symbol_id, stem in SPRITE_ICONS.items():
        if symbol_id not in symbols:
            raise SystemExit(f"symbol {symbol_id!r} is missing from {SPRITE}")
        view_box, body = symbols[symbol_id]
        # A symbol's clip paths live outside it in the sprite; pull them back in.
        needed = [c for ident, c in clips.items() if ident.startswith(symbol_id + "_clip")]
        defs = "<defs>%s</defs>" % "".join(needed) if needed else ""
        write(stem, view_box, defs + body)


def from_gravity() -> None:
    if not GRAVITY_SOURCE.exists():
        print(f"skipping gravity icons, {GRAVITY_SOURCE} not found")
        return

    source = GRAVITY_SOURCE.read_text()
    pattern = re.compile(r"pub const (\w+): IconData = IconData \{(.*?)\n\};", re.S)
    for match in pattern.finditer(source):
        name, blob = match.group(1), match.group(2)
        if name not in GRAVITY_ICONS:
            continue
        body = re.search(r'body: r#"(.*?)"#,', blob, re.S).group(1)
        view_box = re.search(r'view_box: "([^"]+)"', blob).group(1)
        write(GRAVITY_ICONS[name], view_box, body)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    from_sprite()
    from_gravity()
