# Engine notes (v0.1)

Written by the engine worker for `feature/engine`. The contract is `docs/api/dbus.md`.

## How to run

```sh
cargo test --workspace                                   # unit, proptest, wiremock, D-Bus contract, e2e
cargo clippy --workspace --all-targets --all-features -- -D warnings

# Demo on a private bus, which leaves the real session alone:
dbus-run-session -- sh -c 'thymed --demo & sleep 1; thyme today; thyme ahead; thyme lockscreen off --at 06:45; thyme status'

# Install for the current user (no root, never enables the service by itself):
scripts/install-dev.sh            # build, copy to ~/.local/bin, unit + D-Bus file, daemon-reload
scripts/install-dev.sh --enable   # also enable --now (or restart if running)

# Accounts (secrets go to the keyring and are read from stdin without echo):
thyme account add todoist
thyme account add ics "Personal" --calendar-color '#87b188' --email you@example.com
thyme account add ics "Work" --lock-hidden
thyme account list | remove <id>
```

- **Demo mode:** `thymed --demo` uses no network, keyring, cache or config accounts.
- **Paths:** the config is `$XDG_CONFIG_HOME/thyme/config.toml` and the cache is `$XDG_CACHE_HOME/thyme/cache.sqlite` (mode 0600, no secrets).
- **Logs:** `THYME_LOG=debug` raises the log level; logs go to stderr, so to the journal under systemd.

## Crates

| Crate | Role |
| --- | --- |
| `thyme-model` | `ids` (every identifier), domain types, contract payload types, config schema. No I/O |
| `thyme-auth` | `Secret` (redacting `Debug`, zeroised, no `Display`/`Serialize`), `SecretStore` over `oo7`, `MemoryStore`, `atomic_write` (write, fsync, rename, fsync dir; 0600) |
| `thyme-providers` | Todoist v1 sync, ICS (download cap, bounded RRULE expansion), demo fixtures |
| `thyme-routine` | Routine detection, done/missed/next/upcoming, catch-up plan |
| `thyme-rank` | `RuleRanker` with one-line reasons, folding, suggested slots |
| `thyme-engine` | Scheduler, SQLite cache, dedupe, view builders, sanitiser, lock state, Join |
| `thymed` | zbus 5 server for `Agenda1`, `LockView1`, `Control1`; logind watcher |
| `thyme-cli` | The `thyme` binary |

## Decisions

- **Priority on the wire:** `ranked[].priority` is the user-facing P number, so 1 is most urgent and 4 is none. The API's 4 maps to 1. The driver agreed, and `dbus.md` says so.
- **Contract additions** (asked for by the driver, recorded in `dbus.md`):
  - `DayView.month`;
  - `LockSnapshot.folded`;
  - `Changed` is not emitted per minute;
  - `timeline[].joinable`, and `Join` accepts any event with a link;
  - `morning.top3` as `{title, detail}` objects;
  - suggested slots coloured with the Hearth accent `#ea8b60`.

  Deferred to M2 by the driver: a sign-in method, weekly-review data, and a move-all-overdue method.
- **`Status()` has an extra `demo: bool`.** Additive.
- **`Changed` cadence:** the scheduler wakes only on boundaries: event start/end, 10 min before a start (Join), routine times plus grace, task times, lock one-shots, night edges, midnight and the next sync, with at most 15 min of sleep. A view fingerprint decides whether the generation bumps. It ignores minute-by-minute text (countdowns, lateness, gap sizes), and the ranker runs on a quarter-hour clock, so the order can't churn every minute.
- **Todoist writes use sync `commands`.** They are idempotent by uuid and are checked per command in `sync_status`.
  - Complete and CatchUp use `item_close`, which the docs say moves a recurring task to its next occurrence. **Side effect:** CatchUp records a completion in Todoist's history for each missed occurrence it moves.
  - **Snooze refuses recurring Todoist tasks** (returns `false`). The docs don't say whether a due update keeps the recurrence, and losing a recurrence silently is the worst outcome. Non-recurring tasks get `item_update` with a floating local date or time.
- **Snooze presets:**
  - `later_today`: now + 3 h, rounded up to :00 or :30; from 22:00 it becomes tomorrow 09:00;
  - `tomorrow`: keeps the time if the task has one;
  - `next_week`: next Monday.
- **The sync token lives in memory.** Each daemon start does one full sync, and the cache covers offline starts. There are 100 full syncs per 15 min.
- **Routine detection:**
  - recurring Todoist tasks with a time (`routine.todoist_recurring_with_time`);
  - dated tasks in `routine.projects` and `routine.labels`;
  - recurring timed events from `routine.calendars` (account name or id).
- **Routine states:**
  - **Missed:** an item is missed `grace_min` (15) after its time. A task due on an earlier day is one `missed` item with no "N days" count.
  - **Done:** recorded when we complete a task, when the demo says so, or when a routine task's due moves past today between syncs (completed elsewhere).
  - **Calendar routines can't be checked off.** A past one counts as done, never missed, and CatchUp skips them.
- **Ranking:**
  - Candidates are tasks due within `ranking.horizon_days` (3), plus undated P1–P3.
  - Undated P4 tasks are the someday pool and don't count as folded.
  - `folded` counts the candidates beyond `top_n` plus recurring chores not yet due.
  - Routine items are never ranked.
- **Dedupe:**
  - Accounts marked `mirror_of_todoist` are skipped.
  - Heuristic: a calendar with 3 or more events in the window, where at least 60 % of titles equal open Todoist task titles, is skipped as a mirror.
  - Identical events (same `when` and normalised title) merge, and the first account in config order wins.
- **Lock screen:**
  - **Precedence:** `off` > `morning` > `night` > `day`. The state persists in the cache, so a restart keeps `off` overnight.
  - **Morning:** lasts `lock.morning_min` (30) after an `on --at` fires, or until the first unlock seen through logind.
  - **Night:** off until both `lock.night_start` and `night_end` are set.
- **Lock exclusions:**
  - `accounts[].lock_hidden` hides an account;
  - `lock.hidden_projects` lists project names to hide;
  - `lock.titles = false` replaces each title with its kind.

  These apply before the snapshot is built. The sanitiser then:
  - strips control, bidi and zero-width characters;
  - strips URLs and Markdown;
  - caps strings at 80 chars;
  - bounds lists (12 timeline, 5 ranked, 3×6 ahead, 16 routine, 4 all-day);
  - keeps only `#rrggbb` colours;
  - drops items until the JSON is ≤ 16 KiB.
- **Join:**
  - **Timing:** `Join` opens any event that has a link, at any time. `joinable` (within 10 min or running) is a display hint.
  - **Opening:** only `https` links open. `open_with` is split into argv and `{url}` is one argument, with no shell.
  - **Google accounts:** Meet links get `authuser=<email>` when the account has `email`.
  - **Where links come from:** ICS `URL`, `X-GOOGLE-CONFERENCE`, or the first Meet, Zoom, Teams or Jitsi link in the description or location.
- **Sync interval:**
  - 2 min while unlocked and 10 min while locked, using logind `LockedHint` via `/org/freedesktop/login1/user/self` → `Display` session;
  - 5 min when logind is unavailable;
  - a sync on resume (`PrepareForSleep(false)`).
- **Busy blocks:** ICS events titled `Busy` (or untitled) become `busy` timeline blocks.
- **Bin days:** a title with the word bin, bins, recycling, rubbish, trash, garbage or compost shows as `bin` in Ahead, even when it is a routine task.
- **Untrusted times:** every operation on event or task times saturates (`thyme_model::clock::plus`/`minus`), because jiff's operators panic on overflow and release builds abort on panic. Tests cover events at `Timestamp::MIN`/`MAX`.
- **Lock exclusions after an action:** a task we complete or catch up is removed from the views at once. It stays in a `closed` list until its account syncs again, so the exclusions still apply to its done record.
- **No accounts:** the daemon still serves every interface, with `sync.state = needs_signin` and a hint. If the keyring is missing, accounts stay paused with `secrets_locked`, and cached data still shows.

## Gaps (v0.1)

- **Encrypted-file secret fallback:** it is stubbed. With no Secret Service, `SecretError::FallbackUnavailable` gives a clear message and sync pauses. The plan wants an `oo7` file backend: M1b.
- **Todoist:** there is no OAuth and no `RotatingTokenStore` (personal tokens don't rotate). `atomic_write` is in place, with a simulated-crash test, for when OAuth lands.
- **Google:** there is no Google OAuth; the ICS secret address covers v0.1. The rest of M1b (CalDAV, M2) is not built.
- **Missing Todoist data:** labels, sections and saved filters aren't fetched beyond what items carry (label names).
- **Recurrence history:**
  - The "Every 2 days, missed the last 4" reason needs history we don't have, so recurring overdue chores read "Every week, catch up".
  - The week strip's done/missed counts come only from the local log, starting at install.
- **ICS:** TZIDs that aren't IANA (Windows names) fall back to the user's zone. A DTSTART inside a DST gap or overlap expands in UTC, an hour off after the change. `RDATE` and `EXRULE` are ignored.
- **Month dots:** they cover the sync window (today − 7 to today + 9 days), not the whole month.
- **Not built (later milestones):** `Settings1` (KCM), nudges, notifications, DND, the Unix-socket API and the 72 h soak.
- **Identifiers:** every name comes from `thyme_model::ids`, except the zbus `#[interface(name = …)]` and `#[proxy]` literals, which the macros require. A contract test checks the served names against `ids`. A rename also touches `packaging/dbus/io.github.OWNER.Thyme.service.in`.

## Budget

`thymed --demo` (release build, private bus, after five rounds of `today`, `ahead` and `Snapshot` calls), measured with `ps -o rss,cputime` after 2 min:

- RSS: 11.7 MB (VmHWM 11.7 MB), with and without the logind watcher, within the 25 MB budget;
- CPU time 0 s over the 2 min, in both modes;
- one OS thread (tokio current-thread); 10 open fds, or 12 with the logind watcher;
- one scheduler task, which sleeps until the next boundary.

**A busy loop was found and fixed before hand-off.** Without logind (`--no-logind`, or no system bus), the scheduler polled a closed watch channel and spun at 100 % CPU. The branch is now disabled once the channel closes. `run_loop_sleeps_when_the_lock_watcher_is_gone` measures thread CPU and fails without the fix.
