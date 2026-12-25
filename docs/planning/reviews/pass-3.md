# Review passes 2 and 3 for the Plasma front-ends

Branch `bugfix/pass-2-plasma`, from `1f749ad`. Covers QML robustness (pass 2) and UX, design fidelity and accessibility (pass 3). Everything listed as fixed is fixed on this branch.

**Counts:** critical 0 · high 8 · medium 11 · low 8. All fixed except the open points at the end. No security invariant was broken; three lock-screen defaults were made safer (M1, M2, M11).

**Method:**
- `AgendaClient` and the lock's `Agenda` ran on a private bus (`scripts/test-bus.conf`) against `mock_thymed.py`, which can now misbehave on request (`--fault`, and the test-only `Mock1` interface), and against `thymed --demo`.
- Every view was rendered offscreen, in walnut and paper, for normal, waiting, empty, long-title, crowded, stale, signed-out and 1.5× font days (`plasma/dev/Scenarios.js`), and compared with the Hearth mockups. The mockups were rendered in headless Chromium with a small stand-in for the canvas runtime (not committed).
- Contrast was computed from the tokens with the WCAG formula, with translucent surfaces placed over black and over white.
- The new tests were also run on the old code, to check that they fail there. Some fail there because the function or property they test did not exist.

## High

| # | Finding | Evidence | Fix |
| --- | --- | --- | --- |
| H1 | A failed Complete, Snooze, Join, Catch up or Sync was never shown. On a D-Bus error the row also stayed struck through and left the list, so an undone task looked done. | `call()` dropped errors; `complete()` ran its callback only on a reply | Every action reports back. The row returns, and a notice names the task and says what happened. |
| H2 | A slow "no" came after the row had left (0.95 s), so the task stayed hidden until the next poll. | `test_late_refusal_brings_the_row_back` | Row state lives in the list, keyed by task and pending call, not in the delegate. |
| H3 | Before the first payload, or when it was malformed, the popup said "Nothing left today" and the desktop card was blank. | Renders of waiting and empty were the same image | "Getting your day…", "Thyme isn't answering" and "Thyme and this widget don't match" states, with the command to run. |
| H4 | A daemon that keeps its bus name but stops answering left the old day on screen as "Updated 1 min ago" for ever. | `tst_hang.qml` | The day stays, marked "Not answering · updated N min ago". The client retries after 5, 10, 20 s, up to 60 s. |
| H5 | With an all-day event and "Offline" in the header, the popup content grew wider than the popup. Settings, snooze, Catch up and the month arrows were cut off. | Settings button at x = 783 in a 780 px popup | The all-day chip gives way first. A test checks that every control is inside the popup. |
| H6 | Wrong-typed payloads (`ranked: "x"`, `null` entries, bad colours) threw `TypeError`s inside bindings and blanked parts of the views. | `--fault wrongtypes` | `Util.normalizeDay` and `normalizeAhead` check each payload once. Bad entries are dropped; a payload that isn't a day keeps the last good one. |
| H7 | Text on dark calendar colours was unreadable (dark ink on, for example, navy), in the popup and on the lock. | Crowded-day renders | Ink is chosen by contrast (`inkOn`), always at least 4.5:1. |
| H8 | At 1.5× fonts the popup and card overlapped: week strip over the routine line, "missed" under Catch up, times over markers. | Large-font renders | Sizes follow the font scale. The popup scrolls when the screen is too short, and follows the keyboard focus. |

## Medium

| # | Finding | Fix |
| --- | --- | --- |
| M1 | The lock showed titles unless `titles` was exactly `false`, so a missing or odd value leaked them. | Titles need an explicit `titles: true`. |
| M2 | An unknown lock `state` rendered as the full day. | It renders as the quiet clock. |
| M3 | The daemon's minimal fallback snapshot (no day in it) rendered as "Free for the rest of the day". | No claim is made without a timeline. One old test expected the claim; it now checks the opposite. |
| M4 | Contrast below AA: paper accent text 3.6–4.5, past blocks 1.9–3.0, other-month days 2.5–3.4, stale timeline 3.7–4.4 on paper, lock `fg-4` text 3.5–4.3, night view 2.1–2.9, morning Ahead 1.5–2.6. | See "Contrast" below. |
| M5 | Accents, overdue marks and the day rail used the card's face on the panel: 2.0–2.2 for walnut on a light panel, 2.4–3.0 for paper on a dark one. | Panel marks follow the panel's brightness. |
| M6 | The desktop card showed neither stale data nor account trouble, and had no empty state. | Sync chip, account notice, and "Nothing planned" per day. |
| M7 | The lock's Ahead and morning views didn't show staleness. | "Not synced recently" in each. |
| M8 | In a crowded lock lane, three or more overlapping blocks were drawn over each other, and close routine steps piled up. | As many columns as needed. Close steps share a row: the two most relevant, and "+N". |
| M9 | Each 60 s poll rebuilt the task rows: it closed open snooze chips and dropped keyboard focus. The daemon's update also cut the completion animation short. | Lists are compared before they are replaced, and wait for a leaving row. |
| M10 | A late reply could overwrite a newer one, and a reply from a stopped daemon counted for its successor. | Requests are numbered per daemon session, and per request on the lock. |
| M11 | If the daemon died, the lock went on showing yesterday's day as today after midnight. | After midnight, with nothing fresh for 15 min, it falls back to the gradient and clock. It also refetches after sleep, and retries after 10 s rather than 5 min. |

## Low

| # | Finding | Fix |
| --- | --- | --- |
| L1 | The keyboard could not see focus on the check ring or on Join; Enter depended on the platform theme; Escape closed the whole popup with snooze chips open; focus was lost when a task left. | Focus ring on every control, Enter works, Escape closes the chips first, and the next task takes the focus. |
| L2 | Icon-only buttons had no visible label. | Tooltips on hover and on focus. |
| L3 | Screen readers heard "✓ ✗", no "overdue" and no "past", and stale tasks while the daemon was stopped. | Words instead of symbols, and a status name for the panel button. |
| L4 | Long waits read "in 320 min" and "updated 1500 min ago". | "in 5 h 20", "updated 25 h ago". |
| L5 | `MultiEffect` draws nothing without shader support, which took the card's ink line with it. | The ink line is drawn separately. Stale colours are computed, not an effect. |
| L6 | Baselines of numerals and text didn't line up; lock Ahead rows were looser than the mockup. | Aligned to baselines; row spacing matches. |
| L7 | The tooltip had no maximum width; a three-digit task count was cut off on a 30 px panel; text overflowed a 24 px panel at large fonts. | Wrapped, "99+", and sizes capped by the panel. |
| L8 | `check-lockscreen.sh` missed `print()`, an aliased `Qt` or `console`, `eval`, `Accessible.on…` actions, and code after a string containing ` //`. | All banned or visible to the check now, each with a self-test. The rules only got stricter. |

## Contrast

Ratios after the fixes, enforced by `test_contrast` in both suites:

- **Accent as text** uses a new `accentText` token: `#f09a74` (walnut), `#8f3d18` (paper). `accent` is unchanged for fills, lines and marks. With "Follow Plasma accent", it is derived until it reaches 4.5.
- **Past blocks** fade their fill (35 %) and keep full-strength text. **Stale** data loses 60 % of its colour, not its contrast.
- **Lock:** `fg-4` is for marks only, and text starts at `fg-3` (as `tokens.md` already says). The night glyphs are at least 3:1 at night opacity, and the "Next" line is now 24 px, so it counts as large text.
- **Morning, second screen:** Ahead is at 85 % with no glow behind it, instead of 35 %.

State is never shown by colour alone: overdue has a clock or ring, missed a ring, done a strike-through, next a filled dot, stale a dashed chip with text.

**Reduced motion:** with motion off, rows leave at once, the now dot rests and the lock drift jumps. Plasma's "instant" speed counts as off.

## Verified

- `plasma/tests/run.sh`: lock 94, plasmoid 60, live against the mock 15, hanging daemon 3, `thymed --demo` 4 (the 11 fault tests need the mock and are skipped there).
- The whole applet loaded under `plasmawindowed` (offscreen, private bus, temporary HOME) with no QML warning from the package. That is the desktop form.

## Not verified

- The greeter was not run, and nothing was shown on a real screen. Run `plasma/dev/greeter-smoke.sh` before a release.
- The panel forms of `main.qml` (compact view, popup opening, the tooltip) are linted, and their views are tested, but they were not run inside a panel.
- Card shadow: the offscreen renderer has no shader effects.
- Screen readers: names and roles were checked in code, not with Orca.

## Open

1. **For the owner:** the night view is slightly brighter, and the morning's second screen much brighter, than the approved mockups. `docs/PRODUCT.md` asks for AA "at night-dim levels", so AA won.
2. **`docs/design/tokens.md`** needs `accentText`, the three night colours (`#c96a4c`, `#c06f52`, `#d68a6e`) and the 85 % value.
3. **Daemon data that would help:** `ranked[].recurring`, to hide Snooze where it is always refused, and a total overdue count, because the banner and tooltip count only the ranked tasks.
4. The lock clock ticks every second, not once a minute as plan §5 says. A one-minute timer would show the wrong time after sleep, for up to a minute.
5. Mini-month dots cover the current month only, because that is all the contract sends.
