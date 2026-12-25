"""The Thyme mark ("Turning leaves").

Thyme grows its leaves in opposite pairs, each pair turned a quarter from the last. Seen from
above, two pairs turn around the stem the way the hours turn around a day.

* One leaf, drawn once and turned four times, so all four are identical.
* The whole figure leans 7 degrees, which makes it turn instead of sit.
* The stem is not drawn: the clear space in the middle is where it would be.

Everything is built on a 1024 canvas around its centre. `small=True` returns the small-size cut
(shorter, plumper leaves with more air between them) used for 16-32 px.
"""
import math
from geo import P, f

C = 512
LEAN = -7


def params(small=False):
    """length and belly of a leaf, its distance from the centre, and `gap`, the space across the stem."""
    q = dict(length=452, belly=214, off=44) if small else dict(length=452, belly=206, off=34)
    return dict(q, gap=2 * q["off"])


def _curve(i, small):
    """Leaf i as (base, c1, c2, tip, c3, c4). Order: upper right, lower right, lower left, upper left."""
    p = params(small)
    a = math.radians(-45 + LEAN + 90 * i)
    u, v = (math.cos(a), math.sin(a)), (-math.sin(a), math.cos(a))
    L, b, o = p["length"], p["belly"], p["off"]
    at = lambda x, y: (C + u[0] * x + v[0] * y, C + u[1] * x + v[1] * y)  # noqa: E731
    return (at(o, 0), at(o + L * .34, -b), at(o + L * .68, -b), at(o + L, 0), at(o + L * .68, b), at(o + L * .34, b))


def parts(small=False):
    """Path data for the four leaves on the 1024 canvas."""
    out = []
    for i in range(4):
        base, c1, c2, tip, c3, c4 = _curve(i, small)
        out.append(f"M{P(base)}C{P(c1, c2, tip)}C{P(c3, c4, base)}Z")
    return out


def axes(small=False):
    """(base, tip) of each leaf, for gradients that run along it."""
    return [(k[0], k[3]) for k in (_curve(i, small) for i in range(4))]


def outline_points(small=False):
    """The outlines as sampled points, for the bounding box and the enclosing circle."""
    pts = []
    for i in range(4):
        base, c1, c2, tip, c3, c4 = _curve(i, small)
        for a, b, c, d in ((base, c1, c2, tip), (tip, c3, c4, base)):
            for n in range(101):
                t = n / 100
                pts.append(tuple((1 - t) ** 3 * a[k] + 3 * (1 - t) ** 2 * t * b[k] + 3 * (1 - t) * t * t * c[k] + t ** 3 * d[k]
                                 for k in (0, 1)))
    return pts


def bbox_points(small=False):
    """Tight bounding box of the mark (for centring)."""
    pts = outline_points(small)
    xs, ys = [q[0] for q in pts], [q[1] for q in pts]
    return min(xs), min(ys), max(xs), max(ys)


def centred(small=False, box=1024, fill=0.86):
    """Group transform that centres the mark in a box of `box` units."""
    x0, y0, x1, y1 = bbox_points(small)
    s = box * fill / max(x1 - x0, y1 - y0)
    return f"translate({f(box / 2)} {f(box / 2)}) scale({s:.5f}) translate({f(-(x0 + x1) / 2)} {f(-(y0 + y1) / 2)})"
