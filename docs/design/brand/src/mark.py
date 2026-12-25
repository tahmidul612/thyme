"""The Thyme mark ("Day leaf").

A day half and a leaf half, separated by a straight gap: the gap is *now*.

* The day half is a segment of a circle cut by the gap line: round, blunt, sun-like.
* The leaf half sits on the other side of the gap. Its inner edge runs along the gap;
  its outer edge bulges out and ends in a sharp tip that overshoots the day circle.
* The gap line sits off the circle's centre, angled at 45 degrees, so the whole
  silhouette is a disc with a blade, never a lens or an ellipse.

Everything is built on a 1024 canvas. `params(small=True)` returns the small-size cut
(wider gap, longer overshoot, fuller leaf) used for 16-32 px.
"""
import math
from geo import P, add, f

U = (math.cos(math.radians(-45)), math.sin(math.radians(-45)))  # along the gap, to the upper right
N = (math.cos(math.radians(45)), math.sin(math.radians(45)))    # across the gap, to the lower right


def params(small=False):
    if small:
        return dict(c=(470, 470), r=300, d=92, gap=104, base=0.86, over=300, belly=0.40, width=262, tipcurl=40)
    return dict(c=(470, 470), r=300, d=78, gap=54, base=0.90, over=250, belly=0.40, width=236, tipcurl=36)


def parts(small=False):
    """Return {'day': d, 'leaf': d} path data on the 1024 canvas (not yet centred)."""
    p = params(small)
    c, r, d, g = p["c"], p["r"], p["d"], p["gap"]
    h = math.sqrt(r * r - d * d)
    mid = add(c, N, d)
    e1, e2 = add(mid, U, -h), add(mid, U, h)
    # Day: the large side of the circle, from the lower-left chord end round to the upper-right one.
    day = f"M{P(e1)}A{f(r)} {f(r)} 0 1 1 {P(e2)}Z"
    # Leaf: inner edge along the gap, outer edge a cubic that swells and comes to a point.
    lmid = add(c, N, d + g)
    base = add(lmid, U, -h * p["base"])
    tip = add(add(lmid, U, h + p["over"]), N, -p["tipcurl"])
    L = math.dist(base, tip)
    c1 = add(add(base, U, L * 0.20), N, p["width"] * 0.80)
    c2 = add(add(base, U, L * (p["belly"] + 0.34)), N, p["width"] * 1.02)
    leaf = f"M{P(base)}C{P(c1, c2, tip)}L{P(base)}Z"
    return {"day": day, "leaf": leaf}


def outline_points(small=False):
    """Both outlines as sampled points, for the bounding box and the enclosing circle."""
    p = params(small)
    c, r, d, g = p["c"], p["r"], p["d"], p["gap"]
    pts = []
    h = math.sqrt(r * r - d * d)
    # Sample the full circle and keep the day side of the gap.
    for i in range(720):
        a = 2 * math.pi * i / 720
        q = (c[0] + r * math.cos(a), c[1] + r * math.sin(a))
        if (q[0] - c[0]) * N[0] + (q[1] - c[1]) * N[1] <= d:
            pts.append(q)
    lmid = add(c, N, d + g)
    base = add(lmid, U, -h * p["base"])
    tip = add(add(lmid, U, h + p["over"]), N, -p["tipcurl"])
    L = math.dist(base, tip)
    c1 = add(add(base, U, L * 0.20), N, p["width"] * 0.80)
    c2 = add(add(base, U, L * (p["belly"] + 0.34)), N, p["width"] * 1.02)
    for i in range(101):
        t = i / 100
        q = tuple((1 - t) ** 3 * base[k] + 3 * (1 - t) ** 2 * t * c1[k] + 3 * (1 - t) * t * t * c2[k] + t ** 3 * tip[k] for k in (0, 1))
        pts.append(q)
    return pts + [base, tip]


def bbox_points(small=False):
    """Tight bounding box of the mark (for centring)."""
    pts = outline_points(small)
    xs, ys = [q[0] for q in pts], [q[1] for q in pts]
    return min(xs), min(ys), max(xs), max(ys)


def centred(small=False, box=1024, fill=0.86, nudge_y=-8):
    """Group transform that centres the mark optically in a box of `box` units."""
    x0, y0, x1, y1 = bbox_points(small)
    s = box * fill / max(x1 - x0, y1 - y0)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    return f"translate({f(box / 2)} {f(box / 2 + nudge_y * box / 1024)}) scale({s:.5f}) translate({f(-cx)} {f(-cy)})"
