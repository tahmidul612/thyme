# Thyme: implementation plan

Status: **draft for approval**. Inputs:
- product decisions: `docs/planning/interview.md`
- research verdicts: `docs/research/*.md`
- design: `docs/design/tokens.md` and `docs/design/mockups/`
- invariants: `AGENTS.md`

## 1. Scope

Thyme is a **personal day system**: a headless Rust engine that syncs tasks, calendars and routines, ranks what matters now, and drives several front-ends through a stable local API.

| Front-end | Milestone |
| --- | --- |
| KDE panel clock (horizontal and vertical), agenda popup, desktop widget | M1 |
| KDE lock screen (Today \| Ahead, night, morning) | M1 |
| `thyme` CLI (including `lockscreen on\|off\|--at`) | M1 |
| Accounts and settings KCM | M1 |
| Desktop planning app (weekly review, routine setup, triage) | later (M5+) |
| Phone companion | later (M6+) |

## 2. Architecture

```
                 ┌───────────────────────── user session ─────────────────────────┐
 Todoist API ──┐ │  thymed (systemd --user, Rust, tokio current-thread)            │
 Google Cal  ──┼─┤   providers → normalise → store (SQLite) → routine + rank       │
 ICS / CalDAV ─┘ │        ▲             │            │                            │
   (HTTPS only)  │   auth: keyring /    │      snapshot builder ──► sanitiser     │
                 │   encrypted file     │            │                  │         │
                 │                      ▼            ▼                  ▼         │
                 │        D-Bus  io.github.tahmidul612.Thyme (session bus)            │
                 │   ┌──────────────┬────────────────┬──────────────┬──────────┐  │
                 │   │ Agenda1      │ Control1       │ Settings1    │ LockView1│  │
                 │   │ read + act   │ display verbs  │ KCM writes   │ read-only│  │
                 │   └──────┬───────┴───────┬────────┴──────┬───────┴────┬─────┘  │
                 │          │               │               │            │        │
                 │  cxx-qt QML plugin   thyme CLI       KCM (QML)        │        │
                 │  (panel, popup,      (also over SSH)                  │        │
                 │   desktop plasmoid)                                   │        │
                 └───────────────────────────────────────────────────────┼────────┘
                                                                         │ JSON string,
                       kscreenlocker_greet (KWin-spawned, shared QML engine)  pull + Changed signal
                       └─ wallpaper package io.github.tahmidul612.thyme.lock (pure QML)
```

### The lock-screen data path, and why it stays read-only

1. `thymed` builds a **LockSnapshot** from the store. It is a bounded struct:
   - at most 12 timeline items, 5 ranked tasks, 3 Ahead days of 6 items each;
   - strings capped at 80 characters;
   - no descriptions, URLs, meeting links, locations or attendee data.

   The **sanitiser** applies per-calendar and per-project "never on lock" exclusions and the titles toggle, strips control and bidi characters, and serialises the snapshot to JSON (at most 16 KiB).
2. The JSON is exposed only as `LockView1.Snapshot() -> s`, plus a `Changed()` signal. **The `LockView1` interface has no methods that write.** Display state (on, off, night, morning, the schedule) is a field inside the snapshot.
3. The greeter's wallpaper package is **pure QML**, built as follows:
   - Its root `main.qml` imports only `QtQuick` and `org.kde.plasma.plasmoid`, and draws the gradient and clock.
   - A `Loader` holds `Agenda.qml`, which uses `org.kde.plasma.workspace.dbus` `SessionBus.asyncCall` and `SignalWatcher` to fetch and `JSON.parse` the snapshot.
   - On any error, the root keeps showing the gradient and clock (tested in the spike).
   - It takes no focus, has no input handlers, does no file I/O, writes nothing to stdout, and renders text only with `Text.PlainText`.
4. The greeter registers no D-Bus object and invokes only `Snapshot`. The greeter's shared QML engine *could* call any session-bus method, so this is enforced by our code, not by the platform. A CI check allowlists the lock package's D-Bus calls (`LockView1.Snapshot` only), its imports, and bans `console.*`, `Qt.quit`, `Process`/`executable` and `XmlListModel`.

**Lock display states.** The daemon computes one state into the snapshot; the QML only renders it. Precedence runs from highest to lowest:

1. **`off`:** set by `thyme lockscreen off`, including the phone's Sleep Focus automation. Renders the dim clock plus the next routine step, which is the "clock-only night mode" chosen in round 1.
2. **`morning`:** for 30 min after a scheduled `lockscreen on --at` fires, or until the first unlock.
3. **`night`:** inside the user's night hours (off until set). Same rendering as `off`, at dimmer brightness.
4. **`day`:** Today \| Ahead.

The prompt fade overlays every state and is the only state the QML derives locally.

### Processes and IPC

| Component | Tech | Talks to |
| --- | --- | --- |
| `thymed` | Rust, `tokio` (current-thread), `zbus`, `reqwest` + rustls, `rusqlite` (bundled), `jiff` for tz-aware time, `tracing` → journald | Network, keyring, D-Bus |
| `thyme-qml` | `cxx-qt` 0.10 QML module: `AgendaModel`, `TimelineModel`, `RankedModel`, `WeekModel` (`QAbstractListModel`s) | `Agenda1` over D-Bus via `zbus` (blocking-free, `cxx-qt` threading) |
| Plasmoid `io.github.tahmidul612.thyme.clock` | QML; compact representations for horizontal and vertical panels, popup, desktop full representation | `thyme-qml` |
| Wallpaper `io.github.tahmidul612.thyme.lock` | Pure QML (see above) | `LockView1` only |
| KCM `kcm_thyme` | QML KCM (KCMUtils) with a thin C++ class; the daemon does the work | `Settings1`, `Agenda1.ResetLearning` |
| `thyme` CLI | Rust, `clap` | `Agenda1`, `Control1` |

- **D-Bus activation:** a `.service` file starts `thymed` on first call. The systemd user unit sets `MemoryMax=64M` and `Nice=10`.
- **Second API:** a Unix-socket JSON API (`$XDG_RUNTIME_DIR/thyme.sock`, mode 0600) mirrors `Agenda1` for the future app and CLI-over-SSH without a D-Bus session. It is deferred to M5 unless SSH testing needs it earlier.

## 3. Crates and modules (Cargo workspace)

```
crates/
  thyme-model     domain types: Task, Event, RoutineItem, Occurrence, Day, Snapshot, LockSnapshot; no I/O
  thyme-auth      OAuth2 PKCE + loopback listener; SecretStore trait (oo7 Secret Service | encrypted file);
                  RotatingTokenStore (write-fsync-rename BEFORE use)
  thyme-providers Provider trait + one module per provider: todoist (api/v1 sync), google (calendarList,
                  events syncToken, multi-account), ics, caldav (M2); recorded-fixture test harness
  thyme-routine   routine detection (recurring tasks, chosen project/section/label, recurring events),
                  occurrence states (done/missed/next/upcoming), catch-up reset planner
  thyme-rank      Ranker trait; RuleRanker (urgency, slack, gap-fit, contexts); LearnedRanker (M2);
                  Decider backends Jev/Kev + Haiku re-rank (M3, feature-gated, off by default)
  thyme-engine    sync scheduler (adaptive polling, resume/network hooks), store (SQLite), dedupe
                  (Todoist-mirror calendars, same event across accounts), snapshot builder, sanitiser,
                  nudges (briefing, drift alerts, DND, end-of-day), lock display schedule
  thymed          binary: D-Bus interfaces, config (TOML, XDG), systemd integration
  thyme-cli       binary `thyme`
  thyme-qml       cxx-qt QML module for the plasmoid
plasma/
  plasmoid/       io.github.tahmidul612.thyme.clock (KPackage)
  lockscreen/     io.github.tahmidul612.thyme.lock (Plasma/Wallpaper KPackage, pure QML)
  kcm/            kcm_thyme
  themes/hearth/  tokens + slot QML (ClockFace, Timeline, TaskRow, LockCluster)
```

**Key traits:**

```rust
#[async_trait] // or native async fn in traits (Rust 1.75+), boxed only at the registry boundary
pub trait Provider {
    fn id(&self) -> ProviderId;
    async fn sync(&mut self, since: Option<SyncToken>) -> Result<Delta, ProviderError>;
    async fn act(&mut self, action: Action) -> Result<(), ProviderError>; // complete, reschedule
}
pub trait Ranker {
    fn rank(&self, day: &DayContext) -> Ranking; // order, folded, one-line reasons; pure, no I/O
}
pub trait SecretStore {
    fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError>;
    fn put(&self, key: &SecretKey, value: &Secret) -> Result<(), SecretError>; // atomic
}
```

**Conventions:**
- Errors use `thiserror` in libraries and `anyhow` only in the binaries.
- No `unwrap` or `expect` outside tests.
- Workspace lints: `clippy::pedantic` (warn), `unsafe_code = "forbid"` except `thyme-qml`, which needs cxx-qt.
- `missing_docs` is denied in libraries.

## 4. Threat model

**Assets:**
- lock integrity;
- OAuth tokens, personal API tokens, ICS URLs;
- calendar and task content;
- the user's attention, which a broken nudge or wrong data would waste.

| Threat | Mitigation |
| --- | --- |
| Our code makes the greeter exit 0, print `Unlocked`, or fail to start, which unlocks | No compiled code in the greeter. Pure QML only; no `Qt.quit` (gated anyway); nothing writes to stdout. Reviewed by an invariant check in CI (grep the lock package for `import` allowlist, `console.` and `Qt.quit`). |
| A broken lock QML crashes the greeter (4 crashes → emergency window) | Trivial root plus `Loader`; `qmllint` in `scripts/check`; a `kscreenlocker_greet --testing` smoke script before release; the package is versioned with Thyme so the daemon and QML match. |
| Malicious event titles (anyone can send an invite) | The sanitiser strips control and bidi characters, caps length and drops markup; QML uses `Text.PlainText` only; exclusions run in the daemon. |
| Another same-user process owns the `io.github.tahmidul612.Thyme` name and feeds fake data to the lock screen | Same-user processes are inside the trust boundary, and the worst case is wrong *display*, never an unlock. `thymed` claims the name at login via D-Bus activation. Documented. |
| A same-user process calls `Agenda1` to complete or snooze tasks, or `Control1` to blank the lock view | Same trust boundary as reading the token from the keyring. `Control1` verbs affect display only. Actions are logged (titles hashed). |
| CLI over SSH | Runs as the user via their session bus (`DBUS_SESSION_BUS_ADDRESS`) and gains nothing beyond the user's rights; documented setup for the iPhone automation. |
| A same-user process reads or changes settings through `Settings1` | Same trust boundary as the config file, which it could edit. Secrets never cross this interface in either direction, because other processes can watch the bus. `open_with`, a command, can't be changed through it. The daemon refuses every call while the session is locked, and the lock package may not even name the interface (`check-lockscreen.sh`). |
| Tokens at rest | Secret Service via `oo7`. Fallback: an `oo7` encrypted file, never plaintext. Without an unlock, sync pauses ("secrets locked"). |
| Todoist refresh-token replay revokes everything | `RotatingTokenStore` persists the new token with write, fsync and rename before first use; a single in-flight refresh per account (mutex); retries reuse the persisted state. |
| Secrets in logs or fixtures | `Secret` type with a redacting `Debug`; tracing filters; fixtures recorded through a scrubber; gitleaks in hooks. |
| AI layer (M3) sends titles off-machine | Off by default; per-backend opt-in with a clear data notice; never sends descriptions; local Kev option. |
| Third-party themes run QML in the greeter | The lock screen loads only bundled themes' QML; third-party themes may change only tokens (data). |

## 5. Resource budget

| Metric | Target | How measured |
| --- | --- | --- |
| `thymed` RSS, steady state | ≤ 25 MB (hard cap 64 MB via systemd) | `/proc/<pid>/status` VmRSS sampled every 60 s during the soak; `smem -P thymed` |
| Heap growth over 72 h | < 1 MB | `heaptrack thymed` soak; RSS slope ≈ 0 |
| Idle wakeups | ≤ 60 per hour while locked, ≤ 120 per hour active | `perf stat -e 'sched:sched_wakeup'` over 1 h; `powertop` |
| Network | Todoist partial sync and Google `syncToken` every 2 min active / 10 min locked; on resume and network-up | Request counter in `thyme status --debug` |
| CPU | < 0.1 % average | `pidstat -p <pid> 60` |
| Plasmoid | < 15 MB added to `plasmashell` | `plasmashell` RSS with and without the widget |
| Lock QML | One minute-aligned timer plus the drift timer; snapshot pulled on `Changed`, else every 5 min | Code review and the QML test |

The engine uses timer coalescing: one scheduler wheel, minute-aligned clock updates, and no per-item timers.

## 6. UI and motion spec

The source of truth is `docs/design/tokens.md` and `docs/design/mockups/Hearth*.dc.html`.

- **Horizontal panel compact:** date, time, and a pill that alternates every 8 s between the next event (shown 30 min ahead, with a progress underline during it) and the #1 ranked task. Hover gives a tooltip (date, week, next, counts). Click or **Meta+A** opens the popup.
- **Vertical panel compact:** HH over MM; a day rail sized to the spare height (routine segments in green, tasks in amber, past dimmed, an accent now-tick); task count plus an overdue dot. Each part can be toggled per instance.
- **Popup (Today with actions):**
  - Today timeline with event blocks and Join (shown only within 10 min of an event with a link);
  - a mini month with dots;
  - ranked tasks with complete (check, then exit animation) and inline snooze chips (Later today / Tomorrow / Next week);
  - a catch-up reset chip;
  - a footer with sync freshness.
- **Desktop widget (Ahead and week):** the pinned card; a week strip (load bars, done/missed for past days); routine progress with Catch up; the next 3 days; a someday pick on light days; a weekly-review card on the review day.
- **Lock, Today:** clock, next card, the routine as a timeline lane (done, missed, next, upcoming), dashed suggested-slot blocks, a ranked top 5 with reasons, and a drift alert line.
- **Lock, Ahead:** "Ahead · <range>" headline and summary, then 3 day columns with load bars and items, with routine collapsed.
- **Lock behaviour:** the two monitors swap hourly; the layout drifts every 2 min; night shows a dim clock plus the next routine step; morning shows the briefing when `lockscreen on --at` fires; the prompt fades content out in 300 ms.
- **Nudges:**
  - a morning briefing card on the first unlock of the day (a Plasma notification with an expandable body);
  - drift alerts 15 min after an unchecked routine or P1 item;
  - DND during busy meetings;
  - an end-of-day summary.

  All are opt-in toggles.
- **Accessibility:** WCAG AA; state is never shown by colour alone; motion scales with Plasma's animation speed and Thyme's toggle; fonts scale with Plasma.

## 7. Ranking spec (M1: `RuleRanker`)

score = urgency(due, deadline, overdue age) + slack(time to due − duration) + gap_fit(next free slot ≥ duration) + context(time-of-day profile × project or label) + recurrence(missed streak, soft) + priority (it works when everything is P4)

- **Explanations:** each top-ranked task carries one short reason, e.g. "Fits your free hour after lunch" or "Every 2 days, missed the last 4".
- **Folding:** p4 tasks with no date, recurring chores not due today, and anything beyond the top N fold away; nothing is hidden silently, there is always a "+N folded" line.
- **Catch-up planner:** late weekly chores are proposed into future free slots ("Moved to tomorrow 11:00"); missed routine instances collapse to "missed".
- **M2:** `LearnedRanker`, a logistic regression on completion and snooze events, cold-started from the rule weights and blended in after ~50 events.
- **M3:** Decider backends (Jev, Kev) for title-derived signals, and a Haiku list re-rank. These run only when the data changes, are cached by snapshot hash, and fall back silently.

## 8. Testing strategy

| Layer | What | Tooling |
| --- | --- | --- |
| Unit | Model invariants, time maths (DST, all-day, multi-day, time zones), sanitiser, ranker scoring | `cargo test`, `proptest` for time and recurrence and the drift-offset invariants, `insta` snapshots of rankings and explanations |
| Provider integration | Todoist sync/delta/410-like resets, Google syncToken + 410, ICS parsing, token rotation incl. the 60 s retry window | `wiremock` servers replaying **scrubbed recorded fixtures**; clock injection |
| Auth | Loopback listener (`state` check, single use), atomic rotation under crash (kill between write and rename) | Fault-injection tests |
| D-Bus | Each interface's contract; LockView1 has no write methods (introspection test) | Private `dbus-daemon --session` per test via `zbus` |
| QML | Lock package: Loader fallback on a broken child, no focus, no `MouseArea`/`Keys`, `PlainText` only; plasmoid models | `qmltestrunner`, `qmllint`, an invariant grep in CI |
| Greeter smoke | Install to a temp prefix, run `kscreenlocker_greet --testing` with a dummy D-Bus service (the spike harness, promoted) | Manual pre-release script, documented |
| Soak | 72 h `thymed` against fixture servers that mutate data; RSS slope, wakeups, no FD growth | `scripts/soak.sh`, `heaptrack`, `/proc` sampling |
| Fuzz | Sanitiser and ICS parser | `cargo fuzz` (nightly, optional CI job) |

## 9. Milestones

### v0.1 "first usable version" (unattended build, 2026-11-27)

A thin vertical slice of M1 that the owner can use daily. It is followed by three review, fix and improve passes.

- **Engine:** `thymed` with Todoist (personal token), calendars via **ICS URLs** (Google's secret iCal address works, and Google OAuth stays M1b), a local SQLite cache, RuleRanker, routine detection, the D-Bus `Agenda1` + `LockView1` + `Control1`, and secrets in the Secret Service (`oo7`). A `--demo` flag serves fixture data.
- **CLI:** `thyme today|ahead|done|snooze|lockscreen on|off|--at|status`.
- **Plasma:** a plasmoid built in **pure QML over `org.kde.plasma.workspace.dbus`** for v0.1. The cxx-qt models move to M1c. It covers horizontal and vertical compact, the popup and the desktop Ahead view.
- **Lock screen:** the wallpaper package with Today \| Ahead, drift, night/off/morning and the prompt fade.
- **Install:** `scripts/install-dev.sh` (user-local: `~/.local/bin`, `kpackagetool6 --install`, a systemd user unit) and a README quick start. The PKGBUILD stays in M1e.

Each milestone is done only when its proof passes.

| Milestone | Scope | Acceptance and proof |
| --- | --- | --- |
| **M1a Engine core + CLI** | Workspace, model, store, Todoist (personal token), RuleRanker, routine detection, `thymed` D-Bus `Agenda1`, `thyme today` | `cargo test --workspace` green; `thyme today` prints a ranked list from a fixture server; RSS ≤ 25 MB after 1 h (`ps -o rss`) |
| **M1b Calendars + auth** | Google BYO OAuth (loopback + PKCE, multi-account), ICS, dedupe, keyring and encrypted fallback, atomic rotation | Integration tests green incl. the rotation crash test; a real BYO account syncs (manual screenshot) |
| **M1c Panel, popup, desktop** | cxx-qt plugin, plasmoid (horizontal and vertical compact, popup, desktop Ahead), complete, snooze, Join (account-aware) | Screenshots matching the Hearth mockups in walnut and paper; `qmltestrunner` green; plasmoid RSS delta < 15 MB |
| **M1d Lock screen + control** | Wallpaper package, LockView1 + sanitiser, Today \| Ahead, drift and swap, night, morning, prompt fade, `thyme lockscreen on\|off\|--at`, schedule | Greeter smoke script passes; the broken-child test shows the fallback; a screen recording of drift and swap; invariant grep clean |
| **M1e Settings + packaging** | KCM (accounts, calendars per surface, routine sources, contexts, lock options), PKGBUILD (release and `-git`), systemd and D-Bus service files, i18n scaffolding | `makepkg -si` on a clean CachyOS VM; `pre-commit run --all-files --hook-stage pre-push` green |
| **M2** | CalDAV, LearnedRanker, nudges (briefing, drift alerts, DND, end-of-day), catch-up planner UI, weekly-review card | 72 h soak passes the budget table; nudge e2e via `dbus-monitor` |
| **M3** | Theme system release (Tide, Instrument, StandBy as bundled themes, mix-and-match), AI layer (Jev/Kev, Haiku), more clock faces | Theme switch screenshots; AI off by default (config test) |
| **M4** | Todoist OAuth (after the loopback spike), optional verified Google client, KDE Store listing | OAuth flow e2e against the real service (manual); store page live |
| **M5+** | Desktop planning app, socket API; then the phone companion and its sync story | Separate plans |

**Progress (2026-12-25).** v0.1.0 has the engine, the CLI, the pure-QML plasmoid and the lock screen. Built since, on `feature/v0-2`: the M2 parts CalDAV (not tested against real servers), LearnedRanker, nudges with DND (not tried on a real session) and the weekly-review card. M2 is not done: the 72 h soak has not run, and idle context switches are over the wakeup budget (`docs/planning/reviews/pass-2.md`). Still open from M1: Google OAuth, the encrypted secrets fallback, the PKGBUILD, i18n. `Settings1` and the KCM are built (`docs/planning/briefs/settings-notes.md`), but not tried in the System Settings window or with a real CalDAV server.

## 10. Spikes

| Spike | Before | Question |
| --- | --- | --- |
| cxx-qt plasmoid packaging on Plasma 6.8 | M1c | Can a KPackage plasmoid load our cxx-qt QML module from the system QML path cleanly, and how does the AUR package lay it out? |
| Primary-screen detection in the greeter | M1d | Does `Screen.name` in the wallpaper match a configured output name, and what is the fallback if the configured output is missing? |
| Google "In production" unverified expiry | M1b | Confirm in the Console that no 7-day expiry applies, and the sensitivity of `calendarlist.readonly`. |
| Meet `authuser` + browser profile mapping | M1c | Verify that `authuser=<email>` selects the account; per-account `xdg-open` versus a browser-profile command template. |
| Todoist third-party loopback | M4 | Does a DCR or metadata client of ours get `http://127.0.0.1:<port>` accepted? |
| Kev-0.8B latency and quality | M3 | Measure on the target machine; compare with labelled completions. |

## 11. Open questions

1. **Name:** "Thyme" is a working name. The crate `thyme` is taken (a GUI library), and sourcegraph/thyme (a time tracker, AUR `thyme-bin`, which installs `/usr/bin/thyme`) overlaps. Decide **before M1e packaging**. Until then every identifier comes from one constant set (`APP_ID`, binary names, D-Bus prefix), so a rename is a scripted change. The brand work runs on branch `chore/branding`.
2. ~~**GitHub owner**~~ Resolved 2026-12-18: `tahmidul612`, repo `tahmidul612/thyme`.
3. **Login screen (SDDM) view:** needs a sanitised, world-readable snapshot. Is the privacy trade-off acceptable?
4. **Phone companion sync** for engine-only state (routine history, learned weights): which user-owned storage (a file in their cloud, Todoist comments, CalDAV)?
5. **Haiku pricing and models** for M3: verify on Anthropic's pricing page when M3 starts.
6. **Ship Bricolage Grotesque (OFL) in the package,** or depend on a system font package?
7. ~~**DND integration**~~ Resolved 2026-12-25: Plasma's `Inhibit` works from a user daemon and ends with its bus connection. Evidence: `docs/planning/briefs/nudges-notes.md`.
