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

import math
import pathlib
import re

ROOT = pathlib.Path(__file__).resolve().parents[2]
SPRITE = ROOT / "tools/icons/sprite.svg"
OUT = ROOT / "packages/ui/assets/icons"

# sprite symbol id -> output file stem
SPRITE_ICONS = {
    "play_filled_l": "play-filled",
    "pause_filled_l": "pause-filled",
    "previous_xxs": "skip-back",
    "next_xxs": "skip-forward",
    "settings_xxs": "settings",
    "check_xxs": "check",
    "arrowLeft_xxs": "arrow-left",
    "arrowRight_xxs": "arrow-right",
    "search_xs": "search",
    "repeat_xs": "repeat",
    "shuffle_xs": "shuffle",
    "volume_xs": "volume-2",
    "playQueue_xs": "list-music",
    "arrowDown_xs": "chevron-down",
    # The sprite's three close symbols are not interchangeable: `close_xs` is
    # 24x24 and `close_xxs` carries a `<clipPath>` the extractor has to pull
    # back in. `close_xxxs` is a single evenodd path at 18x18 with no clip, so
    # it flattens to a file with nothing else attached.
    "close_xxxs": "x",
    # The track menu (design: Board - TrackRow States). The design file names
    # these by their Lucide equivalents -- `ellipsis`, `heart-off`,
    # `list-start`, `list-plus`, `disc-3`, `mic-vocal`, `share-2` -- because
    # the mock-up was drawn with Lucide's library loaded. The sprite this app
    # actually ships is Yandex's own, and it carries all seven at the same
    # `_xxs` size the rest of the menu-scale icons come from, so the shipped
    # glyphs are the reference app's rather than a lookalike of it. Both the
    # `ellipsis` file name and the `share` one keep the design's word where it
    # was already the sprite's word too.
    "more_xxs": "ellipsis",
    "dislike_xxs": "dislike",
    "playNext_xxs": "play-next",
    "addToPlaylist_xxs": "add-to-playlist",
    "album_xxs": "album",
    # A microphone, which is what the design asked for by naming `mic-vocal`.
    "artist_xxs": "artist",
    # `Перемешать`, in the card and hero context menus (design: Board - Context
    # Menus). Same `_xxs` family as the track menu's glyphs, so a menu that
    # mixes track actions with card actions mixes one icon family, not two.
    # The boards also draw pin, download, edit and delete items; the sprite
    # carries all four (`pin_xxs`, `download_xxs`, `pencil_xxs`, `bucket_xxs`)
    # and none is extracted, because no action behind them is wired.
    "shuffle_xxs": "shuffle",
    "share_xxs": "share",
    # The Liked hero's `Копировать ссылку` (design: Screen - Liked). Same `_xxs`
    # size as the rest of the menu-scale set, and it carries a `<clipPath>` the
    # extractor pulls back in the way `close_xxs` needs one.
    "link_xxs": "link",
    # The `Создать плейлист` card's glyph (design: Screen - Collection,
    # Section - Playlists). `add_l` rather than `add_xxs`: the card draws it at
    # 26, and the 40x40 symbol is a single evenodd path with no `<clipPath>` to
    # pull back in, while the 20x20 one carries one. The sprite's own `plus` is
    # the Yandex Plus wordmark and not a `+` at all.
    "add_l": "plus",
}

# gravity-ui icons, taken from the iconify export the Dioxus build inlined
GRAVITY_ICONS = {
    "Heart": "heart",
    "Pause": "pause",
    "Play": "play",
}

# gravity-ui icons written a second time as a solid silhouette. The sprite sheet
# does carry a filled heart family (`liked_xxs`, `liked_xs`, `liked_m`), and one
# `SPRITE_ICONS` entry would pull one in, but those are drawn at 20 and 24 in a
# different family: a toggle between two silhouettes that do not agree visibly
# jumps under the pointer. Deriving the filled state from the outlined state's
# own outer contour is what makes the two states one shape.
GRAVITY_FILLED = {
    "Heart": "heart-filled",
}
GRAVITY_SOURCE = ROOT / "tools/icons/gravity_ui.rs"


def bar(x: float, top: float, bottom: float, width: float) -> str:
    """A vertical bar with semicircular caps, as a closed subpath.

    Written as arcs rather than a `<rect rx=..>` because every inline icon is
    one `d` string, and because a stroked line would vanish: GPUI keeps only the
    alpha channel, so a glyph has to be a filled area.
    """
    r = width / 2
    return (
        f"M{x + r:g} {top:g}"
        f"A{r:g} {r:g} 0 0 1 {x + width:g} {top + r:g}"
        f"L{x + width:g} {bottom - r:g}"
        f"A{r:g} {r:g} 0 0 1 {x + r:g} {bottom:g}"
        f"A{r:g} {r:g} 0 0 1 {x:g} {bottom - r:g}"
        f"L{x:g} {top + r:g}"
        f"A{r:g} {r:g} 0 0 1 {x + r:g} {top:g}Z"
    )


def disc(cx: float, cy: float, r: float) -> str:
    """A circle as a closed subpath."""
    return (
        f"M{cx - r:g} {cy:g}"
        f"A{r:g} {r:g} 0 0 1 {cx + r:g} {cy:g}"
        f"A{r:g} {r:g} 0 0 1 {cx - r:g} {cy:g}Z"
    )


def hbar(x1: float, x2: float, cy: float, width: float) -> str:
    """A horizontal bar with semicircular caps, as a closed subpath.

    [`bar`]'s sibling, and separate from it because that one is written for the
    vertical case only. `x2 - x1` must be at least `width`, or the two caps
    overlap and the subpath crosses itself -- which `evenodd` would then cancel
    into a notch rather than draw as a round end.
    """
    r = width / 2
    if x2 - x1 < width:
        raise SystemExit("a round-capped bar cannot be shorter than it is thick")
    return (
        f"M{x1 + r:g} {cy - r:g}"
        f"L{x2 - r:g} {cy - r:g}"
        f"A{r:g} {r:g} 0 0 1 {x2 - r:g} {cy + r:g}"
        f"L{x1 + r:g} {cy + r:g}"
        f"A{r:g} {r:g} 0 0 1 {x1 + r:g} {cy - r:g}Z"
    )


def crescent(cx, cy, r, hx, hy, hr) -> str:
    """The part of circle (cx, cy, r) that circle (hx, hy, hr) does not cover.

    Traced as one closed subpath rather than as two overlapping discs: under
    `fill-rule="evenodd"` the cutting disc's own overhang would fill in as a
    second lobe, and there is no per-subpath winding direction to lean on here.
    """
    d = math.hypot(hx - cx, hy - cy)
    # Distance from `cx,cy` along the centre line to the chord the two circles
    # share, and half that chord's length.
    along = (d * d + r * r - hr * hr) / (2 * d)
    half = math.sqrt(r * r - along * along)

    ux, uy = (hx - cx) / d, (hy - cy) / d
    bx, by = cx + along * ux, cy + along * uy

    x1, y1 = bx - uy * half, by + ux * half
    x2, y2 = bx + uy * half, by - ux * half

    return (
        f"M{x1:.3f} {y1:.3f}"
        # The long way round the outer circle, i.e. away from the cut.
        f"A{r:g} {r:g} 0 1 1 {x2:.3f} {y2:.3f}"
        f"A{hr:g} {hr:g} 0 0 0 {x1:.3f} {y1:.3f}Z"
    )


def wave(x0, x1, cy, amplitude, thickness, samples=44) -> str:
    """One cycle of a sine, thickened along its own normal.

    Offsetting along the normal rather than vertically is what keeps the ribbon
    an even width through the steep middle of the curve.
    """
    span = x1 - x0
    points = []
    for i in range(samples + 1):
        t = i / samples
        phase = 2 * math.pi * t
        x = x0 + span * t
        y = cy - amplitude * math.sin(phase)
        slope = -amplitude * math.cos(phase) * 2 * math.pi / span
        length = math.hypot(1, slope)
        points.append((x, y, -slope / length, 1 / length))

    half = thickness / 2
    upper = [(x + nx * half, y + ny * half) for x, y, nx, ny in points]
    lower = [(x - nx * half, y - ny * half) for x, y, nx, ny in points]

    edge = " L".join(f"{x:.2f} {y:.2f}" for x, y in upper)
    back = " L".join(f"{x:.2f} {y:.2f}" for x, y in reversed(lower))
    return f"M{edge} L{back}Z"


# Equaliser bars for the hero art (§4.1), drawn at 52px: five bars, uneven.
AUDIO_LINES = (
    bar(1.7, 5.75, 10.25, 1.8)
    + bar(4.4, 3.75, 12.25, 1.8)
    + bar(7.1, 1.5, 14.5, 1.8)
    + bar(9.8, 4.5, 11.5, 1.8)
    + bar(12.5, 6, 10, 1.8)
)

# The rail logo (§2), drawn at 28px. A single wave rather than bars, so it is
# not a second reading of `audio-lines` above.
AUDIO_WAVEFORM = wave(1.0, 15.0, 8, 4.3, 2.0)

# A crescent with four rays: moon and sun in one glyph, which is what the
# design's name asks for (§7, "Оформление"). Every ray sits left of x=3.8,
# where the crescent's outer circle has already ended, or clear of it above and
# below, so nothing overlaps and `evenodd` has nothing to cancel.
SUN_MOON = (
    crescent(8.8, 8, 5.0, 11.9, 4.9, 5.2)
    + bar(7.4, 0.5, 2.7, 1.2)
    + bar(7.4, 13.3, 15.5, 1.2)
    + bar(3.0, 2.6, 4.8, 1.2)
    + bar(3.0, 11.2, 13.4, 1.2)
)

# A person: head and shoulders, both filled, neither overlapping the other.
USER = disc(8, 5.1, 2.9) + "M2.7 14.6C2.7 10.9 5.1 9.2 8 9.2C10.9 9.2 13.3 10.9 13.3 14.6Z"


def polygon(points: list[tuple[float, float]]) -> str:
    """A closed subpath through `points`, wound clockwise on screen.

    Winding matters for the icons written with `fill-rule="nonzero"`: there a
    subpath adds to the shape when it turns the same way as the others and cuts
    a hole when it turns the other way. Screen coordinates put y downwards, so
    a clockwise outline has a positive signed area, and the points are reversed
    when they came out the other way round.
    """
    area = sum(
        x1 * y2 - x2 * y1
        for (x1, y1), (x2, y2) in zip(points, points[1:] + points[:1])
    )
    ordered = points if area > 0 else points[::-1]
    return "M" + "L".join(f"{x:.3f} {y:.3f}" for x, y in ordered) + "Z"


def hole(cx: float, cy: float, r: float) -> str:
    """[`disc`] wound the other way, so `fill-rule="nonzero"` cuts it out."""
    return (
        f"M{cx - r:g} {cy:g}"
        f"A{r:g} {r:g} 0 0 0 {cx + r:g} {cy:g}"
        f"A{r:g} {r:g} 0 0 0 {cx - r:g} {cy:g}Z"
    )


def cross(cx: float, cy: float, arm: float, width: float) -> str:
    """An X as one twelve-point subpath, not two crossing bars.

    Two bars would overlap at their centre, and an overlap is exactly what
    neither fill rule renders the way it looks: `evenodd` cancels it to a hole
    and `nonzero` needs both bars wound alike. One simple polygon has no
    overlap to resolve, so it draws the same under either rule.
    """
    h = width / 2
    plus = [
        (-h, -arm), (h, -arm), (h, -h), (arm, -h), (arm, h), (h, h),
        (h, arm), (-h, arm), (-h, h), (-arm, h), (-arm, -h), (-h, -h),
    ]
    k = math.sqrt(0.5)
    return polygon([(cx + (x - y) * k, cy + (x + y) * k) for x, y in plus])


def stroke(x1: float, y1: float, x2: float, y2: float, width: float) -> str:
    """A straight bar of `width` between two points, with flat ends.

    [`bar`] is the same shape with round caps and only ever vertical; this one
    runs at any angle, which is what a magnifier's handle and a slash need.
    """
    dx, dy = x2 - x1, y2 - y1
    length = math.hypot(dx, dy)
    nx, ny = -dy / length * width / 2, dx / length * width / 2
    return polygon(
        [(x1 + nx, y1 + ny), (x2 + nx, y2 + ny), (x2 - nx, y2 - ny), (x1 - nx, y1 - ny)]
    )


def annulus_sector(
    cx: float, cy: float, r_out: float, r_in: float, start: float, sweep: float
) -> str:
    """Part of a ring: `sweep` degrees of it, from `start`, drawn as one subpath.

    The spinner (design §12.2) is an arc, and an arc is the one shape a stroke
    would be the obvious way to draw and the one GPUI cannot render -- it keeps
    only the alpha channel, so an unfilled path with a stroke rasterises to
    nothing. Written as a filled area instead: out along the outer radius, in
    across the end, back along the inner radius.
    """
    def at(radius: float, degrees: float) -> tuple[float, float]:
        angle = math.radians(degrees)
        return cx + radius * math.cos(angle), cy - radius * math.sin(angle)

    large = 1 if abs(sweep) > 180 else 0
    # y points down, so a positive (counter-clockwise) sweep is sweep-flag 0.
    out_flag, in_flag = (0, 1) if sweep > 0 else (1, 0)
    ox, oy = at(r_out, start)
    oex, oey = at(r_out, start + sweep)
    iex, iey = at(r_in, start + sweep)
    ix, iy = at(r_in, start)
    return (
        f"M{ox:.3f} {oy:.3f}"
        f"A{r_out:g} {r_out:g} 0 {large} {out_flag} {oex:.3f} {oey:.3f}"
        f"L{iex:.3f} {iey:.3f}"
        f"A{r_in:g} {r_in:g} 0 {large} {in_flag} {ix:.3f} {iy:.3f}Z"
    )


def circle_top_meet(
    c1: tuple[float, float, float], c2: tuple[float, float, float]
) -> tuple[float, float]:
    """The higher of the two points where two overlapping circles meet."""
    (x1, y1, r1), (x2, y2, r2) = c1, c2
    d = math.hypot(x2 - x1, y2 - y1)
    if not abs(r1 - r2) < d < r1 + r2:
        raise SystemExit("the cloud's circles must overlap to share an outline")
    along = (d * d + r1 * r1 - r2 * r2) / (2 * d)
    half = math.sqrt(r1 * r1 - along * along)
    ux, uy = (x2 - x1) / d, (y2 - y1) / d
    bx, by = x1 + along * ux, y1 + along * uy
    return min(
        ((bx - uy * half, by + ux * half), (bx + uy * half, by - ux * half)),
        key=lambda p: p[1],
    )


def cloud(
    left: tuple[float, float, float],
    top: tuple[float, float, float],
    right: tuple[float, float, float],
    base: float,
) -> str:
    """Three bumps over a flat base, traced as **one** subpath.

    Not three overlapping discs and a rectangle: that is a union, and a union
    written as separate subpaths is drawn as its own cancellation under
    `evenodd`. Tracing the outline instead means the shape has no interior
    edges at all, which is what lets `cloud-off`'s slash cut a clean gap
    through it -- the slash is the only overlap in the file, and it is there on
    purpose.
    """
    def foot(circle: tuple[float, float, float], side: int) -> tuple[float, float]:
        cx, cy, r = circle
        dy = base - cy
        if abs(dy) >= r:
            raise SystemExit("a cloud bump must reach its base line")
        return cx + side * math.sqrt(r * r - dy * dy), base

    start = foot(left, -1)
    end = foot(right, 1)
    m1 = circle_top_meet(left, top)
    m2 = circle_top_meet(top, right)
    arcs = [(left[2], m1), (top[2], m2), (right[2], end)]
    # Left to right over the top: clockwise on a y-down screen, so sweep-flag 1.
    path = f"M{start[0]:.3f} {start[1]:.3f}"
    for r, (x, y) in arcs:
        path += f"A{r:g} {r:g} 0 0 1 {x:.3f} {y:.3f}"
    return path + "Z"


# The magnifier of `search` with an X in its lens (design §12.4). `nonzero`,
# because the handle overlaps the lens: under `evenodd` that overlap would be
# subtracted and the handle would meet the lens across a notch.
SEARCH_X = (
    disc(6.7, 6.7, 4.9)
    + hole(6.7, 6.7, 3.5)
    + stroke(9.4, 9.4, 14.3, 14.3, 1.7)
    + cross(6.7, 6.7, 1.85, 1.25)
)

# A cloud with a slash through it (design §12.4). `evenodd`, and the one file
# that uses the rule for what it does rather than in spite of it: the slash
# overlaps the cloud, so the rule turns it into a gap across the silhouette,
# and the two ends that reach past the cloud stay filled.
CLOUD_OFF = cloud((5.0, 8.4, 2.9), (8.4, 7.0, 3.6), (11.6, 8.8, 2.5), 11.2) + stroke(
    2.9, 2.9, 13.1, 13.1, 1.6
)

# The spinner (design §12.2): three quarters of a ring whose inner radius is
# 0.8 of its outer, rotated by an animation rather than by a second file.
LOADER_ARC = annulus_sector(8, 8, 7, 5.6, 90, 270)

# The sound-settings mixer the redesigned player bar names `sliders-horizontal`
# (design: `Board - Player States`, Output cluster). Three rails with a knob on
# each, at the design's staggered positions.
#
# Each rail is drawn as **two** bars, one either side of its knob, and never as
# one bar running underneath it. A bar through a disc is an overlap, and an
# overlap between subpaths is what `evenodd` cancels into a hole -- the trap
# `cross` and `cloud` above are both written to avoid. Breaking the rail leaves
# the file with no overlapping subpaths at all, so it draws the same under
# either fill rule.
SLIDERS_HORIZONTAL = "".join(
    hbar(1.6, knob - 2.3, cy, 1.4)
    + hbar(knob + 2.3, 14.4, cy, 1.4)
    + disc(knob, cy, 1.8)
    for cy, knob in ((3.3, 9.6), (8.0, 5.6), (12.7, 10.4))
)

# Icons with no sprite/gravity-ui source: hand-authored to match the gravity-ui
# style (16x16 viewBox, one filled path, solid fill -- GPUI needs a filled alpha
# mask, not a stroked outline). stem -> (view_box, path `d`) and optionally a
# fill rule, which is `evenodd` unless the glyph says otherwise.
INLINE_ICONS = {
    "globe": (
        "0 0 16 16",
        "M1.5 8a6.5 6.5 0 0 1 13 0a6.5 6.5 0 0 1-13 0Z"
        "m1 0a5.5 5.5 0 0 1 11 0a5.5 5.5 0 0 1-11 0Z"
        "M2.7 7.6h10.6v.8H2.7Z"
        "M8 2.8a2.3 5.2 0 0 1 0 10.4a2.3 5.2 0 0 1 0-10.4Z"
        "m0 .4a1.9 4.8 0 0 1 0 9.6a1.9 4.8 0 0 1 0-9.6Z",
    ),
    "sun-moon": ("0 0 16 16", SUN_MOON),
    "log-out": (
        "0 0 16 16",
        "M9 2H2V14H9V12.4H3.6V3.6H9Z"
        "M4 7.4H9.5V5.7L13.7 8L9.5 10.3V8.6H4Z",
    ),
    "audio-lines": ("0 0 16 16", AUDIO_LINES),
    "audio-waveform": ("0 0 16 16", AUDIO_WAVEFORM),
    # `home_m` in the sprite is a music note and `artist_xxs` is a microphone,
    # so neither reads as the glyph the design names. Both are drawn here.
    "house": (
        "0 0 16 16",
        "M8 1.4L15.2 8H13.3V14.6H9.7V10.1H6.3V14.6H2.7V8H0.8Z",
    ),
    "user": ("0 0 16 16", USER),
    "search-x": ("0 0 16 16", SEARCH_X, "nonzero"),
    "cloud-off": ("0 0 16 16", CLOUD_OFF),
    "loader-arc": ("0 0 16 16", LOADER_ARC),
    "sliders-horizontal": ("0 0 16 16", SLIDERS_HORIZONTAL),
    # The sprite has `arrowLeft`, `arrowRight` and `arrowDown`, and no up. A
    # stem with a chevron head, in the weight of `arrow-left`.
    "arrow-up": (
        "0 0 16 16",
        "M8 1.6L13.6 7.2L12.5 8.3L8.8 4.6V14.4H7.2V4.6L3.5 8.3L2.4 7.2Z",
        "nonzero",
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


def outer_contour(body: str) -> str:
    """`body` with its path's first subpath kept and every later one dropped.

    A gravity-ui outline glyph is a single `<path>` carrying two subpaths under
    `fill-rule="evenodd"`: the outer silhouette, and the inner hole that turns
    it from a solid shape into an outline. Dropping the second fills the shape
    in, and because the first is copied out byte for byte the filled glyph's
    edge lands exactly on the outlined glyph's outer edge -- which is the whole
    point, since anything else would make a toggle between the two states jump.

    The subpath split is a scan for the moveto commands, `M` and `m`, which are
    the only two letters in a `d` string that can begin a subpath. Both the
    count and the presence of the path data are asserted rather than assumed: a
    future icon update that reshapes the glyph should stop the script here
    rather than quietly emit half a heart.
    """
    data = re.search(r'\bd="([^"]+)"', body)
    if data is None:
        raise SystemExit("the glyph to fill has no path data")

    subpaths = re.findall(r"[Mm][^Mm]*", data.group(1))
    if len(subpaths) != 2:
        raise SystemExit(
            "expected a silhouette and one hole, found %d subpaths" % len(subpaths)
        )

    return body[: data.start(1)] + subpaths[0] + body[data.end(1) :]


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
        if name in GRAVITY_FILLED:
            write(GRAVITY_FILLED[name], view_box, outer_contour(body))


def from_inline() -> None:
    for stem, entry in INLINE_ICONS.items():
        view_box, d = entry[0], entry[1]
        rule = entry[2] if len(entry) > 2 else "evenodd"
        body = (
            '<path fill="currentColor" fill-rule="%s" d="%s" clip-rule="%s"/>'
            % (rule, d, rule)
        )
        write(stem, view_box, body)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    from_sprite()
    from_gravity()
    from_inline()
