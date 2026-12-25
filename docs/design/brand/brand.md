# Thyme brand sheet

How the Thyme identity looks, what it means and which file to use where. Open `review.html` in a browser to see every asset in context. Open decisions are in `QUESTIONS.md`; UI tokens live in `docs/design/tokens.md`.

## The mark: Turning leaves

Four identical leaves in two opposite pairs, turned around a stem that is left as clear space. That is how thyme grows, seen from above, and it turns the way hours go round a day, with no clock face. The colours run through dusk, from amber through rose to plum. It is not built on a letter, so it survives a rename.

- **Clear space:** 2 × the gap in the middle, on every side (`mark/thyme-mark-spec.svg`).
- **Two cuts:** the master, with gradients, from 48 px up; the small cut, in flat colours with a wider gap, from 16 to 32 px. Never go below 16 px.
- **On a panel:** the 16–24 px app icon has no tile, so its plums are lighter and show on light and dark panels.
- **Lockup:** no narrower than 96 px. Below that, use the mark alone.

| Need | File |
| --- | --- |
| Full colour, light background | `mark/thyme-mark.svg` |
| On walnut | `mark/thyme-mark-reversed.svg` |
| One flat colour per leaf (print, stickers) | `mark/thyme-mark-flat.svg` |
| One colour | `mark/thyme-mark-mono-dark.svg`, `-mono-light.svg`, `-currentcolor.svg` |
| 16–32 px | `mark/thyme-mark-small.svg`, `-small-mono.svg` |
| Wordmark and lockups | `wordmark/` (`-light` and `-reversed` are for dark backgrounds) |

## Colour

OKLCH is the source of truth. The SVGs use hex, because Qt's SVG renderer has no `oklch()`.

| Token | OKLCH | Hex | Use |
| --- | --- | --- | --- |
| Terracotta | `oklch(0.55 0.14 42)` | `#b35025` | UI accent on light |
| Terracotta, dark face | `oklch(0.73 0.13 45)` | `#ea8b60` | UI accent on walnut |
| Deep sage | `oklch(0.52 0.08 145)` | `#4a754c` | Second UI colour on light |
| Sage | `oklch(0.72 0.075 145)` | `#87b188` | Second UI colour on walnut |
| Bottle teal | `oklch(0.66 0.06 215)` | `#669ca9` | Third colour, in the UI only |
| Walnut | `oklch(0.24 0.028 50)` | `#2a1b13` | Dark background |
| Paper | `oklch(0.95 0.025 86)` | `#f6eedc` | Light background |
| Ink | `oklch(0.16 0.02 45)` | `#150a06` | Outline, mono mark |

Brand-only gradient stops, first to last:

| Part | On paper | On walnut |
| --- | --- | --- |
| Illustrations, day | `oklch(0.62 0.14 48)` `#c86830` → `oklch(0.50 0.14 38)` `#a33f1e` | `oklch(0.80 0.11 58)` `#f3ac75` → `oklch(0.66 0.14 40)` `#d8714c` |
| Illustrations, leaf | `oklch(0.62 0.085 140)` `#6a9362` → `oklch(0.46 0.08 150)` `#346440` | `oklch(0.82 0.07 140)` `#add0a5` → `oklch(0.66 0.08 150)` `#6ea078` |
| Tile | `oklch(0.97 0.018 86)` `#faf5e8` → `oklch(0.915 0.032 80)` `#eee1cc` | `oklch(0.29 0.032 52)` `#38271c` → `oklch(0.18 0.024 45)` `#1a0e09` |

The mark has its own dusk colours, set as hex in `src/build.py`. Each gradient runs from the middle to the tip. The interface and its illustrations stay terracotta and sage.

| Leaf | On paper | On walnut | Small, on paper | Small, on walnut | Panel icon |
| --- | --- | --- | --- | --- | --- |
| Upper right | `#c9546a` → `#f0a050` | `#dd6b7c` → `#f7b468` | `#e08a48` | `#f3a75f` | `#d47a36` |
| Lower right | `#2e1530` → `#5b2d56` | `#7d4a7a` → `#b07aa8` | `#3f1d3d` | `#a26b9c` | `#8d5a9c` |
| Lower left | `#e8934a` → `#c9546a` | `#f3a75f` → `#dd6b7c` | `#c9546a` | `#e27686` | `#d4586f` |
| Upper left | `#a8476a` → `#4b2446` | `#d0668a` → `#93588c` | `#7d3860` | `#c06a94` | `#a9487f` |

## Type

- **Bricolage Grotesque** (SIL Open Font License 1.1) for the wordmark, headlines, the clock and numerals. The wordmark is weight 500, optical size 96, tracking −1.5 %. Text in the SVGs is outlined, so no font is needed to view them.
- **The system font** (Noto Sans on a stock Plasma) for UI text.
- The font file and its licence are in `plasma/common/fonts/`.

## Voice

Plain and brief. The tagline is **"Tend your time."**, and the line under it is "Your tasks, calendars and routines, in view on KDE Plasma 6." Claim only what the current release does.

## Do and don't

| Do | Don't |
| --- | --- |
| Keep the four leaves in their colours and order | Recolour the leaves, or give the mark the UI colours |
| Use the reversed mark on walnut or dark photos | Put the light-background mark on a dark surface |
| Keep the middle clear, so the background shows through | Draw a stem, or join the leaves |
| Use the small cut at 32 px and below | Shrink the master |
| Let a banner crop the mark at its edge | Rotate, mirror or stretch it, or add a clock face |

## What goes where

`ID` stands for `io.github.tahmidul612.thyme`. The scripts copy these files from this folder, so a rebuilt asset reaches the packages at the next staging or install.

### In use

| Asset | Where it goes | Wired by |
| --- | --- | --- |
| `icons/hicolor/{16x16,22x22,24x24,32x32,scalable}/apps/ID.svg`, `symbolic/apps/ID-symbolic.svg` | `~/.local/share/icons/hicolor/<same path>` | `scripts/install-plasma-dev.sh`, which also removes them on `--uninstall` |
| The icon name `ID` | `"Icon"` in both staged `metadata.json` files | `plasma/stage.sh --themed-icon`, for installs that also place the icon. Otherwise the stock `view-calendar-day` stays |
| `glyphs/{16,22}/` for **settings, offline, secrets-locked and snooze** | `contents/ui/Glyphs.js` in the widget package | `plasma/stage.sh`, through `plasma/glyphs.py` |
| `illustrations/*-{paper,walnut}.svg` | `contents/images/` in the widget package | `plasma/stage.sh`; shown by `Illustration.qml` |
| `previews/plasmoid-512.png` | `contents/screenshot.png` in the widget package, where the widget explorer looks for it. It is shown as a 128 px square | `plasma/stage.sh` |
| `previews/lock-preview-1920x1080.png`, `lock-thumbnail-400x250.png` | `contents/images/` in the lock-screen package | `plasma/stage.sh` |
| `banners/readme-header-{paper,walnut}.png` | Top of `README.md`, following the reader's colour scheme | `README.md` |

- **Glyphs are drawn as shapes.** `Icon.qml` paints the filled paths itself, so a glyph needs neither an installed icon nor shader support. `plasma/glyphs.py` accepts only plain filled paths. To use another glyph, add its name to the `glyphs.py` line in `plasma/stage.sh`. The other 16 are ready but unused; the widget's remaining icons are stroke paths in `Icons.js`.
- **Lock-screen previews are passive files.** No QML may load them or any other brand file, and `scripts/check-lockscreen.sh` enforces that.

### Not in use yet

| Asset | Meant for |
| --- | --- |
| `banners/github-social-1280x640.png` | GitHub → Settings → Social preview (set by hand) |
| `export/icons/hicolor/512x512/apps/ID.png` | KDE Store product logo |
| `banners/store-banner-1920x1080.png`, `previews/*` | KDE Store gallery |
| `banners/store-cover-800x400.png` | Announcements and link cards |
| `icons/plasma/ID-notification-symbolic.svg` | Notification icon |
| `icons/plasma/ID.plasmoid.svg`, `ID.kcm.svg` | Copies of the app icon, if the widget or settings page needs a name of its own |
| `icons/breeze/{16,22,24}/ID-symbolic.svg` | An upstream Breeze submission |
| `export/icons/hicolor/<size>x<size>/apps/ID.png`, 48 px and up | Systems without an SVG icon loader |
| `icons/hicolor/scalable/apps/ID-dark.svg` | The walnut version of the app icon |
| `favicon/*` | Root of a future site |
| `icons/ios`, `icons/android`, `icons/desktop` | Future apps |

**KDE Store sizes:** no official page was found. A 2021 post on the store's forum gives a square logo (up to 2000 × 2000, 2 MB) and up to five 16:9 gallery pictures (5 MB). The 800 × 400 cover is the brief's own size.

## Platform notes

- **iOS:** 1024 px, opaque and square. The system rounds the corners. The dark version is the same drawing on walnut.
- **Android:** 432 px layers (108 dp). The mark stays inside the 264 px (66 dp) safe circle, and the monochrome layer is for themed icons.
- **macOS and Windows:** an 824 px tile centred on a 1024 px canvas.
- **Symbolic icons and glyphs** use `currentColor` and the Breeze `ColorScheme-Text` class, so Plasma recolours them.

## Previews

The UI in `previews/` and in the banners is the shipped QML, rendered offscreen from the fixtures in `plasma/dev/fixtures/`. Every name, task and event in them is invented.

## Build and check

```sh
python3 docs/design/brand/src/build.py --font plasma/common/fonts/BricolageGrotesque.ttf
python3 docs/design/brand/src/check.py
```

The build needs Python with fontTools and PyQt6, `rsvg-convert`, ImageMagick, `optipng`, `pngquant`, and Qt 6's `qml` in `/usr/lib/qt6/bin`. Add `--only mark wordmark icons glyphs art exports` with the stages you want. `check.py` fails if an asset is missing, over 512 KB, the wrong size, unreadable by Qt, or uses text, filters, masks, embedded images or `oklch()`. Edit the generators in `src/`, not the generated files.
