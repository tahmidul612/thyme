# Brand brief, round 2: abstract and artful

From the driver session, on the owner's instruction. The owner is away; the driver picks the concept from this round. You don't need the owner's choice. Questions go to the driver (`SendMessage`), never to the owner.

## Why round 1 doesn't fit

Round 1 (a sprig hand, leaf glass, a sundial, a day rail) is competent and well tested at 16 px, but it is **literal clip-art**: a clock with a leaf on it. The owner's taste, shown across a long naming process, points the other way:

| Liked | Why |
| --- | --- |
| **Obsidian** | A cool, dark, abstract *material*, not a picture of a note |
| **Linear** | One distilled idea, geometric, with a quiet meaning (straight lines, steady progress) |
| **Notion** | Wordplay: a note and an idea |
| **Slate** | Short, cool, calm (rejected only because the meaning didn't fit) |
| **Tendly**, **Thyme** | Tending, gardens, a herb that sounds like *time* |

| Rejected every time | Examples |
| --- | --- |
| Literal or basic | Tide, Chime, Dial, Hand, Bell |
| Complicated or ornate | Lodestone, Astrolabe |
| Generic metaphors | Nautical, paths |

So the mark should feel like **Obsidian, Linear and Notion marks**:
- abstract, aesthetic, a little artsy;
- calm, cool, warm;
- **holding the thyme/time double meaning without drawing a clock, an hourglass or a literal sprig.**

## Explore 5–6 abstract directions (examples, not requirements)

- **Leaf as an arc of the day:** a single thyme leaf built from two arcs (sunrise and sunset curves); its midrib is the "now" line.
- **Whorl:** thyme leaves grow in opposite pairs around the stem. Seen from above, the pairs form a rosette of rotating petals, which reads as cycles and hours without numerals. Overlapping translucent petals, maybe 12, are subtle.
- **Growth rings:** concentric, slightly irregular rings (time accumulating, as in a tree) whose outer contour is a leaf.
- **Negative space:** a calm disc (the day) with a leaf-shaped cut, or a leaf whose negative space forms a crescent or arc.
- **Gesture:** one brush-like stroke that is both a leaf and a sweeping hand. Hand-made, matching the Hearth "inked" look.
- **Material:** a smooth, stone-like pebble form (the Obsidian and Slate feel) with a leaf vein etched in, a quiet object you keep on your desk.

The colour, texture and depth are yours to push for the **full-colour app icon and brand art**: soft gradients, layered translucency, grain, an inked edge. The **monochrome mark** must still reduce to one clean silhouette. Use the Hearth palette (`docs/design/tokens.md`: terracotta, sage, bottle teal, walnut, paper, ink) and add a couple of brand-only tones if needed.

## How to draw

- **Draw large first.** Author each master on a 1024 × 1024 canvas in hand-written SVG with real detail.
- **Rasterise and look at it.** Use `rsvg-convert`, `inkscape --export-type=png` or `magick`. Look at the ONGs with the Read tool at full size and at downscales (512, 256, 128, 64, 48, 32, 24, 22, 16).
- **Small sizes are separate designs.** Hand-simplify 16, 22 and 24 px cuts rather than shrinking the master. Show all of it on the review page.
- **The symbolic icon is a separate, simplified silhouette:** Breeze style, `currentColor`.
- Your earlier technical decisions stand: hex in committed SVGs (Qt's SVG renderer has no `oklch()`); outlined Bricolage Grotesque wordmark (OFL); nothing built on the letter T.

## Process

1. Publish a round-2 page (a new section on your existing artifact is fine): 5–6 directions, each shown as the app icon (light and dark contexts), the mono mark, the 16/22/32 px panel strips and a wordmark lockup.
2. Message the driver "branding round 2 ready <url>". The driver picks one (or asks for a merge of two) and replies.
3. Refine the pick, then generate **every asset below**.

## Asset checklist (all required)

Put everything under `docs/design/brand/`. Keep the masters and the generator scripts; raster exports go under `export/`.

1. **Mark:**
   - the master SVG (1024);
   - full-colour, mono-dark and mono-light versions;
   - reversed (on walnut);
   - clear-space and minimum-size spec.
2. **Wordmark** "Thyme" (outlined) and **lockups:** horizontal, stacked, mark-only.
3. **App icon (KDE hicolor):**
   - `apps/scalable/io.github.tahmidul612.thyme.svg`;
   - hand-tuned `16`, `22`, `24`, `32`;
   - PNG exports at `16, 22, 24, 32, 48, 64, 96, 128, 256, 512, 1024` in an `icons/hicolor/<size>x<size>/apps/` tree;
   - `install` notes.
4. **Symbolic icons:**
   - `io.github.tahmidul612.thyme-symbolic.svg` (16, plus 22 and 24 variants);
   - **plasmoid**, **KCM** and **notification** icons (they may reuse the mark).
5. **UI glyph set** (symbolic, 16/22, one stroke family): task, done, routine, event, busy (work), overdue/missed, next, snooze, join (video), catch-up, weekly review, someday, bin/collection day, sync, offline, secrets locked, sign-in needed, settings, night, morning.
6. **Lock-screen wallpaper package preview** (`contents/images/` preview at 1920×1080 and a 400×250 thumbnail) and the **plasmoid preview** image for the widget explorer.
7. **README header** (1600×400) and **GitHub social preview** (1280×640); a **KDE Store banner and cover** (Store sizes: check the current KDE Store docs, fallback 1920×1080 and 800×400); **favicon** set (32, 180, `.ico`, SVG) for a future site.
8. **Future app icons** (prepared, not shipped yet):
   - iOS 1024 master;
   - Android adaptive icon (foreground and background layers, 432 px, safe zone respected) plus a monochrome layer;
   - a macOS/Windows-style 1024 rounded tile.
9. **Empty-state and onboarding art:** 3 small calm illustrations in the brand style (nothing left today, offline, getting started), SVG, for the popup and the future app.
10. **Brand sheet:**
    - `brand.md` (tokens in OKLCH plus hex, type pairing, the mark's meaning, do/don't, usage);
    - the review page showing every asset in context: panel strips, the Hearth card, the lock screen, the KDE Store mock.

Commit on `chore/branding` in logical steps (`docs(brand): …`, AI attribution trailer). Don't push. When everything on the checklist exists and renders, message the driver "branding done <commit>".
