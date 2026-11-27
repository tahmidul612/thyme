//! Builders for the contract payloads. Pure functions of a [`ViewInput`].

use jiff::civil::{Date, Weekday};
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use thyme_model::clock::{minus, plus};
use thyme_model::config::Config;
use thyme_model::ids::PAYLOAD_VERSION;
use thyme_model::views::{
    AheadDay, AheadItem, AheadKind, AheadView, AllDayItem, DayView, DriftAlert, LockAhead,
    LockAheadDay, LockLayout, LockMorning, LockNext, LockNight, LockRanked, LockRoutine,
    LockRoutineItem, LockSnapshot, LockState, LockTimelineItem, MonthView, MorningTask, NextEvent,
    RankedTask, RoutineItem, RoutineState, RoutineView, SomedayPick, SyncInfo, SyncState,
    TimelineItem, TimelineKind, WeekDay,
};
use thyme_model::{Due, Event, EventWhen, Task};
use thyme_rank::{DayContext, Ranker, RuleRanker, human_mins};
use thyme_routine::{DoneOccurrence, Occurrence, RoutineInput, late_label};

use crate::store::LogEntry;

/// Everything a view is built from.
#[derive(Debug, Clone, Copy)]
pub struct ViewInput<'a> {
    /// Now.
    pub now: Timestamp,
    /// User zone.
    pub tz: &'a TimeZone,
    /// Config.
    pub cfg: &'a Config,
    /// Open tasks.
    pub tasks: &'a [Task],
    /// Deduplicated events.
    pub events: &'a [Event],
    /// Known completions.
    pub done: &'a [DoneOccurrence],
    /// Routine log for the week strip.
    pub log: &'a [LogEntry],
    /// Sync health.
    pub sync: &'a SyncInfo,
    /// Current generation.
    pub generation: u64,
}

/// Colour of suggested slots: the Hearth `accent` (walnut), `docs/design/tokens.md`.
pub const SUGGESTED_COLOR: &str = "#ea8b60";

/// Minutes in a "full" day for load bars.
const FULL_DAY_MIN: i64 = 8 * 60;

fn weekday_name(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

fn month_name(m: i8) -> &'static str {
    const M: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    M[usize::try_from(m - 1).unwrap_or(0).min(11)]
}

fn short(d: Date) -> String {
    format!("{} {}", &weekday_name(d.weekday())[..3], d.day())
}

fn hhmm(ts: Timestamp, tz: &TimeZone) -> String {
    let t = ts.to_zoned_datetime(tz.clone()).time();
    format!("{:02}:{:02}", t.hour(), t.minute())
}

fn day_bounds(d: Date, tz: &TimeZone) -> (Timestamp, Timestamp) {
    let start = d
        .to_zoned_datetime(tz.clone())
        .map_or(Timestamp::UNIX_EPOCH, |z| z.timestamp());
    let end = d
        .tomorrow()
        .ok()
        .and_then(|t| t.to_zoned_datetime(tz.clone()).ok())
        .map_or(plus(start, SignedDuration::from_hours(24)), |z| {
            z.timestamp()
        });
    (start, end)
}

fn add_days(d: Date, n: i64) -> Date {
    d.checked_add(jiff::Span::new().days(n)).unwrap_or(d)
}

fn on_day(e: &Event, d: Date, tz: &TimeZone) -> bool {
    match e.when {
        EventWhen::AllDay { start, end } => start <= d && d < end,
        EventWhen::Timed { start, end } => {
            let (ds, de) = day_bounds(d, tz);
            start < de && (end > ds || start >= ds)
        }
    }
}

fn task_date(t: &Task, tz: &TimeZone) -> Option<Date> {
    match t.due {
        Some(Due::Date(d)) => Some(d),
        Some(Due::At(ts)) => Some(ts.to_zoned_datetime(tz.clone()).date()),
        None => None,
    }
}

fn is_bin(title: &str) -> bool {
    let t = title.to_lowercase();
    [
        "bin",
        "bins",
        "recycling",
        "rubbish",
        "trash",
        "garbage",
        "compost",
    ]
    .iter()
    .any(|w| t.split(|c: char| !c.is_alphanumeric()).any(|x| x == *w))
}

/// Today's routine occurrences.
pub fn routine(inp: &ViewInput<'_>) -> Vec<Occurrence> {
    thyme_routine::today(&RoutineInput {
        tasks: inp.tasks,
        events: inp.events,
        done: inp.done,
        cfg: &inp.cfg.routine,
        now: inp.now,
        tz: inp.tz,
    })
}

fn is_routine(t: &Task, cfg: &Config) -> bool {
    thyme_routine::is_routine_task(t, &cfg.routine)
}

fn timed_today<'a>(inp: &ViewInput<'a>, today: Date) -> Vec<&'a Event> {
    let mut v: Vec<&Event> = inp
        .events
        .iter()
        .filter(|e| matches!(e.when, EventWhen::Timed { .. }) && on_day(e, today, inp.tz))
        .filter(|e| !thyme_routine::is_routine_event(e, &inp.cfg.routine))
        .collect();
    v.sort_by_key(|e| e.timed_range().map(|r| r.0));
    v
}

/// Build `DayView`.
#[expect(
    clippy::too_many_lines,
    reason = "one field per block, kept together for readability"
)]
pub fn day_view(inp: &ViewInput<'_>) -> DayView {
    let tz = inp.tz;
    let z = inp.now.to_zoned_datetime(tz.clone());
    let today = z.date();
    let now = inp.now;

    let all_day = inp
        .events
        .iter()
        .filter_map(|e| match e.when {
            EventWhen::AllDay { start, end } if start <= today && today < end => {
                let total = start.until(end).map_or(1, |s| s.get_days());
                let n = start.until(today).map_or(0, |s| s.get_days()) + 1;
                Some(AllDayItem {
                    title: e.title.clone(),
                    detail: if total > 1 {
                        format!("day {n} of {total}")
                    } else {
                        String::new()
                    },
                    calendar_color: e.color.clone(),
                })
            }
            _ => None,
        })
        .collect();

    let timed = timed_today(inp, today);
    let busy: Vec<(Timestamp, Timestamp)> = timed.iter().filter_map(|e| e.timed_range()).collect();
    let next_ev = inp
        .events
        .iter()
        .filter_map(|e| e.timed_range().map(|r| (e, r)))
        .filter(|(_, (s, e))| *e > now && *s < plus(now, SignedDuration::from_hours(24)))
        .filter(|(e, _)| !thyme_routine::is_routine_event(e, &inp.cfg.routine))
        .min_by_key(|(_, (s, _))| *s);
    let next = next_ev.map(|(e, (s, en))| {
        let in_min = if s <= now {
            0
        } else {
            s.duration_since(now).as_mins().max(0)
        };
        NextEvent {
            event_id: e.id.clone(),
            title: e.title.clone(),
            start: hhmm(s, tz),
            end: hhmm(en, tz),
            in_min,
            joinable: e.url.is_some() && in_min <= 10,
        }
    });
    let running = busy.iter().any(|(s, e)| *s <= now && now < *e);
    let free_until = if running {
        None
    } else {
        busy.iter()
            .map(|(s, _)| *s)
            .filter(|s| *s > now)
            .min()
            .map(|s| hhmm(s, tz))
    };

    let (ds, de) = day_bounds(today, tz);
    let mut timeline: Vec<TimelineItem> = timed
        .iter()
        .filter_map(|e| {
            let (s, en) = e.timed_range()?;
            Some(TimelineItem {
                id: e.id.clone(),
                kind: if e.busy_only {
                    TimelineKind::Busy
                } else {
                    TimelineKind::Event
                },
                title: e.title.clone(),
                start: hhmm(s.max(ds), tz),
                end: hhmm(en.min(de), tz),
                color: e.color.clone(),
                past: en <= now,
                joinable: e.url.is_some()
                    && en > now
                    && minus(s, SignedDuration::from_mins(10)) <= now,
            })
        })
        .collect();
    let candidates: Vec<Task> = inp
        .tasks
        .iter()
        .filter(|t| !is_routine(t, inp.cfg))
        .cloned()
        .collect();
    for t in &candidates {
        if let Some(Due::At(ts)) = t.due
            && ts >= ds
            && ts < de
        {
            let end = plus(
                ts,
                SignedDuration::from_mins(i64::from(
                    t.duration_min
                        .unwrap_or(inp.cfg.ranking.default_duration_min),
                )),
            );
            timeline.push(TimelineItem {
                id: t.id.clone(),
                kind: TimelineKind::Task,
                title: t.title.clone(),
                start: hhmm(ts, tz),
                end: hhmm(end.min(de), tz),
                color: None,
                past: end <= now,
                joinable: false,
            });
        }
    }

    // Rank on a quarter-hour clock so the order cannot churn every minute.
    let secs = now.as_second();
    let rank_now = Timestamp::from_second(secs - secs.rem_euclid(900)).unwrap_or(now);
    let ranking = RuleRanker.rank(&DayContext {
        tasks: &candidates,
        now: rank_now,
        tz,
        busy: &busy,
        cfg: &inp.cfg.ranking,
    });
    for s in &ranking.suggestions {
        if let Some(t) = candidates.iter().find(|t| t.id == s.task_id) {
            timeline.push(TimelineItem {
                id: t.id.clone(),
                kind: TimelineKind::Suggested,
                title: t.title.clone(),
                start: hhmm(s.start, tz),
                end: hhmm(s.end, tz),
                color: Some(SUGGESTED_COLOR.to_owned()),
                past: false,
                joinable: false,
            });
        }
    }
    timeline.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| a.end.cmp(&b.end)));

    let ranked = ranking
        .ranked
        .iter()
        .zip(1u32..)
        .filter_map(|(r, rank)| {
            let t = candidates.iter().find(|t| t.id == r.task_id)?;
            Some(RankedTask {
                task_id: t.id.clone(),
                rank,
                title: t.title.clone(),
                reason: r.reason.clone(),
                meta: r.meta.clone(),
                overdue: r.overdue,
                priority: t.priority,
                duration_min: t.duration_min,
            })
        })
        .collect();

    let occ = routine(inp);
    let mut drift_alerts: Vec<DriftAlert> = occ
        .iter()
        .filter(|o| o.state == RoutineState::Missed)
        .filter_map(|o| {
            o.late_min.map(|m| DriftAlert {
                title: o.title.clone(),
                late: late_label(m),
            })
        })
        .collect();
    let grace = SignedDuration::from_mins(i64::from(inp.cfg.routine.grace_min));
    for t in candidates.iter().filter(|t| t.priority == 1) {
        if let Some(Due::At(ts)) = t.due
            && ts >= ds
            && plus(ts, grace) < now
        {
            drift_alerts.push(DriftAlert {
                title: t.title.clone(),
                late: late_label(now.duration_since(ts).as_mins()),
            });
        }
    }
    let routine = routine_view(&occ);

    let month = month_view(inp, today);
    DayView {
        v: PAYLOAD_VERSION,
        generation: inp.generation,
        now: format!("{:02}:{:02}", z.hour(), z.minute()),
        date: today.to_string(),
        weekday: weekday_name(today.weekday()).to_owned(),
        sync: inp.sync.clone(),
        all_day,
        next,
        free_until,
        timeline,
        routine,
        ranked,
        folded: ranking.folded,
        drift_alerts,
        month,
    }
}

fn routine_view(occ: &[Occurrence]) -> RoutineView {
    let count = |s: RoutineState| {
        u32::try_from(occ.iter().filter(|o| o.state == s).count()).unwrap_or(u32::MAX)
    };
    RoutineView {
        done: count(RoutineState::Done),
        total: u32::try_from(occ.len()).unwrap_or(u32::MAX),
        missed: count(RoutineState::Missed),
        items: occ
            .iter()
            .map(|o| RoutineItem {
                id: o.id.clone(),
                title: o.title.clone(),
                time: o.time.map(|t| t.to_string()).unwrap_or_default(),
                state: o.state,
            })
            .collect(),
    }
}

fn month_view(inp: &ViewInput<'_>, today: Date) -> MonthView {
    let first = today.first_of_month();
    let mut busy = Vec::new();
    let mut d = first;
    while d.month() == today.month() {
        let has = inp.events.iter().any(|e| on_day(e, d, inp.tz))
            || inp.tasks.iter().any(|t| task_date(t, inp.tz) == Some(d));
        if has {
            busy.push(d.to_string());
        }
        let Ok(n) = d.tomorrow() else { break };
        d = n;
    }
    MonthView {
        year: today.year(),
        month: today.month(),
        busy,
    }
}

struct DayLoad {
    items: Vec<AheadItem>,
    minutes: i64,
    chores: usize,
    events: usize,
    routine: usize,
}

fn load_for(inp: &ViewInput<'_>, d: Date) -> DayLoad {
    let tz = inp.tz;
    let (ds, de) = day_bounds(d, tz);
    let mut timed: Vec<(Timestamp, AheadItem)> = Vec::new();
    let mut untimed: Vec<AheadItem> = Vec::new();
    let mut minutes = 0i64;
    let mut events = 0usize;
    for e in inp.events.iter().filter(|e| on_day(e, d, tz)) {
        match e.timed_range() {
            Some((s, en)) => {
                if thyme_routine::is_routine_event(e, &inp.cfg.routine) {
                    continue;
                }
                events += 1;
                minutes += en.min(de).duration_since(s.max(ds)).as_mins().max(0);
                timed.push((
                    s,
                    AheadItem {
                        time: hhmm(s.max(ds), tz),
                        title: e.title.clone(),
                        kind: AheadKind::Event,
                    },
                ));
            }
            None => untimed.push(AheadItem {
                time: String::new(),
                title: e.title.clone(),
                kind: AheadKind::Allday,
            }),
        }
    }
    let mut chores = 0usize;
    let mut routine = 0usize;
    for t in inp.tasks.iter().filter(|t| task_date(t, tz) == Some(d)) {
        let bin = is_bin(&t.title);
        if is_routine(t, inp.cfg) && !bin {
            routine += 1;
            continue;
        }
        chores += 1;
        minutes += i64::from(
            t.duration_min
                .unwrap_or(inp.cfg.ranking.default_duration_min),
        );
        let kind = if bin { AheadKind::Bin } else { AheadKind::Task };
        match t.due {
            Some(Due::At(ts)) => timed.push((
                ts,
                AheadItem {
                    time: hhmm(ts, tz),
                    title: t.title.clone(),
                    kind,
                },
            )),
            _ => untimed.push(AheadItem {
                time: String::new(),
                title: t.title.clone(),
                kind,
            }),
        }
    }
    timed.sort_by_key(|(s, _)| *s);
    let mut items = untimed;
    items.extend(timed.into_iter().map(|(_, i)| i));
    DayLoad {
        items,
        minutes,
        chores,
        events,
        routine,
    }
}

fn pct(minutes: i64) -> u8 {
    u8::try_from((minutes * 100 / FULL_DAY_MIN).clamp(0, 100)).unwrap_or(100)
}

fn load_label(l: &DayLoad) -> String {
    let mut parts = Vec::new();
    if l.chores > 0 {
        parts.push(format!(
            "{} {}",
            l.chores,
            if l.chores == 1 { "chore" } else { "chores" }
        ));
    }
    if l.events > 0 {
        parts.push(format!(
            "{} {}",
            l.events,
            if l.events == 1 { "event" } else { "events" }
        ));
    }
    if parts.is_empty() {
        return "Free".to_owned();
    }
    if l.minutes > 0 {
        parts.push(human_mins(l.minutes));
    }
    parts.join(" · ")
}

/// Build `AheadView` for `days` days from tomorrow (clamped to 1–7).
pub fn ahead_view(inp: &ViewInput<'_>, days: u32) -> AheadView {
    let days = days.clamp(1, 7);
    let today = inp.now.to_zoned_datetime(inp.tz.clone()).date();
    let mut out_days = Vec::new();
    let mut loads = Vec::new();
    for i in 1..=i64::from(days) {
        let d = add_days(today, i);
        let l = load_for(inp, d);
        out_days.push(AheadDay {
            date: d.to_string(),
            label: if i == 1 {
                "Tomorrow".to_owned()
            } else {
                weekday_name(d.weekday()).to_owned()
            },
            short: short(d),
            load_pct: pct(l.minutes),
            load_label: load_label(&l),
            items: l.items.clone(),
            routine_summary: if l.routine == 0 {
                "Routine as usual".to_owned()
            } else {
                format!("Routine as usual, {} scheduled", l.routine)
            },
        });
        loads.push((d, l));
    }
    let range_label = match (out_days.first(), out_days.last()) {
        (Some(a), Some(b)) if out_days.len() > 1 => format!("{} – {}", a.short, b.short),
        (Some(a), _) => a.short.clone(),
        _ => String::new(),
    };
    let summary = summary(&loads);

    // Week strip, Monday to Sunday.
    let back = i64::from(today.weekday().to_monday_zero_offset());
    let monday = add_days(today, -back);
    let week = (0..7)
        .map(|i| {
            let d = add_days(monday, i);
            let l = load_for(inp, d);
            let count = |done: bool| {
                u32::try_from(
                    inp.log
                        .iter()
                        .filter(|e| e.date == d && e.done == done)
                        .count(),
                )
                .unwrap_or(0)
            };
            WeekDay {
                date: d.to_string(),
                dow: weekday_name(d.weekday())[..3].to_owned(),
                day: u8::try_from(d.day()).unwrap_or(0),
                load_pct: pct(l.minutes),
                done: count(true),
                missed: count(false),
                is_today: d == today,
            }
        })
        .collect();

    let today_load = load_for(inp, today);
    let someday_pick = if pct(today_load.minutes) < 40 {
        let pool: Vec<&Task> = inp
            .tasks
            .iter()
            .filter(|t| t.due.is_none() && t.deadline.is_none() && !t.recurring)
            .collect();
        let idx = usize::try_from(today.day_of_year()).unwrap_or(0) % pool.len().max(1);
        pool.get(idx).map(|t| SomedayPick {
            task_id: t.id.clone(),
            title: t.title.clone(),
        })
    } else {
        None
    };

    AheadView {
        v: PAYLOAD_VERSION,
        generation: inp.generation,
        range_label,
        summary,
        days: out_days,
        week,
        someday_pick,
    }
}

fn summary(loads: &[(Date, DayLoad)]) -> String {
    let Some((busiest, l)) = loads.iter().max_by_key(|(_, l)| l.minutes) else {
        return String::new();
    };
    if pct(l.minutes) < 25 {
        return "A light few days.".to_owned();
    }
    let light: Vec<&str> = loads
        .iter()
        .filter(|(d, l)| d != busiest && pct(l.minutes) < 25)
        .map(|(d, _)| weekday_name(d.weekday()))
        .collect();
    let mut s = format!(
        "Busiest on {} ({}).",
        weekday_name(busiest.weekday()),
        load_label(l)
    );
    if let Some(first) = light.first() {
        s.push_str(" A light ");
        s.push_str(first);
        s.push('.');
    }
    s
}

/// Inputs for the lock snapshot beyond the views.
#[derive(Debug, Clone, Copy)]
pub struct LockInput {
    /// Display state.
    pub state: LockState,
}

fn kind_title(kind: TimelineKind) -> &'static str {
    match kind {
        TimelineKind::Event => "Event",
        TimelineKind::Task | TimelineKind::Suggested => "Task",
        TimelineKind::Busy => "Busy",
    }
}

fn ahead_kind_title(kind: AheadKind) -> &'static str {
    match kind {
        AheadKind::Task => "Task",
        AheadKind::Event | AheadKind::Allday => "Event",
        AheadKind::Bin => "Bins",
    }
}

/// Build the lock snapshot from views already filtered for the lock screen.
/// The caller sanitises the result.
#[expect(clippy::too_many_lines, reason = "one block per snapshot field")]
pub fn lock_snapshot(
    inp: &ViewInput<'_>,
    day: &DayView,
    ahead: &AheadView,
    li: LockInput,
) -> LockSnapshot {
    let titles = inp.cfg.lock.titles;
    let t = |s: &str, kind: &str| {
        if titles {
            s.to_owned()
        } else {
            kind.to_owned()
        }
    };
    let z = inp.now.to_zoned_datetime(inp.tz.clone());
    let today = z.date();

    let all_day = day
        .all_day
        .iter()
        .map(|a| {
            let title = t(&a.title, "Event");
            if a.detail.is_empty() {
                title
            } else {
                format!("{title} · {}", a.detail)
            }
        })
        .collect();
    let next = day.next.as_ref().map(|n| LockNext {
        title: t(&n.title, "Event"),
        start: n.start.clone(),
        end: n.end.clone(),
        in_min: n.in_min,
    });
    let timeline = day
        .timeline
        .iter()
        .map(|i| LockTimelineItem {
            kind: i.kind,
            title: t(&i.title, kind_title(i.kind)),
            start: i.start.clone(),
            end: i.end.clone(),
            color: i.color.clone(),
        })
        .collect();
    let routine = LockRoutine {
        done: day.routine.done,
        total: day.routine.total,
        missed: day.routine.missed,
        items: day
            .routine
            .items
            .iter()
            .map(|r| LockRoutineItem {
                title: t(&r.title, "Routine"),
                time: r.time.clone(),
                state: r.state,
            })
            .collect(),
    };
    let ranked = day
        .ranked
        .iter()
        .map(|r| LockRanked {
            rank: r.rank,
            title: t(&r.title, "Task"),
            reason: r.reason.clone(),
            warn: r.overdue,
        })
        .collect();
    let drift_alert = day
        .drift_alerts
        .first()
        .map(|d| format!("{} not checked · {} late", t(&d.title, "Routine"), d.late));
    let ahead_days = ahead
        .days
        .iter()
        .map(|d| LockAheadDay {
            label: d.label.clone(),
            short: d.short.clone(),
            load_pct: d.load_pct,
            load_label: d.load_label.clone(),
            items: d
                .items
                .iter()
                .map(|i| AheadItem {
                    time: i.time.clone(),
                    title: t(&i.title, ahead_kind_title(i.kind)),
                    kind: i.kind,
                })
                .collect(),
            routine_summary: d.routine_summary.clone(),
        })
        .collect();

    let next_routine = day
        .routine
        .items
        .iter()
        .find(|r| matches!(r.state, RoutineState::Next | RoutineState::Upcoming));
    let night = LockNight {
        next_routine: next_routine.map(|r| t(&r.title, "Routine")),
        next_routine_time: next_routine
            .map(|r| r.time.clone())
            .filter(|s| !s.is_empty()),
    };

    let hour = z.hour();
    let greeting = match hour {
        4..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
    .to_owned();
    let mut lines = Vec::new();
    if let Some(n) = &day.next {
        lines.push(format!(
            "First up: {} at {}.",
            t(&n.title, "Event"),
            n.start
        ));
    }
    if let Some(r) = next_routine.filter(|r| !r.time.is_empty()) {
        lines.push(format!(
            "Routine continues at {} with {}.",
            r.time,
            t(&r.title, "Routine").to_lowercase()
        ));
    }
    let bins = inp
        .tasks
        .iter()
        .filter(|tk| task_date(tk, inp.tz) == Some(today) && is_bin(&tk.title))
        .count();
    if bins > 0 {
        lines.push("Bin day today.".to_owned());
    }
    let top3 = day
        .ranked
        .iter()
        .take(3)
        .map(|r| {
            let task = inp.tasks.iter().find(|tk| tk.id == r.task_id);
            let time = match task.and_then(|tk| tk.due.as_ref()) {
                Some(Due::At(ts)) if ts.to_zoned_datetime(inp.tz.clone()).date() == today => {
                    Some(hhmm(*ts, inp.tz))
                }
                _ => None,
            };
            let dur = r.duration_min.map(|m| human_mins(i64::from(m)));
            let detail = [time, dur]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            MorningTask {
                title: t(&r.title, "Task"),
                detail,
            }
        })
        .collect();

    LockSnapshot {
        v: PAYLOAD_VERSION,
        generation: inp.generation,
        state: li.state,
        titles,
        stale: inp.sync.state != SyncState::Ok,
        now: day.now.clone(),
        date_label: format!(
            "{} {} {}",
            weekday_name(today.weekday()),
            today.day(),
            month_name(today.month())
        ),
        all_day,
        next,
        timeline,
        routine,
        ranked,
        folded: day.folded,
        drift_alert,
        ahead: LockAhead {
            range_label: ahead.range_label.clone(),
            summary: ahead.summary.clone(),
            days: ahead_days,
        },
        night,
        morning: LockMorning {
            greeting,
            lines,
            top3,
        },
        layout: LockLayout {
            drift_every_s: inp.cfg.lock.drift_every_s.clamp(30, 900),
            swap_every_s: inp.cfg.lock.swap_every_s.max(60),
            move_style: inp.cfg.lock.move_style.clone(),
            reduce_motion: inp.cfg.lock.reduce_motion,
        },
    }
}

/// Instants today at which the views may roll over.
pub fn boundaries(inp: &ViewInput<'_>) -> Vec<Timestamp> {
    let today = inp.now.to_zoned_datetime(inp.tz.clone()).date();
    let (_, midnight) = day_bounds(today, inp.tz);
    let join = SignedDuration::from_mins(10);
    let grace = SignedDuration::from_mins(i64::from(inp.cfg.routine.grace_min));
    let mut out = vec![midnight];
    for e in inp.events {
        if let Some((s, en)) = e.timed_range() {
            out.extend([minus(s, join), s, en]);
        }
    }
    for t in inp.tasks {
        if let Some(Due::At(ts)) = t.due {
            out.extend([ts, plus(ts, grace)]);
            if let Some(d) = t.duration_min {
                out.push(plus(ts, SignedDuration::from_mins(i64::from(d))));
            }
        }
    }
    out.retain(|b| *b > inp.now);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extreme_event_and_task_times_never_panic() {
        let tz = TimeZone::get("Europe/London").unwrap();
        let cfg = Config::default();
        let now: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
        let ev = |start: Timestamp, end: Timestamp| Event {
            id: "a:e".into(),
            account: "a".into(),
            calendar: "c".into(),
            uid: "u".into(),
            title: "t".into(),
            when: EventWhen::Timed { start, end },
            color: None,
            url: Some("https://meet.google.com/x".into()),
            busy_only: false,
            recurring: false,
        };
        let events = vec![ev(Timestamp::MIN, Timestamp::MAX), ev(now, Timestamp::MAX)];
        let tasks = vec![Task {
            id: "a:t".into(),
            account: "a".into(),
            native_id: "t".into(),
            title: "x".into(),
            project: None,
            labels: vec![],
            priority: 1,
            due: Some(Due::At(Timestamp::MAX)),
            deadline: None,
            duration_min: Some(u32::MAX),
            recurring: true,
            recurrence: None,
        }];
        let sync = SyncInfo::default();
        let inp = ViewInput {
            now,
            tz: &tz,
            cfg: &cfg,
            tasks: &tasks,
            events: &events,
            done: &[],
            log: &[],
            sync: &sync,
            generation: 1,
        };
        let day = day_view(&inp);
        let ahead = ahead_view(&inp, 7);
        let _ = lock_snapshot(
            &inp,
            &day,
            &ahead,
            LockInput {
                state: LockState::Day,
            },
        );
        let _ = boundaries(&inp);
        let _ = routine(&inp);
    }
}
