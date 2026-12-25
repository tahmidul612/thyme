# Brand: open questions

These are the round-1 questions, kept for the record. The answers chosen so far, and what still needs the owner, are in "Round 2 status" below.

Review page for round 1: <https://claude.ai/artifact/1JaAFxATmysU5bhKyKLC6a> (private to the owner).

## 1. Which mark should be refined?

Each concept joins a thyme sprig with one way of telling time. Each was drawn on a 16 px grid first.

| Concept | Idea | Works | Watch |
| --- | --- | --- | --- |
| **A · Sprig hand** | A clock face; the minute hand is a sprig and the hour hand carries the accent | Clearest time signal at 16 px | Closest to a generic clock icon; the sprig only shows from 22 px up |
| **B · Leaf glass** | An hourglass whose two bulbs are leaves meeting at the waist; the upper leaf is open (time still to come) | The most ownable silhouette; still reads as an hourglass at 16 px | The open leaf blurs at 16 px; an hourglass hints at countdowns, which is less calm |
| **C · Sundial** | A sprig stands as the gnomon under the arc of the day | The warmest idea | Reads as a gauge at 16 px; the weakest at panel sizes |
| **D · Day rail** | The stem is the side-panel day rail; leaf pairs are the hours and a now-line crosses it | Ties straight to the vertical day rail | Reads as a plant before it reads as time; a bar across a stem can look like a cross |

**Recommendation: B · Leaf glass.** Round 2 would soften the countdown feel and hand-tune a 16 px cut in which both leaves are filled.

## 2. What form should the full-colour app icon take?

- **Pinned card (recommended):** a cream tile (light) or walnut tile (dark) with an ink outline, a hard offset shadow and a terracotta pin, so the icon and the Hearth widget read as one object. The pin and shadow are dropped at 16 and 22 px.
- **Mark only:** the coloured mark on transparent, like many Breeze app icons. It is lighter but less tied to Hearth.

## 3. Smaller decisions (defaults chosen; override if needed)

- **Committed SVGs use hex colours, not OKLCH.** Qt's SVG renderer doesn't support `oklch()`, CSS variables, masks or filters. `brand.md` will list both values. All brand tokens fall inside sRGB.
- **Symbolic icons follow Breeze:** a 16 px viewBox, `fill:currentColor` and the `ColorScheme-Text` class, copied from the installed Breeze icons. Small sizes get hand-tuned cuts with strokes aligned to the pixel grid.
- **The wordmark is outlined from Bricolage Grotesque (OFL)**, so the committed SVGs don't depend on an installed font. The OFL notice goes in `brand.md`.
- **No mark is built on the letter T**, so the system survives a rename.

## Round 3: the owner chose the mark

The owner turned down Day leaf and picked **Turning leaves**, in its dusk colours, from a new set of 50 sketches. It replaces Day leaf everywhere, and the rest of the kit was rebuilt from it: the palette, the leaf field, the banners and the illustrations. The owner also confirmed the cream tile for the app icon. They also confirmed the tagline, and a widget and lock screen in the same colours.

## Round 2 status: finished; its mark was replaced in round 3

Open `review.html` in a browser to see everything. `brand.md` holds the rules, the colours and where each file goes.

Decisions taken by the driver session while the owner was away. The owner can confirm or reverse each one:

- **Mark (replaced in round 3):** 1 · Day leaf, from the six round-2 directions. It was refined so it no longer reads as a coffee bean or Pac-Man: a round day half, an angled off-centre gap ("now") and a pointed leaf half whose tip overshoots the day circle. This answers question 1.
- **App icon:** a cream tile with a soft gradient, terracotta day and sage leaf. A walnut tile exists as an alternative. This answers question 2.
- **Wordmark:** Bricolage Grotesque, weight 500, display optical size, −1.5 % tracking, outlined.
- **Tagline on the banners:** "Tend your time.", taken from the README.

Every item in the `BRIEF-round2.md` checklist exists, and `src/check.py` passes. Still open:

- The GitHub social preview has to be uploaded by hand, and the store art waits for a KDE Store listing (`brand.md` § Not in use yet).
- No official KDE Store image sizes were found; the banner and cover use the brief's fallback sizes.
- `review.html` is written by hand and has the glyphs inlined, so update it when a glyph changes.
