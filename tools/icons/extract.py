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
    "settings_xxs": "settings",
    "check_xxs": "check",
    "arrowRight_xxs": "arrow-right",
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

# Icons with no sprite/gravity-ui source: hand-authored to match the gravity-ui
# style (16x16 viewBox, single evenodd path, solid fill -- GPUI needs a filled
# alpha mask, not a stroked outline). stem -> (view_box, path `d`).
INLINE_ICONS = {
    "globe": (
        "0 0 16 16",
        "M1.5 8a6.5 6.5 0 0 1 13 0a6.5 6.5 0 0 1-13 0Z"
        "m1 0a5.5 5.5 0 0 1 11 0a5.5 5.5 0 0 1-11 0Z"
        "M2.7 7.6h10.6v.8H2.7Z"
        "M8 2.8a2.3 5.2 0 0 1 0 10.4a2.3 5.2 0 0 1 0-10.4Z"
        "m0 .4a1.9 4.8 0 0 1 0 9.6a1.9 4.8 0 0 1 0-9.6Z",
    ),
    "appearance": (
        "0 0 16 16",
        "M8 1.5A6.5 6.5 0 0 0 8 14.5L8 13.5A5.5 5.5 0 0 0 8 2.5Z"
        "M8 1.5A6.5 6.5 0 0 1 8 14.5Z",
    ),
    "logout": (
        "0 0 16 16",
        "M9 2H2V14H9V12.4H3.6V3.6H9Z"
        "M4 7.4H9.5V5.7L13.7 8L9.5 10.3V8.6H4Z",
    ),
}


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


def from_inline() -> None:
    for stem, (view_box, d) in INLINE_ICONS.items():
        body = (
            '<path fill="currentColor" fill-rule="evenodd" d="%s" clip-rule="evenodd"/>'
            % d
        )
        write(stem, view_box, body)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    from_sprite()
    from_gravity()
    from_inline()
