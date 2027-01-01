# Configuration

Settings live in `$XDG_CONFIG_HOME/thyme/config.toml` (normally `~/.config/thyme/config.toml`). Every key is optional. You can edit it, or use the settings page (**Thyme** in System Settings), which changes the same file and keeps your comments. A change made on the page applies at once; one made in an editor applies at the next `thyme refresh` or daemon restart. A file with a mistake is ignored as a whole, and `thyme status` says which line is wrong.

This page covers `[general]` and `[nudges]`. The other sections are documented in `crates/thyme-model/src/config.rs`.

## `[general]`

| Key | Default | Meaning |
| --- | --- | --- |
| `timezone` | the system's | An IANA zone such as `"Europe/London"` |
| `show_others_tasks` | `false` | Also show tasks assigned to someone else in a shared Todoist project. By default you see only your own and unassigned tasks, on every screen and in notifications, and **Catch up** leaves the others alone. With `true` they count like yours, so **Catch up** also ticks off their missed routine tasks; **Move to today** never touches them |

## `[nudges]`: notifications

Everything here is **off** until you turn it on.

```toml
[nudges]
briefing = true
drift = true
heads_up = true
summary = true
dnd = true
```

| Key | Default | Meaning |
| --- | --- | --- |
| `briefing` | `false` | Your day in one notification, on the first unlock of the day: first event, next routine item, bin day, anything already late, and the top 3 tasks |
| `briefing_from` | `"05:00"` | An unlock before this belongs to the night before |
| `briefing_until` | `"12:00"` | No briefing from this time on |
| `drift` | `false` | An alert when a routine item, or a P1 task with a time, is still unchecked `routine.grace_min` minutes (15) after its time. Items that are late together share one alert |
| `heads_up` | `false` | A notification before each event, with **Join** if it has a meeting link. Events from `routine.calendars` get none |
| `heads_up_min` | `10` | How many minutes before the start (1 to 120) |
| `summary` | `false` | An end-of-day summary: routine done and missed, tasks still open, and tomorrow's first event |
| `summary_at` | `"21:00"` | When to send it. Up to 2 hours late if the screen was locked |
| `dnd` | `false` | Plasma's Do Not Disturb while an event with a meeting link is running. Events longer than 4 hours don't count. If you turn it off during a meeting, it stays off for that meeting |

**When it stays quiet:**

- while the screen is locked, during `lock.night_start` to `lock.night_end`, and with the lock view off (`thyme lockscreen off`). Set `summary_at` before your night hours, or the summary never comes;
- with `dnd` on, the briefing, drift alerts and summary wait for the end of the meeting. A heads-up is still sent, but Do Not Disturb keeps it from popping up;
- a heads-up missed until the event started is dropped, and so is a drift alert more than an hour late.

**Privacy:** `lock_hidden` (of an account or a calendar), `lock.hidden_projects` and `lock.titles` apply to notifications whenever one could show on a lock screen. When the screen locks, a notification that names something you hide there is closed. If Thyme can't tell whether the screen is locked (no logind), it treats every notification that way from the start, leaves out the buttons, and sends no briefing.

## The settings page

The page is a KDE settings module, `kcm_thyme`. It covers accounts and calendars, the lock screen, notifications, ranking and routine. Adding an account stays in the terminal (`thyme account add`), so that a token, password or calendar address goes straight into the keyring.

- **From a source checkout,** `scripts/install-plasma-dev.sh` builds it if the tools are there and adds **Thyme Settings** to the application menu. It is not listed inside System Settings: Qt looks for compiled plugins only in the system's folder and in `$QT_PLUGIN_PATH`. Don't set that variable for your whole session, because the lock screen's process would get it too.
- **A distribution package** installs it where System Settings finds it: `cmake -S plasma/kcm -B build -DCMAKE_INSTALL_PREFIX=/usr -DBUILD_TESTING=OFF && cmake --build build && DESTDIR=… cmake --install build`. That puts `kcm_thyme.so` into Qt's `plugins/plasma/kcms/systemsettings/` and `kcm_thyme.desktop` into `share/applications/`. It needs KCMUtils, KI18n, Kirigami and KDeclarative at run time, and `extra-cmake-modules` to build.

**Work hours** on the page are the `[[ranking.contexts]]` entry named `work hours`. Turning them off sets `disabled = true` there and keeps the rest. Other contexts are only in the file.
