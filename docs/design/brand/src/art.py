"""Banners, previews, future app icons, favicons and illustrations.

The UI in the previews is the real one: `capture()` renders the shipped QML offscreen against the
invented fixtures in plasma/dev/fixtures. It needs the Qt 6 `qml` tool. No daemon, bus or account is used.
"""
import math
import os
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor

import mark
from geo import f
from qtpath import instance_font, path_to_d, text_path
from PyQt6.QtCore import QPointF, QRectF, Qt
from PyQt6.QtGui import QColor, QImage, QPainter, QPainterPath, QPen

import build as B

FONT = None
_families = {}
_pool = ThreadPoolExecutor(6)
_jobs = []


# ---------------------------------------------------------------- helpers
def text(s, x, y, px, fill, wght=400, opsz=None, track=0.0, anchor="start"):
    """Outlined Bricolage Grotesque with its baseline at (x, y)."""
    opsz = opsz or max(12, min(96, px * 0.75))
    key = (wght, round(opsz))
    if key not in _families:
        _families[key] = instance_font(FONT, wght, round(opsz), alias=f"ThymeBrand{wght}x{round(opsz)}")
    p = text_path(_families[key], s, 200, track)  # outline large, then scale: exact at any size
    k = px / 200
    w = p.boundingRect().right() * k
    x -= {"start": 0, "middle": w / 2, "end": w}[anchor]
    return f'<path fill="{fill}" transform="translate({f(x)} {f(y)}) scale({k:.5f})" d="{path_to_d(p)}"/>'


def pal(theme):
    if theme == "paper":
        return dict(fg=B.H(.24, .06, 325), fg2=B.H(.38, .06, 330), fg3=B.H(.47, .05, 335), line=B.H(.80, .035, 60),
                    ink=B.H(.30, .07, 328), bg=(B.H(.965, .02, 86), B.H(.915, .034, 80)))
    return dict(fg=B.H(.94, .022, 85), fg2=B.H(.83, .03, 40), fg3=B.H(.73, .045, 350), line=B.H(.42, .06, 328),
                ink=B.H(.17, .045, 325), bg=(B.H(.30, .07, 328), B.H(.18, .05, 322)))


def backdrop(theme, w, h, pre):
    a, b = pal(theme)["bg"]
    return (f'<defs><linearGradient id="{pre}bg" gradientUnits="userSpaceOnUse" x1="0" y1="0" x2="{f(w * .8)}" y2="{f(h)}">'
            f'<stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs>'
            f'<rect width="{f(w)}" height="{f(h)}" fill="url(#{pre}bg)"/>')


def placed_mark(theme, cx, cy, height, pre, small=False):
    """The full-colour mark centred on (cx, cy) at the given height."""
    x0, y0, x1, y1 = mark.bbox_points(small)
    s = height / (y1 - y0)
    fills = B.THEME[theme]["flat"] if small else B.shaded(pre)
    return (("" if small else B.grads(theme, pre)) + f'<g transform="translate({f(cx)} {f(cy)}) scale({s:.5f}) translate({f(-(x0 + x1) / 2)} {f(-(y0 + y1) / 2)})">'
            f'{B.leaves(fills, small)}</g>')


def blend(stops, t):
    """Colour at t (0 to 1) along evenly spaced hex stops."""
    t = min(max(t, 0), 1) * (len(stops) - 1)
    i = min(int(t), len(stops) - 2)
    a, b = ([int(c[k:k + 2], 16) for k in (1, 3, 5)] for c in stops[i:i + 2])
    return "#" + "".join(f"{round(p + (q - p) * (t - i)):02x}" for p, q in zip(a, b))


def field(theme, x, y, cell, cols, rows, skip=()):
    """The leaf field: the mark repeated on a grid, its leaves coloured by where they fall in the day,
    from morning on the left to night on the right. `skip` holds (column, row, leaf) to leave out."""
    k, out = cell / 880, []
    for c in range(cols):
        for r in range(rows):
            for i, d in enumerate(mark.parts(False)):
                if (c, r, i) in skip:
                    continue
                t = (c + (.75 if i < 2 else .25)) / cols
                out.append(f'<path fill="{blend(B.THEME[theme]["ramp"], t)}" transform="translate({f(x + c * cell)} {f(y + r * cell)}) '
                           f'scale({k:.5f}) translate(-72 -72)" d="{d}"/>')
    return "".join(out)


def lockup(theme, x, base, px, pre):
    """Mark and wordmark in a row, with the same proportions as wordmark/thyme-lockup-horizontal.svg."""
    fam = instance_font(FONT, 500, 96, alias="ThymeBrandWord")
    p = text_path(fam, "Thyme", 400, -1.5)
    r, k = p.boundingRect(), px / 400
    cap = -r.y() * k
    x0, y0, x1, y1 = mark.bbox_points(False)
    mh = cap * 1.32
    s = mh / (y1 - y0)
    mw = (x1 - x0) * s
    tx = x + mw + 3.5 * mark.params(False)["gap"] * s - r.x() * k
    return (placed_mark(theme, x + mw / 2, base - cap / 2, mh, pre)
            + f'<path fill="{pal(theme)["fg"]}" transform="translate({f(tx)} {f(base)}) scale({k:.5f})" d="{path_to_d(p)}"/>')


def raster(svg_text, w, h):
    """SVG text -> QImage, through rsvg-convert."""
    with tempfile.TemporaryDirectory() as t:
        src, dst = os.path.join(t, "a.svg"), os.path.join(t, "a.png")
        with open(src, "w") as fh:
            fh.write(svg_text)
        subprocess.run(["rsvg-convert", "-w", str(w), "-h", str(h), src, "-o", dst], check=True)
        return QImage(dst).convertToFormat(QImage.Format.Format_ARGB32_Premultiplied)


def save(img, rel, quant=False):
    path = os.path.join(B.ROOT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    img.save(path)
    _jobs.append(_pool.submit(optimise, path, quant))


def optimise(path, quant):
    if quant:
        subprocess.run(["pngquant", "--force", "--skip-if-larger", "--quality", "85-98", "--speed", "1", "-o", path, path])
    subprocess.run(["optipng", "-quiet", "-o2", "-strip", "all", path], check=True)


def painter(img):
    p = QPainter(img)
    p.setRenderHints(QPainter.RenderHint.Antialiasing | QPainter.RenderHint.SmoothPixmapTransform)
    return p


def rrect(x, y, w, h, r):
    p = QPainterPath()
    p.addRoundedRect(QRectF(x, y, w, h), r, r)
    return p


def paste(p, src, crop, x, y, w, radius, shadow=True, pin=None, edge="#150a06"):
    """Draw `crop` (x, y, w, h) of a screenshot as a Hearth card: soft shadow, hard ink line, rounded corners."""
    k = w / crop[2]
    h = crop[3] * k
    shape = rrect(x, y, w, h, radius)
    if pin:
        c = QPainterPath()
        c.addEllipse(QPointF(x + (pin[0] - crop[0]) * k, y + (pin[1] - crop[1]) * k), pin[2] * k, pin[2] * k)
        shape = shape.united(c)
    if shadow:
        cw, ch = p.device().width(), p.device().height()
        # A blur filter is fine here: this SVG is only a step towards a PNG and is never saved.
        soft = (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {cw} {ch}"><filter id="b" filterUnits="userSpaceOnUse" '
                f'x="{x - 120}" y="{y - 120}" width="{w + 240}" height="{h + 240}"><feGaussianBlur stdDeviation="24"/></filter>'
                f'<rect x="{x}" y="{y + 18}" width="{w}" height="{h}" rx="{radius}" fill="#1a0a1e" fill-opacity=".42" '
                f'filter="url(#b)"/></svg>')
        p.drawImage(0, 0, raster(soft, cw, ch))
        p.fillPath(rrect(x, y + 3, w, h, radius), QColor(edge))
    p.save()
    p.setClipPath(shape)
    target = QRectF(x - crop[0] * k, y - crop[1] * k, src.width() * k, src.height() * k)
    # Scale in one high-quality step; QPainter alone aliases when it shrinks a lot.
    scaled = src.scaled(round(target.width()), round(target.height()), Qt.AspectRatioMode.IgnoreAspectRatio,
                        Qt.TransformationMode.SmoothTransformation)
    p.drawImage(QPointF(target.x(), target.y()), scaled)
    p.restore()
    return h


# ---------------------------------------------------------------- UI capture
EDGE = 60  # the margin that Render.qml leaves around the desktop card, at 2x


def card(img):
    """The desktop card in a 2x render: its crop box, and its pin (centre and radius)."""
    w = img.width() - 2 * EDGE
    return (EDGE, EDGE, w, img.height() - 2 * EDGE), (EDGE + w / 2, EDGE, 14.5)


def capture():
    """Render the shipped QML against the fixtures. Returns {name: QImage}."""
    repo = os.path.abspath(os.path.join(B.ROOT, "..", "..", ".."))
    env = dict(os.environ, QT_QPA_PLATFORM="offscreen", QML_XHR_ALLOW_FILE_READ="1")
    qml = ["/usr/lib/qt6/bin/qml", os.path.join(repo, "plasma/dev/render-lock.qml"), "--"]
    shots = {}
    with tempfile.TemporaryDirectory() as t:
        # The widget script also stages the packages that the lock renders load, so it runs first.
        subprocess.run([os.path.join(repo, "plasma/tests/plasmoid/render.sh"), t], check=True,
                       env=dict(env, QT_SCALE_FACTOR="2"), stdout=subprocess.DEVNULL)
        runs = {}
        for size, tag in (("1920x1080", "lock"), ("1600x1000", "small")):
            os.makedirs(os.path.join(t, tag))
            runs[tag] = subprocess.Popen([*qml, size, os.path.join(t, tag)], env=env)
        for tag, run in runs.items():
            if run.wait():
                raise RuntimeError(f"lock-screen render failed ({tag})")
            for n in os.listdir(os.path.join(t, tag)):
                shots[f"{tag}/{n[:-4]}"] = QImage(os.path.join(t, tag, n))
        for n in os.listdir(t):
            if n.endswith(".png"):
                shots[n[:-4]] = QImage(os.path.join(t, n))
    return shots


def build_previews(shots):
    save(shots["lock/lock-day-today"], "previews/lock-preview-1920x1080.png")
    # 400x250 is too small for the whole screen, so the thumbnail shows its left column.
    big = shots["small/lock-day-today"]
    thumb = big.copy(20, 40, 1040, 650).scaled(400, 250, Qt.AspectRatioMode.IgnoreAspectRatio,
                                               Qt.TransformationMode.SmoothTransformation)
    save(thumb, "previews/lock-thumbnail-400x250.png")
    # The widget explorer shows a 128 px square, so this is a square cut from the top of the card.
    img = QImage(512, 512, QImage.Format.Format_ARGB32_Premultiplied)
    img.fill(0)
    p = painter(img)
    box, pin = card(shots["walnut-desktop"])
    paste(p, shots["walnut-desktop"], (*box[:3], 940), 10, 22, 492, 14, shadow=False, pin=pin)
    p.end()
    save(img, "previews/plasmoid-512.png")
    for face in ("walnut", "paper"):
        src = shots[f"{face}-desktop"]
        box, pin = card(src)
        img = QImage(box[2] + 40, box[3] + 50, QImage.Format.Format_ARGB32_Premultiplied)
        img.fill(0)
        p = painter(img)
        paste(p, src, box, 20, 25, box[2], 28, shadow=False, pin=pin)
        p.end()
        save(img, f"previews/widget-{face}.png", quant=True)
        save(shots[f"{face}-popup"], f"previews/popup-{face}.png", quant=True)
    save(shots["walnut-compact-h-event"], "previews/panel.png")


# ---------------------------------------------------------------- banners
TAG = "Tend your time."
SUB = "Your tasks, calendars and routines,"
SUB2 = "in view on KDE Plasma 6."


# Leaves left out on the morning side, so the field grows in instead of starting at a wall.
LOOSE = {(0, 0, 3), (0, 0, 2), (0, 0, 1), (0, 1, 3), (0, 2, 2), (0, 2, 3), (0, 2, 0), (0, 3, 2), (0, 1, 0), (1, 0, 2), (1, 2, 3)}


def wide(theme, w, h, x, base, px, tag_px, sub_px, grid, pre):
    """Lockup and tagline on the left; the leaf field on the right."""
    c = pal(theme)
    y = base + px * .30 + tag_px
    inner = (backdrop(theme, w, h, pre) + field(theme, *grid, skip=LOOSE) + lockup(theme, x, base, px, pre + "l")
             + text(TAG, x, y, tag_px, c["fg"], 500)
             + text(SUB, x, y + sub_px * 1.75, sub_px, c["fg2"])
             + text(SUB2, x, y + sub_px * 3.1, sub_px, c["fg2"]))
    return B.svg(inner, w, h, "Thyme: tend your time")


def build_banners(shots):
    for theme, tag in (("paper", "light"), ("walnut", "dark")):
        s = wide(theme, 1600, 400, 96, 180, 140, 36, 24, (800, 0, 400 / 3, 6, 3), f"h{theme[0]}-")
        B.out(f"banners/readme-header-{tag}.svg", s)
        save(raster(s, 1600, 400), f"banners/readme-header-{tag}.png")
        B.out(f"pattern/thyme-field-{tag}.svg", B.svg(backdrop(theme, 1600, 800, "f-") + field(theme, 0, 0, 200, 8, 4), 1600, 800,
                                                      "Thyme leaf field"))
    s = wide("paper", 800, 400, 48, 178, 88, 28, 19, (432, 0, 400 / 3, 3, 3), "c-")
    B.out("banners/store-cover-800x400.svg", s)
    save(raster(s, 800, 400), "banners/store-cover-800x400.png")

    c = pal("paper")
    w, h = 1280, 640
    back = B.svg(backdrop("paper", w, h, "s-") + field("paper", 800, 0, 160, 3, 4) + lockup("paper", 80, 262, 112, "sl-")
                 + text(TAG, 82, 350, 40, c["fg"], 500) + text(SUB, 82, 406, 25, c["fg2"])
                 + text(SUB2, 82, 440, 25, c["fg2"]), w, h)
    img = raster(back, w, h)
    p = painter(img)
    box, pin = card(shots["walnut-desktop"])
    paste(p, shots["walnut-desktop"], box, 716, 64, 484, 14, pin=pin)
    p.end()
    save(img, "banners/github-social-1280x640.png")

    c = pal("walnut")
    w, h = 1920, 1080
    back = B.svg(backdrop("walnut", w, h, "b-") + field("walnut", 960, 0, 120, 8, 2, LOOSE) + lockup("walnut", 110, 208, 124, "bl-")
                 + text(TAG, 112, 304, 46, c["fg"], 500) + text(SUB, 112, 366, 29, c["fg2"])
                 + text(SUB2, 112, 406, 29, c["fg2"]), w, h)
    img = raster(back, w, h)
    p = painter(img)
    paste(p, shots["lock/lock-day-today"], (0, 0, 1920, 1080), 800, 251, 1028, 14)
    p.setPen(QPen(QColor(B.H(.42, .06, 328)), 2))
    p.setBrush(Qt.BrushStyle.NoBrush)
    p.drawPath(rrect(800, 251, 1028, 578.25, 14))
    popup = shots["paper-popup"]
    paste(p, popup, (0, 0, popup.width(), popup.height()), 110, 490, 610, 14)
    p.end()
    save(img, "banners/store-banner-1920x1080.png")


# ---------------------------------------------------------------- future app icons, favicons
def full_bleed(theme, size, fill, pre, with_mark=True):
    th = B.THEME[theme]
    bg = (f'<defs><linearGradient id="{pre}full" gradientUnits="userSpaceOnUse" x1="{size / 2}" y1="0" x2="{size / 2}" y2="{size}">'
          f'<stop offset="0" stop-color="{th["tile"][0]}"/><stop offset="1" stop-color="{th["tile"][1]}"/></linearGradient></defs>'
          f'<rect width="{size}" height="{size}" fill="url(#{pre}full)"/>')
    if with_mark:
        bg += B.grads(theme, pre) + B.mark_group(False, fill, size, B.shaded(pre))
    return bg


def opaque(img):
    return img.convertToFormat(QImage.Format.Format_RGB888)


def build_app_icons():
    for theme, tag in (("paper", ""), ("walnut", "-dark")):
        s = B.svg(full_bleed(theme, 1024, .64, f"i{theme[0]}-"), 1024)
        B.out(f"icons/ios/thyme-ios{tag}-1024.svg", s)
        save(opaque(raster(s, 1024, 1024)), f"icons/ios/thyme-ios{tag}-1024.png")

    # Android: 108 dp canvas at 432 px; the mark stays inside the 66 dp (264 px) safe circle.
    x0, y0, x1, y1 = mark.bbox_points(False)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    reach = max(math.dist((cx, cy), q) for q in mark.outline_points(False))
    fill = 128 / reach * max(x1 - x0, y1 - y0) / 432
    layers = {
        "background": full_bleed("paper", 432, 0, "ab-", with_mark=False),
        "foreground": B.grads("paper", "af-") + B.mark_group(False, fill, 432, B.shaded("af-")),
        "monochrome": B.mark_group(False, fill, 432, "#ffffff"),
    }
    for name, inner in layers.items():
        s = B.svg(inner, 432, title=f"Thyme adaptive icon, {name}")
        B.out(f"icons/android/ic_launcher_{name}.svg", s)
        save(raster(s, 432, 432), f"icons/android/ic_launcher_{name}.png")

    # Desktop tile: Apple's 824 px body in a 1024 canvas; also right for Windows.
    pre = "d-"
    tile = B.grads("paper", pre) + (f'<rect x="100" y="100" width="824" height="824" rx="186" fill="url(#{pre}tile)" '
                                    f'stroke="{B.TOK["ink"]}" stroke-width="12"/>')
    s = B.svg(tile + B.mark_group(False, .56, 1024, B.shaded(pre)), 1024)
    B.out("icons/desktop/thyme-tile-1024.svg", s)
    save(raster(s, 1024, 1024), "icons/desktop/thyme-tile-1024.png")


def build_favicon():
    g = B.mark_group(True, 1.0, 32, list("ABCD"))
    for i, c in enumerate("ABCD"):
        g = g.replace(f'fill="{c}"', f'class="l{i}"')
    rules = {t: "".join(f".l{i}{{fill:{c}}}" for i, c in enumerate(B.THEME[t]["flat"])) for t in ("paper", "walnut")}
    style = f'<style>{rules["paper"]}@media(prefers-color-scheme:dark){{{rules["walnut"]}}}</style>'
    B.out("favicon/favicon.svg", B.svg(style + g, 32))
    flat = B.svg(B.mark_group(True, 1.0, 32, B.THEME["paper"]["flat"]), 32)
    with tempfile.TemporaryDirectory() as tmp:
        files = []
        for s in (16, 32, 48):
            files.append(os.path.join(tmp, f"{s}.png"))
            raster(flat, s, s).save(files[-1])
        subprocess.run(["magick", *files, os.path.join(B.ROOT, "favicon/favicon.ico")], check=True)
    save(raster(flat, 32, 32), "favicon/favicon-32.png")
    save(opaque(raster(B.svg(full_bleed("paper", 1024, .70, "t-"), 1024), 180, 180)), "favicon/apple-touch-icon-180.png")


# ---------------------------------------------------------------- illustrations
def leaf_at(base, tip, fill):
    """The mark's leaf, laid from base to tip."""
    a, b = mark.axes(False)[0]
    k = math.dist(base, tip) / math.dist(a, b)
    turn = math.degrees(math.atan2(tip[1] - base[1], tip[0] - base[0]) - math.atan2(b[1] - a[1], b[0] - a[0]))
    return (f'<path fill="{fill}" transform="translate({f(base[0])} {f(base[1])}) rotate({f(turn)}) scale({k:.5f}) '
            f'translate({f(-a[0])} {f(-a[1])})" d="{mark.parts(False)[0]}"/>')


def line(x0, y0, x1, y1, color, w=2.5, extra=""):
    return f'<path fill="none" stroke="{color}" stroke-width="{w}" stroke-linecap="round"{extra} d="M{f(x0)} {f(y0)}L{f(x1)} {f(y1)}"/>'


def illustration(name, theme):
    c, pre = pal(theme), f"{name[0]}{theme[0]}-"
    th = B.THEME[theme]
    defs = "<defs>" + "".join(
        f'<linearGradient id="{pre}{r}" x1="0.2" y1="0" x2="0.8" y2="1"><stop offset="0" stop-color="{th[r][0]}"/>'
        f'<stop offset="1" stop-color="{th[r][1]}"/></linearGradient>' for r in ("day", "leaf")) + "</defs>"
    day, leaf = f"url(#{pre}day)", f"url(#{pre}leaf)"
    if name == "nothing-left":
        # The day has set behind the horizon; a leaf rests beside it.
        g = (f'<path fill="{day}" d="M92 132A48 48 0 0 1 188 132Z"/>' + leaf_at((204, 131), (256, 86), leaf)
             + line(52, 140, 268, 140, c["ink"] if theme == "paper" else c["fg3"])
             + line(108, 152, 172, 152, th["day"][0], 3) + line(121, 162, 159, 162, c["line"], 3)
             + line(133, 172, 147, 172, c["line"], 3))
        g = f'<g transform="translate(0 -26)">{g}</g>'
        title = "Nothing left today"
    elif name == "offline":
        # The mark, with one leaf drifted off on a thread of dots.
        (x0, y0, x1, y1), ds = mark.bbox_points(False), mark.parts(False)
        s = 112 / (y1 - y0)
        base, tip = mark.axes(False)[0]
        n = math.dist(base, tip)
        ux, uy = (tip[0] - base[0]) / n, (tip[1] - base[1]) / n
        ox, oy, k = 148, 110, 34  # centre of the mark, and how far the leaf has drifted
        at = lambda d: (f'translate({f(ox + ux * d)} {f(oy + uy * d)}) scale({s:.5f}) '  # noqa: E731
                        f'translate({f(-(x0 + x1) / 2)} {f(-(y0 + y1) / 2)})')
        g = "".join(f'<g transform="{at(k if i == 0 else 0)}"><path fill="{day if i % 2 == 0 else leaf}" d="{d}"/></g>'
                    for i, d in enumerate(ds))
        for i in range(3):
            r = 12 + i * 9
            g += f'<circle cx="{f(ox + ux * r)}" cy="{f(oy + uy * r)}" r="2.6" fill="{c["fg3"]}"/>'
        title = "Offline"
    else:
        # The first opposite pair of leaves under the arc the day will take; the sun is just up.
        a = math.radians(205)
        g = (f'<path fill="none" stroke="{c["fg3"]}" stroke-width="2.5" stroke-linecap="round" stroke-dasharray="0.1 9" '
             f'd="M66 150A94 94 0 0 1 254 150"/>'
             f'<circle cx="{f(160 + 94 * math.cos(a))}" cy="{f(150 + 94 * math.sin(a))}" r="17" fill="{day}"/>'
             + line(160, 150, 160, 118, c["ink"] if theme == "paper" else c["fg3"])
             + leaf_at((163, 119), (208, 79), leaf) + leaf_at((157, 119), (112, 79), leaf)
             + line(52, 150, 268, 150, c["ink"] if theme == "paper" else c["fg3"]))
        title = "Getting started"
    return B.svg(defs + g, 320, 200, title)


def build_illustrations():
    for name in ("nothing-left", "offline", "getting-started"):
        for theme in ("paper", "walnut"):
            B.out(f"illustrations/{name}-{theme}.svg", illustration(name, theme))


# ---------------------------------------------------------------- mark spec
def build_spec():
    """Clear space (2 gap widths) and minimum sizes, as one drawing."""
    c = pal("paper")
    x0, y0, x1, y1 = mark.bbox_points(False)
    s = 260 / (y1 - y0)
    g, mw, mh = mark.params(False)["gap"] * s, (x1 - x0) * s, 260
    m = 2 * g
    cx, cy = 100 + m + mw / 2, 120 + m + mh / 2
    acc = B.TOK["rose"]
    dash = ' stroke-dasharray="5 5"'
    inner = [f'<rect width="1200" height="560" fill="{B.H(.97, .015, 86)}"/>', placed_mark("paper", cx, cy, mh, "p-")]
    inner.append(f'<rect x="{f(cx - mw / 2)}" y="{f(cy - mh / 2)}" width="{f(mw)}" height="{f(mh)}" fill="none" stroke="{c["line"]}" stroke-width="1.5"/>')
    inner.append(f'<rect x="{f(cx - mw / 2 - m)}" y="{f(cy - mh / 2 - m)}" width="{f(mw + 2 * m)}" height="{f(mh + 2 * m)}" fill="none" stroke="{acc}" stroke-width="1.5"{dash}/>')
    for i in range(2):
        inner.append(f'<rect x="{f(cx - mw / 2 - m + i * g)}" y="{f(cy - g / 2)}" width="{f(g)}" height="{f(g)}" fill="none" stroke="{acc}" stroke-width="1.5"/>')
    inner.append(text("Clear space", 100, 70, 26, c["fg"], 600))
    inner.append(text("2 × the gap in the middle, on every side", 100, 98, 18, c["fg2"]))
    X = 690
    inner.append(text("Minimum sizes", X, 70, 26, c["fg"], 600))
    inner.append(text("Shown at true size at 100 % zoom", X, 98, 18, c["fg2"]))
    rows = [(16, True, "to 32 px: the small cut"), (32, True, ""), (48, False, "and up: the master")]
    y = 160
    for size, small, label in rows:
        inner.append(placed_mark("paper", X + 30, y, size * (y1 - y0) / (x1 - x0), f"p{size}-", small))
        inner.append(text(f"{size} px", X + 80, y + 6, 18, c["fg"], 600))
        if label:
            inner.append(text(label, X + 150, y + 6, 18, c["fg2"]))
        y += 62
    inner.append(lockup("paper", X, y + 26, 21.8, "pl-"))
    inner.append(text("Lockup: 96 px wide or more", X + 150, y + 20, 18, c["fg2"]))
    B.out("mark/thyme-mark-spec.svg", B.svg("".join(inner), 1200, 560, "Thyme mark: clear space and minimum sizes"))


def build(font):
    global FONT
    FONT = font
    build_spec()
    build_illustrations()
    build_app_icons()
    build_favicon()
    shots = capture()
    build_previews(shots)
    build_banners(shots)
    for job in _jobs:
        job.result()
