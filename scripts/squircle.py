"""Generate the 9-slice SVG mask used for curvature-continuous (G2) corners in WebKit.

Corner curve: superellipse |x|^n + |y|^n = 1 with n = 4 (CSS `corner-shape: squircle`,
i.e. superellipse(2)). Its curvature is 0 where it meets the straight edge, so the
transition is curvature-continuous, unlike a circular border-radius (G1 only).

The image is (2R+1) x (2R+1) units; CSS slices R units off each side, so the corners
keep their shape at any element size (-webkit-mask-box-image ... R fill / <radius>).
Run: python scripts/squircle.py  -> prints the CSS url(...) value.
"""

import math
import urllib.parse

R = 100      # corner size in SVG units (= slice value in CSS)
N = 4        # superellipse exponent
STEPS = 24   # points per corner


def sgnpow(v: float, e: float) -> float:
    return math.copysign(abs(v) ** e, v)


W = 2 * R + 1
# corner centres, walked clockwise in screen coordinates (y points down),
# each corner spans 90 degrees starting at the given angle
CORNERS = [((W - R, R), -90), ((W - R, W - R), 0), ((R, W - R), 90), ((R, R), 180)]
pts = []
for (cx, cy), start in CORNERS:
    for i in range(STEPS + 1):
        t = math.radians(start + 90 * i / STEPS)
        pts.append((cx + R * sgnpow(math.cos(t), 2 / N), cy + R * sgnpow(math.sin(t), 2 / N)))

d = "M" + " L".join(f"{round(x, 2):g} {round(y, 2):g}" for x, y in pts) + " Z"
svg = f"<svg xmlns='http://www.w3.org/2000/svg' width='{W}' height='{W}' viewBox='0 0 {W} {W}'><path d='{d}'/></svg>"
uri = "data:image/svg+xml," + urllib.parse.quote(svg, safe="/:=' ,.")
if __name__ == "__main__":
    print(f'url("{uri}")')
