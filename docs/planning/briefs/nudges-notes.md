# Nudges: design and evidence

User options: [`docs/configuration.md`](../../configuration.md).

## How it fits together

| Part | Role |
| --- | --- |
| `thyme-engine/src/nudges.rs` | Pure. `Nudger::step` takes the view input, the lock state and the time. It returns what to show, change and close, the meeting to hold Do Not Disturb for, and when to look again |
| `thyme-engine/src/engine.rs` | Steps the planner at the end of every `recompute`, saves the ledger, adds the wake-up to the scheduler, and runs the buttons |
| `thymed/src/notify.rs` | A task of its own that talks to `org.freedesktop.Notifications` and reports buttons and closes back |

## Rules and why

- **At most once.** The ledger (ids and times, no titles) goes into the cache's `kv` table *before* the notification is sent, so a crash in between loses a nudge instead of repeating it. Only a certain non-delivery (nobody owns the bus name) is taken back and tried again while still timely. Clearing the cache forgets the ledger.
- **A moved item is a new item.** Keys hold the item's time, so an event that moves gets a new heads-up, and tomorrow's occurrence of a repeating task is not today's.
- **True or gone.** Each step redraws what is on screen from the current data. A change becomes a silent update, and a finished item closes its notification. The day's nudges close at midnight, and a heads-up closes when its event ends.
- **No burst.** Drift alerts share one notification, items already late at the first unlock go into the briefing, and at most 3 heads-ups show at once.
- **Buttons carry the occurrence they were offered for.** A repeating task keeps its id, so "Done" on an old alert would otherwise complete tomorrow's occurrence. `still_applies` checks first; then the button takes the same path as `Agenda1.Join`, `Complete` or `Snooze`. The due it was offered for goes along and is checked again there, because a running sync may move the task on. Snooze means "later today" and is not offered for repeating tasks. A group has no buttons. While the screen is locked or its state is unknown, buttons do nothing, and with an unknown state none are offered. A failed action shows a short notification.
- **Reports name one notification.** The planner is ahead of the sender while a call is slow, so a slot may already hold a newer alert when a press or a close of the old one arrives. Each notification shown gets a number (`Nudge::serial`), and a report about one that was replaced is ignored: otherwise the newer alert would be forgotten and stay up over the lock screen, or its button would run.
- **Lock state at start.** Nudges wait up to a minute for logind's first answer, because what may be shown depends on it.
- **Text.** Titles go through the lock screen's `sanitize::clean` (control and bidi characters, links, markup, 80 characters). The body is also escaped when the server announces `body-markup`.

## Do Not Disturb (plan §11 item 7): built

`Inhibit` is **not** in the freedesktop.org specification (1.3). It is Plasma's extension on the same interface, announced by the `inhibitions` capability. Without that capability the option does nothing. Read in plasma-workspace 6.8.4, `libnotificationmanager/server_p.cpp`:

- **It ends if the daemon dies.** `Inhibit` watches the caller's unique bus name, and `onInhibitionServiceUnregistered` releases its cookies when the name goes. The bus drops the name however the process ends.
- **One cookie at a time.** `UnInhibit` stops watching the caller even if it holds another cookie, and that one would then outlive a crash. Back-to-back meetings therefore share one inhibition.
- **A slow `Inhibit` is waited for, without a time limit.** Plasma may grant it after a hang, and only the cookie in its answer can end it. The wait runs beside everything else, and a cookie that comes after the meeting is released at once. We don't use a second bus connection that we could close instead: from the way Plasma watches names, a caller that has left before Plasma reads the request would never be seen leaving.
- **Cookies and ids restart from 1 with Plasma.** A stale one could hit another application's, so calls go to the server's unique name and everything is forgotten when the owner changes.
- **The user wins.** Turning Do Not Disturb off in Plasma clears every application's inhibitions. We see `Inhibited` become false and don't ask again during that meeting.

Our tests cover our side on a private bus, including the bus reporting a killed connection. Plasma's side is read from its source, **not tested live**.

## Other Plasma behaviour that shaped this

- A replaced notification stays silent and keeps its "expired" flag. A new drift item is therefore a new notification, not a replacement.
- About 3 minutes after it is shown, Plasma removes a notification's buttons but keeps it in the history. With the `persistence` capability we can still update or close it there. Join stays available in the panel.
- The locker covers Plasma's popups. Other desktops may show them over the lock screen, hence the privacy rules.

## Limits

- If the daemon stops while Plasma hangs with an unanswered `Inhibit`, Do Not Disturb may stay on until Plasma restarts or the user turns it off (reasoned from the source, not tested).
- After a crash (not a normal stop), notifications already shown stay until dismissed, and their buttons do nothing.
- A heads-up during a Do Not Disturb meeting only reaches the history.
- "Meeting" means an event with a known meeting link: the feed's free/busy flag (`TRANSP`) isn't read.
- The summary counts routine items only as done; completed one-off tasks aren't logged.
- `scripts/install-plasma-dev.sh` installs the symbolic icon and the two files that list Thyme in Plasma's notification settings (`plasma/desktop/`). An install from the release zips has neither yet: it uses `x-office-calendar` and gets no settings entry. The daemon looks for the icon once, at start.
- Text is English only, like the engine's other strings.

## Also fixed

`thyme lockscreen off --at` could act late, by up to the sync interval (10 minutes while locked), because the scheduler didn't look at its plan again. It now does (`a_new_lock_schedule_is_on_time`).
