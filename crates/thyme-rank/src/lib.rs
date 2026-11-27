//! Task ranking (plan §7): `RuleRanker`.
//!
//! score = urgency(due, deadline, overdue age) + slack + gap fit + context +
//! recurrence + priority + quick win. It works when every task is P4: time
//! of day, lateness, duration and free gaps still separate tasks. Each
//! ranked task carries the reason of its largest contributing term.
#![deny(missing_docs)]

use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use thyme_model::config::RankingConfig;
use thyme_model::{ClockTime, Due, Task};

/// Inputs for one ranking.
#[derive(Debug, Clone, Copy)]
pub struct DayContext<'a> {
    /// Candidate tasks (routine items already removed).
    pub tasks: &'a [Task],
    /// Now.
    pub now: Timestamp,
    /// User zone.
    pub tz: &'a TimeZone,
    /// Today's busy intervals (timed events), any order.
    pub busy: &'a [(Timestamp, Timestamp)],
    /// Config.
    pub cfg: &'a RankingConfig,
}

/// One ranked task.
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    /// Task id.
    pub task_id: String,
    /// Total score.
    pub score: f64,
    /// One-line reason.
    pub reason: String,
    /// Short due label, e.g. "due Wed".
    pub meta: String,
    /// Past due.
    pub overdue: bool,
}

/// A proposed slot for a ranked task without a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    /// Task id.
    pub task_id: String,
    /// Slot start.
    pub start: Timestamp,
    /// Slot end.
    pub end: Timestamp,
}

/// Result of a ranking.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Ranking {
    /// Top tasks, best first.
    pub ranked: Vec<Ranked>,
    /// How many candidates were folded away.
    pub folded: u32,
    /// Suggested slots for top tasks.
    pub suggestions: Vec<Suggestion>,
}

/// A ranker. Pure: no I/O.
pub trait Ranker {
    /// Rank the day.
    fn rank(&self, day: &DayContext<'_>) -> Ranking;
}

/// The rule-based ranker.
#[derive(Debug, Clone, Copy, Default)]
pub struct RuleRanker;

/// Latest hour for suggested slots.
const DAY_END_HOUR: i8 = 22;

fn weekday_short(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "Mon",
        Weekday::Tuesday => "Tue",
        Weekday::Wednesday => "Wed",
        Weekday::Thursday => "Thu",
        Weekday::Friday => "Fri",
        Weekday::Saturday => "Sat",
        Weekday::Sunday => "Sun",
    }
}

fn due_date(t: &Task, tz: &TimeZone) -> Option<Date> {
    match t.due {
        Some(Due::Date(d)) => Some(d),
        Some(Due::At(ts)) => Some(ts.to_zoned_datetime(tz.clone()).date()),
        None => None,
    }
}

fn days_between(a: Date, b: Date) -> i64 {
    a.until(b).map_or(0, |s| i64::from(s.get_days()))
}

/// Taskwarrior due factor: 0.2 at 14+ days out, 1.0 at 7+ days overdue.
fn due_factor(days_until: f64) -> f64 {
    (0.2 + 0.8 * (14.0 - days_until) / 21.0).clamp(0.2, 1.0)
}

struct Term {
    score: f64,
    reason: Option<String>,
}

fn in_context(
    t: &Task,
    now: Timestamp,
    tz: &TimeZone,
    cfg: &RankingConfig,
) -> Option<(f64, String)> {
    let z = now.to_zoned_datetime(tz.clone());
    let time = ClockTime(z.time());
    cfg.contexts
        .iter()
        .filter(|c| c.days.is_empty() || c.days.iter().any(|d| d.matches(z.weekday())))
        .filter(|c| {
            let start = ClockTime(c.start.time());
            let end = ClockTime(c.end.time());
            if start <= end {
                time >= start && time < end
            } else {
                time >= start || time < end
            }
        })
        .find(|c| {
            t.project
                .as_ref()
                .is_some_and(|p| c.projects.iter().any(|x| x.eq_ignore_ascii_case(p)))
                || t.labels
                    .iter()
                    .any(|l| c.labels.iter().any(|x| x.eq_ignore_ascii_case(l)))
        })
        .map(|c| (c.boost, format!("Good fit for {}", c.name)))
}

/// Free minutes from now until the next busy block today (or day end).
fn free_gap(
    now: Timestamp,
    busy: &[(Timestamp, Timestamp)],
    tz: &TimeZone,
) -> Option<(i64, Option<Timestamp>)> {
    if busy.iter().any(|(s, e)| *s <= now && now < *e) {
        return None;
    }
    let next = busy.iter().map(|(s, _)| *s).filter(|s| *s > now).min();
    let day_end = now
        .to_zoned_datetime(tz.clone())
        .date()
        .at(DAY_END_HOUR, 0, 0, 0)
        .to_zoned_datetime(tz.clone())
        .ok()?
        .timestamp();
    let until = next.map_or(day_end, |n| n.min(day_end));
    let mins = until.duration_since(now).as_mins();
    (mins > 0).then_some((mins, next.filter(|n| *n <= day_end)))
}

impl RuleRanker {
    // Day and minute counts are small, so the f64 casts are exact.
    #[expect(clippy::cast_precision_loss, reason = "small day and minute counts")]
    #[expect(clippy::too_many_lines, reason = "one block per scoring term")]
    fn score(
        t: &Task,
        day: &DayContext<'_>,
        today: Date,
        gap: Option<(i64, Option<Timestamp>)>,
    ) -> (f64, String, bool) {
        let tz = day.tz;
        let dur = i64::from(t.duration_min.unwrap_or(day.cfg.default_duration_min));
        let mut terms: Vec<Term> = Vec::new();
        let mut overdue = false;

        if let Some(d) = due_date(t, tz) {
            let days = days_between(today, d);
            let mut frac = days as f64;
            if let Some(Due::At(ts)) = t.due {
                frac = ts.duration_since(day.now).as_secs_f64() / 86_400.0;
                overdue = ts < day.now;
            } else {
                overdue = d < today;
            }
            let reason = if overdue {
                Some(if days <= -1 {
                    format!("Overdue since {}", weekday_short(d.weekday()))
                } else {
                    "Overdue today".to_owned()
                })
            } else if days == 0 {
                Some("Due today".to_owned())
            } else {
                None
            };
            terms.push(Term {
                score: 12.0 * due_factor(frac),
                reason,
            });
        }
        if let Some(dl) = t.deadline {
            let days = days_between(today, dl);
            let reason = Some(match days.cmp(&0) {
                std::cmp::Ordering::Less => "Past its deadline".to_owned(),
                std::cmp::Ordering::Equal => "Deadline today".to_owned(),
                std::cmp::Ordering::Greater => format!("Deadline {}", weekday_short(dl.weekday())),
            });
            terms.push(Term {
                score: 8.0 * due_factor(days as f64),
                reason,
            });
        }
        if let Some(Due::At(ts)) = t.due
            && !overdue
        {
            let left = ts.duration_since(day.now).as_mins();
            let slack = left - dur;
            if (0..120).contains(&slack) || slack < 0 {
                let s = if slack < 0 {
                    5.0
                } else {
                    5.0 * (1.0 - slack as f64 / 120.0)
                };
                let at = ClockTime(ts.to_zoned_datetime(tz.clone()).time());
                terms.push(Term {
                    score: s,
                    reason: Some(format!("Due at {at}, start soon")),
                });
            }
        }
        if let Some((mins, next)) = gap
            && dur <= mins
        {
            let reason = match next {
                Some(n) => format!(
                    "Fits your free {} before {}",
                    human_mins(mins),
                    ClockTime(n.to_zoned_datetime(tz.clone()).time())
                ),
                None => format!("Fits your free {}", human_mins(mins)),
            };
            terms.push(Term {
                score: 2.0,
                reason: Some(reason),
            });
        }
        if let Some((boost, reason)) = in_context(t, day.now, tz, day.cfg) {
            terms.push(Term {
                score: boost,
                reason: Some(reason),
            });
        }
        if t.recurring && overdue {
            let r = t.recurrence.as_deref().map_or_else(
                || "Recurring, catch up".to_owned(),
                |r| format!("{}, catch up", capitalise(r)),
            );
            terms.push(Term {
                score: 1.5,
                reason: Some(r),
            });
        }
        let prio = match t.priority {
            1 => 6.0,
            2 => 3.9,
            3 => 1.8,
            _ => 0.0,
        };
        if prio > 0.0 {
            terms.push(Term {
                score: prio,
                reason: Some(format!("Priority {}", t.priority)),
            });
        }
        if dur <= 15 {
            terms.push(Term {
                score: 1.0,
                reason: Some(format!("Quick {dur} min")),
            });
        }

        let score: f64 = terms.iter().map(|t| t.score).sum();
        let reason = terms
            .iter()
            .filter(|t| t.reason.is_some())
            .max_by(|a, b| a.score.total_cmp(&b.score))
            .and_then(|t| t.reason.clone())
            .unwrap_or_else(|| "No date, pick it up when free".to_owned());
        (score, reason, overdue)
    }
}

fn capitalise(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// `"1 h 30"` or `"45 min"`.
pub fn human_mins(mins: i64) -> String {
    if mins >= 60 {
        let (h, m) = (mins / 60, mins % 60);
        if m == 0 {
            format!("{h} h")
        } else {
            format!("{h} h {m:02}")
        }
    } else {
        format!("{mins} min")
    }
}

/// Short due label for a task.
pub fn meta(t: &Task, now: Timestamp, tz: &TimeZone) -> String {
    let today = now.to_zoned_datetime(tz.clone()).date();
    match t.due {
        None => t.deadline.map_or_else(
            || "no date".to_owned(),
            |d| format!("deadline {}", weekday_short(d.weekday())),
        ),
        Some(Due::At(ts)) => {
            let z = ts.to_zoned_datetime(tz.clone());
            if z.date() == today {
                format!("due {}", ClockTime(z.time()))
            } else {
                format!(
                    "due {} {}",
                    weekday_short(z.date().weekday()),
                    ClockTime(z.time())
                )
            }
        }
        Some(Due::Date(d)) if d == today => "due today".to_owned(),
        Some(Due::Date(d)) if days_between(today, d) == 1 => "due tomorrow".to_owned(),
        Some(Due::Date(d)) => format!("due {}", weekday_short(d.weekday())),
    }
}

impl Ranker for RuleRanker {
    fn rank(&self, day: &DayContext<'_>) -> Ranking {
        let today = day.now.to_zoned_datetime(day.tz.clone()).date();
        let horizon = i64::from(day.cfg.horizon_days);
        let gap = free_gap(day.now, day.busy, day.tz);
        let mut folded_extra = 0u32;
        let mut scored: Vec<(f64, &Task, String, bool)> = Vec::new();
        for t in day.tasks {
            let due = due_date(t, day.tz);
            let in_window = due.is_some_and(|d| days_between(today, d) <= horizon)
                || t.deadline
                    .is_some_and(|d| days_between(today, d) <= horizon);
            let urgent_undated = due.is_none() && t.priority < 4;
            if !(in_window || urgent_undated) {
                continue; // someday pool, not counted
            }
            // Recurring chores not due yet fold away.
            if t.recurring && due.is_some_and(|d| d > today) {
                folded_extra += 1;
                continue;
            }
            let (score, reason, overdue) = Self::score(t, day, today, gap);
            scored.push((score, t, reason, overdue));
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.title.cmp(&b.1.title)));
        let top_n = usize::try_from(day.cfg.top_n).unwrap_or(usize::MAX);
        let folded =
            u32::try_from(scored.len().saturating_sub(top_n)).unwrap_or(u32::MAX) + folded_extra;
        let ranked: Vec<Ranked> = scored
            .into_iter()
            .take(top_n)
            .map(|(score, t, reason, overdue)| Ranked {
                task_id: t.id.clone(),
                score,
                reason,
                meta: meta(t, day.now, day.tz),
                overdue,
            })
            .collect();
        let suggestions = suggest(&ranked, day);
        Ranking {
            ranked,
            folded,
            suggestions,
        }
    }
}

/// Place up to three untimed top tasks into today's free gaps.
fn suggest(ranked: &[Ranked], day: &DayContext<'_>) -> Vec<Suggestion> {
    let Ok(end_of_day) = day
        .now
        .to_zoned_datetime(day.tz.clone())
        .date()
        .at(DAY_END_HOUR, 0, 0, 0)
        .to_zoned_datetime(day.tz.clone())
        .map(|z| z.timestamp())
    else {
        return Vec::new();
    };
    let mut busy: Vec<(Timestamp, Timestamp)> = day.busy.to_vec();
    busy.sort();
    // Start at the next quarter hour.
    let secs = day.now.as_second();
    let mut cursor = Timestamp::from_second(secs + (900 - secs.rem_euclid(900))).unwrap_or(day.now);
    let mut out = Vec::new();
    for r in ranked {
        if out.len() >= 3 {
            break;
        }
        let Some(t) = day.tasks.iter().find(|t| t.id == r.task_id) else {
            continue;
        };
        if matches!(t.due, Some(Due::At(_))) {
            continue;
        }
        let len = SignedDuration::from_mins(i64::from(
            t.duration_min.unwrap_or(day.cfg.default_duration_min),
        ));
        let mut placed = None;
        let mut start = cursor;
        while thyme_model::clock::plus(start, len) <= end_of_day {
            let end = thyme_model::clock::plus(start, len);
            if let Some((_, e)) = busy.iter().find(|(s, e)| *s < end && *e > start) {
                start = *e;
            } else {
                placed = Some((start, end));
                break;
            }
        }
        if let Some((s, e)) = placed {
            out.push(Suggestion {
                task_id: t.id.clone(),
                start: s,
                end: e,
            });
            busy.push((s, e));
            busy.sort();
            cursor = e;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use thyme_model::config::ContextConfig;

    const D: Date = date(2026, 11, 27); // Friday

    fn tz() -> TimeZone {
        TimeZone::get("Europe/London").unwrap()
    }

    fn at(h: i8, m: i8) -> Timestamp {
        D.at(h, m, 0, 0)
            .to_zoned_datetime(tz())
            .unwrap()
            .timestamp()
    }

    fn task(id: &str, due: Option<Due>) -> Task {
        Task {
            id: id.into(),
            account: "a".into(),
            native_id: id.into(),
            title: id.into(),
            project: None,
            labels: vec![],
            priority: 4,
            due,
            deadline: None,
            duration_min: Some(30),
            recurring: false,
            recurrence: None,
        }
    }

    fn rank(tasks: &[Task], busy: &[(Timestamp, Timestamp)], cfg: &RankingConfig) -> Ranking {
        RuleRanker.rank(&DayContext {
            tasks,
            now: at(10, 0),
            tz: &tz(),
            busy,
            cfg,
        })
    }

    #[test]
    fn overdue_beats_due_later_even_when_all_p4() {
        let tasks = [
            task("later", Some(Due::Date(date(2026, 11, 30)))),
            task("overdue", Some(Due::Date(date(2026, 11, 24)))),
            task("today", Some(Due::Date(D))),
        ];
        let r = rank(&tasks, &[], &RankingConfig::default());
        let order: Vec<_> = r.ranked.iter().map(|r| r.task_id.as_str()).collect();
        assert_eq!(order, vec!["overdue", "today", "later"]);
        assert_eq!(r.ranked[0].reason, "Overdue since Tue");
        assert!(r.ranked[0].overdue);
    }

    #[test]
    fn folds_beyond_top_n_and_recurring_chores_not_due() {
        let mut tasks: Vec<Task> = (0..7)
            .map(|i| task(&format!("t{i}"), Some(Due::Date(D))))
            .collect();
        let mut chore = task("chore", Some(Due::Date(date(2026, 11, 29))));
        chore.recurring = true;
        tasks.push(chore);
        tasks.push(task("someday", None));
        let r = rank(&tasks, &[], &RankingConfig::default());
        assert_eq!(r.ranked.len(), 5);
        assert_eq!(r.folded, 3, "2 beyond top 5 plus 1 recurring chore");
    }

    #[test]
    fn gap_fit_reason_names_next_event() {
        let mut quick = task("quick", None);
        quick.priority = 3;
        quick.duration_min = Some(45);
        let busy = [(at(11, 0), at(12, 0))];
        let r = rank(&[quick], &busy, &RankingConfig::default());
        assert_eq!(r.ranked[0].reason, "Fits your free 1 h before 11:00");
    }

    #[test]
    fn context_boost_applies_in_window() {
        let cfg = RankingConfig {
            contexts: vec![ContextConfig {
                name: "work hours".into(),
                days: vec![],
                start: "09:00".parse().unwrap(),
                end: "17:00".parse().unwrap(),
                projects: vec!["Work".into()],
                labels: vec![],
                boost: 10.0,
            }],
            ..RankingConfig::default()
        };
        let mut w = task("work", Some(Due::Date(date(2026, 11, 29))));
        w.project = Some("Work".into());
        let home = task("home", Some(Due::Date(date(2026, 11, 29))));
        let r = rank(&[home, w], &[], &cfg);
        assert_eq!(r.ranked[0].task_id, "work");
        assert_eq!(r.ranked[0].reason, "Good fit for work hours");
    }

    #[test]
    fn suggestions_avoid_busy_blocks() {
        let tasks = [task("a", Some(Due::Date(D)))];
        let busy = [(at(10, 0), at(11, 30))];
        let r = rank(&tasks, &busy, &RankingConfig::default());
        assert_eq!(r.suggestions[0].start, at(11, 30));
    }

    #[test]
    fn meta_labels() {
        assert_eq!(
            meta(&task("x", Some(Due::Date(D))), at(10, 0), &tz()),
            "due today"
        );
        assert_eq!(
            meta(&task("x", Some(Due::At(at(16, 0)))), at(10, 0), &tz()),
            "due 16:00"
        );
        assert_eq!(
            meta(
                &task("x", Some(Due::Date(date(2026, 11, 25)))),
                at(10, 0),
                &tz()
            ),
            "due Wed"
        );
    }

    proptest::proptest! {
        #[test]
        fn due_factor_is_monotonic_and_bounded(a in -30.0f64..30.0, b in -30.0f64..30.0) {
            let (fa, fb) = (due_factor(a), due_factor(b));
            proptest::prop_assert!((0.2..=1.0).contains(&fa));
            if a <= b { proptest::prop_assert!(fa >= fb); }
        }

        #[test]
        fn ranking_is_deterministic_and_bounded(n in 0usize..30, top in 1u32..10) {
            let tasks: Vec<Task> = (0..n).map(|i| task(&format!("t{i:02}"), Some(Due::Date(D)))).collect();
            let cfg = RankingConfig { top_n: top, ..RankingConfig::default() };
            let a = rank(&tasks, &[], &cfg);
            let b = rank(&tasks, &[], &cfg);
            proptest::prop_assert_eq!(&a, &b);
            proptest::prop_assert!(a.ranked.len() <= top as usize);
            proptest::prop_assert_eq!(a.ranked.len() + a.folded as usize, n);
        }
    }
}
