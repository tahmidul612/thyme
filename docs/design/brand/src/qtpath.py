"""Qt helpers: outline text with real kerning, turn strokes into fills, and render SVG with QtSvg.

Qt is used because Plasma renders our SVGs with QtSvg, and because QPainterPathStroker
gives exact stroke-to-fill outlines without Inkscape.
"""
import functools
import io
import os

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
from PyQt6.QtCore import QPointF, QRectF, Qt  # noqa: E402
from PyQt6.QtGui import (QColor, QFont, QFontDatabase, QGuiApplication, QImage,  # noqa: E402
                         QPainter, QPainterPath, QPainterPathStroker, QPen, QRawFont, QTransform)
from PyQt6.QtSvg import QSvgRenderer  # noqa: E402

from geo import f  # noqa: E402

_app = QGuiApplication.instance() or QGuiApplication([])


def path_to_d(path):
    """QPainterPath -> SVG path data (absolute M/L/C/Z)."""
    out, i, n = [], 0, path.elementCount()
    start = None
    while i < n:
        e = path.elementAt(i)
        if e.type == QPainterPath.ElementType.MoveToElement:
            if start is not None:
                out.append("Z")
            out.append(f"M{f(e.x)} {f(e.y)}")
            start = (e.x, e.y)
            i += 1
        elif e.type == QPainterPath.ElementType.LineToElement:
            out.append(f"L{f(e.x)} {f(e.y)}")
            i += 1
        elif e.type == QPainterPath.ElementType.CurveToElement:
            c2, p = path.elementAt(i + 1), path.elementAt(i + 2)
            out.append(f"C{f(e.x)} {f(e.y)} {f(c2.x)} {f(c2.y)} {f(p.x)} {f(p.y)}")
            i += 3
        else:
            i += 1
    if start is not None:
        out.append("Z")
    return "".join(out)


@functools.lru_cache(maxsize=None)
def instance_font(var_ttf, wght=500, opsz=96, alias=None):
    """Instantiate a static TTF (the `wdth` axis stays at its default, 100) and register it with Qt.

    `alias` renames the family, so several instances can be registered side by side.
    """
    from fontTools import subset
    from fontTools.ttLib import TTFont
    from fontTools.varLib import instancer
    font = TTFont(var_ttf)
    sub = subset.Subsetter()  # instancing the whole font takes seconds; the art only needs these
    sub.populate(text="".join(map(chr, range(32, 127))) + "\u00d7\u00b7")
    sub.subset(font)
    font = instancer.instantiateVariableFont(font, {"wght": wght, "opsz": opsz})
    if alias:
        for rec in font["name"].names:
            if rec.nameID in (1, 3, 4, 6, 16):
                rec.string = alias
    data = io.BytesIO()
    font.save(data)
    # From memory, not a temporary file: Qt reads the file lazily and falls back silently if it is gone.
    fid = QFontDatabase.addApplicationFontFromData(data.getvalue())
    if fid < 0:
        raise RuntimeError(f"Qt rejected the font {var_ttf}")
    return QFontDatabase.applicationFontFamilies(fid)[0]


def text_path(family, text, px, tracking_pct=0.0):
    font = QFont(family)
    font.setPixelSize(int(px))
    font.setKerning(True)
    font.setHintingPreference(QFont.HintingPreference.PreferNoHinting)
    if tracking_pct:
        font.setLetterSpacing(QFont.SpacingType.PercentageSpacing, 100 + tracking_pct)
    if QRawFont.fromFont(font).familyName() != family:
        raise RuntimeError(f"Qt fell back to {QRawFont.fromFont(font).familyName()!r} for {family!r}")
    p = QPainterPath()
    p.addText(QPointF(0, 0), font, text)
    return p


def stroke(path, width, cap="round", join="round"):
    s = QPainterPathStroker()
    s.setWidth(width)
    s.setCapStyle({"round": Qt.PenCapStyle.RoundCap, "flat": Qt.PenCapStyle.FlatCap, "square": Qt.PenCapStyle.SquareCap}[cap])
    s.setJoinStyle({"round": Qt.PenJoinStyle.RoundJoin, "miter": Qt.PenJoinStyle.MiterJoin}[join])
    return s.createStroke(path)


def qt_render(svg_bytes, size, out_png, bg=None):
    """Render with QtSvg (what Plasma uses). Returns False if Qt reports the SVG invalid."""
    r = QSvgRenderer(svg_bytes)
    if not r.isValid():
        return False
    img = QImage(size, size, QImage.Format.Format_ARGB32)
    img.fill(QColor(bg) if bg else QColor(0, 0, 0, 0))
    painter = QPainter(img)
    painter.setRenderHint(QPainter.RenderHint.Antialiasing)
    r.render(painter, QRectF(0, 0, size, size))
    painter.end()
    img.save(out_png)
    return True


__all__ = ["QPainterPath", "QPointF", "QRectF", "QTransform", "QPen", "path_to_d", "instance_font",
           "text_path", "stroke", "qt_render"]
