//! Duplicate handling.
//!
//! - Calendars marked `mirror_of_todoist` are skipped.
//! - Heuristic: a calendar with at least [`MIRROR_MIN_EVENTS`] events in the
//!   window where at least [`MIRROR_RATIO`] of event titles equal an open
//!   Todoist task title is treated as a Todoist mirror and skipped.
//! - Identical events across sources (same start, end and title) are merged;
//!   the first account in config order wins.

use std::collections::{HashMap, HashSet};

use thyme_model::{Event, Task};

/// Minimum events before the mirror heuristic applies.
pub const MIRROR_MIN_EVENTS: usize = 3;
/// Share of titles matching tasks that marks a mirror.
pub const MIRROR_RATIO: f64 = 0.6;

fn norm(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// An account, or one calendar of an account that has several.
pub type Source = (String, Option<String>);

/// Calendars whose events look like a mirror of the Todoist tasks.
pub fn detect_mirrors(events: &[Event], tasks: &[&Task]) -> HashSet<Source> {
    let titles: HashSet<String> = tasks.iter().map(|t| norm(&t.title)).collect();
    let mut per: HashMap<(&str, Option<&str>), (usize, usize)> = HashMap::new();
    for e in events {
        let entry = per.entry(e.source()).or_default();
        entry.0 += 1;
        if titles.contains(&norm(&e.title)) {
            entry.1 += 1;
        }
    }
    per.into_iter()
        .filter(|(_, (n, m))| {
            #[expect(clippy::cast_precision_loss, reason = "event counts are small")]
            let ratio = *m as f64 / *n as f64;
            *n >= MIRROR_MIN_EVENTS && ratio >= MIRROR_RATIO
        })
        .map(|((a, c), _)| (a.to_owned(), c.map(str::to_owned)))
        .collect()
}

/// Drop events of `skip` calendars and merge identical events. `order` gives
/// account precedence.
pub fn dedupe<S: std::hash::BuildHasher>(
    events: Vec<Event>,
    skip: &HashSet<Source, S>,
    order: &[&str],
) -> Vec<Event> {
    let rank = |a: &str| order.iter().position(|o| *o == a).unwrap_or(usize::MAX);
    let mut events: Vec<Event> = events
        .into_iter()
        .filter(|e| {
            let (a, c) = e.source();
            !skip.contains(&(a.to_owned(), c.map(str::to_owned)))
        })
        .collect();
    events.sort_by_key(|e| rank(&e.account));
    let mut seen = HashSet::new();
    events.retain(|e| {
        seen.insert((
            serde_json::to_string(&e.when).unwrap_or_default(),
            norm(&e.title),
        ))
    });
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use thyme_model::EventWhen;

    fn ev(account: &str, title: &str, h: i64) -> Event {
        let start = jiff::Timestamp::from_second(h * 3600).unwrap();
        Event {
            id: format!("{account}:{title}{h}"),
            account: account.into(),
            calendar: account.into(),
            uid: title.into(),
            title: title.into(),
            when: EventWhen::Timed { start, end: start },
            color: None,
            url: None,
            busy_only: false,
            recurring: false,
            calendar_ref: None,
        }
    }

    fn task(title: &str) -> Task {
        Task {
            id: title.into(),
            account: "todoist".into(),
            native_id: title.into(),
            title: title.into(),
            project: None,
            labels: vec![],
            priority: 4,
            due: None,
            deadline: None,
            duration_min: None,
            recurring: false,
            recurrence: None,
            due_zone: None,
            project_id: None,
            assigned_to_other: false,
        }
    }

    #[test]
    fn merges_identical_events_keeping_first_account() {
        let out = dedupe(
            vec![
                ev("work", "Sync", 1),
                ev("home", "sync ", 1),
                ev("home", "Other", 2),
            ],
            &HashSet::new(),
            &["home", "work"],
        );
        assert_eq!(out.len(), 2);
        assert!(out.iter().all(|e| e.account == "home"));
    }

    #[test]
    fn detects_todoist_mirror_calendar() {
        let tasks = [task("Laundry"), task("Bins"), task("Call mum")];
        let refs: Vec<&Task> = tasks.iter().collect();
        let events = vec![
            ev("mirror", "Laundry", 1),
            ev("mirror", "Bins", 2),
            ev("mirror", "Call mum", 3),
            ev("real", "Laundry", 4),
            ev("real", "Dinner", 5),
            ev("real", "Gym", 6),
        ];
        let m = detect_mirrors(&events, &refs);
        assert!(m.contains(&("mirror".to_owned(), None)));
        assert!(!m.contains(&("real".to_owned(), None)));
    }

    #[test]
    fn a_mirror_among_the_calendars_of_one_account_is_found_alone() {
        let tasks = [task("Laundry"), task("Bins"), task("Call mum")];
        let refs: Vec<&Task> = tasks.iter().collect();
        let of = |id: &str, title: &str, h| Event {
            calendar_ref: Some(thyme_model::CalendarRef {
                id: id.into(),
                own: true,
            }),
            ..ev("cloud", title, h)
        };
        let events = vec![
            of("todoist", "Laundry", 1),
            of("todoist", "Bins", 2),
            of("todoist", "Call mum", 3),
            of("home", "Dinner", 5),
        ];
        let m = detect_mirrors(&events, &refs);
        let left = dedupe(events, &m, &["cloud"]);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].title, "Dinner");
    }
}
