#!/usr/bin/env python3
"""Check that every brand asset exists, parses, renders and keeps the SVG rules.

Usage: python3 docs/design/brand/src/check.py     (needs PyQt6; exit 0 = all good)
"""
import glob
import os
import re
import sys
import xml.etree.ElementTree as ET

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
from PyQt6.QtGui import QImage  # noqa: E402

from build import APP_ID, ROOT  # noqa: E402
from glyphs import NAMES  # noqa: E402
from qtpath import qt_render  # noqa: E402

MAX = 512 * 1024  # the check-added-large-files hook
HICOLOR = (16, 22, 24, 32, 48, 64, 96, 128, 256, 512, 1024)
CURRENT = {f"glyphs/{s}/thyme-{n}-symbolic.svg" for s in (16, 22) for n in NAMES} | {
    f"icons/breeze/{s}/{APP_ID}-symbolic.svg" for s in (16, 22, 24)} | {
    f"icons/hicolor/symbolic/apps/{APP_ID}-symbolic.svg", f"icons/plasma/{APP_ID}-notification-symbolic.svg"}
FACES = ("paper", "walnut")
TAGS = ("light", "dark")

SVGS = CURRENT | {f"mark/thyme-mark{s}.svg" for s in (
    "", "-flat", "-mono-dark", "-mono-light", "-currentcolor", "-reversed", "-small", "-small-mono", "-spec")} | {
    f"wordmark/thyme-{n}.svg" for n in (
        "wordmark", "wordmark-light", "wordmark-currentcolor", "lockup-horizontal", "lockup-horizontal-reversed",
        "lockup-stacked", "lockup-stacked-reversed")} | {
    f"icons/hicolor/{s}x{s}/apps/{APP_ID}.svg" for s in (16, 22, 24, 32)} | {
    f"icons/hicolor/scalable/apps/{APP_ID}{s}.svg" for s in ("", "-dark")} | {
    f"icons/plasma/{APP_ID}.{s}.svg" for s in ("plasmoid", "kcm")} | {
    f"icons/android/ic_launcher_{n}.svg" for n in ("background", "foreground", "monochrome")} | {
    f"icons/ios/thyme-ios{s}-1024.svg" for s in ("", "-dark")} | {
    f"illustrations/{n}-{t}.svg" for n in ("nothing-left", "offline", "getting-started") for t in FACES} | {
    f"{n}-{t}.svg" for n in ("banners/readme-header", "pattern/thyme-field") for t in TAGS} | {
    "banners/store-cover-800x400.svg", "icons/desktop/thyme-tile-1024.svg", "favicon/favicon.svg", "glyphs/contact-sheet.svg"}

PNGS = {f"export/icons/hicolor/{s}x{s}/apps/{APP_ID}.png": (s, s) for s in HICOLOR}
PNGS |= {f"export/mark/thyme-mark{s}-512.png": (512, 512) for s in ("", "-reversed", "-mono-dark", "-mono-light")}
PNGS |= {f"export/wordmark/thyme-lockup-{n}.png": None for n in ("horizontal", "horizontal-reversed", "stacked", "stacked-reversed")}
PNGS |= {f"icons/android/ic_launcher_{n}.png": (432, 432) for n in ("background", "foreground", "monochrome")}
PNGS |= {f"banners/readme-header-{t}.png": (1600, 400) for t in TAGS}
PNGS |= {f"previews/{n}-{t}.png": None for n in ("widget", "popup") for t in FACES}
PNGS |= {
    "banners/github-social-1280x640.png": (1280, 640), "banners/store-banner-1920x1080.png": (1920, 1080),
    "banners/store-cover-800x400.png": (800, 400), "previews/lock-preview-1920x1080.png": (1920, 1080),
    "previews/lock-thumbnail-400x250.png": (400, 250), "previews/plasmoid-512.png": (512, 512), "previews/panel.png": None,
    "icons/ios/thyme-ios-1024.png": (1024, 1024), "icons/ios/thyme-ios-dark-1024.png": (1024, 1024),
    "icons/desktop/thyme-tile-1024.png": (1024, 1024), "favicon/favicon-32.png": (32, 32),
    "favicon/apple-touch-icon-180.png": (180, 180)}
OPAQUE = {"icons/ios/thyme-ios-1024.png", "icons/ios/thyme-ios-dark-1024.png", "favicon/apple-touch-icon-180.png"}
OTHER = {"brand.md", "review.html", "favicon/favicon.ico"}
BANNED = re.compile(r"<(text|image|filter|mask|clipPath|foreignObject|script|use)\b|oklch\(|var\(|https?://(?!www\.w3\.org/2000/svg)")


def ink(img):
    """Share of sampled pixels that are not transparent."""
    w, h = img.width(), img.height()
    pts = [(x, y) for x in range(0, w, max(1, w // 64)) for y in range(0, h, max(1, h // 64))]
    return sum(img.pixelColor(x, y).alpha() > 40 for x, y in pts) / len(pts)


def main():
    bad = []
    tmp = os.path.join(os.environ.get("TMPDIR", "/tmp"), f"thyme-brand-check-{os.getpid()}.png")
    for rel in sorted(SVGS | set(PNGS) | OTHER):
        path = os.path.join(ROOT, rel)
        if not os.path.isfile(path):
            bad.append(f"missing: {rel}")
        elif os.path.getsize(path) > MAX:
            bad.append(f"over 512 KB: {rel}")
    found = {os.path.relpath(p, ROOT) for e in ("svg", "png") for p in glob.glob(f"{ROOT}/**/*.{e}", recursive=True)}
    bad += [f"not on the checklist: {rel}" for rel in sorted(found - SVGS - set(PNGS))]
    for rel in sorted(SVGS & found):
        with open(os.path.join(ROOT, rel), encoding="utf-8") as fh:
            src = fh.read()
        try:
            root = ET.fromstring(src)
        except ET.ParseError as err:
            bad.append(f"does not parse: {rel}: {err}")
            continue
        if not root.get("viewBox"):
            bad.append(f"no viewBox: {rel}")
        hit = BANNED.search(src)
        if hit:
            bad.append(f"banned construct {hit.group(0)!r}: {rel}")
        if rel in CURRENT and ("currentColor" not in src or "ColorScheme-Text" not in src):
            bad.append(f"does not follow the Plasma colour scheme: {rel}")
        if not qt_render(src.encode(), 128, tmp):
            bad.append(f"Qt cannot render: {rel}")
        elif ink(QImage(tmp)) < 0.02:
            bad.append(f"renders empty in Qt: {rel}")
    for rel, size in PNGS.items():
        if rel not in found:
            continue
        img = QImage(os.path.join(ROOT, rel))
        if img.isNull():
            bad.append(f"unreadable: {rel}")
        elif size and (img.width(), img.height()) != size:
            bad.append(f"size {img.width()}x{img.height()}, want {size[0]}x{size[1]}: {rel}")
        elif rel in OPAQUE and img.hasAlphaChannel():
            bad.append(f"must be opaque: {rel}")
    if os.path.exists(tmp):
        os.remove(tmp)
    if bad:
        print("\n".join(bad))
        return 1
    print(f"ok: {len(SVGS)} SVG, {len(PNGS)} PNG, {len(OTHER)} other files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
