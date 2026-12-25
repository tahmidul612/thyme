//! JSON payloads of the D-Bus contract v1 (`docs/api/dbus.md`).
//!
//! Field names and shapes follow the contract exactly; optional values are
//! serialised as `null` rather than omitted, so clients see a stable shape.

use serde::{Deserialize, Serialize};

/// Sync health shown in the footer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    /// Fresh data.
    #[default]
    Ok,
    /// Last good sync is older than 15 minutes.
    Stale,
    /// The last attempt failed on the network.
    Offline,
    /// The keyring is locked or missing.
    SecretsLocked,
    /// An account has no or a rejected credential.
    NeedsSignin,
}

/// `sync` object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SyncInfo {
    /// Overall state.
    pub state: SyncState,
    /// Minutes since the last successful sync, `null` if never.
    pub updated_min_ago: Option<u64>,
    /// Short human message, or `null`.
    pub message: Option<String>,
}

/// All-day chip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllDayItem {
    /// Title.
    pub title: String,
    /// e.g. "day 3 of 7"; empty for single days.
    pub detail: String,
    /// Calendar colour.
    pub calendar_color: Option<String>,
}

/// The next (or current) timed event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextEvent {
    /// Event id for `Join`.
    pub event_id: String,
    /// Title.
    pub title: String,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`.
    pub end: String,
    /// Minutes until start; 0 while it runs. Correct across midnight.
    pub in_min: i64,
    /// A meeting link exists and the event starts within 10 minutes or runs.
    pub joinable: bool,
    /// `"Tomorrow"` or a weekday (`"Sat"`) when it starts on a later day;
    /// `null` today.
    #[serde(default)]
    pub day_label: Option<String>,
    /// Set when it ends on a later day than it starts; `end` is then `"24:00"`.
    #[serde(default)]
    pub end_day_label: Option<String>,
}

/// Kind of a timeline block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineKind {
    /// Calendar event.
    Event,
    /// Timed task.
    Task,
    /// Suggested slot for a ranked task.
    Suggested,
    /// Free/busy-only block.
    Busy,
}

/// Timeline block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineItem {
    /// Event or task id.
    pub id: String,
    /// Block kind.
    pub kind: TimelineKind,
    /// Title.
    pub title: String,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`; `"24:00"` when it runs to or past midnight.
    pub end: String,
    /// Colour.
    pub color: Option<String>,
    /// Already over.
    pub past: bool,
    /// Day it really ends (`"Tomorrow"`, `"Sat"`) when that is after today.
    #[serde(default)]
    pub end_day_label: Option<String>,
    /// An event with a meeting link that starts within 10 minutes or is
    /// running; `false` for every other kind.
    #[serde(default)]
    pub joinable: bool,
}

/// Routine occurrence state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoutineState {
    /// Checked off (or, for calendar routines, passed).
    Done,
    /// Not done in time; collapsed, never "overdue by N days".
    Missed,
    /// The first upcoming item.
    Next,
    /// Later today.
    Upcoming,
}

/// Routine item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineItem {
    /// Task or event id.
    pub id: String,
    /// Title.
    pub title: String,
    /// `HH:MM`, or `""` when untimed.
    pub time: String,
    /// State.
    pub state: RoutineState,
    /// Day of a missed occurrence carried over from an earlier day
    /// (`"Wed"`, or `"20 Nov"` when older than a week); `null` for today's.
    #[serde(default)]
    pub day_label: Option<String>,
}

/// Routine block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RoutineView {
    /// Done count.
    pub done: u32,
    /// Total for today.
    pub total: u32,
    /// Missed count.
    pub missed: u32,
    /// Items in time order.
    pub items: Vec<RoutineItem>,
}

/// Ranked task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedTask {
    /// Task id.
    pub task_id: String,
    /// 1-based rank.
    pub rank: u32,
    /// Title.
    pub title: String,
    /// One-line reason.
    pub reason: String,
    /// e.g. "due Wed".
    pub meta: String,
    /// Past due.
    pub overdue: bool,
    /// User-facing priority, 1 (most urgent) to 4 (none).
    pub priority: u8,
    /// Duration estimate.
    pub duration_min: Option<u32>,
    /// Whether it repeats; `Snooze` always refuses such a task.
    #[serde(default)]
    pub recurring: bool,
}

/// Drift alert.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriftAlert {
    /// Title.
    pub title: String,
    /// e.g. "5 h 42".
    pub late: String,
}

/// `Agenda1.Today()` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayView {
    /// Payload version.
    pub v: u32,
    /// View generation.
    pub generation: u64,
    /// `HH:MM`.
    pub now: String,
    /// The daemon's clock, in Unix seconds.
    #[serde(default)]
    pub now_epoch: i64,
    /// The daemon's IANA time zone (all `HH:MM` strings are in it).
    #[serde(default)]
    pub tz: String,
    /// The zone's current UTC offset in minutes.
    #[serde(default)]
    pub utc_offset_min: i32,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// e.g. "Friday".
    pub weekday: String,
    /// Sync health.
    pub sync: SyncInfo,
    /// All-day chips.
    pub all_day: Vec<AllDayItem>,
    /// Next or current event.
    pub next: Option<NextEvent>,
    /// `HH:MM` of the next busy block when free now.
    pub free_until: Option<String>,
    /// Today's blocks.
    pub timeline: Vec<TimelineItem>,
    /// Routine.
    pub routine: RoutineView,
    /// Ranked tasks.
    pub ranked: Vec<RankedTask>,
    /// Folded count.
    pub folded: u32,
    /// All overdue tasks, ranked or folded; routine items are not counted.
    #[serde(default)]
    pub overdue: u32,
    /// Those of `overdue` that `MoveOverdue` would move to today.
    #[serde(default)]
    pub overdue_movable: u32,
    /// Drift alerts.
    pub drift_alerts: Vec<DriftAlert>,
    /// Current month, for the popup's mini-month dots.
    pub month: MonthView,
}

/// Current month with the days that have any event or task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MonthView {
    /// Year.
    pub year: i16,
    /// Month, 1–12.
    pub month: i8,
    /// `YYYY-MM-DD` days with an event or task.
    pub busy: Vec<String>,
}

/// Kind of an Ahead item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AheadKind {
    /// Task.
    Task,
    /// Timed event.
    Event,
    /// Bin day.
    Bin,
    /// All-day event.
    Allday,
}

/// Ahead item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AheadItem {
    /// `HH:MM`, empty when untimed.
    pub time: String,
    /// Title.
    pub title: String,
    /// Kind.
    pub kind: AheadKind,
}

/// One Ahead day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AheadDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// "Tomorrow" or the weekday.
    pub label: String,
    /// e.g. "Sat 28".
    pub short: String,
    /// 0–100.
    pub load_pct: u8,
    /// e.g. "3 chores · 2 h 30".
    pub load_label: String,
    /// Items.
    pub items: Vec<AheadItem>,
    /// e.g. "Routine as usual".
    pub routine_summary: String,
}

/// Week strip day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeekDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// e.g. "Mon".
    pub dow: String,
    /// Day of month.
    pub day: u8,
    /// 0–100.
    pub load_pct: u8,
    /// Routine items done.
    pub done: u32,
    /// Routine items missed.
    pub missed: u32,
    /// Today.
    pub is_today: bool,
}

/// Someday pick.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SomedayPick {
    /// Task id.
    pub task_id: String,
    /// Title.
    pub title: String,
}

/// The heaviest of the next seven days.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeaviestDay {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// e.g. "Tuesday".
    pub label: String,
    /// Load, 0–100.
    pub load_pct: u8,
    /// e.g. "2 events · 6 h".
    pub load_label: String,
}

/// The seven days after the review day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextWeek {
    /// e.g. "Mon 30 – Sun 6".
    pub range_label: String,
    /// Average load of the seven days, 0–100.
    pub load_pct: u8,
    /// `None` when nothing is planned.
    pub heaviest: Option<HeaviestDay>,
}

/// The weekly review, on the review day only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeeklyReview {
    /// The seven days up to today, e.g. "Mon 23 – Sun 29".
    pub range_label: String,
    /// Routine occurrences done in those days.
    pub done: u32,
    /// Routine occurrences missed in those days.
    pub missed: u32,
    /// For how many of the seven days the log can be trusted. Below 7, the
    /// two counts above are incomplete.
    pub logged_days: u32,
    /// Whether `logged_days` is below 7.
    pub incomplete: bool,
    /// Overdue tasks to triage (`DayView.overdue`).
    pub triage: u32,
    /// Those that `MoveOverdue` would move to today.
    pub overdue_movable: u32,
    /// Tasks with neither a due date nor a deadline.
    pub unscheduled: u32,
    /// One short sentence about the seven days after today.
    pub note: String,
    /// The week ahead.
    pub next_week: NextWeek,
}

/// `Agenda1.Ahead(days)` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AheadView {
    /// Payload version.
    pub v: u32,
    /// View generation.
    pub generation: u64,
    /// e.g. "Sat 28 – Mon 30".
    pub range_label: String,
    /// One sentence.
    pub summary: String,
    /// Days.
    pub days: Vec<AheadDay>,
    /// Mon–Sun of this week.
    pub week: Vec<WeekDay>,
    /// Someday pick on a light day.
    pub someday_pick: Option<SomedayPick>,
    /// The weekly review, on the review day.
    #[serde(default)]
    pub review: Option<WeeklyReview>,
}

/// Lock display state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LockState {
    /// Today | Ahead.
    #[default]
    Day,
    /// Night hours: dim clock and next routine step.
    Night,
    /// Turned off: dim clock and next routine step.
    Off,
    /// Morning briefing.
    Morning,
}

/// Lock next card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockNext {
    /// Title.
    pub title: String,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`.
    pub end: String,
    /// Minutes until start.
    pub in_min: i64,
    /// As `NextEvent.day_label`.
    #[serde(default)]
    pub day_label: Option<String>,
    /// As `NextEvent.end_day_label`.
    #[serde(default)]
    pub end_day_label: Option<String>,
}

/// Lock timeline block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockTimelineItem {
    /// Kind.
    pub kind: TimelineKind,
    /// Title.
    pub title: String,
    /// `HH:MM`.
    pub start: String,
    /// `HH:MM`, or `"24:00"`.
    pub end: String,
    /// Colour.
    pub color: Option<String>,
    /// As `TimelineItem.end_day_label`.
    #[serde(default)]
    pub end_day_label: Option<String>,
}

/// Lock routine item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockRoutineItem {
    /// Title.
    pub title: String,
    /// `HH:MM`.
    pub time: String,
    /// State.
    pub state: RoutineState,
    /// As `RoutineItem.day_label`.
    #[serde(default)]
    pub day_label: Option<String>,
}

/// Lock routine block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LockRoutine {
    /// Done.
    pub done: u32,
    /// Total.
    pub total: u32,
    /// Missed.
    pub missed: u32,
    /// Items.
    pub items: Vec<LockRoutineItem>,
}

/// Lock ranked task.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockRanked {
    /// Rank.
    pub rank: u32,
    /// Title.
    pub title: String,
    /// Reason.
    pub reason: String,
    /// Overdue or otherwise flagged.
    pub warn: bool,
}

/// Lock Ahead day.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockAheadDay {
    /// Label.
    pub label: String,
    /// Short label.
    pub short: String,
    /// 0–100.
    pub load_pct: u8,
    /// Load label.
    pub load_label: String,
    /// Items.
    pub items: Vec<AheadItem>,
    /// Routine summary.
    pub routine_summary: String,
}

/// Lock Ahead block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct LockAhead {
    /// Range label.
    pub range_label: String,
    /// Summary.
    pub summary: String,
    /// Days.
    pub days: Vec<LockAheadDay>,
}

/// Night block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockNight {
    /// Next routine step title.
    pub next_routine: Option<String>,
    /// `HH:MM`.
    pub next_routine_time: Option<String>,
}

/// Morning block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockMorning {
    /// Greeting.
    pub greeting: String,
    /// Briefing lines.
    pub lines: Vec<String>,
    /// Top three tasks.
    pub top3: Vec<MorningTask>,
}

/// A task in the morning briefing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MorningTask {
    /// Title.
    pub title: String,
    /// e.g. "10:00 · 1 h", "30 min" or "".
    pub detail: String,
}

/// Layout parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockLayout {
    /// Drift interval.
    pub drift_every_s: u32,
    /// Monitor swap interval.
    pub swap_every_s: u32,
    /// `glide` or `fade`.
    pub move_style: String,
    /// Reduce motion.
    pub reduce_motion: bool,
}

/// `LockView1.Snapshot()` payload. Sanitised and bounded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockSnapshot {
    /// Payload version.
    pub v: u32,
    /// Generation.
    pub generation: u64,
    /// Display state.
    pub state: LockState,
    /// Titles shown.
    pub titles: bool,
    /// Data is stale.
    pub stale: bool,
    /// `HH:MM`.
    pub now: String,
    /// The daemon's clock, in Unix seconds.
    #[serde(default)]
    pub now_epoch: i64,
    /// The daemon's IANA time zone.
    #[serde(default)]
    pub tz: String,
    /// The zone's current UTC offset in minutes.
    #[serde(default)]
    pub utc_offset_min: i32,
    /// e.g. "Friday 27 November".
    pub date_label: String,
    /// All-day lines.
    pub all_day: Vec<String>,
    /// Next card.
    pub next: Option<LockNext>,
    /// Timeline.
    pub timeline: Vec<LockTimelineItem>,
    /// Routine.
    pub routine: LockRoutine,
    /// Ranked.
    pub ranked: Vec<LockRanked>,
    /// Tasks folded away (copy of `DayView.folded`).
    pub folded: u32,
    /// Drift alert line.
    pub drift_alert: Option<String>,
    /// Ahead.
    pub ahead: LockAhead,
    /// Night block.
    pub night: LockNight,
    /// Morning block.
    pub morning: LockMorning,
    /// Layout.
    pub layout: LockLayout,
}

/// A pending one-shot lock change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingLock {
    /// `on` or `off`.
    pub state: String,
    /// `HH:MM`.
    pub at: String,
}

/// Per-account status line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountStatus {
    /// Account id.
    pub id: String,
    /// `todoist` or `ics`.
    pub kind: String,
    /// Display name.
    pub name: String,
    /// Sync state.
    pub state: SyncState,
    /// Minutes since last good sync.
    pub updated_min_ago: Option<u64>,
}

/// The learned ranker, in `Control1.Status()`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningStatus {
    /// Whether the config allows learning.
    pub enabled: bool,
    /// Whether it affects the order now. It needs enough events first.
    pub active: bool,
    /// Completed and snoozed tasks it has learned from.
    pub events: u32,
}

/// A project the lock screen hides under a name it no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenamedProject {
    /// The name in `lock.hidden_projects`.
    pub hidden_as: String,
    /// Its name now.
    pub name: String,
}

/// `Control1.Status()` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// Payload version.
    pub v: u32,
    /// Current lock display state.
    pub lock_state: LockState,
    /// Pending one-shots.
    pub pending: Vec<PendingLock>,
    /// Sync health.
    pub sync: SyncInfo,
    /// Accounts.
    pub accounts: Vec<AccountStatus>,
    /// Whether the daemon serves demo data.
    pub demo: bool,
    /// The learned ranker.
    #[serde(default)]
    pub learning: LearningStatus,
    /// Hidden projects that were renamed: the config needs their new name.
    #[serde(default)]
    pub renamed_hidden_projects: Vec<RenamedProject>,
}

#[cfg(test)]
mod tests {
    use super::*;

    // The examples from docs/api/dbus.md must deserialize into our types.
    #[test]
    fn contract_day_view_example_parses() {
        let json = r##"{
          "v": 1, "generation": 42, "now": "13:42", "date": "2026-11-27", "weekday": "Friday",
          "sync": {"state": "ok", "updated_min_ago": 1, "message": null},
          "all_day": [{"title": "Long weekend away", "detail": "day 3 of 7", "calendar_color": "#87b188"}],
          "next": {"event_id": "e1", "title": "Lunch", "start": "14:00", "end": "15:00", "in_min": 18, "joinable": false, "day_label": "Tomorrow", "end_day_label": null},
          "free_until": "14:00",
          "timeline": [{"id": "e1", "kind": "event", "title": "Lunch", "start": "14:00", "end": "15:00",
                        "color": "#87b188", "past": false, "joinable": false}],
          "routine": {"done": 3, "total": 9, "missed": 1,
                      "items": [{"id": "r1", "title": "Breakfast", "time": "08:00", "state": "done", "day_label": "Wed"}]},
          "ranked": [{"task_id": "t1", "rank": 1, "title": "Call a friend", "reason": "Quick 15 min, do it before lunch",
                      "meta": "due Wed", "overdue": true, "priority": 4, "duration_min": 15}],
          "folded": 4,
          "drift_alerts": [{"title": "Morning stretch", "late": "5 h 42"}],
          "month": {"year": 2026, "month": 11, "busy": ["2026-11-27"]}
        }"##;
        let v: DayView = serde_json::from_str(json).unwrap();
        assert_eq!(v.ranked[0].priority, 4);
        assert_eq!(v.next.unwrap().day_label.as_deref(), Some("Tomorrow"));
        assert_eq!(v.routine.items[0].day_label.as_deref(), Some("Wed"));
        assert_eq!(v.tz, "", "new fields are optional for old payloads");
    }

    #[test]
    fn contract_ahead_view_example_parses() {
        let json = r#"{
          "v": 1, "generation": 42, "range_label": "Sat 28 – Mon 30", "summary": "Catch-up chores Saturday, a light Sunday.",
          "days": [{"date": "2026-11-28", "label": "Tomorrow", "short": "Sat 28", "load_pct": 60, "load_label": "3 chores · 2 h 30",
                    "items": [{"time": "10:00", "title": "Fridge clean-out", "kind": "task"}],
                    "routine_summary": "Routine as usual"}],
          "week": [{"date": "2026-11-23", "dow": "Mon", "day": 23, "load_pct": 70, "done": 5, "missed": 0, "is_today": false}],
          "someday_pick": {"task_id": "t9", "title": "Build a shelf"}
        }"#;
        let v: AheadView = serde_json::from_str(json).unwrap();
        assert_eq!(v.days[0].items[0].kind, AheadKind::Task);
    }

    #[test]
    fn contract_lock_snapshot_example_parses() {
        let json = r##"{
          "v": 1, "generation": 42, "state": "day", "titles": true, "stale": false, "now": "13:42",
          "date_label": "Friday 27 November", "all_day": ["Long weekend away · day 3 of 7"],
          "next": {"title": "Lunch", "start": "14:00", "end": "15:00", "in_min": 18},
          "timeline": [{"kind": "event", "title": "Lunch", "start": "14:00", "end": "15:00", "color": "#87b188"}],
          "routine": {"done": 3, "total": 9, "missed": 1, "items": [{"title": "Breakfast", "time": "08:00", "state": "done"}]},
          "ranked": [{"rank": 1, "title": "Call a friend", "reason": "Quick 15 min, do it before lunch", "warn": true}],
          "folded": 4,
          "drift_alert": "Morning stretch not checked · 5 h 42 late",
          "ahead": {"range_label": "Sat 28 – Mon 30", "summary": "…", "days": [{"label": "Tomorrow", "short": "Sat 28", "load_pct": 60,
                     "load_label": "3 chores", "items": [{"time": "10:00", "title": "Fridge clean-out", "kind": "task"}], "routine_summary": "…"}]},
          "night": {"next_routine": "Read", "next_routine_time": "22:00"},
          "morning": {"greeting": "Good morning", "lines": ["Routine starts at 08:00 with breakfast."], "top3": [{"title": "Call a friend", "detail": "10:00 · 15 min"}]},
          "layout": {"drift_every_s": 120, "swap_every_s": 3600, "move_style": "glide", "reduce_motion": false}
        }"##;
        let v: LockSnapshot = serde_json::from_str(json).unwrap();
        assert_eq!(v.state, LockState::Day);
    }
}
