//! Nudges: which notifications are due, which are no longer true, and when
//! to look again. Pure: the caller passes the views' input, the lock state
//! and the time, persists the [`Ledger`] and does the sending.
//!
//! Rules:
//! - Everything is opt-in ([`NudgesConfig`]).
//! - A nudge is recorded in the ledger before it is sent, so it is never sent
//!   twice, also across restarts.
//! - Nothing is shown while locked, in night hours or with the lock view off.
//!   The one exception is [`Slot::Problem`], the answer to a button.
//! - A nudge whose moment has passed is dropped, not sent late.
//! - A nudge on screen follows the data: it is updated or closed when an item
//!   was done, moved or deleted.
//!
//! [`NudgesConfig`]: thyme_model::config::NudgesConfig

use std::collections::{BTreeMap, BTreeSet};

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use thyme_model::clock::{minus, plus};
use thyme_model::config::Config;
use thyme_model::views::{LockState, RoutineState, SyncState};
use thyme_model::{ClockTime, Due, Event, Task};
use thyme_routine::{DoneOccurrence, Occurrence, Source};

use crate::hidden::{HiddenProjects, is_listed};
use crate::lockctl::next_occurrence;
use crate::sanitize::clean;
use crate::views::{self, ViewInput};

/// An unchecked item is still worth an alert this long after the alert was
/// due (the screen was locked, say). Older ones stay on the panel only.
const DRIFT_FRESH: SignedDuration = SignedDuration::from_hours(1);
/// How late the end-of-day summary may be.
const SUMMARY_FRESH: SignedDuration = SignedDuration::from_hours(2);
/// Longest the briefing waits after the unlock for a sync.
const BRIEFING_WAIT: SignedDuration = SignedDuration::from_mins(1);
/// Data this old is fresh enough for the briefing.
const BRIEFING_FRESH_MIN: u64 = 15;
/// How long the ledger remembers an item after its time.
const LEDGER_KEEP: SignedDuration = SignedDuration::from_hours(48);
/// Most heads-ups at one time; a feed can hold any number of events.
const MAX_HEADS_UP: usize = 3;
/// Most items listed in one notification.
const MAX_ITEMS: usize = 5;
/// Tasks in the briefing.
const BRIEFING_TASKS: usize = 3;
/// A longer event with a link (a day-long workshop) does not silence
/// notifications.
const DND_MAX: SignedDuration = SignedDuration::from_hours(4);

/// Everything a step decides from.
#[derive(Debug, Clone, Copy)]
pub struct NudgeInput<'a> {
    /// The unfiltered view input (the one behind `Today()`).
    pub view: ViewInput<'a>,
    /// What the lock screen displays.
    pub lock: LockState,
    /// Whether the screen is locked; `None` when unknown.
    pub locked: Option<bool>,
    /// When the session was last seen to become unlocked, or the start of
    /// the daemon if it was unlocked then.
    pub unlocked_at: Option<Timestamp>,
}

/// Identifies a notification; a new one in the same slot replaces the old.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Slot {
    /// The morning briefing.
    Briefing,
    /// All drift alerts together.
    Drift,
    /// One event's heads-up.
    HeadsUp {
        /// Event id.
        event_id: String,
        /// Its start; a moved event is a new heads-up.
        start: Timestamp,
    },
    /// The end-of-day summary.
    Summary,
    /// A button of ours that did not work.
    Problem,
}

/// A button. It names the occurrence it was offered for: check it with
/// [`still_applies`] before acting, because a recurring task keeps its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NudgeAction {
    /// Open the meeting link.
    Join {
        /// Event id.
        event_id: String,
        /// Its start.
        start: Timestamp,
    },
    /// Complete the task.
    Done {
        /// Task id.
        task_id: String,
        /// Its due when offered.
        due: Timestamp,
    },
    /// Snooze the task until later today.
    Snooze {
        /// Task id.
        task_id: String,
        /// Its due when offered.
        due: Timestamp,
    },
}

impl NudgeAction {
    /// The key sent to the notification server.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Join { .. } => "join",
            Self::Done { .. } => "done",
            Self::Snooze { .. } => "snooze",
        }
    }

    /// The button's text.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Join { .. } => "Join",
            Self::Done { .. } => "Done",
            Self::Snooze { .. } => "Snooze",
        }
    }
}

/// A notification's content. Titles in it are already cleaned; the sender
/// still escapes the body if the server reads markup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nudge {
    /// Its slot.
    pub slot: Slot,
    /// Tells it from others that had the slot before or get it later. An
    /// update keeps it.
    pub serial: u64,
    /// Plain-text heading.
    pub summary: String,
    /// Plain-text body, one item per line.
    pub lines: Vec<String>,
    /// Buttons.
    pub actions: Vec<NudgeAction>,
    /// Holds text the user keeps off the lock screen.
    pub private: bool,
}

/// What the sender must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Show a new notification, instead of the one in the same slot if any.
    Show(Nudge),
    /// Change the content in place without alerting again.
    Update(Nudge),
    /// Close it.
    Close(Slot),
}

/// Work for the sender: one engine step.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Batch {
    /// Notifications to show, change and close.
    pub ops: Vec<Op>,
    /// The meeting to hold Do Not Disturb for, if any. Repeating it is fine
    /// and retries an inhibition that failed.
    pub dnd: Option<String>,
}

/// What the sender reports back. It names notifications by [`Nudge::serial`]:
/// the sender may be behind, and the slot may already hold another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feedback {
    /// The user pressed a button.
    Action {
        /// On this notification.
        serial: u64,
        /// The action's key.
        key: String,
    },
    /// A notification is gone, or its server is.
    Closed(u64),
    /// A notification was certainly not shown: there is no server.
    Undelivered(u64),
}

/// The outcome of one [`Nudger::step`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Step {
    /// In order.
    pub ops: Vec<Op>,
    /// The meeting to hold Do Not Disturb for; `None` ends it.
    pub dnd: Option<String>,
    /// When to step again at the latest; `None` when nothing is turned on.
    /// Data and lock changes need a step too.
    pub wake: Option<Timestamp>,
    /// The ledger changed: persist it **before** carrying out `ops`.
    pub save: bool,
}

/// What was already sent. Holds ids and times, no titles.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    briefing: Option<Date>,
    summary: Option<Date>,
    /// Drift alerts and heads-ups, with the time of the item.
    items: BTreeMap<String, Timestamp>,
}

/// Whether the nudge of day `sent` counts for `today`. Flying west can make
/// today "yesterday" again; a date further ahead comes from a wrong clock.
fn sent_today(sent: Option<Date>, today: Date) -> bool {
    sent.is_some_and(|d| d == today || today.tomorrow().is_ok_and(|t| d == t))
}

/// One line of the briefing, tied to the item it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum BriefItem {
    First { event_id: String, start: Timestamp },
    Routine { id: String },
    Bins { task_id: String, due: Option<Due> },
    Late { task_id: String, due: Timestamp },
    Next { task_id: String, due: Option<Due> },
}

/// What a notification on screen is about.
#[derive(Debug, Clone, PartialEq, Eq)]
enum About {
    Briefing(Vec<BriefItem>),
    Drift(BTreeSet<(String, Timestamp)>),
    HeadsUp,
    Summary,
    /// With the action whose item it names, if it does.
    Problem(Option<NudgeAction>),
}

#[derive(Debug, Clone)]
struct Live {
    nudge: Nudge,
    about: About,
    day: Date,
}

/// Whether a task may show on the lock screen.
pub(crate) fn task_on_lock(cfg: &Config, remembered: &HiddenProjects, t: &Task) -> bool {
    let hidden = &cfg.lock.hidden_projects;
    let project_ok = match &t.project {
        Some(p) => !is_listed(hidden, p) && !remembered.contains(t),
        // In a project whose name we don't know, it could be a hidden one.
        None => hidden.is_empty() || t.project_id.is_none(),
    };
    project_ok && !cfg.account(&t.account).is_some_and(|a| a.lock_hidden)
}

/// Whether an event may show on the lock screen.
pub(crate) fn event_on_lock(cfg: &Config, e: &Event) -> bool {
    cfg.account(&e.account)
        .is_none_or(|a| !a.hides_on_lock(e.calendar_ref.as_ref()))
}

/// Whether the item behind a button is still the one it was offered for.
pub fn still_applies(view: &ViewInput<'_>, action: &NudgeAction) -> bool {
    match action {
        NudgeAction::Join { event_id, start } => {
            find_event(view, event_id, *start).is_some_and(joinable)
        }
        NudgeAction::Done { task_id, due } => find_task(view, task_id, *due).is_some(),
        NudgeAction::Snooze { task_id, due } => {
            find_task(view, task_id, *due).is_some_and(|t| !t.recurring)
        }
    }
}

fn find_event<'a>(view: &ViewInput<'a>, id: &str, start: Timestamp) -> Option<&'a Event> {
    view.events.iter().find(|e| {
        e.id == id
            && e.timed_range()
                .is_some_and(|(s, end)| s == start && end > view.now)
    })
}

fn find_task<'a>(view: &ViewInput<'a>, id: &str, due: Timestamp) -> Option<&'a Task> {
    view.tasks
        .iter()
        .find(|t| t.id == id && t.due == Some(Due::At(due)))
}

fn joinable(e: &Event) -> bool {
    e.url
        .as_deref()
        .is_some_and(thyme_providers::ics::is_meeting_url)
}

fn drift_key(id: &str, due: Timestamp) -> String {
    format!("drift:{id}@{}", due.as_second())
}

fn heads_up_key(id: &str, start: Timestamp) -> String {
    format!("event:{id}@{}", start.as_second())
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// An unchecked item past its grace time.
struct Late<'a> {
    task: &'a Task,
    due: Timestamp,
}

/// One step's data. With an unknown lock state, items kept off the lock
/// screen have been filtered out, and `redact` applies `lock.titles` and
/// leaves out the buttons.
struct Ctx<'a> {
    v: ViewInput<'a>,
    today: Date,
    redact: bool,
}

impl<'a> Ctx<'a> {
    fn date(&self, ts: Timestamp) -> Date {
        ts.to_zoned_datetime(self.v.tz.clone()).date()
    }

    fn due_date(&self, t: &Task) -> Option<Date> {
        Some(match t.due.as_ref()? {
            Due::Date(d) => *d,
            Due::At(ts) => self.date(*ts),
        })
    }

    fn hhmm(&self, ts: Timestamp) -> String {
        ClockTime(ts.to_zoned_datetime(self.v.tz.clone()).time()).to_string()
    }

    fn title(&self, raw: &str, kind: &str) -> String {
        if self.redact && !self.v.cfg.lock.titles {
            return kind.to_owned();
        }
        let t = clean(raw);
        if t.is_empty() { kind.to_owned() } else { t }
    }

    /// Whether naming an item reveals something the lock screen hides.
    fn private(&self, on_lock: bool) -> bool {
        !self.redact && (!self.v.cfg.lock.titles || !on_lock)
    }

    fn private_event(&self, e: &Event) -> bool {
        self.private(event_on_lock(self.v.cfg, e))
    }

    fn private_task(&self, t: &Task) -> bool {
        self.private(task_on_lock(self.v.cfg, self.v.hidden, t))
    }

    fn grace(&self) -> SignedDuration {
        SignedDuration::from_mins(i64::from(self.v.cfg.routine.grace_min))
    }

    fn lead(&self) -> SignedDuration {
        SignedDuration::from_mins(i64::from(self.v.cfg.nudges.heads_up_min.clamp(1, 120)))
    }

    /// Timed events that aren't routine, with their times.
    fn events(&self) -> impl Iterator<Item = (&'a Event, Timestamp, Timestamp)> {
        let cfg = &self.v.cfg.routine;
        self.v
            .events
            .iter()
            .filter(|e| !thyme_routine::is_routine_event(e, cfg))
            .filter_map(|e| e.timed_range().map(|(s, end)| (e, s, end)))
    }

    /// Tasks that drift when unchecked: routine or P1, with a time.
    fn drifting(&self) -> impl Iterator<Item = Late<'a>> {
        let cfg = &self.v.cfg.routine;
        self.v.tasks.iter().filter_map(|task| {
            let Some(Due::At(due)) = task.due else {
                return None;
            };
            (task.priority == 1 || thyme_routine::is_routine_task(task, cfg))
                .then_some(Late { task, due })
        })
    }

    /// Items due today whose grace time is over, oldest first.
    fn late(&self) -> Vec<Late<'a>> {
        let mut out: Vec<Late<'a>> = self
            .drifting()
            .filter(|l| self.date(l.due) == self.today && self.v.now > plus(l.due, self.grace()))
            .collect();
        out.sort_by(|a, b| (a.due, &a.task.id).cmp(&(b.due, &b.task.id)));
        out
    }

    /// The running meeting that ends last, and its end.
    fn meeting(&self) -> Option<(String, Timestamp)> {
        let now = self.v.now;
        self.events()
            .filter(|(e, s, end)| {
                joinable(e) && *s <= now && now < *end && end.duration_since(*s) <= DND_MAX
            })
            .max_by_key(|(_, _, end)| *end)
            .map(|(e, s, end)| (heads_up_key(&e.id, s), end))
    }

    fn heads_up(&self, e: &Event, start: Timestamp, end: Timestamp) -> Nudge {
        let when = if self.date(start) == self.date(end) {
            format!("{} to {}", self.hhmm(start), self.hhmm(end))
        } else {
            format!("Starts at {}", self.hhmm(start))
        };
        let actions = (joinable(e) && !self.redact).then(|| NudgeAction::Join {
            event_id: e.id.clone(),
            start,
        });
        Nudge {
            slot: Slot::HeadsUp {
                event_id: e.id.clone(),
                start,
            },
            serial: 0,
            summary: self.title(&e.title, "Event"),
            lines: vec![when],
            actions: actions.into_iter().collect(),
            private: self.private_event(e),
        }
    }

    fn late_line(&self, l: &Late<'_>) -> String {
        format!(
            "{} · {}",
            self.hhmm(l.due),
            self.title(&l.task.title, "Task")
        )
    }

    fn drift(&self, items: &[&Late<'_>]) -> Nudge {
        let private = items.iter().any(|l| self.private_task(l.task));
        let (summary, lines, actions) = if let [l] = items {
            let mut actions = vec![NudgeAction::Done {
                task_id: l.task.id.clone(),
                due: l.due,
            }];
            // The engine refuses to snooze repeating tasks.
            if !l.task.recurring {
                actions.push(NudgeAction::Snooze {
                    task_id: l.task.id.clone(),
                    due: l.due,
                });
            }
            if self.redact {
                actions.clear();
            }
            (
                self.title(&l.task.title, "Task"),
                vec![format!("Not checked off, due at {}", self.hhmm(l.due))],
                actions,
            )
        } else {
            let mut lines: Vec<String> = items
                .iter()
                .take(MAX_ITEMS)
                .map(|l| self.late_line(l))
                .collect();
            if items.len() > MAX_ITEMS {
                lines.push(format!("+{} more", items.len() - MAX_ITEMS));
            }
            let summary = format!("{} not checked off", plural(items.len(), "item", "items"));
            (summary, lines, Vec::new())
        };
        Nudge {
            slot: Slot::Drift,
            serial: 0,
            summary,
            lines,
            actions,
            private,
        }
    }

    /// What the briefing is about, from the current data.
    fn briefing_items(&self, late: &[Late<'_>]) -> Vec<BriefItem> {
        let now = self.v.now;
        let mut items = Vec::new();
        let first = self
            .events()
            .filter(|(_, s, end)| *end > now && self.date(*s) == self.today)
            .min_by_key(|(e, s, _)| (*s, e.id.as_str()));
        if let Some((e, start, _)) = first {
            items.push(BriefItem::First {
                event_id: e.id.clone(),
                start,
            });
        }
        let occ = views::routine(&self.v);
        if let Some(o) = occ.iter().find(|o| o.time.is_some() && upcoming(o)) {
            items.push(BriefItem::Routine { id: o.id.clone() });
        }
        let bins = self
            .v
            .tasks
            .iter()
            .find(|t| views::is_bin(&t.title) && self.due_date(t) == Some(self.today));
        items.extend(bins.map(|t| BriefItem::Bins {
            task_id: t.id.clone(),
            due: t.due.clone(),
        }));
        items.extend(late.iter().take(MAX_ITEMS).map(|l| BriefItem::Late {
            task_id: l.task.id.clone(),
            due: l.due,
        }));
        let ranked = views::day_view(&self.v).ranked;
        let next = ranked
            .iter()
            .filter_map(|r| self.v.tasks.iter().find(|t| t.id == r.task_id))
            // Already listed.
            .filter(|t| !late.iter().any(|l| l.task.id == t.id))
            .filter(|t| bins.is_none_or(|b| b.id != t.id))
            .take(BRIEFING_TASKS);
        items.extend(next.map(|t| BriefItem::Next {
            task_id: t.id.clone(),
            due: t.due.clone(),
        }));
        items
    }

    /// The briefing for the `items` that still hold, or `None` when it had
    /// items and none does.
    fn briefing(&self, items: &[BriefItem]) -> Option<Nudge> {
        let occ = views::routine(&self.v);
        let mut private = false;
        let mut lines = Vec::new();
        for item in items {
            let line = match item {
                BriefItem::First { event_id, start } => {
                    find_event(&self.v, event_id, *start).map(|e| {
                        private |= self.private_event(e);
                        let title = self.title(&e.title, "Event");
                        format!("First up: {title} at {}", self.hhmm(*start))
                    })
                }
                BriefItem::Routine { id } => {
                    occ.iter().find(|o| o.id == *id && upcoming(o)).map(|o| {
                        private |= self.private_occurrence(o);
                        let title = self.title(&o.title, "Routine");
                        let at = o.time.map(|t| format!(" at {t}")).unwrap_or_default();
                        format!("Routine: {title}{at}")
                    })
                }
                BriefItem::Late { task_id, due } => find_task(&self.v, task_id, *due).map(|t| {
                    private |= self.private_task(t);
                    let title = self.title(&t.title, "Task");
                    format!("Not checked off: {title} ({})", self.hhmm(*due))
                }),
                BriefItem::Next { task_id, due } | BriefItem::Bins { task_id, due } => self
                    .v
                    .tasks
                    .iter()
                    .find(|t| t.id == *task_id && t.due == *due)
                    .map(|t| {
                        private |= self.private_task(t);
                        let label = match item {
                            BriefItem::Bins { .. } => "Bin day",
                            _ => "To do",
                        };
                        format!("{label}: {}", self.title(&t.title, "Task"))
                    }),
            };
            lines.extend(line);
        }
        if lines.is_empty() {
            if !items.is_empty() {
                return None;
            }
            lines.push("Nothing planned today.".to_owned());
        }
        Some(Nudge {
            slot: Slot::Briefing,
            serial: 0,
            summary: "Your day".to_owned(),
            lines,
            actions: Vec::new(),
            private,
        })
    }

    fn private_occurrence(&self, o: &Occurrence) -> bool {
        match o.source {
            Source::Task => self
                .v
                .tasks
                .iter()
                .find(|t| t.id == o.id)
                .is_none_or(|t| self.private_task(t)),
            Source::Event => self
                .v
                .events
                .iter()
                .find(|e| e.id == o.id)
                .is_none_or(|e| self.private_event(e)),
        }
    }

    /// The end-of-day summary, or `None` when there is nothing to say.
    fn summary(&self) -> Option<Nudge> {
        let mut private = false;
        let mut lines = Vec::new();
        let occ = views::routine(&self.v);
        let today: Vec<&Occurrence> = occ.iter().filter(|o| !o.from_earlier_day).collect();
        if !today.is_empty() {
            let done = today
                .iter()
                .filter(|o| o.state == RoutineState::Done)
                .count();
            lines.push(format!("Routine: {done} of {} done", today.len()));
        }
        let missed: Vec<&&Occurrence> = today
            .iter()
            .filter(|o| o.state == RoutineState::Missed)
            .collect();
        for o in missed.iter().take(MAX_ITEMS) {
            private |= self.private_occurrence(o);
            lines.push(format!("Missed: {}", self.title(&o.title, "Routine")));
        }
        if missed.len() > MAX_ITEMS {
            lines.push(format!("+{} more missed", missed.len() - MAX_ITEMS));
        }
        let open = self
            .v
            .tasks
            .iter()
            .filter(|t| !thyme_routine::is_routine_task(t, &self.v.cfg.routine))
            .filter(|t| self.due_date(t).is_some_and(|d| d <= self.today))
            .count();
        if open > 0 {
            lines.push(format!("{} still open", plural(open, "task", "tasks")));
        }
        let tomorrow = self.today.tomorrow().ok();
        let first = self
            .events()
            .filter(|(_, s, _)| Some(self.date(*s)) == tomorrow)
            .min_by_key(|(e, s, _)| (*s, e.id.as_str()));
        if let Some((e, start, _)) = first {
            private |= self.private_event(e);
            let title = self.title(&e.title, "Event");
            lines.push(format!("Tomorrow: {title} at {}", self.hhmm(start)));
        }
        (!lines.is_empty()).then(|| Nudge {
            slot: Slot::Summary,
            serial: 0,
            summary: "End of day".to_owned(),
            lines,
            actions: Vec::new(),
            private,
        })
    }

    /// Today at a wall-clock time.
    fn at(&self, t: ClockTime) -> Option<Timestamp> {
        let z = self
            .today
            .to_datetime(t.time())
            .to_zoned_datetime(self.v.tz.clone());
        Some(z.ok()?.timestamp())
    }

    /// When the first unlock of the day was, if the briefing is still due.
    fn briefing_unlock(&self, unlocked_at: Option<Timestamp>) -> Option<Timestamp> {
        let n = &self.v.cfg.nudges;
        let (from, until) = (self.at(n.briefing_from)?, self.at(n.briefing_until)?);
        unlocked_at.filter(|u| from <= *u && *u <= self.v.now && self.v.now < until)
    }

    fn synced(&self) -> bool {
        self.v
            .sync
            .updated_min_ago
            .is_some_and(|m| m <= BRIEFING_FRESH_MIN)
    }

    /// The title of the item an action is about, and whether the item may
    /// show on the lock screen.
    fn subject(&self, action: &NudgeAction) -> Option<(&'a str, bool)> {
        let cfg = self.v.cfg;
        match action {
            NudgeAction::Join { event_id, start } => find_event(&self.v, event_id, *start)
                .map(|e| (e.title.as_str(), event_on_lock(cfg, e))),
            NudgeAction::Done { task_id, due } | NudgeAction::Snooze { task_id, due } => {
                find_task(&self.v, task_id, *due)
                    .map(|t| (t.title.as_str(), task_on_lock(cfg, self.v.hidden, t)))
            }
        }
    }

    /// The live nudge's content now, or `None` when it no longer holds.
    fn render(&self, live: &Live) -> Option<Nudge> {
        let n = &self.v.cfg.nudges;
        match (&live.about, &live.nudge.slot) {
            (About::HeadsUp, Slot::HeadsUp { event_id, start }) if n.heads_up => {
                let e = find_event(&self.v, event_id, *start)?;
                let (_, end) = e.timed_range()?;
                Some(self.heads_up(e, *start, end))
            }
            // The rest are about one day.
            _ if live.day != self.today => None,
            (About::Briefing(items), _) if n.briefing => self.briefing(items),
            (About::Drift(keys), _) if n.drift => {
                let late = self.late();
                let held: Vec<&Late<'_>> = late.iter().filter(|l| in_drift(keys, l)).collect();
                (!held.is_empty()).then(|| self.drift(&held))
            }
            (About::Summary, _) if n.summary => self.summary(),
            (About::Problem(named), _) => {
                let mut n = live.nudge.clone();
                // An item that is gone can't be checked any more.
                n.private |= named.as_ref().is_some_and(|a| {
                    !self.v.cfg.lock.titles || self.subject(a).is_none_or(|(_, on_lock)| !on_lock)
                });
                Some(n)
            }
            _ => None,
        }
    }
}

fn in_drift(keys: &BTreeSet<(String, Timestamp)>, l: &Late<'_>) -> bool {
    keys.iter()
        .any(|(id, due)| *id == l.task.id && *due == l.due)
}

fn upcoming(o: &Occurrence) -> bool {
    matches!(o.state, RoutineState::Next | RoutineState::Upcoming)
}

/// Items for a lock screen we can't rule out: the state is unknown.
struct Filtered {
    tasks: Vec<Task>,
    events: Vec<Event>,
    done: Vec<DoneOccurrence>,
}

fn lock_filtered(v: &ViewInput<'_>) -> Filtered {
    let cfg = v.cfg;
    let tasks: Vec<Task> = v
        .tasks
        .iter()
        .filter(|t| task_on_lock(cfg, v.hidden, t))
        .cloned()
        .collect();
    let done = v
        .done
        .iter()
        // A done record doesn't say which project it was in.
        .filter(|d| match v.tasks.iter().find(|t| t.id == d.task_id) {
            Some(t) => task_on_lock(cfg, v.hidden, t),
            None => {
                cfg.lock.hidden_projects.is_empty() && !cfg.accounts.iter().any(|a| a.lock_hidden)
            }
        })
        .cloned()
        .collect();
    let events = v
        .events
        .iter()
        .filter(|e| event_on_lock(cfg, e))
        .cloned()
        .collect();
    Filtered {
        tasks,
        events,
        done,
    }
}

/// Decides on nudges; keeps the ledger and what is on screen.
#[derive(Debug, Default)]
pub struct Nudger {
    ledger: Ledger,
    live: BTreeMap<Slot, Live>,
    /// The last [`Nudge::serial`] given out.
    serial: u64,
}

impl Nudger {
    /// Start from the persisted ledger. Unreadable JSON starts empty.
    pub fn load(json: Option<&str>) -> Self {
        let ledger = json
            .and_then(|j| {
                serde_json::from_str(j)
                    .inspect_err(|e| tracing::warn!(error = %e, "nudge ledger unreadable"))
                    .ok()
            })
            .unwrap_or_default();
        Self {
            ledger,
            ..Self::default()
        }
    }

    /// The ledger to persist.
    pub fn to_json(&self) -> String {
        serde_json::to_string(&self.ledger).unwrap_or_default()
    }

    /// A button of a notification, unless that has been replaced or closed.
    pub fn action(&self, serial: u64, key: &str) -> Option<&NudgeAction> {
        let live = self.live.get(&self.slot(serial)?)?;
        live.nudge.actions.iter().find(|a| a.key() == key)
    }

    /// The user or the server closed a notification.
    pub fn closed(&mut self, serial: u64) {
        self.take(serial);
    }

    fn slot(&self, serial: u64) -> Option<Slot> {
        let mut live = self.live.iter();
        live.find(|(_, l)| l.nudge.serial == serial)
            .map(|(slot, _)| slot.clone())
    }

    fn take(&mut self, serial: u64) -> Option<Live> {
        self.live.remove(&self.slot(serial)?)
    }

    /// A [`Op::Show`] certainly never reached a server (none is running yet,
    /// at login): forget it was sent, so a later step can try again while it
    /// is still timely. Persist the ledger afterwards.
    pub fn undelivered(&mut self, serial: u64) {
        let Some(live) = self.take(serial) else {
            return;
        };
        match (&live.about, &live.nudge.slot) {
            (About::Briefing(items), _) => {
                self.ledger.briefing = None;
                for i in items {
                    if let BriefItem::Late { task_id, due } = i {
                        self.ledger.items.remove(&drift_key(task_id, *due));
                    }
                }
            }
            (About::Drift(keys), _) => {
                for (id, due) in keys {
                    self.ledger.items.remove(&drift_key(id, *due));
                }
            }
            (_, Slot::HeadsUp { event_id, start }) => {
                self.ledger.items.remove(&heads_up_key(event_id, *start));
            }
            (About::Summary, _) => self.ledger.summary = None,
            _ => {}
        }
    }

    /// Whether a step can be skipped: nothing is turned on or on screen.
    pub fn idle(&self, cfg: &Config) -> bool {
        !cfg.nudges.any() && self.live.is_empty()
    }

    /// The notification for a button that did not work, or `None` while the
    /// screen is locked.
    pub fn problem(&mut self, inp: &NudgeInput<'_>, action: &NudgeAction) -> Option<Op> {
        let ctx = Ctx {
            v: inp.view,
            today: inp.view.now.to_zoned_datetime(inp.view.tz.clone()).date(),
            redact: inp.locked.is_none(),
        };
        let (summary, line) = match action {
            NudgeAction::Join { .. } => (
                "The meeting link did not open",
                "Open it from your calendar.",
            ),
            NudgeAction::Done { .. } => (
                "Not marked as done",
                "The change could not be saved. Try again from the panel.",
            ),
            NudgeAction::Snooze { .. } => (
                "Not snoozed",
                "The change could not be saved. Try again from the panel.",
            ),
        };
        if inp.locked == Some(true) {
            return None;
        }
        let mut lines = Vec::new();
        let mut private = false;
        let mut named = None;
        if let Some((title, on_lock)) = ctx.subject(action)
            && (!ctx.redact || on_lock)
        {
            private = ctx.private(on_lock);
            if !ctx.redact || ctx.v.cfg.lock.titles {
                named = Some(action.clone());
            }
            lines.push(ctx.title(title, "Untitled"));
        }
        lines.push(line.to_owned());
        let nudge = Nudge {
            slot: Slot::Problem,
            serial: 0,
            summary: summary.to_owned(),
            lines,
            actions: Vec::new(),
            private,
        };
        let mut ops = Vec::new();
        self.show(&ctx, nudge, About::Problem(named), &mut ops);
        ops.pop()
    }

    /// Decide what to send, change and close now.
    pub fn step(&mut self, inp: &NudgeInput<'_>) -> Step {
        let mut step = Step::default();
        if !inp.view.cfg.nudges.any() {
            let live = std::mem::take(&mut self.live);
            step.ops.extend(live.into_keys().map(Op::Close));
            return step;
        }
        let filtered = inp.locked.is_none().then(|| lock_filtered(&inp.view));
        let mut v = inp.view;
        if let Some(f) = &filtered {
            v.tasks = &f.tasks;
            v.events = &f.events;
            v.done = &f.done;
        }
        let ctx = Ctx {
            today: v.now.to_zoned_datetime(v.tz.clone()).date(),
            v,
            redact: filtered.is_some(),
        };
        let before = self.ledger.clone();
        self.prune(v.now);
        self.refresh(&ctx, inp.locked == Some(false), &mut step.ops);

        let meeting = ctx.meeting().filter(|_| v.cfg.nudges.dnd);
        let quiet =
            inp.locked == Some(true) || matches!(inp.lock, LockState::Off | LockState::Night);
        let mut briefing_wake = None;
        if !quiet {
            self.heads_ups(&ctx, &mut step.ops);
            if meeting.is_none() {
                // With an unknown state that unlock may be over.
                let unlocked_at = inp.unlocked_at.filter(|_| inp.locked == Some(false));
                briefing_wake = self.day_nudges(&ctx, unlocked_at, &mut step.ops);
            }
        }
        step.wake = self.wake(&ctx, meeting.as_ref().map(|m| m.1), briefing_wake);
        step.dnd = meeting.map(|m| m.0);
        step.save = self.ledger != before;
        step
    }

    fn prune(&mut self, now: Timestamp) {
        let since = minus(now, LEDGER_KEEP);
        self.ledger.items.retain(|_, at| *at >= since);
    }

    /// Update or close what is on screen.
    fn refresh(&mut self, ctx: &Ctx<'_>, unlocked: bool, ops: &mut Vec<Op>) {
        self.live.retain(|slot, live| {
            let Some(mut n) = ctx.render(live).filter(|n| unlocked || !n.private) else {
                ops.push(Op::Close(slot.clone()));
                return false;
            };
            n.serial = live.nudge.serial;
            // Not a change on screen.
            live.nudge.private = n.private;
            if n != live.nudge {
                live.nudge = n.clone();
                ops.push(Op::Update(n));
            }
            true
        });
    }

    fn show(&mut self, ctx: &Ctx<'_>, mut nudge: Nudge, about: About, ops: &mut Vec<Op>) {
        self.serial += 1;
        nudge.serial = self.serial;
        // One show per slot is enough, whatever `refresh` just did to it.
        ops.retain(|op| match op {
            Op::Update(n) => n.slot != nudge.slot,
            _ => true,
        });
        ops.push(Op::Show(nudge.clone()));
        let live = Live {
            nudge,
            about,
            day: ctx.today,
        };
        self.live.insert(live.nudge.slot.clone(), live);
    }

    fn heads_ups(&mut self, ctx: &Ctx<'_>, ops: &mut Vec<Op>) {
        if !ctx.v.cfg.nudges.heads_up {
            return;
        }
        let now = ctx.v.now;
        let mut due: Vec<_> = ctx
            .events()
            .filter(|(_, s, _)| minus(*s, ctx.lead()) <= now && now < *s)
            .filter(|(e, s, _)| !self.ledger.items.contains_key(&heads_up_key(&e.id, *s)))
            .collect();
        due.sort_by_key(|(e, s, _)| (*s, e.id.as_str()));
        for (e, start, end) in due {
            self.ledger.items.insert(heads_up_key(&e.id, start), start);
            let shown = self
                .live
                .keys()
                .filter(|s| matches!(s, Slot::HeadsUp { .. }))
                .count();
            if shown < MAX_HEADS_UP {
                self.show(ctx, ctx.heads_up(e, start, end), About::HeadsUp, ops);
            }
        }
    }

    /// Briefing, drift alerts and summary. Returns when to look again if the
    /// briefing is waiting for a sync.
    fn day_nudges(
        &mut self,
        ctx: &Ctx<'_>,
        unlocked_at: Option<Timestamp>,
        ops: &mut Vec<Op>,
    ) -> Option<Timestamp> {
        let cfg = &ctx.v.cfg.nudges;
        let now = ctx.v.now;
        let late: Vec<Late<'_>> = if cfg.drift { ctx.late() } else { Vec::new() };
        let (fresh, old): (Vec<Late<'_>>, Vec<Late<'_>>) = late.into_iter().partition(|l| {
            plus(plus(l.due, ctx.grace()), DRIFT_FRESH) >= now
                && !self
                    .ledger
                    .items
                    .contains_key(&drift_key(&l.task.id, l.due))
        });

        if cfg.briefing
            && !sent_today(self.ledger.briefing, ctx.today)
            && let Some(unlocked) = ctx.briefing_unlock(unlocked_at)
        {
            let give_up = plus(unlocked, BRIEFING_WAIT);
            if !ctx.synced() && now < give_up {
                return Some(give_up);
            }
            let items = ctx.briefing_items(&fresh);
            // Without accounts there is no day to brief on.
            let empty = items.is_empty() && ctx.v.sync.state == SyncState::NeedsSignin;
            if !empty && let Some(n) = ctx.briefing(&items) {
                self.ledger.briefing = Some(ctx.today);
                self.mark_drift(&fresh);
                self.show(ctx, n, About::Briefing(items), ops);
                // The late items are in the briefing.
                return None;
            }
        }

        if !fresh.is_empty() {
            self.mark_drift(&fresh);
            // Whatever is still on screen joins the new alert.
            let on_screen = match self.live.get(&Slot::Drift).map(|l| &l.about) {
                Some(About::Drift(keys)) => keys.clone(),
                _ => BTreeSet::new(),
            };
            let mut all: Vec<&Late<'_>> = old.iter().filter(|l| in_drift(&on_screen, l)).collect();
            all.extend(&fresh);
            let keys = all.iter().map(|l| (l.task.id.clone(), l.due)).collect();
            self.show(ctx, ctx.drift(&all), About::Drift(keys), ops);
        }

        if cfg.summary
            && !sent_today(self.ledger.summary, ctx.today)
            && let Some(at) = ctx.at(cfg.summary_at)
            && at <= now
            && now < plus(at, SUMMARY_FRESH)
            && let Some(n) = ctx.summary()
        {
            self.ledger.summary = Some(ctx.today);
            self.show(ctx, n, About::Summary, ops);
        }
        None
    }

    fn mark_drift(&mut self, items: &[Late<'_>]) {
        for l in items {
            self.ledger
                .items
                .insert(drift_key(&l.task.id, l.due), l.due);
        }
    }

    fn wake(
        &self,
        ctx: &Ctx<'_>,
        meeting_end: Option<Timestamp>,
        briefing: Option<Timestamp>,
    ) -> Option<Timestamp> {
        let cfg = &ctx.v.cfg.nudges;
        let now = ctx.v.now;
        let mut at: Vec<Timestamp> = meeting_end.into_iter().chain(briefing).collect();
        for (e, start, end) in ctx.events() {
            if cfg.heads_up {
                at.push(minus(start, ctx.lead()));
                let slot = Slot::HeadsUp {
                    event_id: e.id.clone(),
                    start,
                };
                if self.live.contains_key(&slot) {
                    at.push(end);
                }
            }
            if cfg.dnd && joinable(e) {
                at.push(start);
            }
        }
        if cfg.drift {
            // Late means *past* the grace time.
            let over = ctx.grace() + SignedDuration::from_secs(1);
            at.extend(ctx.drifting().map(|l| plus(l.due, over)));
        }
        if cfg.summary {
            at.extend(next_occurrence(now, cfg.summary_at, ctx.v.tz));
        }
        if self.live.values().any(|l| l.about != About::HeadsUp) {
            at.extend(next_occurrence(
                now,
                ClockTime(jiff::civil::Time::midnight()),
                ctx.v.tz,
            ));
        }
        at.into_iter().filter(|t| *t > now).min()
    }
}
