# Plasma worker notes (v0.1)

What the Plasma worker built for `docs/planning/briefs/plasma.md`, the decisions it took without the owner, and what to check in review.

## Layout

| Path | What |
| --- | --- |
| `plasma/common/Ids.js` | Every D-Bus and package identifier , mirroring `thyme-model::ids` |
| `plasma/common/fonts/` | Bricolage Grotesque variable font plus `OFL.txt` |
| `plasma/plasmoid/` | KPackage `io.github.tahmidul612.thyme.clock` (Plasma/Applet) |
| `plasma/lockscreen/` | KPackage `io.github.tahmidul612.thyme.lock` (Plasma/Wallpaper) |
| `plasma/stage.sh` | Assembles installable packages in `plasma/build/` (package + `Ids.js` + fonts) |
| `plasma/dev/mock_thymed.py` | Session-bus mock serving contract v1 from `plasma/dev/fixtures/` |
| `plasma/dev/greeter-smoke.sh` | Runs the real greeter in `--testing` mode against the mock |
| `plasma/dev/render-lock.qml` | Renders every lock view from the fixtures to PNG images |
| `plasma/tests/run.sh` | Invariant check, its self-test, `qmllint`, both `qmltestrunner` suites |
| `scripts/check-lockscreen.sh` | CI invariant check (pre-commit hook `check-lockscreen`) |
| `scripts/install-plasma-dev.sh` | User-local install/upgrade of both packages; prints the manual steps |

`common/` reaches the packages only through `stage.sh`, so lint, tests, install and the greeter all run against the staged tree. The source tree has a single copy of each shared file.

## How to run

```sh
plasma/tests/run.sh                       # everything; exit 0 = green
scripts/install-plasma-dev.sh             # install or upgrade (user-local)
python3 -I plasma/dev/mock_thymed.py &    # until `thymed --demo` lands
plasmawindowed io.github.tahmidul612.thyme.clock
plasma/dev/greeter-smoke.sh 25 -- --cycle 5   # greeter, all four lock states (25 s cap)
PRIMARY=DP-2 plasma/dev/greeter-smoke.sh 12   # PrimaryOutput honoured
THYMED=path/to/thymed plasma/dev/greeter-smoke.sh 12   # against `thymed --demo`
```

Use the Qt 6 tools in `/usr/lib/qt6/bin/`: `/usr/bin/qml` on this machine is Qt 5.15.

## Verification done

- **Tests:** `plasma/tests/run.sh` is green.
  - Lock suite 41/41, plasmoid suite 33/33.
  - `qmllint` is strict: any warning fails except the named allowlist in `plasma/tests/lint.py` (Plasma's `i18n`, the singleton note, dynamic Loader-item and `Qt.application.screens` lookups).
  - The invariant check passes, and its self-test catches 18 violation classes.
  - Lock tests: the Loader fallback with a broken `Agenda.qml` (only the root clock shows); no daemon keeps the fallback; every state renders in both roles with any QML warning failing the test; `titles: false` hides titles **even when the snapshot still contains them**; hostile payloads render literally; invalid JSON is rejected and the last good snapshot is kept; drift never repeats the last three offsets; Today and Ahead swap with the period; glide and fade drift land on the offset with content visible; a `uiVisible` ancestor drives the prompt fade to 0 and back.
  - `titles: false` is tested in all four states and both roles; it caught morning briefing lines leaking titles (fixed).
- **Greeter run (real `kscreenlocker_greet --testing`, two 2560×1440 monitors, private bus, 25 s, against the mock and against `thymed --demo` from `feature/engine`):**
  - It runs to the timeout (exit 124).
  - Its stdout holds only its own `Locked at …` line.
  - The wallpaper calls nothing but `Snapshot`.
  - It found the prompt holder (`uiVisible`).
  - Both screens rendered day, night, off and morning, with Today on one screen and Ahead on the other.
  - No QML warnings came from our package.
- **Plasmoid in Plasma:** `plasmawindowed` against the mock shows the full Ahead and week card. With the mock stopped it shows "Thyme isn't running" with both commands.
- **Real daemon:** `thymed --demo` (built from an export of `feature/engine`) serves payloads that both front-ends render. Rendering them found overlapping short blocks in the plasmoid popup, fixed in `7e4c01a` with a test that no two block rects intersect.
- **Real scale:** the lock views rendered at 2560×1440 (1.78× canvas scale) stay sharp.
- **Renders vs mockups:** lock views via `plasma/dev/render-lock.qml`, plasmoid views via `plasma/tests/plasmoid/render.sh`, walnut and paper. All are close to the Hearth mockups.

## Decisions taken without the owner (conservative defaults)

- **Screen role from the window position, not `Screen`.** In the greeter, the attached `Screen` reports the same output (`DP-2`, x 2560) for every wallpaper instance. The role comes from the window's x/y matched against `Qt.application.screens`:
  - `PrimaryOutput` set: the screen with that name is primary;
  - otherwise: the leftmost screen.
  Verified in the greeter both ways.
- **Today/Ahead swap from the wall clock.** The view is chosen from `floor(epoch / swap_every_s) % 2` and the screen role, so screens agree without talking to each other. A single screen alternates.
- **The bundled font is a file read.** `FontLoader` loads `contents/fonts/BricolageGrotesque.ttf` from inside the package, behind the Loader (`lock/Theme.qml`). The invariant check allows exactly that one source path and no other `FontLoader`. If the root can't load it, nothing breaks: the fallback clock uses the system font.
- **The variable font needs explicit axes.** `font.weight` alone renders Bricolage Grotesque at its bold default, so numerals set `font.variableAxes` (`wght`, and `opsz` from the pixel size). Lock: `NumText.qml`. Plasmoid: `Num`.
- **The lock views hide titles themselves when `titles` is false.** This is defence in depth on top of the daemon's sanitiser. Ranked reasons and the drift-alert text are hidden too, because they can quote titles.
- **The clock and countdowns are local.** The snapshot's `now` and `in_min` go stale between pulls, because `Changed` doesn't fire every minute (driver's answer). The lock refetches every 5 min, the plasmoid every 60 s, and both refetch on `Changed`.
- **Ambient glows animate** (75 s / 95 s) in day and morning. They stop under `reduce_motion` and in night/off. That's continuous GPU work while the screen is on; drop it if power matters.
- **Night vs off:** night dims the background by 55 % and the clock to 70 %; off dims by 40 % and 80 % (plan § 2: night is dimmer). Both draw the clock on the Today-role screen only, with the drift offsets ×3. The Ahead-role screen is blank.
- **Morning:** the briefing on the Today-role screen; Ahead at 35 % on the other.
- **Contract additions agreed with the driver:**
  - `DayView.month.busy` drives the mini-month dots;
  - `LockSnapshot.folded` drives "+N folded into later days".
  Both render only when present. The fixtures include them.
- **Plasmoid departures from the mockups.** The contract has no field or method for:
  - the weekly-review card;
  - "Move all to today";
  - a sign-in button;
  - per-timeline-item Join.

  Join shows only on `next` within 10 min. There's no Meta+A hint, because a plasmoid can't set its own default shortcut.

## Driver decisions applied after review

- Join shows on any event with `joinable` (per timeline item, or `next.joinable`), from 10 min before its start until it ends.
- `morning.top3` items are `{title, detail}`, and the detail is the sub-line. Bare strings still render, and with `titles: false` the detail is hidden.
- `needs_signin` shows "Run `thyme account add <provider>` to sign in again" (no method until M2).
- No weekly-review card unless data is present, and no move-all-overdue button in v0.1. v0.2 has both: the card on the review day, and "Move … to today" in the popup's overdue banner and on the card.

## Pass-1 review fixes (plasma-owned)

- **H1:** routine items with `day_label` (missed and carried over from an earlier day) render above the lock lane's hour rule as "Water the plants  Wed 18:00 · missed". They are not placed at their old time, and they stay off the plasmoid's vertical rail.
- **H4:** countdowns use the daemon's `in_min` less the signed minutes since the payload's `now`, so they are right across midnight. A next event with `day_label` is never "now": it shows "Tomorrow 18:30 – 20:00" and "in 20 h 56" (lock), or "Tomorrow 18:30" (desktop, tooltip), and the panel pill doesn't treat it as due.
- **H5:** `Util.minutes` and `Theme.toMin` accept "24:00" as 1440, so blocks draw to the end of the day; `end_day_label` shows as "22:00 – Tomorrow".
- **L2:** `check-lockscreen.sh` also bans `Window {`, `ApplicationWindow`, `Popup`, `Dialog`, `Drawer`, `Menu`, `Qt[…]`, and any `textFormat` other than the PlainText pin. `PlainText.qml` re-asserts `Text.PlainText` in `onTextFormatChanged`. The self-test covers each case.
- **L6:** "now" comes from the daemon's clock and zone: the skew `now_epoch` − system clock, applied together with `utc_offset_min`. Without those fields it falls back to the system clock. The plasmoid builds a Date whose local fields read the daemon's wall time (`Util.daemonNow`).

## Things to know

- **Screenshots can't prove the lock screen.** KWin blanks lock surfaces in screenshots (all-black or white captures), and `grabToImage` inside the greeter never calls back. `greeter-smoke.sh` therefore injects a 2 s journal probe into **its own staged copy only**; the committed package never logs (`console.*` is banned). The probe reports screen, role, state and view.
- **The greeter activates helpers on the bus.** `xdg-desktop-portal` and `ksecretd` start on the smoke test's private bus and outlive it. The script kills every process carrying that bus address.
- **An installed copy shadows the test copy.** A package in `~/.local/share` (XDG_DATA_HOME) wins over XDG_DATA_DIRS, so the smoke test points XDG_DATA_HOME at its own directory.
- **Model arrays are `QVariantList`s, not JS `Array`s.** Arrays reaching a delegate's `modelData` fail `Array.isArray`, so `Theme.list()` accepts anything list-like.
- **Plasmoid layout under `plasmawindowed`.** Items built before reaching their final window never laid out again, so views are created through Loaders once `Window.window` exists.
- **The fallback is guarded twice.** `main.qml` hides its fallback clock only once the agenda has parsed a valid snapshot (`ready`). A missing daemon therefore shows the gradient and clock, not an empty agenda.
- **`config.qml` (lock) runs in System Settings, not the greeter.** The invariant check exempts it by name.
- **The plasmoid is still installed** (user-local) from the worker's checks, and the lock wallpaper is installed but **not selected**: `kscreenlockerrc` is untouched. To try it: System Settings → Screen Locking → Appearance → Configure → "Thyme lock screen".

## Open for review

- `org.kde.plasma.workspace.dbus` isn't a documented stable API. Both front-ends depend on it until cxx-qt lands (M1c).
- The plasmoid uses KDE `i18n()`; the lock uses `qsTr()`, because it must not import Kirigami/KI18n. Neither has string extraction set up yet (M1e).
- Re-run `greeter-smoke.sh` and the `plasmawindowed` check once `thymed --demo` lands on `feature/engine`. The mock and the engine may differ in small ways (for example, typed `u` arguments: the plasmoid always sends `DBus.uint32`).
