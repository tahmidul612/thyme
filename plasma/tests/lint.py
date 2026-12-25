#!/usr/bin/env python3
"""Strict qmllint gate: any warning fails, except a short, named allowlist.

usage: lint.py DIR   (lints every .qml under DIR, run from that DIR)
"""
import json
import os
import re
import subprocess
import sys

QMLLINT = "/usr/lib/qt6/bin/qmllint"

# (warning id, file regex, accessed name or message regex, why)
ALLOW = [
    ("unqualified", r".*", r"^i18n[cp]?$", "Plasma injects i18n() into applet QML at runtime"),
    ("import", r"(^|/)Theme\.qml$", r"not declared as singleton", "qmldir does declare it; qmllint misses implicit dir imports"),
    ("missing-property", r"^\./main\.qml$", r"\"(ready|wallpaperRoot)\"", "lock root reads the Loader item dynamically"),
    ("missing-property", r".*", r"\"screens\" not found on type \"QQmlApplication\"", "Qt.application.screens exists; qmllint lacks the type"),
    ("unqualified", r".*", r"^kcm$", "KCMUtils gives the module's object to its QML as `kcm`"),
    ("unqualified", r"^\./config\.qml$", r"^parentLayout$", "the Plasma config dialog injects parentLayout"),
]


def main():
    root = sys.argv[1]
    os.chdir(root)
    files = sorted(os.path.join(dp, f) for dp, _, fs in os.walk(".") for f in fs if f.endswith(".qml"))
    out = subprocess.run([QMLLINT, "-I", "/usr/lib/qt6/qml", "--json", "-", *files],
                         capture_output=True, text=True).stdout
    bad = 0
    for f in json.loads(out)["files"]:
        name = "./" + os.path.relpath(f["filename"])
        src = open(f["filename"], encoding="utf-8").read().split("\n")
        for w in f["warnings"]:
            if w.get("type") == "info":
                continue
            token = ""
            if "line" in w and "column" in w:
                m = re.match(r"[A-Za-z_]\w*", src[w["line"] - 1][w["column"] - 1:])
                token = m.group(0) if m else ""
            subject = token if w.get("id") == "unqualified" else w.get("message", "")
            if any(w.get("id") == i and re.search(fr, name) and re.search(sr, subject) for i, fr, sr, _ in ALLOW):
                continue
            bad += 1
            print(f"qmllint: {name}:{w.get('line', '?')}: [{w.get('id')}] {w.get('message')}", file=sys.stderr)
    print(f"qmllint {root}: {len(files)} files, {bad} unallowed warnings")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
