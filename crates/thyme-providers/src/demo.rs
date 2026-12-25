//! Demo provider for `thymed --demo`: invented fixture data placed relative
//! to today, mutated in memory by actions. Nothing touches the network or
//! the keyring.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};
use serde::Deserialize;
use thyme_model::domain::global_id;
use thyme_model::{ClockTime, Due, Event, EventWhen, Task};

use crate::{Action, Delta, DoneRecord, ProviderError, SyncContext, TaskDelta};

const FIXTURE: &str = include_str!("../fixtures/demo.json");

#[derive(Debug, Deserialize)]
struct Fixture {
    tasks: Vec<FxTask>,
    events: Vec<FxEvent>,
}

#[derive(Debug, Deserialize)]
struct FxTask {
    id: String,
    title: String,
    project: Option<String>,
    day: Option<i64>,
    time: Option<ClockTime>,
    duration: Option<u32>,
    #[serde(default)]
    recurring: bool,
    recurrence: Option<String>,
    #[serde(default = "four")]
    priority: u8,
    done_today: Option<ClockTime>,
}

fn four() -> u8 {
    4
}

#[derive(Debug, Deserialize)]
struct FxEvent {
    id: String,
    title: String,
    calendar: String,
    color: Option<String>,
    day: i64,
    start: Option<ClockTime>,
    end: Option<ClockTime>,
    all_day_days: Option<i64>,
    url: Option<String>,
    #[serde(default)]
    recurring: bool,
    #[serde(default)]
    busy: bool,
}

/// Demo provider.
#[derive(Debug)]
pub struct DemoProvider {
    account: String,
    tasks: Vec<Task>,
    events: Vec<Event>,
    done: Vec<DoneRecord>,
}

/// The demo account id.
pub const DEMO_ACCOUNT: &str = "demo";

fn at(date: Date, t: ClockTime, tz: &TimeZone) -> Option<Timestamp> {
    date.to_datetime(t.time())
        .to_zoned_datetime(tz.clone())
        .ok()
        .map(|z| z.timestamp())
}

fn day(today: Date, offset: i64) -> Date {
    today.checked_add(Span::new().days(offset)).unwrap_or(today)
}

impl DemoProvider {
    /// Build the demo data around `today`.
    ///
    /// # Errors
    /// Only if the embedded fixture is malformed.
    pub fn new(today: Date, tz: &TimeZone) -> Result<Self, ProviderError> {
        let fx: Fixture =
            serde_json::from_str(FIXTURE).map_err(|e| ProviderError::Parse(e.to_string()))?;
        let account = DEMO_ACCOUNT.to_owned();
        let mut done = Vec::new();
        let tasks = fx
            .tasks
            .into_iter()
            .map(|t| {
                let due = t.day.map(|d| {
                    let date = day(today, d);
                    match t.time.and_then(|tm| at(date, tm, tz)) {
                        Some(ts) => Due::At(ts),
                        None => Due::Date(date),
                    }
                });
                let id = global_id(&account, &t.id);
                if let Some(time) = t.done_today {
                    done.push(DoneRecord {
                        task_id: id.clone(),
                        title: t.title.clone(),
                        date: today,
                        time,
                    });
                }
                Task {
                    id,
                    account: account.clone(),
                    native_id: t.id,
                    title: t.title,
                    project: t.project,
                    labels: Vec::new(),
                    priority: t.priority.clamp(1, 4),
                    due,
                    deadline: None,
                    duration_min: t.duration,
                    recurring: t.recurring,
                    recurrence: t.recurrence,
                    due_zone: None,
                    project_id: None,
                    assigned_to_other: false,
                }
            })
            .collect();
        let events = fx
            .events
            .into_iter()
            .filter_map(|e| {
                let date = day(today, e.day);
                let when = match (e.all_day_days, e.start, e.end) {
                    (Some(n), _, _) => EventWhen::AllDay {
                        start: date,
                        end: day(date, n),
                    },
                    (None, Some(s), Some(en)) => EventWhen::Timed {
                        start: at(date, s, tz)?,
                        end: at(date, en, tz)?,
                    },
                    _ => return None,
                };
                Some(Event {
                    id: global_id(&account, &e.id),
                    account: account.clone(),
                    calendar: e.calendar,
                    uid: e.id,
                    title: e.title,
                    when,
                    color: e.color,
                    url: e.url,
                    busy_only: e.busy,
                    recurring: e.recurring,
                    calendar_ref: None,
                })
            })
            .collect();
        Ok(Self {
            account,
            tasks,
            events,
            done,
        })
    }

    /// Account id.
    pub fn account(&self) -> &str {
        &self.account
    }

    /// Current demo data.
    pub fn sync(&mut self, _ctx: &SyncContext) -> Delta {
        Delta {
            tasks: Some(TaskDelta::Full(self.tasks.clone())),
            events: Some(self.events.clone()),
            done: std::mem::take(&mut self.done),
            skipped: Vec::new(),
            projects: None,
        }
    }

    /// Apply an action in memory.
    ///
    /// # Errors
    /// [`ProviderError::Rejected`] for an unknown task.
    pub fn act(&mut self, action: &Action) -> Result<(), ProviderError> {
        match action {
            Action::Close { native_id } => {
                let idx = self
                    .tasks
                    .iter()
                    .position(|t| &t.native_id == native_id)
                    .ok_or_else(|| ProviderError::Rejected("unknown task".to_owned()))?;
                if self.tasks[idx].recurring {
                    // Like Todoist: move to the next occurrence (one day on).
                    let t = &mut self.tasks[idx];
                    t.due = t.due.take().map(|d| match d {
                        Due::Date(date) => Due::Date(day(date, 1)),
                        Due::At(ts) => Due::At(ts.checked_add(Span::new().hours(24)).unwrap_or(ts)),
                    });
                } else {
                    self.tasks.remove(idx);
                }
                Ok(())
            }
            Action::Reschedule { native_id, due, .. } => {
                let t = self
                    .tasks
                    .iter_mut()
                    .find(|t| &t.native_id == native_id)
                    .ok_or_else(|| ProviderError::Rejected("unknown task".to_owned()))?;
                // Same rule as Todoist: never risk a recurrence.
                if t.recurring {
                    return Err(ProviderError::Unsupported("rescheduling a recurring task"));
                }
                t.due = Some(due.clone());
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_loads_with_tasks_events_and_done_records() {
        let tz = TimeZone::UTC;
        let mut p = DemoProvider::new(jiff::civil::date(2026, 11, 27), &tz).unwrap();
        let ctx = SyncContext {
            now: Timestamp::UNIX_EPOCH,
            tz,
            window_start: Timestamp::UNIX_EPOCH,
            window_end: Timestamp::UNIX_EPOCH,
        };
        let d = p.sync(&ctx);
        assert!(matches!(d.tasks, Some(TaskDelta::Full(ref t)) if t.len() > 10));
        assert!(d.events.unwrap().len() > 5);
        assert_eq!(d.done.len(), 2);
    }

    #[test]
    fn rescheduling_recurring_task_is_refused() {
        let mut p = DemoProvider::new(jiff::civil::date(2026, 11, 27), &TimeZone::UTC).unwrap();
        let due = Due::Date(jiff::civil::date(2026, 11, 28));
        assert!(
            p.act(&Action::Reschedule {
                native_id: "t-laundry".into(),
                due: due.clone(),
                zone: None,
            })
            .is_err()
        );
        assert!(
            p.act(&Action::Reschedule {
                native_id: "t-call".into(),
                due,
                zone: None,
            })
            .is_ok()
        );
    }

    #[test]
    fn closing_recurring_task_advances_it() {
        let tz = TimeZone::UTC;
        let mut p = DemoProvider::new(jiff::civil::date(2026, 11, 27), &tz).unwrap();
        let before = p
            .tasks
            .iter()
            .find(|t| t.native_id == "r-read")
            .unwrap()
            .due
            .clone();
        p.act(&Action::Close {
            native_id: "r-read".into(),
        })
        .unwrap();
        let after = p
            .tasks
            .iter()
            .find(|t| t.native_id == "r-read")
            .unwrap()
            .due
            .clone();
        assert_ne!(before, after);
    }
}
