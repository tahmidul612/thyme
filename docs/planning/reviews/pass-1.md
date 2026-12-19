# Review pass 1: correctness and security

Branch `feature/v0-1` at `7c5a119`. Read-only review.

**Baseline:** `cargo test --workspace` is green (all suites pass) and `bash plasma/tests/run.sh` is green (27 QML tests), and `scripts/check-lockscreen.sh` passes.

**Method:**
- `thymed --demo --no-logind` on a private `dbus-daemon`, poked with `gdbus`. The config files were in a scratch directory: an empty one (system zone, America/New_York), `Europe/London`, and `Asia/Kathmandu`, which puts "now" in the late evening.
- A scratch crate outside the repo that calls `thyme_providers::ics::parse_feed` on hand-written feeds.
- A scratch copy of the lock package, mutated, run through `scripts/check-lockscreen.sh`.

No real credentials or APIs were used.

**Counts:** critical 0 · high 6 · medium 2 · low 10.

No security invariant is broken:
- `LockView1` exposes only `Snapshot` and `Changed` (checked with introspection).
- The greeter package is pure QML behind a `Loader`, and all text is `PlainText`.
- `Join` builds an argv with no shell.
- Secrets never reach logs: `net_err` strips URLs and `Secret` has a redacted `Debug`.

The encrypted-file fallback is missing (L7), but the daemon fails closed and never writes plaintext.

---

## High

### H1. A missed routine item from an earlier day shows at its old wall-clock time today (the "18:00 missed at 10:42" bug)

- **Where:** `crates/thyme-routine/src/lib.rs:143-174` (with `crates/thyme-engine/src/views.rs:387-395`, `plasma/lockscreen/contents/ui/lock/TodayLane.qml:34-47`).
- **Root cause:** `today()` keeps any routine task with `date <= today`.
  - For `date < today` it sets `state = Missed` and `from_earlier_day = true`, but keeps `time = Some(original clock time)`.
  - `routine_view` emits that time unchanged, and `from_earlier_day` is dropped. The contract has no field to carry it.
  - So the demo's "Water the plants" (fixture `day: -2, time: 18:00`, every 3 days) arrives as `{"time":"18:00","state":"missed"}` and sorts between 13:00 and 19:30.
  - The lock lane then draws a red "missed" step at 18:00, below the now marker.
- **Verified:** demo at local 10:45 returned `Water the plants 18:00 missed` while `Lunch walk 13:00` was `next`. In `Europe/London` (15:45) it was the same.
- **Failure scenario:** any routine task left undone on a previous day (the common case for "every 3 days" chores) shows as missed at a future time today. This looks like a clock or zone bug, and it also counts toward today's `missed`/`total`.
- **Owner:** engine (contract); plasma follows.
- **Fix:** emit carried-over occurrences as untimed (`time: ""`, sorted first, as the contract already allows), or add `"carried": true` / `"since": "Wed"` to `routine.items[]` and LockSnapshot. The lane would then render those in a "from earlier" row, not on the hour rule. Add a routine unit test: earlier-day item with a later wall time, `now` before that time.

### H2. All-day recurring events with `UNTIL=<date>` vanish completely

- **Where:** `crates/thyme-providers/src/ics.rs:407-447`.
- **Root cause:** a DATE `DTSTART` is rewritten to `DTSTART:YYYYMMDDT000000Z`, but the RRULE is passed through unchanged.
  - `UNTIL=20271231` (a DATE, which RFC 5545 requires when DTSTART is a DATE, and which Google emits) then mismatches the UTC date-time DTSTART, and `rrule` rejects the set.
  - The UTC retry only runs for `IcsTime::At`, so the code returns `vec![start]`, the first occurrence, which is long outside the window.
- **Verified:** scratch harness, `DTSTART;VALUE=DATE:20260105`, `RRULE:FREQ=WEEKLY;UNTIL=20271231` gave **0 occurrences**. The same event without UNTIL gave the expected weekly dates.
- **Failure scenario:** weekly bin day, birthdays with an end date, school terms and other all-day series with an end date never appear in Today, Ahead, the month dots or the lock screen.
- **Owner:** engine.
- **Fix:** when DTSTART is a DATE, rewrite a date-only `UNTIL=YYYYMMDD` to `UNTIL=YYYYMMDDT000000Z` (or `T235959Z`) before parsing. Add the case to `fixtures/calendar.ics` tests.

### H3. CatchUp completes non-recurring routine tasks at Todoist

- **Where:** `crates/thyme-routine/src/lib.rs:81-92` and `:210-216`; `crates/thyme-engine/src/engine.rs:981-1020`.
- **Root cause:** `is_routine_task` accepts any dated task in a configured routine project or label (the chosen-project source in `interview.md` round 3), whether or not it recurs.
  - `catch_up_plan` returns every missed `Source::Task`.
  - `catch_up` sends `Action::Close` for each. For a non-recurring Todoist task, `item_close` completes it for good.
  - The engine then removes it from the views. The contract says CatchUp "moves missed routine occurrences to their next occurrence"; a one-off task has none.
- **Verified live:** demo with `[routine] projects = ["Personal"]`.
  - The one-off "Call a friend" (Personal, due 2 days ago, not recurring) showed as a `missed` routine item.
  - `Agenda1.CatchUp` returned `3`.
  - Afterwards "Call a friend" was gone from routine, ranked and timeline. The demo provider removes a closed non-recurring task, exactly as Todoist's `item_close` would.
  - In code, `is_routine_task` has no `recurring` check on the project/label branch, and `catch_up` never checks `task.recurring`.
- **Failure scenario:** the user sets `routine.projects = ["Routine"]` and has a one-off "Renew passport photo" in that project, due yesterday. One click on "Catch up" marks it done in Todoist, and it disappears.
- **Owner:** engine.
- **Fix:** in `catch_up_plan` (or `catch_up`), only advance occurrences whose task is `recurring`. Leave one-off missed items alone, or reschedule them with `Reschedule` to today/tomorrow. Add a unit test.

### H4. Tomorrow's first event is sent as `next` with only `HH:MM`, and clients show it as "now"

- **Where:** `crates/thyme-engine/src/views.rs:202-223` (window is `now + 24 h`, not today); `plasma/lockscreen/contents/ui/lock/TodayView.qml:22,126`; `plasma/plasmoid/contents/ui/CompactHorizontal.qml:24-31`, `DesktopView.qml:19`, `ToolTipView.qml:17`.
- **Root cause:** `next` may be an event on the next calendar day, but it carries only `start: "HH:MM"`.
  - Every client recomputes the countdown as `minutes(start) - nowMin` (the contract tells them to), which goes negative.
  - The lock prints `qsTr("now")` for `nextIn <= 0`.
- **Verified:** demo in `Asia/Kathmandu` at 21:34 returned `next = {"title":"Climbing session","start":"18:30","in_min":1255}` (tomorrow). The LockSnapshot had the same values. `TodayView` therefore shows "Climbing session · now", and the morning line says "First up: Climbing session at 18:30."
- **Failure scenario:** every evening after the last event of the day, the lock screen's next card says the next event (tomorrow) is happening now.
- **Owner:** engine (contract) + plasma.
- **Fix:**
  - Either restrict `next` to events that start before today's midnight (`free_until` already is), and show "Free for the rest of the day";
  - or add `"day_offset": 1` or `"date"` to `next` (DayView and LockSnapshot), and have clients add `1440 × day_offset` to the countdown and label it "tomorrow".
  - Update `docs/api/dbus.md` in the same commit.

### H5. Events that end at or after midnight get `end: "00:00"` and draw as 15–30 min blocks

- **Where:** `crates/thyme-engine/src/views.rs:248-249` (`hhmm(en.min(de))`) and `:281` (tasks). Clients: `plasma/lockscreen/contents/ui/lock/TodayLane.qml:60`, `plasma/plasmoid/contents/ui/TodayTimeline.qml:29-30`, `CompactVertical.qml:39`.
- **Failure scenario:** a 22:00–00:00 event, or a 23:00–01:00 one, is emitted with `end: "00:00"`. Every client sees `e <= s` and substitutes `s + 15` (lane, popup) or `s + 30` (vertical rail). The block is drawn a fraction of its length, and `past` / "Then …" lines compare against the wrong end. The same applies to a timed task whose duration crosses midnight.
- **Verified:** by code. The clamp to `de` (local midnight) formats as `00:00`, and all three clients treat `end <= start` as "unknown".
- **Owner:** engine (contract) + plasma.
- **Fix:** emit `"24:00"` when the clamped end equals the day end, document it in `dbus.md`, and have `Util.minutes` / `Theme.toMin` accept 24:00. Alternatively, clients treat `end <= start` on an event as 1440.

### H6. A TZID start with a floating `UNTIL` drops the whole series

- **Where:** `crates/thyme-providers/src/ics.rs:426-447`.
- **Failure scenario:** `DTSTART;TZID=America/New_York:20260105T093000` with `RRULE:FREQ=WEEKLY;BYDAY=FR;UNTIL=20271231T093000` (no `Z`, which several producers emit) is rejected by `rrule`. The UTC retry keeps the same floating UNTIL, so it fails too, and the code returns only the first occurrence.
- **Verified:** scratch harness gave 0 occurrences in the window. The same rule with `UNTIL=…Z` gave 5.
- **Owner:** engine.
- **Fix:** normalise `UNTIL` before parsing. A floating date-time is interpreted in the DTSTART zone and converted to UTC `…Z`; a date-only value is handled as in H2. Log the rule's UID hash at `debug` when a series falls back to one occurrence.

---

## Medium

### M1. Ranking reasons run on a quarter-hour clock and disagree with the suggested slots

- **Where:** `crates/thyme-engine/src/views.rs:289-298` (`rank_now` floored to 15 min); `crates/thyme-rank/src/lib.rs:145-165`, `:237-252`, `:407-409`.
- **Failure scenario:**
  - "Fits your free N before HH:MM" uses the gap from `rank_now` to the next busy block.
  - The suggestions start at the *next* quarter after `rank_now`, so a gap of 15 min or less can never hold the suggestion the reason promises.
  - Every short task claims the same gap.
  - Overdue and "Due at X, start soon" also lag by up to 14 min, because they are computed against `rank_now`.
- **Verified:** demo at 10:45.
  - Ranks 1 and 5 both said "Fits your free 15 min before 11:00": a 10 min task and a 10 min task, 20 min in a 15 min gap.
  - The suggestion for rank 1 was placed at 11:30–11:40, after the dentist.
  - At 10:59 the reason still reads "free 15 min".
- **Owner:** engine.
- **Fix:**
  - Compute the gap from the same cursor `suggest()` uses (next quarter hour) and the real `now`.
  - Consume the gap as tasks claim it, or give the gap-fit reason only to the task actually placed there, and reuse the suggestion's slot in the text ("Fits 11:30–11:40").
  - Keep the 15-min floor only for the sort order, not for `overdue`.
- **Why medium, not high:** the order of the list is reasonable; only the one-line reason text and its timing are wrong.

### M2. Snoozing a recurring Todoist task is guarded only by provider-local state

- **Where:** `crates/thyme-engine/src/engine.rs:955-978` (no `task.recurring` check), `crates/thyme-providers/src/todoist.rs:273-278`, `crates/thyme-providers/src/demo.rs:204-212`, `engine.rs:1180-1188` + `:525-605` (every `Refresh()` rebuilds providers).
- **Failure scenario:** the contract says `Snooze` returns `false` for a recurring Todoist task, because an `item_update` with a plain date can drop the recurrence.
  - Verified facts:
    - `Engine::snooze` never checks `task.recurring`, although the engine has it, including for tasks loaded from the SQLite cache.
    - Demo mode never refuses: `Snooze demo:t-laundry later_today` returned `(true,)` for a recurring task, which breaks the contract.
  - The only real guard is `TodoistProvider.recurring`, an in-memory map filled only by a *successful* `sync()`. It is empty after every daemon start and after every `Refresh()`, which rebuilds the providers (L5).
    - A normal Refresh is not a race: `sync_now` holds the providers mutex across the network call, so a queued Snooze waits for it.
    - The reachable case is a start or Refresh whose first sync fails with an error other than a network one (429, 5xx, a parse error). The views keep showing the cached recurring tasks, and their snooze chips stay active.
    - `recurring.get(id)` is then `None`, so the code takes `unwrap_or(false)` and sends `item_update`, which can strip "every week" from the task.
- **Verified:** `gdbus` against the demo; the provider and engine paths were read in code. The Todoist failure path was not run, because no real API was used.
- **Owner:** engine.
- **Fix:**
  - In `Engine::snooze`, return `false` when `task.recurring` (before calling the provider); keep the provider check as defence in depth.
  - Make `DemoProvider::act` refuse too.
  - Separately, only rebuild providers when the account list or secrets changed (see L5).

---

## Low

### L1. Lock timeline keeps the first 12 blocks of the day, not the next 12

- **Where:** `crates/thyme-engine/src/sanitize.rs:118` (`truncate(MAX_TIMELINE)` after `views.rs:313` sorts by start). Also `to_bounded_json` pops from the end (`:175-176`).
- **Failure scenario:** on a busy day (events, timed tasks and up to 3 suggestions), past morning blocks fill the 12 slots and the evening's events never reach the lock lane.
- **Owner:** engine.
- **Fix:** before truncating, drop items with `past == true` that ended more than about 1 h ago, or keep the 12 nearest to now. Pop past items first when shrinking for size.

### L2. `check-lockscreen.sh` misses some greeter-hostile constructs

- **Where:** `scripts/check-lockscreen.sh:47,76-86`.
- **Verified:** each mutation was appended to a scratch copy, and every one passed the check:
  - `Window { visible: true }` (Qt 6 exports `Window` from `QtQuick`, and `QtQuick.Window` is allowlisted). This creates a new top-level surface inside the greeter.
  - `Qt["qu" + "it"]`. The ban is textual only.
  - `PlainText { textFormat: 2 }`. Numeric enum values bypass the `Text.RichText` / `StyledText` / `AutoText` patterns (1 = RichText, 2 = AutoText).
- **Owner:** plasma.
- **Fix:**
  - Ban `\bWindow[[:space:]]*\{`, `ApplicationWindow`, `Popup`, `Qt\[` and any `textFormat:` outside `PlainText.qml`.
  - Make `PlainText.qml` pin `textFormat` as a `readonly`/final binding, or re-assert `Text.PlainText` in `onTextFormatChanged`.
  - Add the three cases to `check-lockscreen-selftest.sh`.

### L3. The meeting-host allowlist can be bypassed with a backslash

- **Where:** `crates/thyme-providers/src/ics.rs:297-310` vs `crates/thyme-engine/src/join.rs:12-15`.
- **Failure scenario:** `https://evil.example\.zoom.us/j/1` passes `find_meeting_link`, which splits on `/` and sees the host as `evil.example\.zoom.us`. `Url::parse` (WHATWG) treats `\` as `/`, so the parsed host is `evil.example`.
  - **Verified:** scratch harness; `url` returns `host = "evil.example"`.
  - So `Join` opens an arbitrary https site from an invite.
  - The impact is limited (https only, the same as clicking a link in the invite), but it defeats the allowlist.
- **Owner:** engine.
- **Fix:** in `find_meeting_link`, parse with `Url::parse` and check `url.host_str()` against `MEETING_HOSTS` (exact or `.`-suffix). Re-check the host in `join::command`.

### L4. The ICS client follows https → http redirects

- **Where:** `crates/thyme-providers/src/net.rs:12` (`.https_only(false)`); `ics.rs:75-86` checks the scheme of the first URL only.
- **Failure scenario:** a feed host (or a MITM on a later hop) answers 301/302 to `http://…`. reqwest follows it and parses a plaintext, tamperable body as the user's calendar. The event titles come from it, and so do the Join links (those still need https).
- **Owner:** engine.
- **Fix:** build the client with `https_only(!allow_http)`, or use a redirect policy that refuses scheme downgrades.

### L5. Every `Refresh()` rebuilds all providers (full Todoist sync, cleared state)

- **Where:** `crates/thyme-engine/src/engine.rs:1180-1188`, `:1119-1143` (`reload_config` returns `true` on any successful parse).
- **Failure scenario:** each press of the plasmoid's refresh, or each `thyme` call that refreshes, throws away the Todoist `sync_token`, the project map and the recurring map, and forces a full sync. That costs bandwidth and rate limit, and it enables M4.
- **Owner:** engine.
- **Fix:** compare the new config's accounts (ids, kinds, disabled, colours) with the old ones and call `configure()` only on a difference; otherwise just sync.

### L6. QML clients use the system clock and zone; the daemon uses `general.timezone`

- **Where:** `plasma/lockscreen/contents/ui/Agenda.qml:84-89`, `plasma/plasmoid/contents/ui/Util.js:16-18,43-47` vs `crates/thyme-engine/src/engine.rs:174-180`.
- **Failure scenario:** with `general.timezone` set to anything but the system zone (it is a supported config key), every countdown, now marker and past/next split in the panel, popup and lock screen is off by the zone difference. The `HH:MM` strings are in the daemon's zone; `nowMin` is in the system's.
- **Owner:** engine + plasma.
- **Fix:** add `"utc_offset_min"` to DayView and LockSnapshot, and have clients compute `nowMin` from UTC plus that offset. Or drop the config key for v0.1 and document "uses the system zone".

### L7. Invariant gap: no encrypted-file fallback for secrets

- **Where:** `crates/thyme-auth/src/lib.rs:32-37`, `crates/thymed/src/main.rs:67-77`; `AGENTS.md` § Security Invariants ("When it is missing, they go to an encrypted file, never plaintext").
- **Failure scenario:** on a session without a Secret Service, accounts stay paused (`secrets_locked`). This fails closed and never writes plaintext, so the security property holds. The documented fallback simply does not exist yet.
- **Owner:** engine.
- **Fix:** either implement the `oo7` file backend, or record the v0.1 exception in `AGENTS.md` / `docs/plan.md` so the invariant text matches the code.

### L8. `folded` leaves out undated P4 tasks and tasks beyond the horizon

- **Where:** `crates/thyme-rank/src/lib.rs:352-360` ("someday pool, not counted").
- **Failure scenario:** plan §7 says "p4 tasks with no date … fold away; nothing is hidden silently, there is always a '+N folded' line". In the demo, "Build a shelf" and "Try a new soup recipe" appear in no list, and `folded` is 2, which counts only the recurring chores and the overflow.
- **Owner:** engine.
- **Fix:** count the skipped someday and out-of-horizon candidates in `folded`, or change plan §7 and the contract text to say what is counted.

### L9. `detect_done` logs a postponed recurring routine task as done

- **Where:** `crates/thyme-engine/src/engine.rs:312-334`.
- **Failure scenario:** the user drags today's 08:00 "Morning stretch" to tomorrow in the Todoist app. The next sync sees the due move forward from a today date, logs `done: true`, and the routine shows it as done and counts it in the week strip.
- **Owner:** engine.
- **Fix:** treat it as done only when the new due is the series' next occurrence: either the item's `completed_at` / activity is available, or the due moved by at least one recurrence step *and* the move happened without a local reschedule. At minimum, ignore moves to tomorrow for "every day" series, or log them as `missed`. Alternatively, document the limitation.

### L10. `open_with` templates cannot quote arguments

- **Where:** `crates/thyme-engine/src/join.rs:25-32`.
- **Failure scenario:** `open_with = 'firefox -P "Work profile" {url}'` becomes the argv `["firefox","-P","\"Work","profile\"",url]`, so the per-account browser profile (the `authuser` spike's other half) fails for any name with a space. This is not an injection: there is still no shell.
- **Owner:** engine.
- **Fix:** split with `shlex::split` (it is still argv, still no shell). Reject a template that does not parse.

---

## Checked and fine

- **LockView1 surface:** methods `Snapshot` only, signals `Changed` (introspection on the demo).
- **Sanitiser:** it strips C0/C1 controls, bidi and zero-width characters, URLs, Markdown and `<>*`, caps strings at 80 characters, keeps colours only when they are `#rrggbb`, and bounds the JSON at 16 KiB. The QML refuses anything over 16 384 chars or with a non-v1 payload.
- **Titles-off mode:** no title-derived text survives (reasons, summaries and load labels carry no titles).
- **Lock exclusions:** `lock_hidden` and `hidden_projects` are applied to events, tasks and done records before the snapshot is built.
- **Control1:** bad states and times return `InvalidArgs`. `off` > `morning` > `night` > `day` is implemented as specified, and morning ends on unlock.
- **Join:** argv-only, `https` required, `authuser` appended only for `meet.google.com` and only when absent. `javascript:`, `file:` and `http:` are refused.
- **Snooze:** unknown preset → `InvalidArgs`. The DST-safe re-zoning in `snooze_due` is correct.
- **Todoist:** priority mapping (API 4 → 1), floating vs `Z` dues, and dues with a fixed timezone.
- **ICS:** TZID weekly with `UNTIL…Z`, floating times, unknown Windows zones (fall back to the user zone), EXDATE (timed and all-day), overrides and cancellations.
- **Secrets:** they are read from stdin without echo, and `reqwest` errors are stripped of URLs. Every committed fixture was grepped: `crates/thyme-providers/fixtures/*`, `plasma/dev/fixtures/*`, the test sources and the proptest regressions. Only placeholder tokens were found (`test-token-not-real`, `fixture-sync-token-*`) and no real hosts. The daemon's demo logs showed no secrets either.
- **Contract shape:** the key sets of live `Today`, `Ahead(3)`, `Snapshot` and `Status` were diffed against the `docs/api/dbus.md` examples.
  - No key is missing or extra, apart from the contents of lists that happened to be empty.
  - Optional values arrive as `null`, never omitted: `sync.message`, `someday_pick`, `drift_alert` and `timeline[].color` were all seen.
- **Greeter files:** all 14 were read (`main`, `Agenda` and the 12 under `lock/`).
  - Every snapshot access goes through `Theme.list` / `Theme.str` / `Theme.title` or `|| ({})`, so a partial snapshot renders as blanks rather than throwing. That includes the daemon's minimal `fallback_json`.
  - There are no input handlers or focus, and every text element is `PlainText` or `NumText`, which derives from `PlainText`.
  - The only file read is the bundled font, through `FontLoader`. It is an explicit exemption in the check script, so a missing font falls back to `sans-serif`.
- **Window edge (not a finding):** `ics.rs:450` `window_start.checked_sub(len)` fails for a day-unit `Span` (jiff `Timestamp` arithmetic rejects days), so all-day occurrences that fall exactly on the first day of the window (today − 7) are dropped in zones west of UTC. It is invisible to the user.

## Not reviewed in this pass

- `crates/thyme-auth/src/keyring.rs` (oo7 calls).
- `crates/thyme-engine/src/store.rs` (SQLite schema and migrations).
- `crates/thyme-cli` beyond the secret prompt in `accounts.rs`.
- `crates/thymed/src/logind.rs`.
- Most plasmoid views (`PopupView`, `DesktopView`, `TaskList`, `TaskRow`, `WeekStrip`, `MiniMonth`, `StatusBanners`, the config pages). Only `AgendaClient`, `Util.js`, `TodayTimeline`, `CompactHorizontal` and `CompactVertical` were read.
- `scripts/install-dev.sh` and `plasma/stage.sh`, except the lines that copy `Ids.js` and the font.
- The greeter smoke script (`plasma/dev/greeter-smoke.sh`). It was not run, because that needs `kscreenlocker_greet`.
