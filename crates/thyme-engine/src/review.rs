//! The weekly review, which days the routine log covers, and what "move
//! overdue to today" does to a task.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use thyme_model::config::Config;
use thyme_model::views::{HeaviestDay, NextWeek, WeeklyReview};
use thyme_model::{Due, Task};

use crate::views::{self, ViewInput, add_days, is_overdue, is_routine};

/// The days on which tasks were synced, so on which the routine log could
/// notice what was done and missed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    /// The day logging began. It is only partly covered, so it doesn't count.
    since: Option<Date>,
    days: BTreeSet<Date>,
}

impl Coverage {
    /// For a log from before coverage was recorded: the days it mentions.
    pub(crate) fn from_log(days: impl Iterator<Item = Date>) -> Self {
        let days: BTreeSet<Date> = days.collect();
        Self {
            since: days.first().copied(),
            days,
        }
    }

    /// Note a sync on `today`, and forget days before `keep_from`. Returns
    /// whether anything changed.
    pub(crate) fn note(&mut self, today: Date, keep_from: Date) -> bool {
        if !self.days.insert(today) {
            return false;
        }
        self.since.get_or_insert(today);
        self.days.retain(|d| *d >= keep_from);
        true
    }

    fn covers(&self, d: Date) -> bool {
        self.days.contains(&d) && self.since.is_some_and(|s| s < d)
    }
}

/// Overdue and safe to move: it doesn't repeat (moving could lose the
/// recurrence), isn't a routine item and isn't someone else's.
pub(crate) fn is_movable(t: &Task, cfg: &Config, now: Timestamp, today: Date) -> bool {
    !t.recurring && !t.assigned_to_other && !is_routine(t, cfg) && is_overdue(t, now, today)
}

/// Today at the task's own time of day or, if that has passed or it has
/// none, today without a time.
pub(crate) fn moved_to_today(due: &Due, now: Timestamp, today: Date, tz: &TimeZone) -> Due {
    if let Due::At(ts) = due {
        let time = ts.to_zoned_datetime(tz.clone()).time();
        if let Ok(z) = today.to_datetime(time).to_zoned_datetime(tz.clone())
            && z.timestamp() > now
        {
            return Due::At(z.timestamp());
        }
    }
    Due::Date(today)
}

fn count<T>(items: impl Iterator<Item = T>) -> u32 {
    u32::try_from(items.count()).unwrap_or(u32::MAX)
}

/// The review on the configured day, else `None`. It covers the seven days
/// up to today and the seven after it.
pub(crate) fn weekly_review(inp: &ViewInput<'_>, today: Date) -> Option<WeeklyReview> {
    if !inp.cfg.review.day.matches(today.weekday()) {
        return None;
    }
    let first = add_days(today, -6);
    let week = first..=today;
    let logged = |done: bool| {
        count(
            inp.log
                .iter()
                .filter(|e| e.done == done && week.contains(&e.date)),
        )
    };
    let tasks = || inp.tasks.iter().filter(|t| !is_routine(t, inp.cfg));
    let logged_days = count((0..7).filter(|i| inp.coverage.covers(add_days(first, *i))));
    let next_week = next_week(inp, today);
    Some(WeeklyReview {
        range_label: views::range_label(first, today),
        done: logged(true),
        missed: logged(false),
        logged_days,
        incomplete: logged_days < 7,
        triage: count(tasks().filter(|t| is_overdue(t, inp.now, today))),
        overdue_movable: count(tasks().filter(|t| is_movable(t, inp.cfg, inp.now, today))),
        unscheduled: count(tasks().filter(|t| t.due.is_none() && t.deadline.is_none())),
        note: note(&next_week),
        next_week,
    })
}

fn note(week: &NextWeek) -> String {
    match &week.heaviest {
        None => "Nothing planned for next week yet.".to_owned(),
        Some(d) => format!("Next week is heaviest on {} ({}).", d.label, d.load_label),
    }
}

fn next_week(inp: &ViewInput<'_>, today: Date) -> NextWeek {
    let days: Vec<_> = (1..=7)
        .map(|i| add_days(today, i))
        .map(|d| (d, views::load_for(inp, d)))
        .collect();
    let minutes: i64 = days.iter().map(|(_, l)| l.minutes).sum();
    // The first of equally heavy days.
    let heaviest = days
        .iter()
        .rev()
        .max_by_key(|(_, l)| l.minutes)
        .filter(|(_, l)| l.minutes > 0)
        .map(|(d, l)| HeaviestDay {
            date: d.to_string(),
            label: views::weekday_name(d.weekday()).to_owned(),
            load_pct: views::pct(l.minutes),
            load_label: views::load_label(l),
        });
    NextWeek {
        range_label: views::range_label(add_days(today, 1), add_days(today, 7)),
        load_pct: views::pct(minutes / 7),
        heaviest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn the_first_day_and_days_without_a_sync_are_not_covered() {
        let day = |d| date(2026, 11, d);
        let mut c = Coverage::default();
        for d in [23, 24, 26] {
            assert!(c.note(day(d), day(1)));
        }
        assert!(!c.note(day(26), day(1)), "once a day is enough");
        let covered: Vec<i8> = (22..=27).filter(|d| c.covers(day(*d))).collect();
        assert_eq!(covered, [24, 26]);
        // Forgetting the first day doesn't make another one the first.
        c.note(day(27), day(24));
        assert!(c.covers(day(24)));
        assert!(!c.covers(day(23)));
    }

    #[test]
    fn moving_keeps_a_time_that_is_still_to_come() {
        let tz = TimeZone::get("Europe/London").unwrap();
        let today = date(2026, 6, 15);
        // 12:00 in London; the clocks changed since the winter due dates.
        let now: Timestamp = "2026-06-15T11:00:00Z".parse().unwrap();
        let moved = |s: &str| moved_to_today(&Due::At(s.parse().unwrap()), now, today, &tz);
        let at = |s: &str| Due::At(s.parse().unwrap());
        assert_eq!(moved("2026-01-05T15:00:00Z"), at("2026-06-15T14:00:00Z"));
        assert_eq!(moved("2026-01-05T11:30:00Z"), Due::Date(today));
        assert_eq!(moved("2026-01-05T12:00:00Z"), Due::Date(today), "just now");
        assert_eq!(
            moved_to_today(&Due::Date(date(2026, 1, 5)), now, today, &tz),
            Due::Date(today)
        );
    }
}
