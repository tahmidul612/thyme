# D-Bus API v1 (contract for v0.1)

`thymed` and every front-end build against this contract. If you change it, change this file in the same commit and bump nothing silently.

- **Bus:** session bus.
- **Well-known name:** `io.github.tahmidul612.Thyme`.
- **Object path:** `/io/github/tahmidul612/Thyme`.

The owner segment is the GitHub account that hosts the repository (`tahmidul612`). Every identifier comes from one constants module (`thyme-model::ids`) and one QML file (`plasma/common/Ids.js`), so the rename is scripted.

Payloads are **JSON strings** (`s`), so pure-QML clients can `JSON.parse` them. Every payload has `"v": 1`. Times are local wall-clock strings `"HH:MM"`; dates are `"YYYY-MM-DD"`. `now` is the daemon's view of the current time, so clients render consistently.

## `io.github.tahmidul612.Thyme.Agenda1` (panel, popup, desktop, CLI)

| Member | Signature | Notes |
| --- | --- | --- |
| `Today()` | `→ s` | A `DayView` (below) |
| `Ahead(u days)` | `→ s` | An `AheadView`; `days` is clamped to 1–7 |
| `Complete(s task_id)` | `→ b` | Closes the task at the provider; on success the task leaves the views at the next `Changed`. `false` also means that the task is no longer the one that was shown: see "Task ids" below |
| `Snooze(s task_id, s preset)` | `→ b` | `preset` ∈ `later_today`, `tomorrow`, `next_week`; another preset is an `InvalidArgs` error. Returns `false` for a recurring Todoist task (v0.1 does not reschedule those, to keep their recurrence) |
| `CatchUp()` | `→ u` | Moves missed routine occurrences to their next occurrence; returns how many moved |
| `MoveOverdue()` | `→ u` | Moves every overdue task that doesn't repeat, and isn't assigned to someone else, to today, and returns how many the provider accepted. A task keeps its time of day if that is still to come today, else it becomes all-day. One refusal doesn't stop the rest; an account that can't be reached twice is left alone. Compare the result with `overdue_movable` to see whether any failed. Tasks are sent one by one, so allow a long call timeout. The daemon never does this by itself |
| `Join(s event_id)` | `→ b` | Opens the meeting link of any event (the `next` one or any timeline event) with the account-aware handler; clients never see the URL. `false` when the event has no `https` link |
| `ResetLearning()` | `→ b` | Forgets the learned ranking, so the plain rules order tasks again. `false` when the saved file could not be removed: the reset then lasts only until the daemon restarts |
| `Refresh()` | `→ ()` | Requests an immediate sync |
| `Changed(u generation)` | signal | Emitted after any change to the views: new data, an action, or a rollover (the next event or a routine item changes, the lock state changes, the day changes). **Not** emitted per minute; clients compute countdowns locally from `now` |

### `DayView`

```json
{
  "v": 1, "generation": 42, "now": "13:42", "now_epoch": 1795786920, "tz": "Europe/London", "utc_offset_min": 0,
  "date": "2026-11-27", "weekday": "Friday",
  "sync": {"state": "ok|stale|offline|secrets_locked|needs_signin", "updated_min_ago": 1, "message": null},
  "all_day": [{"title": "Long weekend away", "detail": "day 3 of 7", "calendar_color": "#87b188"}],
  "next": {"event_id": "e1", "title": "Lunch", "start": "14:00", "end": "15:00", "in_min": 18, "joinable": false,
           "day_label": null, "end_day_label": null},
  "free_until": "14:00",
  "timeline": [{"id": "e1", "kind": "event|task|suggested|busy", "title": "Lunch", "start": "14:00", "end": "15:00",
                "color": "#87b188", "past": false, "joinable": false, "end_day_label": null}],
  "routine": {"done": 3, "total": 9, "missed": 1,
              "items": [{"id": "r1", "title": "Breakfast", "time": "08:00", "state": "done|missed|next|upcoming", "day_label": null}]},
  "ranked": [{"task_id": "todoist:t1@2026-11-25", "rank": 1, "title": "Call a friend", "reason": "Quick 15 min, do it before lunch",
              "meta": "due Wed", "overdue": true, "priority": 4, "duration_min": 15, "recurring": false}],
  "folded": 4, "overdue": 7, "overdue_movable": 5,
  "drift_alerts": [{"title": "Morning stretch", "late": "5 h 42"}],
  "month": {"year": 2026, "month": 11, "busy": ["2026-11-27", "2026-11-28"]}
}
```

- **Clock and zone:** every `HH:MM` is in the daemon's zone `tz` (IANA). Clients compute "now" from `now_epoch` and `utc_offset_min`, not from their own clock or zone.
- **Which event `next` is:** one that starts within 30 min (the soonest), else the running event that started last, else the first one to start within 24 h. So a meeting inside a long event takes over 30 min before it starts and stays until it ends.
- **Other people's tasks:** a task assigned to someone else in a shared project is left out of every view and count, unless `general.show_others_tasks` is on.
- **Days other than today:**
  - `next` may start on a later day (or, while running, an earlier one); then `day_label` is `"Tomorrow"`, `"Yesterday"` or a weekday such as `"Sat"`, and `in_min` is the true minutes until it starts, across midnight. It is `null` today.
  - An end at or after the start day's midnight is sent as `"24:00"`. When the block really ends on a later day, `end_day_label` names that day (`"Tomorrow"`, `"Sat"`); an end at exactly midnight has `"24:00"` and `null`. This applies to `next` and to `timeline[]`.
  - `routine.items[].day_label` is set only for a missed occurrence carried over from an earlier day: `"Yesterday"`, a weekday within a week, else `"20 Nov"`. Its `time` stays the original `HH:MM`, so render it as "Wed 18:00 · missed". Carried-over items come first, oldest first.
- **`sync.message`** is a short line for the user, or `null`. It can be set while `state` is `ok`: a config file with a mistake is ignored (the previous settings stay in effect) and the message says where it is, e.g. ``Config file ignored, line 4: unknown field `headings` ``. If the file is unusable when the daemon starts, there are no accounts, so `state` is `needs_signin` with that message.
- **`sync.state`** `needs_signin` also covers a calendar address the server no longer knows (404 or 410): it needs a new address.
- `folded` counts every candidate task that is not in `ranked`: overflow beyond the top N, recurring chores not yet due, tasks beyond the look-ahead window, and undated someday tasks. Routine items are never ranked or folded.
- **Task ids:** treat `ranked[].task_id` as opaque and send it back as it is. It names the task and the occurrence that was shown, because a repeating task keeps its id when it moves to its next date. If the task has moved since, done or rescheduled here or elsewhere, `Complete` and `Snooze` change nothing and return `false`.
  - An id without the `@…` part still works, as in v0.1. It means the occurrence the daemon holds when the call arrives, and never completes a repeating task that isn't due before tomorrow.
  - Every action first syncs data that is more than 10 s old, so it can take two network requests. `CatchUp` and `MoveOverdue` make the same check for each task.
- `overdue` counts every overdue task, ranked or folded, by the same test as `ranked[].overdue`. Routine items are not counted; they have `routine.missed`.
- `overdue_movable` is how many of `overdue` `MoveOverdue()` would move: those that don't repeat and aren't assigned to someone else.
- `ranked[].recurring` is `true` for a repeating task. `Snooze` always refuses those, so clients can hide the control.
- `ranked[].reason` may be `"Fits your free slot 10:45–10:55"` only for the task actually placed in the next free gap (the same slot as its `suggested` timeline block).
- `priority` is the user-facing Todoist number: 1 is most urgent, 4 is none (the API's 4 maps to 1).
- `timeline[].joinable` is `true` for an event with a meeting link that starts within 10 min or is running; it is `false` for every other item.
- `timeline[]` items of kind `suggested` carry the Hearth accent `#f0a45e` as `color`.
- `routine.items[].time` and Ahead `items[].time` are `""` for untimed items.
- `month.busy` lists the days of the current month with any event or task, for the popup's mini-month dots.
- Optional values (`next`, `free_until`, `sync.message`, `duration_min`, `someday_pick`, …) are `null`, never omitted.

### `AheadView`

```json
{
  "v": 1, "generation": 42, "range_label": "Sat 28 – Mon 30", "summary": "Catch-up chores Saturday, a light Sunday.",
  "days": [{"date": "2026-11-28", "label": "Tomorrow", "short": "Sat 28", "load_pct": 60, "load_label": "3 chores · 2 h 30",
            "items": [{"time": "10:00", "title": "Fridge clean-out", "kind": "task|event|bin|allday"}],
            "routine_summary": "Routine as usual"}],
  "week": [{"date": "2026-11-23", "dow": "Mon", "day": 23, "load_pct": 70, "done": 5, "missed": 0, "is_today": false}],
  "someday_pick": {"task_id": "t9", "title": "Build a shelf"},
  "review": {"range_label": "Mon 23 – Sun 29", "done": 24, "missed": 5, "logged_days": 7, "incomplete": false,
             "note": "Next week is heaviest on Tuesday (2 events · 6 h 24).",
             "triage": 4, "overdue_movable": 3, "unscheduled": 31,
             "next_week": {"range_label": "Mon 30 – Sun 6", "load_pct": 45,
                           "heaviest": {"date": "2026-12-01", "label": "Tuesday", "load_pct": 80, "load_label": "2 events · 6 h 24"}}}
}
```

- **`review`** is the weekly review on the review day (`[review] day` in the config, `"sun"` by default) and `null` on every other day. It covers the seven days up to today and the seven after it, whatever `days` was asked for.
  - `logged_days` (0–7) is on how many of the past seven days Thyme synced tasks. Below 7 `incomplete` is `true`: say so next to the routine counts. The day of the first sync doesn't count, because Thyme saw only part of it.
  - `done` and `missed` count routine tasks, not calendar routines, which can't be checked off. A task left undone for several days counts as one miss.
  - `triage` is `DayView.overdue`, and `overdue_movable` means the same as there. `unscheduled` counts tasks with neither a due date nor a deadline.
  - `next_week.load_pct` is the average of the seven days. `heaviest` is the first of the heaviest days, or `null` when nothing takes time. `note` says it in one short sentence, for display.

## `io.github.tahmidul612.Thyme.LockView1` (lock screen: read-only, no write methods, ever)

| Member | Signature | Notes |
| --- | --- | --- |
| `Snapshot()` | `→ s` | A `LockSnapshot`. Sanitised and bounded (≤ 16 KiB) |
| `Changed()` | signal | Pull `Snapshot()` again |

### `LockSnapshot`

The daemon fills these from `DayView` and `AheadView` **after** sanitising:
- lock exclusions applied;
- strings ≤ 80 chars;
- control and bidi characters stripped;
- no ids, URLs, locations or descriptions.

```json
{
  "v": 1, "generation": 42, "state": "day|night|off|morning", "titles": true, "stale": false, "now": "13:42",
  "now_epoch": 1795786920, "tz": "Europe/London", "utc_offset_min": 0,
  "date_label": "Friday 27 November", "all_day": ["Long weekend away · day 3 of 7"],
  "next": {"title": "Lunch", "start": "14:00", "end": "15:00", "in_min": 18, "day_label": null, "end_day_label": null},
  "timeline": [{"kind": "event|task|suggested|busy", "title": "Lunch", "start": "14:00", "end": "15:00", "color": "#87b188", "end_day_label": null}],
  "routine": {"done": 3, "total": 9, "missed": 1, "items": [{"title": "Breakfast", "time": "08:00", "state": "done", "day_label": null}]},
  "ranked": [{"rank": 1, "title": "Call a friend", "reason": "Quick 15 min, do it before lunch", "warn": true}],
  "folded": 4,
  "drift_alert": "Morning stretch not checked · 5 h 42 late",
  "ahead": {"range_label": "Sat 28 – Mon 30", "summary": "…", "days": [{"label": "Tomorrow", "short": "Sat 28", "load_pct": 60,
             "load_label": "3 chores", "items": [{"time": "10:00", "title": "Fridge clean-out", "kind": "task"}], "routine_summary": "…"}]},
  "night": {"next_routine": "Read", "next_routine_time": "22:00"},
  "morning": {"greeting": "Good morning", "lines": ["Routine starts at 08:00 with breakfast."], "top3": [{"title": "Call a friend", "detail": "10:00 · 15 min"}]},
  "layout": {"drift_every_s": 120, "swap_every_s": 3600, "move_style": "glide|fade", "reduce_motion": false}
}
```

The lock `timeline` holds the blocks that still matter: those that ended more than an hour ago are dropped first, then the oldest past ones, so the next 12 always fit. `now_epoch`, `tz`, `utc_offset_min`, `day_label` and `end_day_label` mean the same as in `DayView`.

`morning.top3[].detail` is the task's time today and its duration, joined by " · ", or `""`.

When `titles` is false, every title is replaced by its kind ("Event", "Task", "Routine"), and times stay.

## `io.github.tahmidul612.Thyme.Control1` (display control; affects only what the lock screen shows)

| Member | Signature | Notes |
| --- | --- | --- |
| `SetLockscreen(s state)` | `→ ()` | `state` ∈ `on`, `off`; anything else is an `InvalidArgs` error |
| `SetLockscreenAt(s state, s at)` | `→ ()` | One-shot; `at` is `"HH:MM"` (next occurrence). It replaces any pending one-shot for that state. A bad state or time is an `InvalidArgs` error |
| `Status()` | `→ s` | `{"v":1,"lock_state":"day","pending":[{"state":"on","at":"06:45"}],"sync":{…},"accounts":[{"id":"todoist","kind":"todoist","name":"Todoist","state":"ok","updated_min_ago":1}],"demo":false,"learning":{"enabled":true,"active":false,"events":12},"renamed_hidden_projects":[{"hidden_as":"Private","name":"Health"}]}`. `renamed_hidden_projects` lists projects that stay hidden on the lock screen under a name from `lock.hidden_projects` they no longer have, so that the user can update the config. `learning.active` says whether the learned ranking affects the order now: it needs `learn` on in `[ranking]` and more than 50 completed or snoozed tasks (`events`) |

## `io.github.tahmidul612.Thyme.Settings1` (the settings page: reads and changes the config file)

The config file is the only store: `Settings1` edits `config.toml` and the daemon then uses it at once. The file stays the user's own, so comments, order and formatting survive, a symlink stays a symlink, and the file mode is kept.

| Member | Signature | Notes |
| --- | --- | --- |
| `Get()` | `→ s` | A `SettingsView` (below), read from the file at the time of the call |
| `Apply(s revision, s changes)` | `→ s` | Makes every change or none, and returns the new `SettingsView`. `revision` is the one from the view the user was looking at |
| `Calendars(s account_id)` | `→ s` | A `CalendarsView`: asks a CalDAV server for its calendars. It uses the network, so call it asynchronously |

### `SettingsView`

```json
{
  "v": 1, "revision": "5f1c0a9be2d47733", "problem": null,
  "settings": {
    "general.show_others_tasks": false,
    "lock.titles": true, "lock.hidden_projects": ["Health"], "lock.night_start": null, "lock.night_end": null,
    "nudges.briefing": false, "nudges.briefing_from": "05:00", "nudges.briefing_until": "12:00", "nudges.drift": false,
    "nudges.heads_up": false, "nudges.heads_up_min": 10, "nudges.summary": false, "nudges.summary_at": "21:00", "nudges.dnd": false,
    "ranking.learn": true,
    "ranking.work_hours": {"enabled": true, "days": ["mon", "tue"], "start": "09:00", "end": "17:00", "projects": ["Work"], "labels": []},
    "routine.todoist_recurring_with_time": true, "routine.projects": [], "routine.labels": [], "routine.grace_min": 15,
    "review.day": "sun"
  },
  "defaults": {"lock.titles": true, "…": "the same keys, each with its default"},
  "accounts": [{"id": "ics-family", "kind": "todoist|ics|caldav", "name": "Family", "calendar_color": "#87b188",
                "lock_hidden": false, "disabled": false, "state": "ok|stale|offline|secrets_locked|needs_signin"}],
  "projects": ["Health", "Work"], "labels": ["errand"],
  "renamed_hidden_projects": [{"hidden_as": "Private", "name": "Health"}],
  "learning": {"enabled": true, "active": false, "events": 12}
}
```

- **`revision`** names the exact contents of the file. Treat it as opaque.
- **`problem`** is `null`, or says why the file is not usable, such as ``line 4: unknown field `headings` ``. The view then shows the settings in effect, and `Apply` refuses until the user has fixed the file.
- **`settings`** holds every key that `Apply` accepts. The other keys of the config file are not on the page and never change.
- **`ranking.work_hours`** is the `[[ranking.contexts]]` entry named "work hours", or `null` without one. Other contexts are left alone.
- **`accounts[].state`** is `null` for a disabled account, and for one the daemon hasn't connected yet.
- **`projects`** and **`labels`** are the names Thyme knows, to choose from. A name that is not listed is allowed.
- **`renamed_hidden_projects`** means the same as in `Control1.Status()`. To settle one, send `lock.hidden_projects` with the new name added, and keep the old one: another project may still have it, and would show on the lock screen without it.

### `changes`

```json
{
  "settings": {"lock.titles": false, "lock.night_start": "22:30", "lock.night_end": "06:30", "review.day": null},
  "accounts": {"ics-family": {"name": "Home", "calendar_color": null, "lock_hidden": true, "disabled": false},
               "caldav-cloud": {"calendars": {"team": {"lock_hidden": false, "calendar_color": "#87b188", "disabled": false}}}}
}
```

- Both parts are optional. Send only what the user changed. At most 64 KiB.
- `null` removes the key, which brings back its default. A comment above a removed key stays. `name`, `disabled` and an account's `lock_hidden` can't be `null`, and neither can `ranking.work_hours`: turn that off with `"enabled": false`, which keeps its lists.
- **Rules:** times are `"HH:MM"`. Night hours need both ends or neither, and different ones. Work hours need different ends. The briefing must start before it ends. `nudges.heads_up_min` is 1 to 120, `routine.grace_min` 0 to 240. Colours are `#rrggbb`. Names are 1 to 200 characters without control characters, can't contain `://` (a pasted address could be a secret), and are unique among accounts. Lists hold at most 100 names.
- **Renaming** an account also renames it in `routine.calendars`, which refers to calendars by name.

### `CalendarsView`

```json
{"v": 1, "calendars": [{"id": "team", "name": "Team", "calendar_color": "#87b188", "own": false, "lock_hidden": true, "disabled": false}]}
```

`lock_hidden` is what applies now: without a setting of its own, a calendar that isn't the user's own is hidden. The account's `lock_hidden` hides them all and is not mixed in here. Names come from the server and can be written by other people: show them as plain text.

### Errors

Each has a D-Bus error name `io.github.tahmidul612.Thyme.Error.<name>` and one line of text. After any of them the file is as it was.

| Name | When |
| --- | --- |
| `Conflict` | The file is not the one `revision` names: it was changed in an editor or by `thyme account`. Call `Get()` and let the user decide again |
| `InvalidValue` | A change is not allowed. The text starts with the key: `lock.night_end: expected HH:MM`, `accounts.ics-family.name: …`. It never repeats what was sent, not even an unknown key, because a secret may have been pasted into the wrong field |
| `ConfigInvalid` | The file has a mistake (`problem`) |
| `NotSaved` | The file could not be read or written, or there is none to write to (`--demo`) |
| `Unavailable` | `Calendars` only: not a connected CalDAV account, or the server didn't answer |
| `ScreenLocked` | Every method, while the session is locked |

### What it does not do

- **No secrets, in or out.** A session bus can be watched by any process of the user, and an ICS address is a secret too. So adding an account, and replacing its token, password or address, stays in `thyme account add`, which reads it from the terminal and writes only to the keyring. No reply or error of this interface contains a secret.
- **It doesn't return or change** an account's `url`, `username`, `email` or `open_with`. The first three are private and not needed on the page; `open_with` is a command that `Join` runs, so it changes only in the file.
- **It is closed while the screen is locked.** The lock screen has no business here. Its package can't name this interface (`scripts/check-lockscreen.sh`), and the daemon refuses every call until the session is unlocked, whoever makes it. A call that starts the daemon waits up to 2 s for logind to say whether it is; without an answer the settings stay closed for the first minute. Without logind the daemon can't know, and only the first rule holds.
- The learned ranking is reset with `Agenda1.ResetLearning()`.
