//! Routine detection and today's occurrence states.
//!
//! A routine item is one of:
//! - a recurring Todoist task with a time (when enabled);
//! - a dated task in a configured routine project or label;
//! - a recurring event from a configured routine calendar.
//!
//! A missed occurrence collapses to one `missed` item, never "overdue by N
//! days". Calendar routine events cannot be checked off, so a past one counts
//! as done and never as missed.
#![deny(missing_docs)]

use std::collections::HashSet;

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use thyme_model::config::RoutineConfig;
use thyme_model::views::RoutineState;
use thyme_model::{ClockTime, Due, Event, EventWhen, Task};

/// A recorded completion of a routine occurrence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneOccurrence {
    /// Global task id.
    pub task_id: String,
    /// Title at completion.
    pub title: String,
    /// Day.
    pub date: Date,
    /// Time.
    pub time: ClockTime,
}

/// Where an occurrence comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// A task (can be checked off and caught up).
    Task,
    /// A calendar event (read-only).
    Event,
}

/// One routine occurrence for today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occurrence {
    /// Task or event id.
    pub id: String,
    /// Title.
    pub title: String,
    /// Time of day; `None` for an untimed routine task.
    pub time: Option<ClockTime>,
    /// State.
    pub state: RoutineState,
    /// Origin.
    pub source: Source,
    /// Minutes late (positive) for missed items scheduled today.
    pub late_min: Option<i64>,
    /// The missed occurrence is from an earlier day.
    pub from_earlier_day: bool,
    /// Day of the occurrence (today, or the earlier day it was missed on).
    pub date: Date,
    /// The underlying task repeats, so catch-up can move it to its next
    /// occurrence.
    pub recurring: bool,
}

/// Inputs for [`today`].
#[derive(Debug, Clone, Copy)]
pub struct RoutineInput<'a> {
    /// All tasks.
    pub tasks: &'a [Task],
    /// All events in the window.
    pub events: &'a [Event],
    /// Completions known so far.
    pub done: &'a [DoneOccurrence],
    /// Config.
    pub cfg: &'a RoutineConfig,
    /// Now.
    pub now: Timestamp,
    /// User zone.
    pub tz: &'a TimeZone,
}

/// Whether a task is a routine item.
pub fn is_routine_task(t: &Task, cfg: &RoutineConfig) -> bool {
    let Some(due) = &t.due else { return false };
    if cfg.todoist_recurring_with_time && t.recurring && matches!(due, Due::At(_)) {
        return true;
    }
    t.project
        .as_ref()
        .is_some_and(|p| cfg.projects.iter().any(|c| c.eq_ignore_ascii_case(p)))
        || t.labels
            .iter()
            .any(|l| cfg.labels.iter().any(|c| c.eq_ignore_ascii_case(l)))
}

/// Whether an event is a routine item: recurring, timed and from a routine
/// calendar (matched by calendar name or account id).
pub fn is_routine_event(e: &Event, cfg: &RoutineConfig) -> bool {
    e.recurring
        && matches!(e.when, EventWhen::Timed { .. })
        && cfg
            .calendars
            .iter()
            .any(|c| c.eq_ignore_ascii_case(&e.calendar) || c.eq_ignore_ascii_case(&e.account))
}

fn local(ts: Timestamp, tz: &TimeZone) -> (Date, Time) {
    let z = ts.to_zoned_datetime(tz.clone());
    (z.date(), z.time())
}

fn clock(t: Time) -> ClockTime {
    ClockTime(t.with().second(0).subsec_nanosecond(0).build().unwrap_or(t))
}

/// Today's routine occurrences in time order, with states assigned.
#[expect(
    clippy::too_many_lines,
    reason = "one block per source: done log, tasks, events"
)]
pub fn today(input: &RoutineInput<'_>) -> Vec<Occurrence> {
    let RoutineInput {
        tasks,
        events,
        done,
        cfg,
        now,
        tz,
    } = *input;
    let today = now.to_zoned_datetime(tz.clone()).date();
    let grace = SignedDuration::from_mins(i64::from(cfg.grace_min));
    let mut out = Vec::new();
    let mut seen: HashSet<(String, Option<ClockTime>)> = HashSet::new();

    for d in done.iter().filter(|d| d.date == today) {
        if seen.insert((d.task_id.clone(), Some(d.time))) {
            out.push(Occurrence {
                id: d.task_id.clone(),
                title: d.title.clone(),
                time: Some(d.time),
                state: RoutineState::Done,
                source: Source::Task,
                late_min: None,
                from_earlier_day: false,
                date: today,
                recurring: true,
            });
        }
    }

    for t in tasks.iter().filter(|t| is_routine_task(t, cfg)) {
        let (date, time, at) = match t.due {
            Some(Due::At(ts)) => {
                let (d, tm) = local(ts, tz);
                (d, Some(clock(tm)), Some(ts))
            }
            Some(Due::Date(d)) => (d, None, None),
            None => continue,
        };
        if date > today || !seen.insert((t.id.clone(), time)) {
            continue;
        }
        let (state, late_min) = if date < today {
            (RoutineState::Missed, None)
        } else if let Some(ts) = at {
            if now > thyme_model::clock::plus(ts, grace) {
                (RoutineState::Missed, Some(now.duration_since(ts).as_mins()))
            } else {
                (RoutineState::Upcoming, None)
            }
        } else {
            (RoutineState::Upcoming, None)
        };
        out.push(Occurrence {
            id: t.id.clone(),
            title: t.title.clone(),
            time,
            state,
            source: Source::Task,
            late_min,
            from_earlier_day: date < today,
            date,
            recurring: t.recurring,
        });
    }

    for e in events.iter().filter(|e| is_routine_event(e, cfg)) {
        let Some((start, end)) = e.timed_range() else {
            continue;
        };
        let (date, tm) = local(start, tz);
        if date != today {
            continue;
        }
        let state = if end <= now {
            RoutineState::Done
        } else {
            RoutineState::Upcoming
        };
        out.push(Occurrence {
            id: e.id.clone(),
            title: e.title.clone(),
            time: Some(clock(tm)),
            state,
            source: Source::Event,
            late_min: None,
            from_earlier_day: false,
            date,
            recurring: e.recurring,
        });
    }

    // Carried-over misses first (oldest first), then untimed, then by time.
    out.sort_by(|a, b| {
        b.from_earlier_day
            .cmp(&a.from_earlier_day)
            .then_with(|| {
                if a.from_earlier_day {
                    a.date.cmp(&b.date)
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .then_with(|| a.time.cmp(&b.time))
            .then_with(|| a.title.cmp(&b.title))
    });
    if let Some(next) = out.iter_mut().find(|o| o.state == RoutineState::Upcoming) {
        next.state = RoutineState::Next;
    }
    out
}

/// Task ids to advance with catch-up: every missed occurrence of a
/// *recurring* task. One-off tasks in a routine project or label have no
/// next occurrence; closing them would complete them for good, so they
/// are left alone.
pub fn catch_up_plan(occurrences: &[Occurrence]) -> Vec<String> {
    occurrences
        .iter()
        .filter(|o| o.state == RoutineState::Missed && o.source == Source::Task && o.recurring)
        .map(|o| o.id.clone())
        .collect()
}

/// Format a lateness in minutes as `"5 h 42"` or `"25 min"`.
pub fn late_label(mins: i64) -> String {
    let mins = mins.max(0);
    if mins < 60 {
        format!("{mins} min")
    } else {
        format!("{} h {:02}", mins / 60, mins % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn tz() -> TimeZone {
        TimeZone::get("Europe/London").unwrap()
    }

    fn at(d: Date, h: i8, m: i8) -> Timestamp {
        d.at(h, m, 0, 0)
            .to_zoned_datetime(tz())
            .unwrap()
            .timestamp()
    }

    fn task(id: &str, due: Due, recurring: bool) -> Task {
        Task {
            id: id.into(),
            account: "a".into(),
            native_id: id.into(),
            title: id.into(),
            project: None,
            labels: vec![],
            priority: 4,
            due: Some(due),
            deadline: None,
            duration_min: None,
            recurring,
            recurrence: None,
            due_zone: None,
            project_id: None,
            assigned_to_other: false,
        }
    }

    fn run(tasks: &[Task], done: &[DoneOccurrence], now: Timestamp) -> Vec<Occurrence> {
        let cfg = RoutineConfig::default();
        today(&RoutineInput {
            tasks,
            events: &[],
            done,
            cfg: &cfg,
            now,
            tz: &tz(),
        })
    }

    const D: Date = date(2026, 11, 27);

    #[test]
    fn recurring_task_with_time_is_routine_but_plain_task_is_not() {
        let cfg = RoutineConfig::default();
        assert!(is_routine_task(
            &task("a", Due::At(at(D, 8, 0)), true),
            &cfg
        ));
        assert!(!is_routine_task(
            &task("b", Due::At(at(D, 8, 0)), false),
            &cfg
        ));
        assert!(!is_routine_task(&task("c", Due::Date(D), true), &cfg));
    }

    #[test]
    fn label_makes_dated_task_routine() {
        let cfg = RoutineConfig {
            labels: vec!["routine".into()],
            ..RoutineConfig::default()
        };
        let mut t = task("a", Due::Date(D), false);
        t.labels.push("Routine".into());
        assert!(is_routine_task(&t, &cfg));
    }

    #[test]
    fn states_follow_time_and_grace() {
        let tasks = [
            task("early", Due::At(at(D, 7, 0)), true),
            task("grace", Due::At(at(D, 9, 50)), true),
            task("later", Due::At(at(D, 12, 0)), true),
            task("evening", Due::At(at(D, 19, 0)), true),
        ];
        let occ = run(&tasks, &[], at(D, 10, 0));
        let states: Vec<_> = occ.iter().map(|o| (o.id.as_str(), o.state)).collect();
        assert_eq!(
            states,
            vec![
                ("early", RoutineState::Missed),
                ("grace", RoutineState::Next),
                ("later", RoutineState::Upcoming),
                ("evening", RoutineState::Upcoming),
            ]
        );
        assert_eq!(occ[0].late_min, Some(180));
    }

    #[test]
    fn days_old_occurrence_collapses_to_one_missed_item() {
        let old = date(2026, 11, 20);
        let occ = run(
            &[task("plants", Due::At(at(old, 18, 0)), true)],
            &[],
            at(D, 10, 0),
        );
        assert_eq!(occ.len(), 1);
        assert_eq!(occ[0].state, RoutineState::Missed);
        assert!(occ[0].from_earlier_day);
        assert_eq!(occ[0].late_min, None, "never overdue by N days");
    }

    #[test]
    fn done_records_show_as_done() {
        let done = [DoneOccurrence {
            task_id: "b".into(),
            title: "Breakfast".into(),
            date: D,
            time: "08:00".parse().unwrap(),
        }];
        let occ = run(&[], &done, at(D, 10, 0));
        assert_eq!(occ[0].state, RoutineState::Done);
    }

    #[test]
    fn catch_up_takes_only_missed_tasks() {
        let tasks = [
            task("m", Due::At(at(D, 7, 0)), true),
            task("u", Due::At(at(D, 20, 0)), true),
        ];
        let occ = run(&tasks, &[], at(D, 10, 0));
        assert_eq!(catch_up_plan(&occ), vec!["m".to_owned()]);
    }

    #[test]
    fn earlier_day_miss_sorts_first_even_when_its_time_is_later_today() {
        // H1: "Water the plants" missed two days ago at 18:00; now is 10:42.
        let old = date(2026, 11, 25);
        let tasks = [
            task("plants", Due::At(at(old, 18, 0)), true),
            task("walk", Due::At(at(D, 13, 0)), true),
        ];
        let occ = run(&tasks, &[], at(D, 10, 42));
        assert_eq!(occ[0].id, "plants");
        assert_eq!(occ[0].state, RoutineState::Missed);
        assert!(occ[0].from_earlier_day);
        assert_eq!(occ[0].date, old);
        assert_eq!(occ[1].state, RoutineState::Next);
    }

    #[test]
    fn catch_up_skips_one_off_tasks_in_routine_projects() {
        // H3: a non-recurring task has no next occurrence to move to.
        let mut one_off = task("passport", Due::Date(date(2026, 11, 26)), false);
        one_off.project = Some("Routine".into());
        let recurring = task("stretch", Due::At(at(D, 7, 0)), true);
        let cfg = RoutineConfig {
            projects: vec!["Routine".into()],
            ..RoutineConfig::default()
        };
        let tasks = [one_off, recurring];
        let occ = today(&RoutineInput {
            tasks: &tasks,
            events: &[],
            done: &[],
            cfg: &cfg,
            now: at(D, 10, 0),
            tz: &tz(),
        });
        assert!(
            occ.iter()
                .any(|o| o.id == "passport" && o.state == RoutineState::Missed)
        );
        assert_eq!(catch_up_plan(&occ), vec!["stretch".to_owned()]);
    }

    #[test]
    fn late_label_formats() {
        assert_eq!(late_label(342), "5 h 42");
        assert_eq!(late_label(25), "25 min");
    }

    proptest::proptest! {
        // Exactly one Next at most, and Missed items are always before now.
        #[test]
        fn at_most_one_next(mins in proptest::collection::vec(0i64..1440, 0..12), now_min in 0i64..1440) {
            let base = at(D, 0, 0);
            let tasks: Vec<Task> = mins.iter().enumerate()
                .map(|(i, m)| task(&format!("t{i}"), Due::At(base + SignedDuration::from_mins(*m)), true))
                .collect();
            let now = base + SignedDuration::from_mins(now_min);
            let occ = run(&tasks, &[], now);
            proptest::prop_assert!(occ.iter().filter(|o| o.state == RoutineState::Next).count() <= 1);
            for (o, m) in occ.iter().zip(mins.iter()) {
                let _ = m;
                if o.state == RoutineState::Missed {
                    proptest::prop_assert!(o.late_min.unwrap_or(0) > 0);
                }
            }
        }
    }
}
