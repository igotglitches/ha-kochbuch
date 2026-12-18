"""Generate the corner images and app icons for the curvature-continuous corners.

Corner curve: curvature along the arc follows sin(pi*u)^2, so it starts at zero with zero
slope (G3) and grows slowly into the apex; there is no visible start of the radius.
Each corner is an image of its own, positioned with CSS `mask`, which all browsers know.
The corner reaches 1.25 x the nominal radius along each edge.

Text buttons are pills (clipped with `clip-path`, not `mask`): each end is one half turn whose curvature rises the same way from
zero and then stays constant, so the end is round but has no visible start either.

Run: .venv/Scripts/python scripts/squircle.py  -> prints the CSS variables, redraws icon/logo.
"""

import math
import urllib.parse
from pathlib import Path

EXTENT = 1.25  # edge length of a corner, relative to the nominal radius (--r in app.css)
ICON_RADIUS = 0.225  # nominal radius of the icon tile, relative to its width


def curve(n: int = 64) -> list[tuple[float, float]]:
    """Top-right corner in a unit square, from (0,0) on the top edge to (1,1) on the right edge."""
    f = [math.sin(math.pi * (i + 0.5) / n) ** 2 for i in range(n)]
    total, angle, x, y, pts = sum(f), 0.0, 0.0, 0.0, [(0.0, 0.0)]
    for v in f:
        turn = math.pi / 2 * v / total
        x += math.cos(angle + turn / 2) / n
        y += math.sin(angle + turn / 2) / n
        angle += turn
        pts.append((x, y))
    end = pts[-1][0]
    return [(px / end, py / end) for px, py in pts]


END_RAMP = 0.35  # share of the half turn over which the curvature rises


def pill_end(n: int = 128) -> list[tuple[float, float]]:
    """Right end of a button of height 1, from (0,0) on the top edge to (0,1) on the bottom edge."""
    k = [math.sin(math.pi / 2 * min(1, min(s, 1 - s) / END_RAMP)) ** 2 for s in ((i + 0.5) / n for i in range(n))]
    total, angle, x, y, pts = sum(k), 0.0, 0.0, 0.0, [(0.0, 0.0)]
    for v in k:
        turn = math.pi * v / total
        x += math.cos(angle + turn / 2)
        y += math.sin(angle + turn / 2)
        angle += turn
        pts.append((x, y))
    height = pts[-1][1]
    assert abs(pts[-1][0]) < 1e-9 * height, "a half turn must end below its start"
    return [(px / height, py / height) for px, py in pts]


def pill_polygon(step: int = 2) -> str:
    """CSS polygon() of a pill: both ends from pill_end(), x relative to --c (the end width).
    A polygon clip instead of mask layers: iOS left out parts of the layered mask (#25)."""
    pts = pill_end()
    width = max(x for x, _ in pts)
    pts = pts[::step] + ([pts[-1]] if (len(pts) - 1) % step else [])
    left = [f"calc(var(--c) * {round(1 - x / width, 4):g}) {round(100 * y, 2):g}%" for x, y in pts]
    right = [f"calc(100% - var(--c) * {round(1 - x / width, 4):g}) {round(100 * y, 2):g}%" for x, y in reversed(pts)]
    return "polygon(" + ", ".join(left + right) + ")"


def svg_url(view_box: str, d: str) -> str:
    _, _, w, h = view_box.split()
    svg = (f"<svg xmlns='http://www.w3.org/2000/svg' width='{w}' height='{h}' viewBox='{view_box}' "
           f"preserveAspectRatio='none'><path d='{d}'/></svg>")
    return f'url("data:image/svg+xml,{urllib.parse.quote(svg, safe="/:=' ,.")}")'


def corner_url(flip_x: bool, flip_y: bool) -> str:
    def at(x, y):
        return f"{round(100 * (1 - x if flip_x else x), 2):g} {round(100 * (1 - y if flip_y else y), 2):g}"

    d = "M" + " L".join(at(x, y) for x, y in [*curve(), (0, 1)]) + " Z"
    return svg_url("0 0 100 100", d)


def redraw_icon(path: Path):
    """Put the same corners on the app icon; safe to run again."""
    from PIL import Image, ImageDraw

    old = Image.open(path).convert("RGBA")
    size = old.width
    background = old.getpixel((size // 2, 2))
    flat = Image.alpha_composite(Image.new("RGBA", old.size, background), old)
    e, big = EXTENT * ICON_RADIUS * size * 4, size * 4  # 4x supersampled
    tr = [(big - e + e * x, e * y) for x, y in curve()]
    br = [(x, big - y) for x, y in reversed(tr)]
    bl = [(big - x, big - y) for x, y in tr]
    tl = [(big - x, y) for x, y in reversed(tr)]
    mask = Image.new("L", (big, big))
    ImageDraw.Draw(mask).polygon(tr + br + bl + tl, fill=255)
    flat.putalpha(mask.resize(old.size, Image.LANCZOS))
    flat.save(path)


if __name__ == "__main__":
    for name, flips in {"tl": (True, False), "tr": (False, False), "br": (False, True), "bl": (True, True)}.items():
        print(f"  --sq-{name}: {corner_url(*flips)};")
    print(f"  clip-path: {pill_polygon()};")
    print(f"  end width / height: {max(x for x, _ in pill_end()):.3f}")
    root = Path(__file__).resolve().parents[1] / "kochbuch"
    for file in ("icon.png", "logo.png"):
        redraw_icon(root / file)
