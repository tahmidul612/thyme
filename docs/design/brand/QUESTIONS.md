# Brand: open questions

These questions are waiting on the owner. Nothing else in `docs/design/brand/` is final until they are answered.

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
