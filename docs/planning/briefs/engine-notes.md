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
thyme account add caldav "Cloud" --url https://cloud.example.com/remote.php/dav/ --username you
thyme account calendars caldav-cloud   # ids, names, and which show on the lock screen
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
| `thyme-providers` | Todoist v1 sync, ICS (download cap, bounded RRULE expansion), read-only CalDAV, demo fixtures |
| `thyme-routine` | Routine detection, done/missed/next/upcoming, catch-up plan |
| `thyme-rank` | `RuleRanker` with one-line reasons, folding, suggested slots; `LearnedRanker` on top (`learner-notes.md`) |
| `thyme-engine` | Scheduler, SQLite cache, dedupe, view builders, sanitiser, lock state, Join, nudge planner (`nudges-notes.md`) |
| `thymed` | zbus 6 server for `Agenda1`, `LockView1`, `Control1`; logind watcher; notification sender |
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

  Weekly-review data (`Ahead().review`) and `MoveOverdue` came after v0.1. A sign-in method is still deferred.
- **`Status()` has an extra `demo: bool`.** Additive.
- **`Changed` cadence:** the scheduler wakes only on boundaries: event start/end, 10 min before a start (Join), routine times plus grace, task times, lock one-shots, night edges, midnight and the next sync, with at most 15 min of sleep. A view fingerprint decides whether the generation bumps. It ignores minute-by-minute text (countdowns, lateness, gap sizes), and the ranker runs on a quarter-hour clock, so the order can't churn every minute.
- **Todoist writes use sync `commands`.** They are idempotent by uuid and are checked per command in `sync_status`.
  - Complete and CatchUp use `item_close`, which the docs say moves a recurring task to its next occurrence. **Side effect:** CatchUp records a completion in Todoist's history for each missed occurrence it moves.
  - **CatchUp only moves recurring tasks.** A one-off task in a routine project or label stays missed: closing it would complete it for good (review H3).
  - **Snooze refuses recurring tasks** (returns `false`). The engine checks its own task data first, so tasks loaded from the cache before the first sync are covered, and the providers refuse too (review M2). The docs don't say whether a due update keeps the recurrence, and losing a recurrence silently is the worst outcome. Non-recurring tasks get `item_update` with a floating local date or time.
- **Snooze presets:**
  - `later_today`: now + 3 h, rounded up to :00 or :30; from 22:00 it becomes tomorrow 09:00;
  - `tomorrow`: keeps the time if the task has one;
  - `next_week`: next Monday.
- **The sync token lives in memory.** Each daemon start does one full sync, and the cache covers offline starts. There are 100 full syncs per 15 min.
- **`Refresh()` reloads the config** but rebuilds providers (and so the Todoist sync token) only when the accounts changed or an enabled account has no provider yet, for example after `thyme account add` or once the keyring unlocks (review L5).
- **Routine detection:**
  - recurring Todoist tasks with a time (`routine.todoist_recurring_with_time`);
  - dated tasks in `routine.projects` and `routine.labels`;
  - recurring timed events from `routine.calendars` (account name or id).
- **Routine states:**
  - **Missed:** an item is missed `grace_min` (15) after its time. A task due on an earlier day is one `missed` item with no "N days" count.
  - **Done:** recorded when we complete a task, when the demo says so, or when a routine task's due moves past today between syncs (completed elsewhere). The sync data can't tell a completion from a postpone, so a forward move counts as done only from an hour before the item's time; an earlier move (a morning postpone of an evening item) just removes it from today (review L9). A task that is gone after a sync is not counted, because it can't be told from a deleted one; so the last occurrence of a series, completed elsewhere, isn't counted either.
  - **Carried-over misses** keep their original `HH:MM`, get a `day_label` ("Wed") and sort first (review H1).
  - **Calendar routines can't be checked off.** A past one counts as done, never missed, and CatchUp skips them.
- **Ranking:**
  - Candidates are tasks due within `ranking.horizon_days` (3), plus undated P1–P3.
  - `folded` counts every non-routine task not in `ranked`: overflow, recurring chores not yet due, tasks beyond the horizon and the undated someday pool, so nothing is hidden silently (review L8).
  - **Two clocks:** the order is scored on a quarter-hour clock, so it can't churn every minute; reasons and `overdue` use the real time. The free gap starts at the next quarter hour, the same cursor as the suggested slots, and the "Fits your free slot HH:MM–HH:MM" reason goes only to the task placed in that gap (review M1).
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
  - on a CalDAV account only the user's own calendars show; `accounts.calendars[].lock_hidden` changes that per calendar (see **CalDAV**);
  - `lock.hidden_projects` lists project names to hide. A project that has matched a name stays hidden when it is renamed: the engine remembers its id until that name is removed from the list. `thyme status` names such a project, so the config can be updated.
    - The ids are in the cache database. **If the cache is cleared or replaced because it was damaged, they are gone**, and a project renamed before that shows until its new name is listed.
    - A project renamed before the engine first saw it under the hidden name can't be recognised either;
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
  - **Opening:** only `https` links to the meeting hosts (Meet, Zoom, Teams, Jitsi) open, with the host taken from the WHATWG parse the opener uses, so `https://evil.example\.zoom.us/` is refused (review L3). `open_with` is split with POSIX quoting (`shlex`), so `firefox -P "Work profile" {url}` works; `{url}` is one argument and there is no shell (review L10).
  - **Google accounts:** Meet links get `authuser=<email>` when the account has `email`.
  - **Where links come from:** ICS `URL`, `X-GOOGLE-CONFERENCE`, or the first Meet, Zoom, Teams or Jitsi link in the description or location.
- **Sync interval:**
  - 2 min while unlocked and 10 min while locked, using logind `LockedHint` via `/org/freedesktop/login1/user/self` → `Display` session;
  - 5 min when logind is unavailable;
  - a sync on resume (`PrepareForSleep(false)`).
- **Feeds over https only:** production HTTP clients are `https_only`, which also refuses a redirect to `http://` (review L4).
- **Times for clients:** `DayView` and `LockSnapshot` carry `now_epoch`, `tz` and `utc_offset_min`, so clients use the daemon's clock and zone (review L6). Blocks ending at or after midnight end at `"24:00"` with `end_day_label` (H5), and a `next` on another day has a `day_label` (H4).
- **RRULE:** `thyme-providers/src/recur.rs` expands rules on `jiff`. No jiff-based crate was mature enough in December 2026 (`occur` was three weeks old and `jiff-rrule` four days old, each with one maintainer).
  - **Local time:** rules expand in the wall time of DTSTART's zone, so a series keeps its local hour across DST. A time in a DST gap moves forward by the gap; an ambiguous time is the first of the two.
  - **`HOURLY`** counts wall-clock hours, so every 8 hours from 06:00 stays at 06:00, 14:00 and 22:00. On the spring change day an hour that doesn't exist falls on the next one (shown once, but both count towards `COUNT`), and the time between two occurrences is an hour shorter. On the autumn day the repeated hour shows once, and that time is an hour longer.
  - **`UNTIL`:** on an all-day series only its date counts (H2). With a timed start, a date-only `UNTIL` lasts to the end of that day in the start's zone, and a floating one is read in that zone (H6).
  - **Fallback:** an unsupported rule, or an `UNTIL` before DTSTART, keeps one occurrence. An unsupported rule logs the UID's hash at debug.
  - **DTSTART that doesn't match its rule** is not an occurrence, as before (RFC 5545 leaves this undefined).
  - **Bounds:** work is counted in steps of about one day (an hour for `HOURLY`): 100,000 per series and 10 million per feed (about 0.2 s in a release build). Series past the feed's limit show nothing. UIDs over 1 KiB are hashed, and longer titles are cut.
  - **Memory:** the ICS parser reads a feed line by line and copies only folded lines. It keeps at most 40,000 `VEVENT`s and 200,000 `EXDATE`/`RDATE` values, and warns when it leaves some out. The worst feed under the 8 MiB cap adds about 14 MB (229 MB before); `tests/ics_memory.rs` holds it under 24 MB, because the systemd unit stops the daemon at 64 MB.
  - **Differences from `rrule` 0.14**, from 24,000 random rules, also checked against `occur` and python-dateutil:
    - `BYDAY=1MO,FR` gives both kinds of day; `rrule` kept only days matching both.
    - `BYDAY=-5FR` works; `rrule` refused it.
    - Times in a DST gap are kept; `rrule` dropped them, and refused a DTSTART in a gap or overlap.
    - `BYSETPOS` in a weekly rule counts from the start of the first week; `rrule` counted from DTSTART.
    - `BYWEEKNO` without `BYDAY` uses DTSTART's weekday (RFC 5545 §3.3.10); `rrule` gave all seven days. Week numbers match the ISO calendar; `rrule` and dateutil put some days around New Year in the wrong week.
- **Time zones:** a `TZID` can be an IANA name or a Windows name (CLDR's default mapping). Anything else falls back to the user's zone.
- **Changed occurrences:** `RDATE` adds occurrences (a period gives only its start). A `RECURRENCE-ID` override also shows when it moves an occurrence into the window from outside.
- **Bad provider data:**
  - **ICS:** a 200 response must open with `BEGIN:VCALENDAR` and close with `END:VCALENDAR`, or the sync fails and the old events stay. A calendar without events still clears the list.
  - **Todoist sync token:** a 400 on an incremental sync drops the token and retries once with a full sync. Todoist's docs name no error for a stale token, only 400 for a bad request. Auth, rate-limit and server errors keep the token.
  - **Todoist items:** an odd priority, duration or deadline is dropped. Any other unreadable item is skipped and counted in a warning, with ids at debug and never the title. If a full sync has no readable item at all, it fails. `Delta.skipped` lists their global ids, and the engine keeps the last known version of those tasks and never logs them as done.
- **CalDAV (`caldav.rs`, `dav.rs`):** read-only, `PROPFIND` and `REPORT` only. **Not tested against a real server.** The tests use invented answers after the RFC examples and the documented habits of Nextcloud, Fastmail and iCloud.
  - **Discovery:** the given address, then `/.well-known/caldav`, then `/`; from there the principal, the calendar home and the calendars. It repeats after a failed sync. There is no DNS (`SRV`) lookup, and only the first calendar home is used.
  - **Every sync** lists the home once. A calendar is fetched again only when its `getctag` or `sync-token`, its settings or the sync window changed. That makes `sync-collection` unnecessary: we need the events in the window, not every change.
  - **Fetching** is a `calendar-query` for the window plus a day on each side. The ICS parser reads the result, so its rules, limits and zone handling apply. Invitations the user declined (by `email` or `username`) are hidden.
  - **All or nothing:** if one calendar fails, the sync fails and the old events stay, shown as stale. The log names the calendar's id; `disabled = true` skips it.
  - **Settings per calendar:** one account holds all calendars. `[[accounts.calendars]]` with an `id` can set `name`, `calendar_color`, `lock_hidden` and `disabled`. The id is the last part of the calendar's address: names can be changed by whoever shares the calendar, and an exclusion must not depend on them.
  - **Lock screen:** an account's `lock_hidden = true` hides everything. Otherwise the calendar's own setting counts. Without one, only calendars whose owner is the user show (interview, "Trims"); shared calendars and those with no known owner stay hidden. The engine decides this for every lock view, so a changed config also covers cached events.
  - **Colour:** the calendar's setting, then the server's, then the account's.
  - **Mirrors of Todoist** are detected per calendar, so one does not hide the rest of the account.
  - **The password** goes only to the scheme, host and port in the account's `url`, with one exception: from `caldav.icloud.com` also to `pNN-caldav.icloud.com`. The rule is checked before every request, redirects included. A server that names any other host gives an error that says to use that host's address. So a domain whose well-known address leads to another host needs that host's address in the config.
  - **XML:** `roxmltree` with DTDs refused, so there are no entities. Limits per answer: 4 MiB, 100,000 nodes, 50,000 attributes, 32 levels. Hostile answers add under 18 MB (`tests/caldav_memory.rs`). Errors hold no address, user name or part of an answer.
- **Lock timeline:** blocks that ended over an hour ago are dropped first, then the oldest past ones, so the next 12 fit (L1).
- **Busy blocks:** ICS events titled `Busy` (or untitled) become `busy` timeline blocks.
- **Bin days:** a title with the word bin, bins, recycling, rubbish, trash, garbage or compost shows as `bin` in Ahead, even when it is a routine task.
- **Untrusted times:** every operation on event or task times saturates (`thyme_model::clock::plus`/`minus`), because jiff's operators panic on overflow and release builds abort on panic. Tests cover events at `Timestamp::MIN`/`MAX`.
- **Lock exclusions after an action:** a task we complete or catch up is removed from the views at once. It stays in a `closed` list until its account syncs again, so the exclusions still apply to its done record.
- **No accounts:** the daemon still serves every interface, with `sync.state = needs_signin` and a hint. If the keyring is missing, accounts stay paused with `secrets_locked`, and cached data still shows.

## Gaps (v0.1)

- **Encrypted-file secret fallback (review L7): still a stub, on purpose.** With no Secret Service, `SecretError::FallbackUnavailable` gives a clear message, accounts pause as `secrets_locked`, cached data still shows, and nothing is written in plaintext.
  - **Why not `oo7`'s file backend now:** it encrypts with a key derived from a master secret (`file::UnlockedKeyring::open(name, secret)`). Its only automatic source, `Secret::sandboxed()`, comes from the XDG secret portal, which needs a running Secret Service, the very thing that is missing.
  - **Options and why they fail:** a daemon has no UI to ask for a password. A key stored next to the file is plaintext in disguise. A key derived from machine data (machine-id, uid) is readable by anything that can read the file.
  - **What a real fix needs:** an unlock step (`thyme secrets unlock` reading a passphrase, or a KCM prompt) that hands the passphrase to `thymed` over D-Bus for the session. That is a design decision for the owner, so the `AGENTS.md` invariant ("they go to an encrypted file") needs a v0.1 exception note or that step in M1b.
- **Todoist:** there is no OAuth and no `RotatingTokenStore` (personal tokens don't rotate). `atomic_write` is in place, with a simulated-crash test, for when OAuth lands.
- **Google:** there is no Google OAuth; the ICS secret address covers v0.1. The rest of M1b is not built.
- **Missing Todoist data:** labels, sections and saved filters aren't fetched beyond what items carry (label names).
- **Recurrence history:**
  - The "Every 2 days, missed the last 4" reason needs history we don't have, so recurring overdue chores read "Every week, catch up".
  - The week strip's done/missed counts come only from the local log, starting at install.
- **ICS:** `FREQ=MINUTELY` and `SECONDLY`, `RSCALE`, `HOURLY` on an all-day event and more than 48 times a day (or an hour, for `HOURLY`) fall back to one occurrence. The log warns with a count per feed when that count changes. `EXRULE`, `RANGE=THISANDFUTURE`, the length of an `RDATE` period, and custom `VTIMEZONE` rules are ignored.
- **Month dots:** they cover the sync window (today − 7 to today + 9 days), not the whole month.
- **Not built (later milestones):** `Settings1` (KCM), the Unix-socket API and the 72 h soak. Nudges, notifications and DND are in `nudges-notes.md`.
- **Identifiers:** every name comes from `thyme_model::ids`, except the zbus `#[interface(name = …)]` and `#[proxy]` literals, which the macros require. A contract test checks the served names against `ids`. A rename also touches `packaging/dbus/io.github.tahmidul612.Thyme.service.in`.

## Budget

`thymed --demo` (release build, private bus, after five rounds of `today`, `ahead` and `Snapshot` calls), measured with `ps -o rss,cputime` after 2 min:

- RSS: 11.7 MB (VmHWM 11.7 MB), with and without the logind watcher, within the 25 MB budget;
- CPU time 0 s over the 2 min, in both modes;
- one OS thread (tokio current-thread); 10 open fds, or 12 with the logind watcher;
- one scheduler task, which sleeps until the next boundary.

**A busy loop was found and fixed before hand-off.** Without logind (`--no-logind`, or no system bus), the scheduler polled a closed watch channel and spun at 100 % CPU. The branch is now disabled once the channel closes. `run_loop_sleeps_when_the_lock_watcher_is_gone` measures thread CPU and fails without the fix.
