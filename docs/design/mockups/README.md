# Approved mockups

These are interactive design-canvas boards (`.dc.html`, the Claude Design canvas format) from the Phase 4 design rounds. They need the canvas runtime (`support.js`) to render, so view them on the private review canvas. These copies are the reference spec.

**Hearth, the approved default theme:**
- `HearthDesktop.dc.html`: top panel (clock, plus a pill alternating next event and top task), vertical side panel (stacked clock, day rail, task count), and the desktop widget showing **Ahead + the week**, with a Sunday weekly-review variant.
- `HearthPopup.dc.html`: the panel popup (Today timeline, mini month, ranked tasks with complete and snooze) and the hover tooltip.
- `HearthStates.dc.html`: Today-view states: busy, empty day, overdue pile-up, offline or stale with sign-in needed.
- `HearthLockDual.dc.html`: the lock screen. Today on one monitor and Ahead on the other, in idle, prompt, night and morning modes.
- `HearthLock.dc.html`: the earlier single-monitor lock study, superseded by `HearthLockDual`.

**Future themes (M3), round-1 directions kept as slot specs:** `Main.dc.html` and `TideLock.dc.html` (Tide), `Instrument*.dc.html`, `Standby*.dc.html`.

Sample data is fictional. The real-wallpaper backdrop used during review is replaced by a plain gradient. Tokens: `docs/design/tokens.md`.
