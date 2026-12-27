//! Normalised tasks and events, as every provider produces them.

use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

/// When a task is due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Due {
    /// Due on a day, no time.
    Date(Date),
    /// Due at an instant.
    At(Timestamp),
}

/// A task from a task provider (Todoist in v0.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// Global id, `<account>:<native id>`.
    pub id: String,
    /// Account id from the config.
    pub account: String,
    /// The provider's own id.
    pub native_id: String,
    /// Title (untrusted text).
    pub title: String,
    /// Project name, when known.
    pub project: Option<String>,
    /// Label names.
    #[serde(default)]
    pub labels: Vec<String>,
    /// User-facing priority: 1 is most urgent, 4 is none.
    pub priority: u8,
    /// Due date or time.
    pub due: Option<Due>,
    /// Hard deadline, if any.
    pub deadline: Option<Date>,
    /// Estimated duration in minutes.
    pub duration_min: Option<u32>,
    /// Whether the due date repeats.
    pub recurring: bool,
    /// Human-readable recurrence (Todoist's due string), e.g. "every day".
    pub recurrence: Option<String>,
    /// The IANA zone a timed due is fixed to. `None` for a floating one,
    /// which keeps its clock time wherever the user is.
    #[serde(default)]
    pub due_zone: Option<String>,
    /// The provider's id of the project. Names can change; this doesn't.
    #[serde(default)]
    pub project_id: Option<String>,
    /// In a shared project, someone else is responsible for it.
    #[serde(default)]
    pub assigned_to_other: bool,
}

impl Task {
    /// Give a floating due that was read in the zone `from` the same clock
    /// time in the zone `to`.
    pub fn move_zone(&mut self, from: &TimeZone, to: &TimeZone) {
        if let Some(Due::At(ts)) = &mut self.due
            && self.due_zone.is_none()
            && let Ok(moved) = ts
                .to_zoned_datetime(from.clone())
                .datetime()
                .to_zoned_datetime(to.clone())
        {
            *ts = moved.timestamp();
        }
    }
}

/// When an event happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EventWhen {
    /// All-day or multi-day; `end` is exclusive.
    AllDay {
        /// First day.
        start: Date,
        /// Day after the last day.
        end: Date,
    },
    /// Timed; `end` is exclusive.
    Timed {
        /// Start instant.
        start: Timestamp,
        /// End instant.
        end: Timestamp,
    },
}

/// One occurrence of a calendar event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// Global, per-occurrence id (stable across syncs).
    pub id: String,
    /// Account id from the config.
    pub account: String,
    /// The calendar's display name.
    pub calendar: String,
    /// The iCalendar UID (shared by all occurrences).
    pub uid: String,
    /// Title (untrusted text).
    pub title: String,
    /// When it happens.
    pub when: EventWhen,
    /// Display colour `#rrggbb`, when configured.
    pub color: Option<String>,
    /// Meeting link (never sent to clients).
    pub url: Option<String>,
    /// Free/busy-only entry with no real title.
    pub busy_only: bool,
    /// Part of a recurring series.
    pub recurring: bool,
    /// Which calendar of the account, when it has several.
    #[serde(default)]
    pub calendar_ref: Option<CalendarRef>,
}

/// One calendar of an account that has several.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CalendarRef {
    /// Stable id: the last part of the calendar's address on the server.
    /// Names are not stable; whoever shares a calendar can change its name.
    pub id: String,
    /// Whether the server says it belongs to the user. False when unknown.
    pub own: bool,
}

impl Event {
    /// Names the calendar this event comes from: the account, plus the
    /// calendar when the account has several.
    pub fn source(&self) -> (&str, Option<&str>) {
        let calendar = self.calendar_ref.as_ref().map(|c| c.id.as_str());
        (&self.account, calendar)
    }

    /// Start instant of a timed event.
    pub fn timed_range(&self) -> Option<(Timestamp, Timestamp)> {
        match self.when {
            EventWhen::Timed { start, end } => Some((start, end)),
            EventWhen::AllDay { .. } => None,
        }
    }
}

/// Build the global id of an item from its account and native id.
pub fn global_id(account: &str, native: &str) -> String {
    format!("{account}:{native}")
}
