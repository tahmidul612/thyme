# Brief: Plasma worker (v0.1)

You build the KDE front-ends of Thyme v0.1: the plasmoid and the lock-screen wallpaper package, both in **pure QML** over `org.kde.plasma.workspace.dbus`. Work in this worktree on branch `feature/plasma`, and commit there often (Conventional Commits, AI attribution trailer). **Don't push.** A driver session (tmux window `claude`) coordinates the run, because the owner is away. Send questions to the driver (`SendMessage` to the name `ListAgents` shows), never to the owner. If something needs the owner's decision, pick the conservative default, note it in `docs/planning/briefs/plasma-notes.md`, and carry on.

## Read first

- `AGENTS.md`: the lock-screen invariants are binding. Read them twice.
- `docs/plan.md` §2, §6 and §9.
- `docs/api/dbus.md`: **the contract.**
- `docs/design/tokens.md` and `docs/design/mockups/Hearth*.dc.html`: the approved look. Match it: the Hearth walnut/paper card, Bricolage Grotesque numerals (bundle the OFL font in the packages, with its licence), and the motion tokens.
- `docs/research/kde-integration.md`, especially "Lock-screen spike results".
- The spike code on branch `chore/spike-lockscreen-wallpaper` (`git show chore/spike-lockscreen-wallpaper:spikes/lockscreen-wallpaper/...`): working QML for the D-Bus calls and prompt detection.

## Scope (v0.1)

1. **`plasma/plasmoid/`**: KPackage `io.github.tahmidul612.thyme.clock` (Plasma/Applet, API 6.0).
   - **Compact horizontal:** date, time, and the pill alternating between next event and top task every 8 s.
   - **Compact vertical**, chosen from `Plasmoid.formFactor`: stacked HH/MM, a day rail filling the spare height, and the task count with an overdue dot.
   - **Popup:** the Today timeline, mini month, and ranked tasks with complete, snooze chips, a catch-up chip and a sync footer.
   - **Desktop full representation:** Ahead + week.
   - **Hover tooltip.**
   - **Config page:** theme face (walnut/paper/follow scheme), follow Plasma accent, reduce motion, fonts.
   - **Data:** `Agenda1` (`Today`, `Ahead`, `Complete`, `Snooze`, `CatchUp`, `Join`), refreshing on `Changed`.
   - **Daemon not running:** a calm "Thyme isn't running" state with the command to start it.
2. **`plasma/lockscreen/`**: KPackage `io.github.tahmidul612.thyme.lock` (Plasma/Wallpaper).
   - **Root `main.qml`:** `WallpaperItem` importing ONLY `QtQuick` and `org.kde.plasma.plasmoid`. It draws the walnut gradient and a minute clock, and is the fallback.
   - **`Loader` → `Agenda.qml`:** imports `org.kde.plasma.workspace.dbus`, calls ONLY `LockView1.Snapshot`, refreshes on `Changed` plus every 5 min, and renders the four states (day = Today \| Ahead by screen role, night/off = dim clock plus next routine, morning = the briefing).
   - **Burn-in and prompt:** drift ±40 px every `layout.drift_every_s`, swap Today/Ahead every `swap_every_s`, and the prompt fade (spike method: find `uiVisible`, fade to 0 in 300 ms; a no-op if not found).
   - **Screen role:** primary = Today, other = Ahead; a single screen alternates. Detect via `Screen.name` and config key `PrimaryOutput`, falling back to the screen at x = 0.
   - **Text:** `Text.PlainText` everywhere.
   - **Banned:** focus, `MouseArea`, `Keys`, `console.*`, `Qt.quit`, file reads.
   - **Config:** `contents/config/main.xml` plus `config.qml` (primary output, drift interval, glide/fade).
3. **`plasma/common/Ids.js`** for identifiers; a small token module (`Theme.qml` singleton per package) mirroring `tokens.md`.
4. **`scripts/check-lockscreen.sh`**: the CI invariant check from plan §2 (import allowlist, call allowlist, banned constructs). Add it to `.pre-commit-config.yaml` as a local hook.
5. **`scripts/install-plasma-dev.sh`**: `kpackagetool6 -t Plasma/Applet` and `-t Plasma/Wallpaper` install/upgrade, user-local. **Don't change the owner's panel layout or `kscreenlockerrc`**; print instructions instead.

## Testing

- `qmllint` clean, plus `qmltestrunner` tests: the Loader fallback when `Agenda.qml` fails; a snapshot JSON renders without errors for every state; `titles: false` hides titles.
- **Daemon for development:** `thymed --demo` from the engine worker, once it lands on `feature/engine`. Merge or cherry-pick it into your branch read-only, or run it from that worktree. Until then use a small Python dbus mock serving the contract JSON (adapt `spikes/lockscreen-wallpaper/dummy_service.py`).
- **Greeter run:** you may run `scripts`' greeter smoke test (`kscreenlocker_greet --testing` under a scratch `XDG_CONFIG_HOME`, with `timeout 25`, as the spike did). It covers the screen for up to 25 s. **Never lock the real session.** Its QML logs go to the user journal.
- **Plasmoid preview:** `plasmawindowed io.github.tahmidul612.thyme.clock` and `plasmoidviewer`.

## Ownership

You own `plasma/`, `scripts/check-lockscreen.sh`, `scripts/install-plasma-dev.sh`, the new hook entry in `.pre-commit-config.yaml` and `docs/planning/briefs/plasma-notes.md`. Don't edit `crates/` or `docs/api/dbus.md`; message the driver if the contract is wrong.

Load the `qt-qml` skill before writing QML, and `impeccable` (`craft`) for visual fidelity.

## Done means

- Both packages install with the script.
- The plasmoid renders all views against `thymed --demo` or the mock.
- The greeter smoke test shows Today \| Ahead and every state.
- The invariant check passes, and the tests are green.
- `plasma-notes.md` is written.
- Then message the driver "plasma ready" with the commit hash.
