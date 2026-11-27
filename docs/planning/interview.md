# Planning interview: decision log

Interview held on 2026-11-27. Each row records the question, the user's answer and the reasoning. Where the answer differs from the option we recommended, the Rationale column says so. The user confirmed the feature list and the MVP cut at the end.

## Content per surface

| Question | Answer | Rationale |
| --- | --- | --- |
| Which tasks to show | Today, overdue and the next 3 days, ranked and folded by a decision model | User asked for a model that picks what comes first and hides the rest |
| Desktop hero | Timeline of the day | User's choice over the recommended now/next card |
| Desktop extras | Day-progress indicator; "Free until…" gap hint | Both are computed locally and need no extra API |
| All-day / multi-day events | Chips above the list ("Conference · day 2 of 3") | They don't compete with timed events |
| Empty or finished day | Calm "clear" state plus a one-line peek at tomorrow | |
| Compact panel clock | Time · date, plus a next-event pill 30 min before an event and a progress underline during it | Quiet the rest of the time |
| Surface roles | Panel-first: panels are the always-visible glance; the popup (click or global shortcut) is the full agenda for actions; the desktop widget carries the richer glanceable view for when few windows are open | User: windows usually cover the desktop; Win+D reveals it |
| Panel orientation | One applet adapts to its panel. Horizontal: time · date + next-event pill. Vertical: stacked clock (HH over MM), a live day rail down the spare height, task count with an overdue dot. Each instance can toggle its parts | User runs a top panel and a vertical right-hand panel, both with clocks to replace |
| Panel popup | Day timeline, ranked tasks and a mini month with event dots; replaces the stock popup | |
| Calendars | Chosen per calendar and per surface; each keeps its own colour, softened; declined events hidden | |

## Ranking (decision model)

| Question | Answer | Rationale |
| --- | --- | --- |
| Ranking design | A core of rules and a personal learner, plus an optional AI layer | See `docs/research/accounts-and-apis.md` § Task ranking |
| Rule core | Taskwarrior-style urgency, deadline slack, and fit into the next free gap | Explainable, works offline, drives the lock screen |
| Learner | Logistic regression on completions and snoozes; on after about 50 events | Learns from this user's own behaviour |
| AI layer | Behind one trait, both off by default. Jev (hosted) or Kev-0.8B (local) produces cached per-task signals from titles; Claude Haiku 5.5 re-ranks the whole list with one-line reasons, only when data changes | User asked to include routing and decision models such as Jev. Research found Jev best for typed per-item signals and weak as the main ranker |

## Interaction (panel and desktop only)

| Question | Answer | Rationale |
| --- | --- | --- |
| Actions | Complete a task, snooze or reschedule, join a meeting link | Needs the `data:read_write` Todoist scope |
| Open in app | Not chosen | |
| Quick-add | None | User wants a viewer, not an input surface |
| Proactive extras | Do Not Disturb during busy meetings; heads-up notification with Join; end-of-day summary | All opt-in |

## Lock screen

| Question | Answer | Rationale |
| --- | --- | --- |
| Privacy | **Titles shown by default**, with per-calendar and per-project exclusions and a privacy toggle | User overrode the proposed "titles hidden by default" invariant. The daemon applies the filtering |
| Movement | Interval (30 s–15 min) and style (glide or fade) are configurable. Default: hold 2 min, glide about 1.2 s to a random safe spot that avoids the prompt zone and recent spots | Burn-in protection |
| Dimming | Night-only, within configurable hours; off until the user sets them | |
| Multi-monitor | Full view on the primary; a small clock on the others | |
| Background | Slow ambient gradient | Burn-in safe and suits OLED. The wallpaper slot is ours, so we draw the background |
| Password prompt | Fade our agenda out when the prompt shows | Depends on the spike: can the wallpaper detect the fader state? |
| Stock clock | Already hidden on this machine (`alwaysShowClock=false`) | |
| Remote control | CLI over the session D-Bus: `lockscreen on`, `off`, `status`, `on --at HH:MM` (one-shot), and recurring quiet hours. The daemon owns the timers | For an iPhone Sleep Focus automation over SSH: off at bedtime, on at the alarm time |
| "Off" state | Clock-only night mode: a tiny, dim, drifting clock | |
| Control surface | The CLI's verbs change only what is *displayed*. The greeter registers no D-Bus object and reads the state from its read-only snapshot | Keeps the lock screen display-only |

## Look and motion

| Question | Answer | Rationale |
| --- | --- | --- |
| Clock style | Several faces: digital by default, with analog-with-ring and typographic faces later | |
| Theming | Modular themes: a token file (colour, type, radius, spacing, motion) plus four swappable QML slots with fixed interfaces (`ClockFace`, `Timeline`, `TaskRow`, `LockCluster`), mix-and-match, fallback to the default theme's slots. The lock screen loads only bundled themes' QML; third-party themes may change it through tokens (data) only. M1 ships one theme; the others (Tide, Instrument, StandBy) land in M3 | User asked to offer every direction as a theme option, built modularly |
| Typography | We suggest the best fonts (a bundled OFL display face for the clock, plus a UI face). The user can pick any font, use the system defaults, or mix the two | Chosen in Phase 4 |
| Colour | Follow the Plasma colour scheme and accent, with an optional curated palette | User runs a Nord theme |
| Light/dark | Follows the colour scheme | |
| Motion | Calm and fluid: soft ease-out decelerations of 200–400 ms, no bounce | |
| Reduced motion | Follow Plasma's animation speed, plus our own toggle | User chose both |

## Accounts and sync

| Question | Answer | Rationale |
| --- | --- | --- |
| Todoist | Personal API token for the MVP; OAuth later, after the loopback spike | Third-party loopback is unverified |
| Google | Bring your own client ID now, in Personal or In-production mode, with a guided setup; optional build-time verified client ID later | Google's terms forbid embedding credentials in open source; the cap is 100 lifetime users |
| Other sources | Generic ICS URLs; CalDAV (Nextcloud, Fastmail, iCloud) | Akonadi not chosen |
| Multiple accounts | Any number per provider | |
| Sync interval | Adaptive: every 2 min while active, every 10 min while locked, immediately on resume or network-up | |
| Offline | Disk cache; "updated N min ago"; a stale badge after 15 min | |
| No Secret Service | Encrypted file (oo7 backend), never plaintext; sync pauses in a "secrets locked" state | |

## Distribution

| Question | Answer | Rationale |
| --- | --- | --- |
| Channels | AUR (release and `-git`); KDE Store for the QML packages, pointing to the AUR | Flatpak can't install plasmoids or lock-screen plugins |
| Settings UI | Plasmoid config for looks and content; a KCM for accounts and the lock screen; every write goes through the daemon | |
| Licence | GPL-3.0-or-later | Matches the KDE ecosystem |
| i18n | i18n-ready (KI18n / gettext, locale-aware dates); English only at launch | |

## Feature list and MVP cut (confirmed)

- **M1 (MVP):**
  - the daemon: Todoist token, Google BYO OAuth plus ICS, the rule ranker, disk cache, D-Bus;
  - the panel clock and popup;
  - the desktop widget;
  - complete, snooze and join;
  - the lock-screen wallpaper: gradient, movement, night dimming, multi-monitor, and the prompt fade if the spike works;
  - the `lockscreen` CLI and its schedule;
  - the accounts KCM.
- **M2:** CalDAV, the learned ranker, DND, heads-up notifications, the end-of-day summary.
- **M3:** the AI layer (Jev/Kev and Haiku backends), more clock faces, the curated palette.
- **M4:** Todoist OAuth, an optional verified Google client ID, the KDE Store listing.

## Name

| Question | Answer | Rationale |
| --- | --- | --- |
| Project name | **tideglass** | "Tide" is the day flowing past (the timeline, the drifting lock view); "glass" is a calm surface you glance at. Checked free on 2026-11-27 on crates.io, the AUR and the KDE Store, with no app of that name. Rejected: dayglass and dayloom (existing calm journal and planner apps), daywell, dayspring |
| IDs | `io.github.<owner>.tideglass…` | `<owner>` is a placeholder until the GitHub owner is chosen |
| Scope (round 3) | **Engine + front-ends**: a "personal day system". The Rust engine (sync, ranking, routines, review, nudges) has a stable local API. KDE surfaces are front-end #1 (MVP). Later: a desktop planning app (weekly review, routine setup, catch-up triage, settings), a phone companion (sync of engine-only state through user-owned storage, no server of ours), and a CLI/TUI | The product outgrew "calendar display" |
| Renamed (round 3) | **Thyme**, a working name: a herb you tend, pronounced "time". Identifiers: `thymed`, `thyme` CLI, `thyme-*` crates, `io.github.<owner>.thyme`. **Open:** the crate `thyme` is taken (a GUI library), and sourcegraph/thyme (a time tracker, AUR `thyme-bin`) overlaps in category; revisit before public release. Rejected in naming rounds: nautical, path, plain-word, stone and coined batches | User chose "Thyme for now" after many rounds |

## Round 2: lock screen as the main reminder (2026-11-27)

The user's core problem: they forget to check their to-do list and calendar, so their routine and days drift. The lock screen is the surface they see most often without asking for it, so it becomes the **primary, detailed reminder**, not a minimal glance.

| Question | Answer | Rationale |
| --- | --- | --- |
| Lock layout | **Today \| Ahead.** Primary monitor shows Today: a big now/next card with a countdown, today's vertical timeline (events and timed tasks), a routine checklist (done, missed, next, upcoming), and the ranked "Do next" list (top 5, each with a one-line reason). Secondary shows Ahead: a large clock, then the next 3 days as columns (tasks, plans, bin days, a load bar, routine collapsed to one line) | User wants detail on the lock screen, split across two monitors |
| Single monitor | Today and Ahead alternate | Follows from the hourly swap |
| Burn-in | The whole layout drifts ±40 px every 2 min; the two monitors swap layouts every hour; text never exceeds L≈0.88; the ambient background keeps moving; night mode still applies | Dense static text is riskier than a small moving block |
| Routine sources | Configurable and auto-detected: recurring Todoist tasks, a chosen Todoist project, section or label, and recurring calendar events (from chosen calendars). Missed instances of a recurring item collapse to "missed", never "overdue by N days" | Users keep routines in different places; the maintainer uses both Todoist and calendar |
| Duplicates | Detect and hide a Todoist→Google calendar sync (or skip that calendar by default) so tasks don't show twice | Common setup |
| Ranking signals | Must work when priorities are unused (all P4): time of day, lateness, duration, fit into free gaps, recurrence. Late weekly chores get spread into future free slots ("tomorrow 10:00 is free") | Observed: nearly all tasks are P4 |
| Nudges | Panel pill alternates between the next event and the #1 ranked task; a morning briefing card on the first unlock of the day; gentle drift alerts for unchecked routine or P1 items (a notification after 15 min, and a line on the lock screen) | User picked all three |
| Login screen | Idea for later: an SDDM theme showing the day at login. **Open question:** SDDM runs before login as its own user, so it can't use the user's session daemon or tokens. It would need a separate, sanitized, world-readable snapshot, which is a privacy trade-off | User suggestion |

## Round 3: whole-product review against how the user actually works (2026-11-27)

Observations that drove this round:
- Face unlock dismisses the lock screen within about 3 s at the desk. The lock screen is mostly read from across the room or away from the keyboard.
- Two 4K monitors are usually covered by windows, so the side panel is the always-visible surface.
- Routine items pile up during busy weeks.
- Most tasks are P4.
- Work and personal Google accounts are separate.
- RAM is tight.

| Question | Answer | Rationale |
| --- | --- | --- |
| Night view | Dim clock plus the next evening routine item, until the sleep automation turns the lock view off | Keeps the evening routine in view |
| Morning view | When `lockscreen on --at <alarm>` fires, the first view is a large "Good morning" briefing: first event, routine start, top 3 tasks, bin day | The phone automation already knows the wake time |
| Work calendars | Both the personal and the work Google accounts are connected, so work events show with titles. Free/busy-only calendars still render as "Busy · work" blocks when that is all there is. The same event seen through two accounts is de-duplicated | Multi-account is the real setup |
| Join | Join opens the right app and account for the calendar the event came from: Google Meet with `authuser=<account email>`, Zoom and Teams through their URI schemes, and an optional per-account browser profile or command template | User requirement |
| Away mode | Not adopted | |
| Catch-up reset | One action moves every missed routine instance to its next occurrence | Overdue walls are noise |
| Time-of-day contexts | Configurable hours: work hours rank the work project higher, evenings favour chores and personal tasks, weekends favour catch-up | Priorities are unused, so context must carry the ranking |
| Weekly review | On the review day, the Ahead view shows a weekly-review card: done vs missed, overdue to triage, unscheduled count, next week's load | The user keeps a Weekly Review project |
| Someday pick | On a light day, surface one unscheduled item | Moves the backlog slowly |
| Surface split | Panel = now/next + top task (always on); popup = Today with actions (on demand); **desktop widget = Ahead + the week**; lock = Today \| Ahead | Each surface adds something; desktop is rarely visible |
| Trims | The workday bar becomes routine progress; Join appears only within 10 min of an event that has a link; only the user's own calendars show on the lock screen by default; a Todoist-mirror calendar is detected and skipped | |

## Superseded rows and the current cut (2026-11-27)

Later rounds override earlier rows. When they conflict, these apply:

| Earlier row | Now |
| --- | --- |
| Desktop hero: timeline of the day | Desktop widget = Ahead + the week (round 3); the Today timeline lives in the popup and on the lock screen |
| Lock multi-monitor: full view on primary, small clock on others | Today \| Ahead across two monitors, swapping hourly; a single monitor alternates (round 2) |
| Lock movement: a small block moves to a random spot | The whole layout drifts ±40 px every 2 min (round 2) |
| "Off" state: clock-only night mode | Kept: `off` shows the dim clock + next routine step; `night` hours render the same, dimmer; `morning` is new (plan §2) |
| Feature list and MVP cut (round 1) | Replaced by `docs/plan.md` §9 (v0.1, then M1a–M5) |

**Plan approval.** The owner started an unattended build of v0.1 from `docs/plan.md` on 2026-11-27, which is taken as approval of the drafted plan. These remain open for the owner:
- Phase 1 items still UNCLEAR/UNVERIFIED: Todoist third-party loopback; Google "In production" expiry, `calendarlist.readonly` class, Personal-mode wording;
- the name;
- the uncovered mockup states (lock titles-off/stale/empty, desktop Ahead empty/stale).
