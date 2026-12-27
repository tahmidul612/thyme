//! Nudge rules: opt-in, at most once, timely, quiet, private and true.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use thyme_engine::nudges::{NudgeAction, NudgeInput, Nudger, Op, Slot, Step, still_applies};
use thyme_engine::views::ViewInput;
use thyme_model::config::Config;
use thyme_model::views::{LockState, SyncInfo, SyncState};
use thyme_model::{Due, Event, EventWhen, Task};
use thyme_routine::DoneOccurrence;

const ALL: &str = "[nudges]\nbriefing = true\ndrift = true\nheads_up = true\nsummary = true\n";

/// Asserts that a step shows and closes nothing, and names what it did otherwise.
macro_rules! assert_silent {
    ($ops:expr $(, $($message:tt)*)?) => {
        assert_eq!($ops, Vec::<Op>::new() $(, $($message)*)?)
    };
}

/// A world to step a [`Nudger`] in. Friday 27 November 2026, UTC.
struct World {
    cfg: Config,
    tasks: Vec<Task>,
    events: Vec<Event>,
    done: Vec<DoneOccurrence>,
    sync: SyncInfo,
    lock: LockState,
    locked: Option<bool>,
    unlocked_at: Option<Timestamp>,
    now: Timestamp,
    nudger: Nudger,
}

fn ts(hhmm: &str) -> Timestamp {
    let s = if hhmm.len() > 8 {
        hhmm.to_owned()
    } else {
        format!("2026-11-27T{hhmm}Z")
    };
    s.parse().unwrap()
}

impl World {
    fn new(cfg: &str) -> Self {
        Self {
            cfg: Config::from_toml(cfg).unwrap(),
            tasks: vec![],
            events: vec![],
            done: vec![],
            sync: SyncInfo {
                state: SyncState::Ok,
                updated_min_ago: Some(1),
                message: None,
            },
            lock: LockState::Day,
            locked: Some(false),
            unlocked_at: None,
            now: ts("09:00:00"),
            nudger: Nudger::default(),
        }
    }

    fn input<R>(&self, f: impl FnOnce(&NudgeInput<'_>) -> R) -> R {
        f(&NudgeInput {
            view: ViewInput {
                now: self.now,
                tz: &TimeZone::UTC,
                cfg: &self.cfg,
                tasks: &self.tasks,
                events: &self.events,
                done: &self.done,
                log: &[],
                sync: &self.sync,
                model: None,
                coverage: &thyme_engine::Coverage::default(),
                hidden: &thyme_engine::HiddenProjects::default(),
                generation: 1,
            },
            lock: self.lock,
            locked: self.locked,
            unlocked_at: self.unlocked_at,
        })
    }

    fn at(&mut self, time: &str) -> Step {
        self.now = ts(time);
        let mut nudger = std::mem::take(&mut self.nudger);
        let step = self.input(|i| nudger.step(i));
        self.nudger = nudger;
        step
    }

    /// A daemon restart: only the ledger survives.
    fn restart(&mut self) {
        self.nudger = Nudger::load(Some(&self.nudger.to_json()));
    }
}

fn task(id: &str, due: &str, priority: u8, recurring: bool) -> Task {
    Task {
        id: id.into(),
        account: "todoist".into(),
        native_id: id.into(),
        title: format!("Task {id}"),
        project: Some("Home".into()),
        labels: vec![],
        priority,
        due: Some(Due::At(ts(due))),
        deadline: None,
        duration_min: None,
        recurring,
        recurrence: None,
        due_zone: None,
        project_id: None,
        assigned_to_other: false,
    }
}

fn event(id: &str, start: &str, end: &str, link: bool) -> Event {
    Event {
        id: id.into(),
        account: "cal".into(),
        calendar: "Calendar".into(),
        uid: id.into(),
        title: format!("Event {id}"),
        when: EventWhen::Timed {
            start: ts(start),
            end: ts(end),
        },
        color: None,
        url: link.then(|| "https://meet.google.com/abc".to_owned()),
        busy_only: false,
        recurring: false,
        calendar_ref: None,
    }
}

fn shown(step: &Step) -> Vec<&thyme_engine::nudges::Nudge> {
    step.ops
        .iter()
        .filter_map(|o| match o {
            Op::Show(n) => Some(n),
            _ => None,
        })
        .collect()
}

fn keys(actions: &[NudgeAction]) -> Vec<&'static str> {
    actions.iter().map(NudgeAction::key).collect()
}

#[test]
fn everything_off_does_nothing_and_never_wakes() {
    let mut w = World::new("");
    w.unlocked_at = Some(ts("08:59:00"));
    w.tasks.push(task("a", "08:00:00", 1, false));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    assert_eq!(w.at("09:00:00"), Step::default());
}

#[test]
fn turning_nudges_off_closes_what_is_shown() {
    let mut w = World::new(ALL);
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    assert_eq!(shown(&w.at("09:00:00")).len(), 1);
    w.cfg.nudges = thyme_model::config::NudgesConfig::default();
    let s = w.at("09:01:00");
    assert!(matches!(s.ops[..], [Op::Close(Slot::HeadsUp { .. })]));
    assert_eq!(s.wake, None);
}

#[test]
fn heads_up_comes_once_with_join_and_survives_a_restart() {
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events.push(event("e", "10:00:00", "10:30:00", true));
    let s = w.at("09:00:00");
    assert!(s.ops.is_empty() && !s.save);
    assert_eq!(s.wake, Some(ts("09:50:00")));
    let s = w.at("09:50:00");
    assert!(s.save, "the ledger is persisted before sending");
    let n = shown(&s)[0];
    assert_eq!(n.summary, "Event e");
    assert_eq!(n.lines, ["10:00 to 10:30"]);
    assert_eq!(keys(&n.actions), ["join"]);
    assert_silent!(w.at("09:51:00").ops);
    w.restart();
    assert_silent!(w.at("09:52:00").ops, "not again after a restart");
}

#[test]
fn a_missed_heads_up_is_dropped() {
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events.push(event("e", "10:00:00", "11:00:00", true));
    // Asleep from before 09:50 until just after the start.
    w.at("09:00:00");
    assert_silent!(w.at("10:00:01").ops);
    // Locked while it was due, unlocked in time: still useful.
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events.push(event("e", "10:00:00", "11:00:00", true));
    w.locked = Some(true);
    assert_silent!(w.at("09:50:00").ops);
    w.locked = Some(false);
    assert_eq!(shown(&w.at("09:55:00")).len(), 1);
}

#[test]
fn heads_up_follows_the_event() {
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events.push(event("e", "10:00:00", "10:30:00", true));
    w.at("09:50:00");
    w.events[0].title = "Renamed".into();
    let s = w.at("09:51:00");
    assert!(matches!(&s.ops[..], [Op::Update(n)] if n.summary == "Renamed"));
    // Moved: the old one goes, and the new time gets its own heads-up.
    w.events[0] = event("e", "12:00:00", "12:30:00", true);
    let s = w.at("09:52:00");
    assert!(matches!(s.ops[..], [Op::Close(_)]));
    assert_eq!(shown(&w.at("11:50:00")).len(), 1);
    assert_eq!(w.at("12:00:00").wake, Some(ts("12:30:00")));
    assert!(matches!(w.at("12:30:00").ops[..], [Op::Close(_)]));
}

#[test]
fn only_real_meeting_links_get_join() {
    let mut w = World::new("[nudges]\nheads_up = true\ndnd = true\n");
    let mut e = event("e", "10:00:00", "10:30:00", true);
    e.url = Some(r"https://evil.example\.zoom.us/j/1".into());
    w.events.push(e);
    let s = w.at("09:55:00");
    assert_eq!(shown(&s)[0].actions, []);
    assert_eq!(w.at("10:05:00").dnd, None);
}

#[test]
fn a_flood_of_events_is_capped() {
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events = (0..500)
        .map(|i| event(&format!("e{i}"), "10:00:00", "10:30:00", false))
        .collect();
    assert_eq!(shown(&w.at("09:55:00")).len(), 3);
    assert_silent!(w.at("09:56:00").ops, "the rest are dropped");
}

#[test]
fn routine_calendars_get_no_heads_up() {
    let mut w = World::new("[nudges]\nheads_up = true\n[routine]\ncalendars = [\"Calendar\"]\n");
    let mut e = event("e", "10:00:00", "10:30:00", false);
    e.recurring = true;
    w.events.push(e);
    assert_silent!(w.at("09:55:00").ops);
}

#[test]
fn drift_waits_for_the_grace_time() {
    let mut w = World::new("[nudges]\ndrift = true\n");
    w.tasks.push(task("p1", "09:00:00", 1, false));
    w.tasks.push(task("p2", "09:00:00", 2, false));
    let s = w.at("09:15:00");
    assert_silent!(s.ops);
    assert_eq!(s.wake, Some(ts("09:15:01")));
    let s = w.at("09:15:01");
    let n = shown(&s)[0];
    assert_eq!(n.summary, "Task p1");
    assert_eq!(n.lines, ["Not checked off, due at 09:00"]);
    assert_eq!(keys(&n.actions), ["done", "snooze"]);
    w.restart();
    assert_silent!(w.at("09:20:00").ops);
}

#[test]
fn a_repeating_task_offers_no_snooze() {
    let mut w = World::new("[nudges]\ndrift = true\n");
    w.tasks.push(task("r", "09:00:00", 4, true));
    let s = w.at("09:16:00");
    assert_eq!(keys(&shown(&s)[0].actions), ["done"]);
}

#[test]
fn drift_alerts_are_grouped_and_shrink_as_items_are_done() {
    let mut w = World::new("[nudges]\ndrift = true\n");
    for id in ["a", "b", "c"] {
        w.tasks.push(task(id, "09:00:00", 4, true));
    }
    let s = w.at("09:16:00");
    let n = shown(&s);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].summary, "3 items not checked off");
    assert_eq!(n[0].actions, [], "no button could say which item");
    w.tasks.remove(0);
    let s = w.at("09:17:00");
    assert!(matches!(&s.ops[..], [Op::Update(n)] if n.summary == "2 items not checked off"));
    // Tomorrow's occurrence of the same task is another item.
    w.tasks[0].due = Some(Due::At(ts("2026-11-28T09:00:00Z")));
    let s = w.at("09:18:00");
    assert!(matches!(&s.ops[..], [Op::Update(n)] if n.summary == "Task c"));
    w.tasks.clear();
    assert!(matches!(w.at("09:19:00").ops[..], [Op::Close(Slot::Drift)]));
}

#[test]
fn a_new_late_item_joins_the_alert_on_screen() {
    let mut w = World::new("[nudges]\ndrift = true\n");
    w.tasks.push(task("a", "09:00:00", 4, true));
    w.tasks.push(task("b", "09:05:00", 4, true));
    w.at("09:16:00");
    let s = w.at("09:21:00");
    assert!(matches!(&s.ops[..], [Op::Show(n)] if n.lines.len() == 2));
    // Had the user dismissed the first, only the new one would show.
    let mut w = World::new("[nudges]\ndrift = true\n");
    w.tasks.push(task("a", "09:00:00", 4, true));
    w.tasks.push(task("b", "09:05:00", 4, true));
    let first = shown(&w.at("09:16:00"))[0].serial;
    w.nudger.closed(first);
    let s = w.at("09:21:00");
    assert_eq!(shown(&s)[0].summary, "Task b");
}

#[test]
fn old_drift_is_not_sent_after_sleep() {
    let mut w = World::new("[nudges]\ndrift = true\n");
    w.tasks.push(task("old", "06:00:00", 4, true));
    w.tasks.push(task("new", "08:40:00", 4, true));
    let s = w.at("09:00:00");
    let n = shown(&s);
    assert_eq!(n.len(), 1);
    assert_eq!(n[0].summary, "Task new");
}

#[test]
fn quiet_while_locked_at_night_and_with_the_lock_view_off() {
    for (locked, lock) in [
        (Some(true), LockState::Day),
        (Some(false), LockState::Night),
        (Some(false), LockState::Off),
        (None, LockState::Off),
    ] {
        let mut w = World::new(ALL);
        w.locked = locked;
        w.lock = lock;
        w.unlocked_at = Some(ts("08:50:00"));
        w.tasks.push(task("a", "08:40:00", 1, false));
        w.events.push(event("e", "09:05:00", "09:30:00", true));
        let s = w.at("09:00:00");
        assert_silent!(s.ops, "{locked:?} {lock:?}");
        assert!(!s.save, "nothing counts as sent");
    }
}

#[test]
fn briefing_on_the_first_unlock_only() {
    let mut w = World::new("[nudges]\nbriefing = true\n");
    w.events.push(event("e", "10:00:00", "10:30:00", false));
    w.tasks.push(task("t", "15:00:00", 4, false));
    w.tasks.push(task("r", "11:00:00", 4, true));
    // On since yesterday, never locked: nobody may be there.
    assert_silent!(w.at("06:00:00").ops);
    w.unlocked_at = Some(ts("08:00:00"));
    let s = w.at("08:00:00");
    assert_eq!(
        shown(&s)[0].lines,
        [
            "First up: Event e at 10:00",
            "Routine: Task r at 11:00",
            "To do: Task t"
        ]
    );
    w.unlocked_at = Some(ts("08:30:00"));
    assert_silent!(w.at("08:30:00").ops);
    w.restart();
    assert_silent!(w.at("08:31:00").ops);
    // A done item leaves the briefing.
    let mut w2 = World::new("[nudges]\nbriefing = true\n");
    w2.tasks.push(task("t", "15:00:00", 4, false));
    w2.unlocked_at = Some(ts("08:00:00"));
    w2.at("08:00:00");
    w2.tasks.clear();
    assert!(matches!(
        w2.at("08:05:00").ops[..],
        [Op::Close(Slot::Briefing)]
    ));
}

#[test]
fn a_night_owl_and_a_late_riser_get_no_briefing() {
    let mut w = World::new("[nudges]\nbriefing = true\n");
    w.unlocked_at = Some(ts("00:30:00"));
    assert_silent!(w.at("00:30:00").ops);
    assert_silent!(w.at("05:00:00").ops, "that unlock was last night's");
    w.unlocked_at = Some(ts("12:00:00"));
    assert_silent!(w.at("12:00:00").ops);
}

#[test]
fn briefing_waits_briefly_for_a_sync() {
    let mut w = World::new(ALL);
    w.sync.updated_min_ago = Some(480);
    w.unlocked_at = Some(ts("08:00:00"));
    w.tasks.push(task("late", "07:30:00", 4, true));
    let s = w.at("08:00:00");
    assert_silent!(s.ops, "drift waits too, to join the briefing");
    assert_eq!(s.wake, Some(ts("08:01:00")));
    let s = w.at("08:01:00");
    let n = shown(&s);
    assert_eq!(n.len(), 1, "one notification, not a burst");
    assert_eq!(n[0].slot, Slot::Briefing);
    assert_eq!(n[0].lines, ["Not checked off: Task late (07:30)"]);
    assert_silent!(w.at("08:02:00").ops, "no second alert for it");
}

#[test]
fn no_briefing_once_the_lock_state_is_unknown() {
    let mut w = World::new("[nudges]\nbriefing = true\n");
    w.unlocked_at = Some(ts("08:59:50"));
    w.sync.updated_min_ago = Some(60);
    assert_silent!(w.at("09:00:00").ops, "waits for a sync");
    w.locked = None;
    w.sync.updated_min_ago = Some(0);
    let s = w.at("09:00:10");
    assert!(s.ops.is_empty() && !s.save);
    w.locked = Some(false);
    assert_eq!(shown(&w.at("09:00:20")).len(), 1);
}

#[test]
fn an_empty_day_is_said_but_not_without_accounts() {
    let mut w = World::new("[nudges]\nbriefing = true\n");
    w.unlocked_at = Some(ts("08:00:00"));
    w.sync.state = SyncState::NeedsSignin;
    assert_silent!(w.at("08:00:00").ops);
    w.sync.state = SyncState::Ok;
    let s = w.at("08:00:30");
    assert_eq!(shown(&s)[0].lines, ["Nothing planned today."]);
}

#[test]
fn summary_once_in_the_evening() {
    let mut w = World::new("[nudges]\nsummary = true\n");
    w.tasks.push(task("missed", "18:00:00", 4, true));
    w.tasks.push(task("open", "15:00:00", 4, false));
    w.events.push(event(
        "next",
        "2026-11-28T09:30:00Z",
        "2026-11-28T10:00:00Z",
        false,
    ));
    w.done.push(DoneOccurrence {
        task_id: "x".into(),
        title: "Walk".into(),
        date: Date::constant(2026, 11, 27),
        time: "08:00".parse().unwrap(),
    });
    let s = w.at("20:59:00");
    assert_silent!(s.ops);
    assert_eq!(s.wake, Some(ts("21:00:00")));
    let s = w.at("21:00:00");
    assert_eq!(
        shown(&s)[0].lines,
        [
            "Routine: 1 of 2 done",
            "Missed: Task missed",
            "1 task still open",
            "Tomorrow: Event next at 09:30"
        ]
    );
    assert_silent!(w.at("21:01:00").ops);
    w.restart();
    assert_silent!(w.at("21:02:00").ops);
    // Too late in the evening is dropped.
    let mut w = World::new("[nudges]\nsummary = true\n");
    w.tasks.push(task("open", "15:00:00", 4, false));
    assert_silent!(w.at("23:00:00").ops);
}

#[test]
fn yesterdays_nudges_are_closed_at_midnight() {
    let mut w = World::new("[nudges]\nsummary = true\n");
    w.tasks.push(task("open", "15:00:00", 4, false));
    assert_eq!(w.at("21:00:00").wake, Some(ts("2026-11-28T00:00:00Z")));
    let s = w.at("2026-11-28T00:00:01Z");
    assert!(matches!(s.ops[..], [Op::Close(Slot::Summary)]));
}

#[test]
fn a_ledger_date_from_a_wrong_clock_does_not_silence_for_good() {
    let mut w = World::new("[nudges]\nsummary = true\n");
    w.tasks.push(task("open", "15:00:00", 4, false));
    w.nudger = Nudger::load(Some(r#"{"summary":"2030-01-01"}"#));
    assert_eq!(shown(&w.at("21:00:00")).len(), 1);
    // Flying west: today is "yesterday" again, and was already summed up.
    let mut w = World::new("[nudges]\nsummary = true\n");
    w.tasks.push(task("open", "15:00:00", 4, false));
    w.nudger = Nudger::load(Some(r#"{"summary":"2026-11-28"}"#));
    assert_silent!(w.at("21:00:00").ops);
}

#[test]
fn a_bad_ledger_starts_empty_and_the_ledger_holds_no_titles() {
    let mut w = World::new(ALL);
    w.nudger = Nudger::load(Some("{nonsense"));
    w.tasks.push(task("a", "08:40:00", 1, false));
    assert_eq!(shown(&w.at("09:00:00")).len(), 1);
    assert!(!w.nudger.to_json().contains("Task a"));
    // Entries go once they can no longer matter.
    w.tasks.clear();
    assert!(w.at("2026-11-30T09:00:00Z").save);
    assert!(!w.nudger.to_json().contains("drift:"));
}

const PRIVATE: &str = r#"
[nudges]
drift = true
heads_up = true
[lock]
hidden_projects = ["home"]
[[accounts]]
id = "cal"
kind = "ics"
name = "Calendar"
lock_hidden = true
"#;

#[test]
fn hidden_items_leave_the_screen_when_it_locks() {
    let mut w = World::new(PRIVATE);
    w.tasks.push(task("a", "08:40:00", 1, false));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    let s = w.at("09:00:00");
    assert_eq!(shown(&s).len(), 2);
    assert!(shown(&s).iter().all(|n| n.private));
    w.locked = Some(true);
    let s = w.at("09:01:00");
    assert_eq!(s.ops.len(), 2);
    assert!(s.ops.iter().all(|o| matches!(o, Op::Close(_))));
    // An item with nothing to hide stays.
    let mut w = World::new("[nudges]\nheads_up = true\n");
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    w.at("09:00:00");
    w.locked = Some(true);
    assert_silent!(w.at("09:01:00").ops);
}

/// The notice isn't built again from the data, unlike the others.
#[test]
fn a_failure_notice_follows_what_is_hidden_now() {
    let cfg = |lock: &str| Config::from_toml(&format!("[nudges]\ndrift = true\n{lock}")).unwrap();
    for (lock, closed) in [
        ("", false),
        ("[lock]\nhidden_projects = [\"home\"]\n", true),
        ("[lock]\ntitles = false\n", true),
    ] {
        for locked in [Some(true), None] {
            let mut w = World::new("[nudges]\ndrift = true\n");
            w.tasks.push(task("a", "09:00:00", 1, false));
            let done = NudgeAction::Done {
                task_id: "a".into(),
                due: ts("09:00:00"),
            };
            let mut nudger = std::mem::take(&mut w.nudger);
            let op = w.input(|i| nudger.problem(i, &done));
            assert!(matches!(op, Some(Op::Show(n)) if n.lines[0] == "Task a" && !n.private));
            w.nudger = nudger;
            w.cfg = cfg(lock);
            assert_silent!(w.at("09:01:00").ops, "it can stay while unlocked");
            w.locked = locked;
            let ops = w.at("09:02:00").ops;
            assert_eq!(
                ops == [Op::Close(Slot::Problem)],
                closed,
                "{lock} {locked:?}"
            );
            assert!(closed || ops.is_empty(), "{ops:?}");
        }
    }
}

/// A calendar someone shares is hidden from the lock screen by default.
#[test]
fn a_shared_calendar_is_private_like_on_the_lock_screen() {
    let cfg = "[nudges]\nheads_up = true\n[[accounts]]\nid = \"cal\"\nkind = \"caldav\"\n\
        name = \"Cloud\"\nurl = \"https://dav.example.com/\"\nusername = \"someone\"\n";
    let setup = |own: bool, locked: Option<bool>| {
        let mut w = World::new(cfg);
        w.locked = locked;
        let mut e = event("e", "09:05:00", "09:30:00", false);
        e.calendar_ref = Some(thyme_model::CalendarRef {
            id: "c".into(),
            own,
        });
        w.events.push(e);
        w
    };
    assert!(shown(&setup(false, Some(false)).at("09:00:00"))[0].private);
    assert!(!shown(&setup(true, Some(false)).at("09:00:00"))[0].private);
    assert_silent!(setup(false, None).at("09:00:00").ops);
    assert_eq!(shown(&setup(true, None).at("09:00:00")).len(), 1);
}

#[test]
fn an_unknown_lock_state_gets_only_what_the_lock_screen_may_show() {
    let mut w = World::new(PRIVATE);
    w.locked = None;
    w.tasks.push(task("a", "08:40:00", 1, false));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    assert_silent!(w.at("09:00:00").ops);

    let mut w = World::new("[nudges]\ndrift = true\nheads_up = true\n[lock]\ntitles = false\n");
    w.locked = None;
    w.tasks.push(task("a", "08:40:00", 1, false));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    let s = w.at("09:00:00");
    let titles: Vec<&str> = shown(&s).iter().map(|n| n.summary.as_str()).collect();
    assert_eq!(titles, ["Event", "Task"]);
}

#[test]
fn titles_are_cleaned() {
    let mut w = World::new("[nudges]\nheads_up = true\n");
    let mut e = event("e", "09:05:00", "09:30:00", false);
    e.title = "\u{202e}Free <b>money</b>\n\u{7} https://evil.example/x now".into();
    w.events.push(e);
    let s = w.at("09:00:00");
    assert_eq!(shown(&s)[0].summary, "Free bmoney/b now");
}

#[test]
fn dnd_covers_meetings_with_a_link() {
    let mut w = World::new("[nudges]\ndnd = true\ndrift = true\n");
    w.events.push(event("call", "10:00:00", "10:30:00", true));
    w.events.push(event("lunch", "12:00:00", "13:00:00", false));
    w.events
        .push(event("workshop", "14:00:00", "19:00:00", true));
    w.tasks.push(task("a", "09:50:00", 1, false));
    let s = w.at("09:59:00");
    assert_eq!((s.dnd, s.wake), (None, Some(ts("10:00:00"))));
    let s = w.at("10:06:00");
    assert!(s.dnd.is_some());
    assert_eq!(s.wake, Some(ts("10:30:00")));
    assert_silent!(s.ops, "drift waits for the end of the meeting");
    let s = w.at("10:30:00");
    assert_eq!(s.dnd, None);
    assert_eq!(shown(&s).len(), 1);
    assert_eq!(w.at("12:30:00").dnd, None);
    assert_eq!(w.at("15:00:00").dnd, None, "longer than 4 h");
}

#[test]
fn a_button_applies_only_to_the_occurrence_it_was_offered_for() {
    let mut w = World::new("[nudges]\ndrift = true\nheads_up = true\n");
    w.tasks.push(task("r", "08:40:00", 4, true));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    let s = w.at("09:00:00");
    let [heads_up, drift] = shown(&s)[..] else {
        panic!("{s:?}");
    };
    let join = w.nudger.action(heads_up.serial, "join").unwrap().clone();
    let done = w.nudger.action(drift.serial, "done").unwrap().clone();
    assert_eq!(w.nudger.action(drift.serial, "snooze"), None);
    assert!(w.input(|i| still_applies(&i.view, &join) && still_applies(&i.view, &done)));
    // Checked off on the phone: the same id is now tomorrow's occurrence.
    w.tasks[0].due = Some(Due::At(ts("2026-11-28T08:40:00Z")));
    assert!(!w.input(|i| still_applies(&i.view, &done)));
    w.now = ts("09:30:00");
    assert!(!w.input(|i| still_applies(&i.view, &join)));
}

#[test]
fn an_undelivered_nudge_is_tried_again_while_timely() {
    let mut w = World::new(ALL);
    w.unlocked_at = Some(ts("08:50:00"));
    w.tasks.push(task("a", "08:30:00", 1, false));
    w.events.push(event("e", "09:05:00", "09:30:00", true));
    for (time, count) in [("09:00:00", 2), ("09:02:00", 2), ("09:06:00", 1)] {
        let s = w.at(time);
        assert_eq!(shown(&s).len(), count, "{time}");
        for n in shown(&s) {
            w.nudger.undelivered(n.serial);
        }
    }
}

proptest::proptest! {
    /// Whatever the order of steps, locks and restarts, no item alerts twice
    /// and no wake lies in the past.
    #[test]
    fn never_twice(steps in proptest::collection::vec((1i64..40, 0u8..6), 1..60)) {
        let mut w = World::new(ALL);
        for (i, t) in ["08:00:00", "08:05:00", "10:00:00", "13:00:00"].iter().enumerate() {
            w.tasks.push(task(&format!("t{i}"), t, 4, true));
            w.events.push(event(&format!("e{i}"), t, "20:00:00", true));
        }
        let mut now = ts("07:30:00");
        let mut seen = std::collections::HashSet::new();
        for (mins, what) in steps {
            now += jiff::SignedDuration::from_mins(mins);
            match what {
                0 => w.locked = Some(true),
                1 => { w.locked = Some(false); w.unlocked_at = Some(now); }
                2 => w.restart(),
                3 => w.locked = None,
                _ => {}
            }
            let s = w.at(&now.to_string());
            proptest::prop_assert!(s.wake.is_none_or(|t| t > now));
            for n in shown(&s) {
                proptest::prop_assert!(w.locked != Some(true));
                match &n.slot {
                    // Its items may be repeated in the next group.
                    Slot::Drift => {}
                    slot => proptest::prop_assert!(
                        seen.insert(format!("{slot:?} {}", now.strftime("%j"))), "{slot:?} twice"
                    ),
                }
            }
        }
    }
}
