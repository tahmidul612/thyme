#!/usr/bin/env bash
# Extracts the texts to translate. KDE's scripts set XGETTEXT and podir.
# shellcheck disable=SC2154,SC2086
find . \( -name '*.cpp' -o -name '*.qml' \) -print0 | xargs -0 $XGETTEXT -o "$podir/kcm_thyme.pot"
