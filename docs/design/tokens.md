# Design tokens: Hearth (default theme)

These are the tokens of the approved Hearth mockups (`docs/design/mockups/Hearth*.dc.html`). Each token maps one-to-one to a property on the QML `Theme` singleton: OKLCH is the source of truth, and hex is what QML consumes. Other themes (Tide, Instrument, StandBy; M3) supply the same token names. See `docs/planning/interview.md` § Theming.

## Colour

Hearth has two widget faces, walnut (dark) and paper (light), plus a lock-screen palette. With "Follow Plasma accent" on, `accent` is replaced by `Kirigami.Theme.highlightColor`, and `accent-ink` is chosen for contrast.

### Walnut (dark)

| Token | OKLCH | Hex |
| --- | --- | --- |
| `surface` (95 % opaque) | `oklch(0.24 0.028 50)` | `#2a1b13` |
| `ink` (card outline) | `oklch(0.16 0.02 45)` | `#150a06` |
| `fg` | `oklch(0.94 0.022 85)` | `#f2eadb` |
| `fg-2` | `oklch(0.83 0.028 80)` | `#d1c6b3` |
| `fg-3` | `oklch(0.73 0.03 75)` | `#b3a593` |
| `line` | `oklch(0.36 0.028 55)` | `#49392f` |
| `track` | `oklch(0.30 0.028 52)` | `#392a21` |
| `chip` | `oklch(0.31 0.028 52)` | `#3c2c23` |
| `accent` | `oklch(0.73 0.13 45)` | `#ea8b60` |
| `accent-text` (accent as text) | `oklch(0.76 0.116 44)` | `#f09a74` |
| `accent-ink` | `oklch(0.20 0.03 45)` | `#21110a` |
| `warn` (overdue, missed) | `oklch(0.76 0.12 18)` | `#f49194` |
| `ok` (done) | `oklch(0.72 0.075 145)` | `#87b188` |
| `cal-work` | `oklch(0.66 0.06 215)` | `#669ca9` |
| `cal-home` | `oklch(0.72 0.075 145)` | `#87b188` |
| `cal-task` | `oklch(0.74 0.11 50)` | `#e3966a` |
| `pin` | `oklch(0.66 0.13 30)` | `#d67161` |

### Paper (light)

| Token | OKLCH | Hex |
| --- | --- | --- |
| `surface` (97 % opaque) | `oklch(0.95 0.025 86)` | `#f6eedc` |
| `ink` | `oklch(0.30 0.035 50)` | `#3c291e` |
| `fg` | `oklch(0.24 0.035 50)` | `#2d1a10` |
| `fg-2` | `oklch(0.38 0.035 55)` | `#513e31` |
| `fg-3` | `oklch(0.47 0.035 60)` | `#6a5647` |
| `line` | `oklch(0.86 0.03 75)` | `#ddcfbc` |
| `track` / `chip` | `oklch(0.90 0.03 80)` | `#e9dcc8` |
| `accent` | `oklch(0.55 0.14 42)` | `#b35025` |
| `accent-text` | `oklch(0.46 0.121 42)` | `#8f3d18` |
| `accent-ink` | `oklch(0.97 0.015 85)` | `#faf5ea` |
| `warn` | `oklch(0.50 0.16 22)` | `#ac3037` |
| `ok` | `oklch(0.52 0.08 145)` | `#4a754c` |
| `cal-work` | `oklch(0.62 0.06 215)` | `#5a909d` |
| `cal-home` | `oklch(0.66 0.08 145)` | `#73a074` |
| `cal-task` | `oklch(0.62 0.13 50)` | `#c36c36` |
| `pin` | `oklch(0.55 0.15 28)` | `#b9473d` |

### Lock screen

Text never goes above L 0.88, to limit burn-in.

| Token | OKLCH | Hex |
| --- | --- | --- |
| `bg-top` → `bg-bottom` (170° linear gradient) | `oklch(0.20 0.03 45)` → `oklch(0.13 0.02 40)` | `#21110a` → `#0e0503` |
| `glow-amber` (38 % alpha, radial) | `oklch(0.40 0.10 55)` | `#6f3600` |
| `glow-sage` (26 % alpha, radial) | `oklch(0.34 0.06 150)` | `#1f4127` |
| `fg` / `fg-2` / `fg-3` / `fg-4` | L 0.88 / 0.78 / 0.68 / 0.58, hue 70–85 | `#ded7c8` / `#c0b6a5` / `#a39684` / `#867867` |
| `accent` | `oklch(0.74 0.13 50)` | `#ec915c` |
| `warn` | `oklch(0.74 0.12 20)` | `#ed8b8b` |
| `ok` | `oklch(0.72 0.075 145)` | `#87b188` |
| `night-clock` (70–80 % opacity) † | `oklch(0.63 0.128 38)` | `#c96a4c` |
| `night-dim` ("Next:", the time) † | `oklch(0.63 0.111 40)` | `#c06f52` |
| `night-hi` (the next step) † | `oklch(0.70 0.102 41)` | `#d68a6e` |
| `aside-opacity` (Ahead beside the morning briefing, no glow behind it) † | 85 % | |
| `line` / `track` | `fg` at 10 % / 7 % alpha | |

† Raised in review pass 3 from the approved mockups' values (`night-clock` `#af583d`, `night-dim` `#89543c`, `night-hi` `#b36b51`, Ahead at 35 %) to meet the contrast rules below. The owner has still to confirm this (board #233).

### Contrast rules

- All text meets WCAG AA against its surface; `fg-3` is the lowest level allowed for text, so the lock's `fg-4` is for marks only.
- `accent` is for fills, lines and marks; accent-coloured text uses `accent-text`. With "Follow Plasma accent" on, it is derived until it reaches 4.5:1.
- Large lock text at night (24 px and up) keeps 3:1 at its reduced opacity. Text on a calendar's own colour is dark or light, whichever reaches 4.5:1.
- State is never conveyed by colour alone. Overdue and missed also get a clock icon or a ring marker; done gets a strike-through; next gets a filled dot.

## Type

| Role | Family | Size / weight (desktop, popup) | Lock size |
| --- | --- | --- | --- |
| Clock, numerals, times | Bricolage Grotesque, tabular figures, `opsz` 96 for the clock | Clock 96 / 300; inline times 13–16 / 400–500 | Clock 140 / 250 |
| UI text | Plasma system font (Noto Sans here); user-overridable | Body 14–15 / 400; titles 16–20 / 600 | Body 16–19; next title 40 / 600 |
| Section label | System font, uppercase, tracking 0.12 em | 13–14 / 600 | 14 / 600 |

- Settings let the user pick any font for clock and UI separately, or use the system font for both.
- Sizes scale with `Kirigami.Theme.defaultFont.pointSize`.

## Space, shape, elevation

| Token | Value |
| --- | --- |
| Spacing scale | 4, 6, 8, 10, 12, 16, 18, 22, 28, 44 px (`Kirigami.Units.smallSpacing` multiples where possible) |
| Card padding | 28 px horizontal, 30 px top, 18 px bottom |
| Radii | card 14, popup 14, chip 13 (pill), button 15–20 (pill), timeline block 6–8, rail 4 |
| Card outline | 1.5 px `ink`, plus a 2 px offset shadow line in `ink` (the "drawn" look) |
| Card shadow | 0 22 50 at `oklch(0.12 0.03 45 / 0.45)`, via QML `MultiEffect` shadow; drop it when GPU-constrained |
| Pin | 14 px circle, `pin` fill, 1.5 px `ink` stroke, centred 7 px above the card edge |

## Motion

The motion personality is **calm and fluid**. All durations scale with Plasma's animation-speed factor (`Kirigami.Units.longDuration` ratio) and with Thyme's own reduce-motion toggle. At zero, moves become 0 ms crossfades.

| Token | Duration | CSS curve (mockups) | QML |
| --- | --- | --- | --- |
| `quick` | 150 ms | `cubic-bezier(.22,1,.36,1)` | `Easing.OutQuint` |
| `standard` | 280 ms | `cubic-bezier(.22,1,.36,1)` | `Easing.OutQuint` |
| `slow` | 450 ms | `cubic-bezier(.22,1,.36,1)` | `Easing.OutQuint` |
| `exit` | 450 ms, 500 ms delay | `cubic-bezier(.64,0,.78,0)` | `Easing.InQuint` |
| `glide` (lock drift) | 1200–1600 ms | `cubic-bezier(.37,0,.63,1)` | `Easing.InOutSine` |
| `fade` (lock fade, night) | 900 ms / 2000 ms | `cubic-bezier(.37,0,.63,1)` | `Easing.InOutSine` |
| `prompt-fade` | 300 ms | `cubic-bezier(.22,1,.36,1)` | `Easing.OutQuint` |
| `breathe` (now dot) | 4 s loop, scale 1 → 1.35 | ease-in-out | `SequentialAnimation` with `Easing.InOutSine` |
| `ambient` (lock glows) | 75 s / 95 s alternate | ease-in-out | `NumberAnimation` with `Easing.InOutSine`, `loops: Animation.Infinite` |

**Choreography:**
- A task completes in two steps: the check fills (`quick`), then the row leaves (`exit`).
- The panel pill swaps between next event and top task every 8 s (`standard`, 4 px rise).
- The lock layout drifts every 2 min (`glide`) and the two monitors swap every 60 min.

## Lock-screen layout parameters

| Parameter | Default |
| --- | --- |
| Drift offsets | ±40 px set, never repeating the last 3 |
| Drift interval | 120 s (configurable 30 s–15 min); style glide or fade |
| Monitor swap | 60 min (Today ↔ Ahead); a single monitor alternates the two views |
| Night mode | Off until the user sets hours. Shows the dim clock plus the next routine item; the background is dimmed by 55 % |
| Prompt fade | Thyme content to opacity 0 in 300 ms when `lockScreenRoot.uiVisible` turns true; optional, and a no-op when that item isn't found |

## Theme slots

A theme supplies the tokens above, plus optional overrides for four QML slots with fixed interfaces:
- `ClockFace { time; compact }`
- `Timeline { model; now; orientation; lane }`
- `TaskRow { task; rank; actions }`
- `LockCluster { snapshot; screenRole }`

Missing slots fall back to Hearth's. The lock screen loads only bundled themes' QML.
