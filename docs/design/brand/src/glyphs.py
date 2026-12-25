"""Thyme UI glyphs: Breeze-style symbolic icons at 16 and 22 px.

Grammar:
* one 1 px line, drawn with round caps and joins, then converted to filled outlines (Breeze icons are fills);
* 16 px: content in 2..14 (1 px margin plus 1 px breathing room); 22 px: content in 3..19, the 16 px drawing
  scaled by 4/3, still with a 1 px line;
* straight lines sit on pixel centres (x.5) at both sizes, so they render as one crisp pixel;
* three motifs recur: a half day (morning), the mark's leaf (someday) and a 45-degree gap (missed);
* every file carries the Breeze `ColorScheme-Text` stylesheet so Plasma recolours it.

Each glyph is written once in 16 px coordinates.
"""
import math

from qtpath import QPainterPath, QPointF, QRectF, QTransform, path_to_d, stroke

UP = 12  # keeps the flattening error of a boolean operation below 1/40 px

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
        self.lines = []               # paths stroked with the 1 px line
        self.fills = []               # paths filled as is
        self.cuts = QPainterPath()    # knocked out of every line drawn before `late`
        self.late = []                # lines drawn on top, after the cuts

    def m(self, v):
        if self.size == 16:
            return v
        x = self.o + v * self.k
        if v % 1 == 0.5:  # a line centre: stay on a pixel centre, ties going away from the middle
            c = self.size / 2
            off = abs(x - c)
            return c + math.copysign(math.floor(off + 1e-6) + 0.5, x - c)
        return round(x * 2) / 2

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
        self.lines.append(p)

    def curve(self, a, c1, c2, b):
        p = QPainterPath(self.pt(*a))
        p.cubicTo(self.pt(*c1), self.pt(*c2), self.pt(*b))
        self.lines.append(p)

    def circle(self, cx, cy, r, fill=False):
        p = QPainterPath()
        p.addEllipse(QPointF(self.m(cx), self.m(cy)), self.r(r), self.r(r))
        (self.fills if fill else self.lines).append(p)

    def arc(self, cx, cy, r, start, sweep):
        """Arc in degrees, 0 = 3 o'clock, positive = clockwise on screen."""
        cx, cy, r = self.m(cx), self.m(cy), self.r(r)
        rect = QRectF(cx - r, cy - r, 2 * r, 2 * r)
        p = QPainterPath()
        p.arcMoveTo(rect, -start)
        p.arcTo(rect, -start, -sweep)
        self.lines.append(p)
        end = math.radians(start + sweep)
        return (cx + r * math.cos(end), cy + r * math.sin(end)), end

    def rrect(self, x0, y0, x1, y1, rad=1.5):
        p = QPainterPath()
        p.addRoundedRect(QRectF(self.m(x0), self.m(y0), self.m(x1) - self.m(x0), self.m(y1) - self.m(y0)), rad, rad)
        self.lines.append(p)

    def head(self, tip, angle, length=2.6):
        """Arrowhead at a mapped tip point, pointing along `angle` (radians, screen coordinates)."""
        L = length * (1 if self.size == 16 else 1.2)
        a, b = (angle + math.pi + side * math.radians(42) for side in (-1, 1))
        p = QPainterPath(QPointF(tip[0] + L * math.cos(a), tip[1] + L * math.sin(a)))
        p.lineTo(QPointF(*tip))
        p.lineTo(QPointF(tip[0] + L * math.cos(b), tip[1] + L * math.sin(b)))
        self.lines.append(p)

    def cut_line(self, a, b, width=2.2):
        p = QPainterPath(self.pt(*a))
        p.lineTo(self.pt(*b))
        self.cuts.addPath(p)
        self.cut_w = width * (1 if self.size == 16 else 1.15)

    def bar(self, y0, y1):
        """Filled bar, for marks centred on a pixel edge where a 1 px line would blur."""
        p = QPainterPath()
        a, b = self.pt(8, y0), self.pt(8, y1)
        p.addRoundedRect(QRectF(self.size / 2 - 1, a.y(), 2, b.y() - a.y()), 0.5, 0.5)
        self.fills.append(p)

    def result(self):
        """Path data for each stroke and fill. They overlap instead of being united: Qt flattens
        curves in boolean operations, so only a glyph with a cut goes through one, at UP times the size."""
        shapes = [stroke(p, 1.0) for p in self.lines]
        if not self.cuts.isEmpty():
            up, down = QTransform.fromScale(UP, UP), QTransform.fromScale(1 / UP, 1 / UP)
            cut = stroke(up.map(self.cuts), self.cut_w * UP, cap="flat")
            shapes = [down.map(stroke(up.map(p), UP).subtracted(cut)) for p in self.lines]
        shapes += self.fills + [stroke(p, 1.0) for p in self.late]
        return [path_to_d(p) for p in shapes]

    def late_line(self, a, b):
        p = QPainterPath(self.pt(*a))
        p.lineTo(self.pt(*b))
        self.late.append(p)


def circle_arc(path, c, r, a0, a1):
    """Append the arc of a circle from angle a0 to a1 (degrees, clockwise on screen when a1 > a0)."""
    path.arcTo(QRectF(c[0] - r, c[1] - r, 2 * r, 2 * r), -a0, a0 - a1)


def crossing(c0, r0, c1, r1, side):
    """One of the two points where two circles meet (side = 1 or -1)."""
    d = math.dist(c0, c1)
    a = (d * d + r0 * r0 - r1 * r1) / (2 * d)
    h = math.sqrt(r0 * r0 - a * a)
    ux, uy = (c1[0] - c0[0]) / d, (c1[1] - c0[1]) / d
    return (c0[0] + a * ux - side * h * uy, c0[1] + a * uy + side * h * ux)


def angle(c, p):
    return math.degrees(math.atan2(p[1] - c[1], p[0] - c[0]))


def moon(P):
    """The day disc with a smaller disc bitten out of its upper right."""
    c, r = (P.m(8), P.m(8)), P.r(5.5)
    b, q = (P.m(11), P.m(5.2)), P.r(4.6)
    p0, p1 = crossing(c, r, b, q, 1), crossing(c, r, b, q, -1)
    path = QPainterPath(QPointF(*p0))
    circle_arc(path, c, r, angle(c, p0), angle(c, p1) + 360)
    a0, a1 = angle(b, p1), angle(b, p0)
    circle_arc(path, b, q, a0 % 360, a1 % 360)
    path.closeSubpath()
    return path


def cloud(P):
    """Two puffs on a flat base."""
    base = P.m(12.5)
    r0, r1, r2 = P.r(2.5), P.r(3.5), P.r(2)
    c0 = (P.m(2.5) + r0, base - r0)
    c2 = (P.m(13.5) - r2, base - r2)
    c1 = (P.m(8.25), P.m(8))
    a, b = crossing(c0, r0, c1, r1, -1), crossing(c1, r1, c2, r2, -1)
    path = QPainterPath(QPointF(c0[0], base))
    circle_arc(path, c0, r0, 90, angle(c0, a) % 360)
    circle_arc(path, c1, r1, angle(c1, a) % 360, angle(c1, b) % 360 + (360 if angle(c1, b) % 360 < angle(c1, a) % 360 else 0))
    circle_arc(path, c2, r2, angle(c2, b), 90)
    path.closeSubpath()
    return path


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
        P.poly((2.5, 9.5), (13.5, 9.5))
    elif name == "overdue":
        P.circle(8, 8, 5.5)
        P.bar(4.5, 9)
        P.bar(10, 12)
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
        # The mark's leaf, on a short stem.
        P.curve((4.5, 11.5), (3.4, 6.6), (6.4, 3.1), (13, 3))
        P.curve((13, 3), (12.9, 9.6), (9.4, 12.6), (4.5, 11.5))
        P.poly((2.5, 13.5), (8, 8))
    elif name == "bin-day":
        P.poly((2.5, 4.5), (13.5, 4.5))
        P.poly((6, 4.5), (6, 2.5), (10, 2.5), (10, 4.5))
        P.poly((4, 4.5), (5, 13.5), (11, 13.5), (12, 4.5))
        P.poly((6.5, 7), (6.5, 11))
        P.poly((9.5, 7), (9.5, 11))
    elif name == "sync":
        tip, end = P.arc(8, 8, 5.5, 200, 140)
        P.head(tip, end + math.pi / 2)
        tip, end = P.arc(8, 8, 5.5, 20, 140)
        P.head(tip, end + math.pi / 2)
    elif name == "offline":
        P.lines.append(cloud(P))
        P.cut_line((1, 1), (15, 15), 4.0)
        P.late_line((2.5, 2.5), (13.5, 13.5))
    elif name == "secrets-locked":
        P.rrect(3.5, 7.5, 12.5, 13.5, 1)
        P.poly((5.5, 7.5), (5.5, 5.5))
        P.poly((10.5, 7.5), (10.5, 5.5))
        P.arc(8, 5.5, 2.5, 180, 180)
        P.circle(8, 10.5, 1.0, fill=True)
    elif name == "sign-in":
        P.poly((9.5, 2.5), (13.5, 2.5), (13.5, 12.5), (9.5, 12.5))
        P.poly((2.5, 7.5), (10.5, 7.5))
        P.poly((7.5, 4.5), (10.5, 7.5), (7.5, 10.5))
    elif name == "settings":
        for y, x in ((3.5, 10.5), (7.5, 5.5), (11.5, 9.5)):
            P.poly((2.5, y), (x - 1.8, y))
            P.poly((x + 1.8, y), (13.5, y))
            P.circle(x, y, 1.5)
    elif name == "night":
        P.lines.append(moon(P))
    elif name == "morning":
        P.poly((1.5, 12.5), (13.5, 12.5))
        P.arc(7.5, 12.5, 4, 180, 180)
        P.poly((7.5, 3.5), (7.5, 5.5))
        P.poly((2.6, 6.2), (4, 7.6))
        P.poly((12.4, 6.2), (11, 7.6))
    else:
        raise KeyError(name)


STYLE = ('<defs id="defs3051"><style type="text/css" id="current-color-scheme">'
         '.ColorScheme-Text { color:#232629; }</style></defs>')


def glyph_svg(name, size):
    P = Pen(size)
    draw(name, P)
    paths = "".join(f'<path style="fill:currentColor;fill-opacity:1;stroke:none" class="ColorScheme-Text" d="{d}"/>'
                    for d in P.result())
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">'
            f'<title>{LABELS[name]}</title>{STYLE}'
            f'{paths}</svg>\n')


def build(out):
    for size in (16, 22):
        for n in NAMES:
            out(f"glyphs/{size}/thyme-{n}-symbolic.svg", glyph_svg(n, size))
    out("glyphs/contact-sheet.svg", sheet_svg())


def sheet_svg():
    """Contact sheet: every glyph at 16 and 22 px (true size) and enlarged, on cream and on night plum."""
    from colors import oklch_hex
    cw, ch, cols = 150, 132, 5
    w, h = cw * cols, ch * 4
    faces = ((oklch_hex(.95, .025, 86)[0], oklch_hex(.24, .06, 325)[0]), (oklch_hex(.22, .055, 325)[0], oklch_hex(.94, .022, 85)[0]))
    body = []
    for fi, (bg, fg) in enumerate(faces):
        body.append(f'<rect y="{fi * h}" width="{w}" height="{h}" fill="{bg}"/>')
        for i, n in enumerate(NAMES):
            x, y = (i % cols) * cw, fi * h + (i // cols) * ch
            paths = {}
            for size in (16, 22):
                P = Pen(size)
                draw(n, P)
                paths[size] = "".join(f'<path d="{d}"/>' for d in P.result())
            body.append(f'<g fill="{fg}"><g transform="translate({x + 43} {y + 18}) scale(4)">{paths[16]}</g>'
                        f'<g transform="translate({x + 48} {y + 98})">{paths[16]}</g>'
                        f'<g transform="translate({x + 80} {y + 95})">{paths[22]}</g></g>')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {2 * h}" width="{w}" height="{2 * h}">'
            f'<title>Thyme UI glyphs</title>{"".join(body)}</svg>\n')
