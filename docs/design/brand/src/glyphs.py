"""Thyme UI glyphs: Breeze-style symbolic icons at 16 and 22 px.

Grammar:
* one 1 px line, drawn with round caps and joins, then converted to filled outlines (Breeze icons are fills);
* 16 px: content in 2..14 (1 px margin plus 1 px breathing room); 22 px: content in 3..19, the 16 px drawing
  scaled by 4/3 and snapped to the half-pixel grid, still with a 1 px line;
* motifs borrowed from the mark: the day half (morning), the leaf blade (someday) and the 45-degree gap (missed);
* every file carries the Breeze `ColorScheme-Text` stylesheet so Plasma recolours it.

Each glyph is written once in 16 px coordinates.
"""
import math

from qtpath import QPainterPath, QPointF, QRectF, path_to_d, stroke

NAMES = ["task", "done", "routine", "event", "busy", "overdue", "next", "snooze", "join", "catch-up",
         "weekly-review", "someday", "bin-day", "sync", "offline", "secrets-locked", "sign-in", "settings",
         "night", "morning"]

LABELS = {"task": "Task", "done": "Done", "routine": "Routine", "event": "Event", "busy": "Busy (work)",
          "overdue": "Overdue or missed", "next": "Next", "snooze": "Snooze", "join": "Join (video)",
          "catch-up": "Catch up", "weekly-review": "Weekly review", "someday": "Someday", "bin-day": "Bin day",
          "sync": "Sync", "offline": "Offline", "secrets-locked": "Secrets locked", "sign-in": "Sign-in needed",
          "settings": "Settings", "night": "Night", "morning": "Morning"}


class Pen:
    """Draws in 16 px design coordinates and maps them onto the target grid."""

    def __init__(self, size):
        self.size = size
        self.k = 1.0 if size == 16 else 4 / 3
        self.o = 0.0 if size == 16 else 3 - 2 * 4 / 3
        self.lines = QPainterPath()   # stroked with the 1 px line
        self.fills = QPainterPath()   # filled as is
        self.cuts = QPainterPath()    # knocked out of everything drawn before `late`
        self.late = QPainterPath()    # lines drawn on top, after the cuts

    def m(self, v):
        if self.size == 16:
            return v
        return round((self.o + v * self.k) * 2) / 2

    def r(self, v):
        return v if self.size == 16 else round(v * self.k * 2) / 2

    def pt(self, x, y):
        return QPointF(self.m(x), self.m(y))

    def poly(self, *pts, closed=False):
        p = QPainterPath(self.pt(*pts[0]))
        for q in pts[1:]:
            p.lineTo(self.pt(*q))
        if closed:
            p.closeSubpath()
        self.lines.addPath(p)

    def curve(self, a, c1, c2, b):
        p = QPainterPath(self.pt(*a))
        p.cubicTo(self.pt(*c1), self.pt(*c2), self.pt(*b))
        self.lines.addPath(p)

    def circle(self, cx, cy, r, fill=False):
        p = QPainterPath()
        p.addEllipse(QPointF(self.m(cx), self.m(cy)), self.r(r), self.r(r))
        (self.fills if fill else self.lines).addPath(p)

    def arc(self, cx, cy, r, start, sweep):
        """Arc in degrees, 0 = 3 o'clock, positive = clockwise on screen."""
        cx, cy, r = self.m(cx), self.m(cy), self.r(r)
        rect = QRectF(cx - r, cy - r, 2 * r, 2 * r)
        p = QPainterPath()
        p.arcMoveTo(rect, -start)
        p.arcTo(rect, -start, -sweep)
        self.lines.addPath(p)
        end = math.radians(start + sweep)
        return (cx + r * math.cos(end), cy + r * math.sin(end)), end

    def rrect(self, x0, y0, x1, y1, rad=1.5):
        p = QPainterPath()
        p.addRoundedRect(QRectF(self.m(x0), self.m(y0), self.m(x1) - self.m(x0), self.m(y1) - self.m(y0)), rad, rad)
        self.lines.addPath(p)

    def head(self, tip, angle, length=2.6):
        """Arrowhead at a mapped tip point, pointing along `angle` (radians, screen coordinates)."""
        L = length * (1 if self.size == 16 else 1.2)
        p = QPainterPath()
        for side in (-1, 1):
            a = angle + math.pi + side * math.radians(42)
            p.moveTo(QPointF(tip[0] + L * math.cos(a), tip[1] + L * math.sin(a)))
            p.lineTo(QPointF(*tip))
        self.lines.addPath(p)

    def cut_line(self, a, b, width=2.2):
        p = QPainterPath(self.pt(*a))
        p.lineTo(self.pt(*b))
        self.cuts.addPath(stroke(p, width * (1 if self.size == 16 else 1.15), cap="flat"))

    def result(self):
        shape = stroke(self.lines, 1.0).united(self.fills)
        if not self.cuts.isEmpty():
            shape = shape.subtracted(self.cuts)
        if not self.late.isEmpty():
            shape = shape.united(stroke(self.late, 1.0))
        return shape.simplified()

    def late_line(self, a, b):
        p = QPainterPath(self.pt(*a))
        p.lineTo(self.pt(*b))
        self.late.addPath(p)


def draw(name, P):
    if name == "task":
        P.circle(8, 8, 5.5)
    elif name == "done":
        P.circle(8, 8, 5.5)
        P.poly((5.4, 8.3), (7.2, 10.1), (10.7, 6.2))
    elif name == "routine":
        tip, end = P.arc(8, 8, 5.5, -60, 290)
        P.head(tip, end + math.pi / 2)
        P.circle(8, 8, 1.2, fill=True)
    elif name == "event":
        P.rrect(2.5, 3.5, 13.5, 13.5)
        P.poly((2.5, 6.5), (13.5, 6.5))
        P.poly((5.5, 2), (5.5, 4.5))
        P.poly((10.5, 2), (10.5, 4.5))
    elif name == "busy":
        P.rrect(2.5, 5.5, 13.5, 13.5)
        P.poly((6, 5.5), (6, 3.5), (10, 3.5), (10, 5.5))
        P.poly((2.5, 9), (13.5, 9))
    elif name == "overdue":
        P.circle(8, 8, 5.5)
        P.poly((8, 4.8), (8, 8.6))
        P.circle(8, 11, 0.85, fill=True)
    elif name == "next":
        P.poly((4.5, 3.5), (9, 8), (4.5, 12.5))
        P.poly((11.5, 3.5), (11.5, 12.5))
    elif name == "snooze":
        P.poly((3, 7.5), (8, 7.5), (3, 13.5), (8, 13.5))
        P.poly((9.5, 2.5), (13, 2.5), (9.5, 6.5), (13, 6.5))
    elif name == "join":
        P.rrect(2.5, 4.5, 10.5, 11.5)
        P.poly((10.5, 7), (13.5, 5), (13.5, 11), (10.5, 9), closed=True)
    elif name == "catch-up":
        P.curve((2.5, 12.5), (2.5, 6), (7.5, 4), (12.5, 6.5))
        P.head((P.m(12.5), P.m(6.5)), math.atan2(2.5, 5))
        P.circle(3.5, 4, 1.0, fill=True)
    elif name == "weekly-review":
        P.rrect(2.5, 3.5, 13.5, 13.5)
        P.poly((2.5, 6.5), (13.5, 6.5))
        P.poly((5.6, 10), (7.3, 11.6), (10.6, 8.4))
    elif name == "someday":
        P.curve((3, 13), (3, 8), (7, 3.5), (13, 3))
        P.curve((13, 3), (13, 9), (8, 13), (3, 13))
        P.poly((5.5, 10.5), (10, 6))
    elif name == "bin-day":
        P.poly((2.5, 4.5), (13.5, 4.5))
        P.poly((6, 4.5), (6, 2.5), (10, 2.5), (10, 4.5))
        P.poly((4, 4.5), (5, 13.5), (11, 13.5), (12, 4.5))
        P.poly((8, 7), (8, 11))
    elif name == "sync":
        tip, end = P.arc(8, 8, 5.5, 200, 140)
        P.head(tip, end + math.pi / 2)
        tip, end = P.arc(8, 8, 5.5, 20, 140)
        P.head(tip, end + math.pi / 2)
    elif name == "offline":
        cloud = QPainterPath()
        for (cx, cy, r) in ((5.2, 10.2, 2.6), (8.6, 8.2, 3.6), (11.4, 10.6, 2.2)):
            e = QPainterPath()
            e.addEllipse(QPointF(P.m(cx), P.m(cy)), P.r(r), P.r(r))
            cloud = cloud.united(e)
        base = QPainterPath()
        base.addRect(QRectF(P.m(5.2), P.m(10), P.m(11.4) - P.m(5.2), P.m(12.8) - P.m(10)))
        cloud = cloud.united(base).simplified()
        P.lines.addPath(cloud)
        P.cut_line((2, 2), (14, 14), 3.0)
        P.late_line((2.5, 2.5), (13.5, 13.5))
    elif name == "secrets-locked":
        P.rrect(3.5, 7.5, 12.5, 13.5, 1)
        P.poly((5.5, 7.5), (5.5, 5.5))
        P.poly((10.5, 7.5), (10.5, 5.5))
        P.arc(8, 5.5, 2.5, 180, 180)
        P.circle(8, 10.5, 1.0, fill=True)
    elif name == "sign-in":
        P.poly((9.5, 2.5), (13.5, 2.5), (13.5, 13.5), (9.5, 13.5))
        P.poly((2.5, 8), (10, 8))
        P.poly((7, 5), (10, 8), (7, 11))
    elif name == "settings":
        for y, x in ((4, 10.5), (8, 5.5), (12, 9)):
            P.poly((2.5, y), (x - 1.8, y))
            P.poly((x + 1.8, y), (13.5, y))
            P.circle(x, y, 1.5)
    elif name == "night":
        moon = QPainterPath()
        moon.addEllipse(QPointF(P.m(8), P.m(8)), P.r(5.5), P.r(5.5))
        bite = QPainterPath()
        bite.addEllipse(QPointF(P.m(11), P.m(5.2)), P.r(4.6), P.r(4.6))
        P.lines.addPath(moon.subtracted(bite).simplified())
    elif name == "morning":
        P.poly((2, 12.5), (14, 12.5))
        P.arc(8, 12.5, 4, 180, 180)
        P.poly((8, 3), (8, 5))
        P.poly((3.2, 6.2), (4.6, 7.6))
        P.poly((12.8, 6.2), (11.4, 7.6))
    else:
        raise KeyError(name)


STYLE = ('<defs id="defs3051"><style type="text/css" id="current-color-scheme">'
         '.ColorScheme-Text { color:#232629; }</style></defs>')


def glyph_svg(name, size):
    P = Pen(size)
    draw(name, P)
    d = path_to_d(P.result())
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">'
            f'<title>{LABELS[name]}</title>{STYLE}'
            f'<path style="fill:currentColor;fill-opacity:1;stroke:none" class="ColorScheme-Text" d="{d}"/></svg>\n')


def build(out):
    for size in (16, 22):
        for n in NAMES:
            out(f"glyphs/{size}/thyme-{n}-symbolic.svg", glyph_svg(n, size))
