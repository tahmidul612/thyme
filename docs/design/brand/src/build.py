#!/usr/bin/env python3
"""Build every Thyme brand asset from source.

Usage (from the repo root):
    python3 docs/design/brand/src/build.py --font /path/to/BricolageGrotesque-variable.ttf

Needs: Python 3, fontTools, PyQt6 (QtSvg), rsvg-convert and ImageMagick (`magick`).
The font is not committed; brand.md says where to get it. Outputs land next to this
folder (mark/, wordmark/, icons/, glyphs/, art/) and raster exports under export/.
"""
import argparse
import os
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)  # docs/design/brand
sys.dont_write_bytecode = True
sys.path.insert(0, HERE)

from colors import oklch_hex  # noqa: E402
from geo import f  # noqa: E402
import mark  # noqa: E402

APP_ID = "io.github.tahmidul612.thyme"


def H(L, C, h):
    return oklch_hex(L, C, h)[0]


# ---------------------------------------------------------------- tokens
TOK = {
    "amber": "#f0a050", "rose": "#c9546a", "rose_deep": H(.46, .14, 8), "plum": "#4b2446",
    "night": H(.22, .055, 325), "paper": H(.95, .025, 86), "ink": H(.17, .045, 325), "paper_text": H(.94, .022, 85),
}
# `mark` holds each leaf's gradient from base to tip, and `flat` its colour in the small cut, in the order of
# mark.parts(). `ramp` is the day from morning to night, for the leaf field. `day` and `leaf` colour the
# illustrations. The faces keep the widget's names: "paper" is light, "walnut" is dark.
THEME = {
    "paper": dict(tile=(H(.97, .018, 86), H(.915, .032, 80)), edge=TOK["ink"],
                  day=("#f0a050", "#d4586f"), leaf=("#a8476a", "#4b2446"),
                  mark=(("#c9546a", "#f0a050"), ("#2e1530", "#5b2d56"), ("#e8934a", "#c9546a"), ("#a8476a", "#4b2446")),
                  flat=("#e08a48", "#3f1d3d", "#c9546a", "#7d3860"),
                  ramp=("#f0a050", "#e07a55", "#c9546a", "#86395f", "#3f1d3d")),
    "walnut": dict(tile=(H(.31, .07, 328), H(.19, .05, 322)), edge=None,
                   day=("#f7b468", "#dd6b7c"), leaf=("#d58ab4", "#93588c"),
                   mark=(("#dd6b7c", "#f7b468"), ("#7d4a7a", "#b07aa8"), ("#f3a75f", "#dd6b7c"), ("#d0668a", "#93588c")),
                   flat=("#f3a75f", "#a26b9c", "#e27686", "#c06a94"),
                   ramp=("#f7b468", "#ee8d70", "#dd6b7c", "#b05c90", "#7d4a7a")),
}
PANEL_FLAT = ("#d47a36", "#8d5a9c", "#d4586f", "#a9487f")  # over 2.5:1 on both Breeze panels


def out(rel, text):
    path = os.path.join(ROOT, rel)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as fh:
        fh.write(text)
    return path


def svg(inner, w, h=None, title="Thyme"):
    h = h or w
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {f(w)} {f(h)}" width="{f(w)}" height="{f(h)}">'
            f'<title>{title}</title>{inner}</svg>\n')


def grads(theme, pre):
    """Gradients for the four leaves ({pre}0 to {pre}3) and the icon tile ({pre}tile)."""
    th = THEME[theme]
    g = []
    for i, ((a, b), (p, q)) in enumerate(zip(th["mark"], mark.axes())):
        g.append(f'<linearGradient id="{pre}{i}" gradientUnits="userSpaceOnUse" x1="{f(p[0])}" y1="{f(p[1])}" x2="{f(q[0])}" y2="{f(q[1])}">'
                 f'<stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>')
    a, b = th["tile"]
    g.append(f'<linearGradient id="{pre}tile" gradientUnits="userSpaceOnUse" x1="512" y1="64" x2="512" y2="960">'
             f'<stop offset="0" stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient>')
    return "<defs>" + "".join(g) + "</defs>"


def shaded(pre):
    """The four gradient fills that grads(theme, pre) defines."""
    return [f"url(#{pre}{i})" for i in range(4)]


def leaves(fills, small=False):
    """The four leaves. `fills` is one colour for all, or four."""
    fills = [fills] * 4 if isinstance(fills, str) else fills
    return "".join(f'<path fill="{c}" d="{d}"/>' for c, d in zip(fills, mark.parts(small)))


def mark_group(small=False, fill=0.86, box=1024, fills="currentColor"):
    return f'<g transform="{mark.centred(small, box, fill)}">{leaves(fills, small)}</g>'


# ---------------------------------------------------------------- mark
def build_mark():
    pre = "m-"
    out("mark/thyme-mark.svg", svg(grads("paper", pre) + mark_group(fills=shaded(pre)), 1024,
                                   title="Thyme mark, full colour"))
    out("mark/thyme-mark-flat.svg", svg(mark_group(fills=THEME["paper"]["flat"]), 1024,
                                        title="Thyme mark, flat colour"))
    out("mark/thyme-mark-mono-dark.svg", svg(mark_group(fills=TOK["ink"]), 1024, title="Thyme mark, ink"))
    out("mark/thyme-mark-mono-light.svg", svg(mark_group(fills=TOK["paper"]), 1024, title="Thyme mark, paper"))
    out("mark/thyme-mark-currentcolor.svg", svg(mark_group(), 1024, title="Thyme mark, currentColor"))
    pre = "r-"
    out("mark/thyme-mark-reversed.svg", svg(
        grads("walnut", pre) + f'<rect width="1024" height="1024" fill="{TOK["night"]}"/>'
        + mark_group(fill=0.70, fills=shaded(pre)), 1024, title="Thyme mark, reversed on night plum"))
    out("mark/thyme-mark-small.svg", svg(mark_group(True, 0.94, fills=THEME["paper"]["flat"]),
                                         1024, title="Thyme mark, small-size cut"))
    out("mark/thyme-mark-small-mono.svg", svg(mark_group(True, 0.94), 1024, title="Thyme mark, small-size cut, currentColor"))


# ---------------------------------------------------------------- wordmark and lockups
def build_wordmark(font):
    from qtpath import instance_font, path_to_d, text_path
    fam = instance_font(font, 500, 96)
    p = text_path(fam, "Thyme", 400, -1.5)
    r = p.boundingRect()
    d = path_to_d(p)
    x0, y0, w, hgt = r.x(), r.y(), r.width(), r.height()
    cap = -y0  # cap/ascender height of "T" above the baseline
    W = dict(d=d, x0=x0, y0=y0, w=w, h=hgt, cap=cap)
    pad = 24
    wm = f'<path fill="{{c}}" transform="translate({f(pad - x0)} {f(pad - y0)})" d="{d}"/>'
    vw, vh = w + 2 * pad, hgt + 2 * pad
    out("wordmark/thyme-wordmark.svg", svg(wm.format(c=TOK["ink"]), vw, vh, "Thyme wordmark, ink"))
    out("wordmark/thyme-wordmark-light.svg", svg(wm.format(c=TOK["paper"]), vw, vh, "Thyme wordmark, paper"))
    out("wordmark/thyme-wordmark-currentcolor.svg", svg(wm.format(c="currentColor"), vw, vh, "Thyme wordmark, currentColor"))
    build_lockups(W)
    return W


def lockup(W, theme, stacked=False):
    """Mark + wordmark. Spacing is a multiple of the mark's gap width (the space across the stem)."""
    x0b, y0b, x1b, y1b = mark.bbox_points(False)
    mw, mh = x1b - x0b, y1b - y0b
    cap = W["cap"]
    s = (cap * 1.32) / mh if not stacked else (cap * 2.2) / mh  # mark height relative to cap height
    gap = mark.params(False)["gap"] * s
    th = THEME[theme]
    pre = f"l{theme[0]}{'s' if stacked else 'h'}-"
    ink = TOK["ink"] if theme == "paper" else TOK["paper_text"]
    mark_svg = leaves(shaded(pre))
    defs = grads(theme, pre)
    pad = 4 * gap
    if not stacked:
        space = 3.5 * gap
        width = pad + mw * s + space + W["w"] + pad
        height = pad + max(mh * s, W["h"]) + pad
        base_y = pad + (max(mh * s, W["h"]) - W["h"]) / 2 - W["y0"]
        mark_ty = base_y - cap / 2 - (mh * s) / 2  # mark centred on the cap height
        g_mark = f'<g transform="translate({f(pad)} {f(mark_ty)}) scale({s:.5f}) translate({f(-x0b)} {f(-y0b)})">{mark_svg}</g>'
        g_word = f'<path fill="{ink}" transform="translate({f(pad + mw * s + space - W["x0"])} {f(base_y)})" d="{W["d"]}"/>'
    else:
        space = 3 * gap
        width = pad + max(mw * s, W["w"]) + pad
        height = pad + mh * s + space + W["h"] + pad
        g_mark = (f'<g transform="translate({f((width - mw * s) / 2)} {f(pad)}) scale({s:.5f}) translate({f(-x0b)} {f(-y0b)})">'
                  f'{mark_svg}</g>')
        g_word = (f'<path fill="{ink}" transform="translate({f((width - W["w"]) / 2 - W["x0"])} {f(pad + mh * s + space - W["y0"])})" '
                  f'd="{W["d"]}"/>')
    bg = "" if theme == "paper" else f'<rect width="{f(width)}" height="{f(height)}" fill="{TOK["night"]}"/>'
    _ = th
    return svg(defs + bg + g_mark + g_word, width, height, f"Thyme lockup, {'stacked' if stacked else 'horizontal'}, {theme}")


def build_lockups(W):
    out("wordmark/thyme-lockup-horizontal.svg", lockup(W, "paper"))
    out("wordmark/thyme-lockup-horizontal-reversed.svg", lockup(W, "walnut"))
    out("wordmark/thyme-lockup-stacked.svg", lockup(W, "paper", True))
    out("wordmark/thyme-lockup-stacked-reversed.svg", lockup(W, "walnut", True))


# ---------------------------------------------------------------- app icons
def app_tile(theme="paper", small=False, edge_w=14, fill=0.60):
    pre = f"a{theme[0]}{'s' if small else ''}-"
    th = THEME[theme]
    edge = f' stroke="{th["edge"]}" stroke-width="{edge_w}"' if th["edge"] else ""
    tile = f'<rect x="72" y="72" width="880" height="880" rx="208" fill="url(#{pre}tile)"{edge}/>'
    return grads(theme, pre) + tile + mark_group(small, fill, fills=th["flat"] if small else shaded(pre))


def small_colour(size):
    """Hand-tuned colour app icon for 16-24 px: the small-cut mark alone, flat colours, no tile.

    With no tile behind it, it has to show on light and dark panels, so its plums are lighter than the mark's."""
    return svg(mark_group(True, 0.98 if size <= 16 else 0.94, box=1024, fills=PANEL_FLAT)
               .replace('<g transform="', '<g transform="scale(' + f"{size / 1024:.6f}" + ') ', 1), size, size,
               "Thyme")


def symbolic(size):
    """Breeze-style symbolic icon: 1 px margin at 16, 3 px at 22, 22 drawing shifted 1 px at 24."""
    content, margin = {16: (14, 1), 22: (16, 3), 24: (16, 4)}[size]
    k = content / 1024
    g = mark_group(True, 1.0).replace('fill="currentColor"', 'fill="currentColor" class="ColorScheme-Text"')
    g = g.replace('<g transform="', f'<g transform="translate({margin} {margin}) scale({k:.6f}) ', 1)
    style = ('<defs id="defs3051"><style type="text/css" id="current-color-scheme">'
             '.ColorScheme-Text { color:#232629; }</style></defs>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {size} {size}" width="{size}" height="{size}">{style}{g}</svg>\n'


def build_icons():
    out(f"icons/hicolor/scalable/apps/{APP_ID}.svg", svg(app_tile("paper"), 1024, title="Thyme"))
    out(f"icons/hicolor/scalable/apps/{APP_ID}-dark.svg", svg(app_tile("walnut"), 1024, title="Thyme"))
    for s in (16, 22, 24):
        out(f"icons/hicolor/{s}x{s}/apps/{APP_ID}.svg", small_colour(s))
    # 32 px: the tile survives, with the small cut and a thinner edge.
    out(f"icons/hicolor/32x32/apps/{APP_ID}.svg", svg(app_tile("paper", True, edge_w=30, fill=0.66), 1024, title="Thyme")
        .replace('width="1024" height="1024"', 'width="32" height="32"', 1))
    out(f"icons/hicolor/symbolic/apps/{APP_ID}-symbolic.svg", symbolic(16))
    for s in (16, 22, 24):
        out(f"icons/breeze/{s}/{APP_ID}-symbolic.svg", symbolic(s))
    # Plasma integration icons: the plasmoid and KCM reuse the app icon, notifications use the symbolic mark.
    out(f"icons/plasma/{APP_ID}.plasmoid.svg", svg(app_tile("paper"), 1024, title="Thyme widget"))
    out(f"icons/plasma/{APP_ID}.kcm.svg", svg(app_tile("paper"), 1024, title="Thyme settings"))
    out(f"icons/plasma/{APP_ID}-notification-symbolic.svg", symbolic(16))


# ---------------------------------------------------------------- raster exports
def rsvg(src_rel, dst_rel, w, h=None):
    src, dst = os.path.join(ROOT, src_rel), os.path.join(ROOT, dst_rel)
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    cmd = ["rsvg-convert", "-w", str(w)] + (["-h", str(h)] if h else []) + [src, "-o", dst]
    subprocess.run(cmd, check=True)
    return dst


def optimise(dst):
    subprocess.run(["magick", dst, "-strip", "-define", "png:compression-level=9", dst], check=True)


def build_exports():
    from concurrent.futures import ThreadPoolExecutor
    jobs = [(f"icons/hicolor/{s}x{s}/apps/{APP_ID}.svg" if s <= 32 else f"icons/hicolor/scalable/apps/{APP_ID}.svg",
             f"export/icons/hicolor/{s}x{s}/apps/{APP_ID}.png", s, s)
            for s in (16, 22, 24, 32, 48, 64, 96, 128, 256, 512, 1024)]
    jobs += [(f"mark/{n}.svg", f"export/mark/{n}-512.png", 512, 512)
             for n in ("thyme-mark", "thyme-mark-reversed", "thyme-mark-mono-dark", "thyme-mark-mono-light")]
    jobs += [(f"wordmark/{n}.svg", f"export/wordmark/{n}.png", 1200)
             for n in ("thyme-lockup-horizontal", "thyme-lockup-horizontal-reversed", "thyme-lockup-stacked",
                       "thyme-lockup-stacked-reversed")]
    with ThreadPoolExecutor(6) as pool:
        list(pool.map(lambda j: optimise(rsvg(*j)), jobs))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--font", required=True, help="Bricolage Grotesque variable TTF (OFL)")
    ap.add_argument("--only", nargs="*", help="stages to run: mark wordmark icons glyphs art exports")
    a = ap.parse_args()
    stages = a.only or ["mark", "wordmark", "icons", "glyphs", "art", "exports"]
    if "mark" in stages:
        build_mark()
    if "wordmark" in stages:
        build_wordmark(a.font)
    if "icons" in stages:
        build_icons()
    if "glyphs" in stages:
        import glyphs
        glyphs.build(out)
    if "art" in stages:
        import art
        art.build(a.font)
    if "exports" in stages:
        build_exports()


if __name__ == "__main__":
    main()
