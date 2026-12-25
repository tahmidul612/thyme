//! Providers: each turns a remote source into normalised [`Task`]s and
//! [`Event`]s, and performs actions (close, reschedule) on tasks.
//!
//! Providers are a closed set ([`AnyProvider`]), so the registry needs no
//! trait objects and the async methods stay native.
#![deny(missing_docs)]

pub mod caldav;
mod dav;
pub mod demo;
pub mod ics;
mod net;
mod recur;
pub mod todoist;
mod windows_zones;

use std::collections::HashMap;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use thyme_model::{Due, Event, Task};

/// Context for one sync.
#[derive(Debug, Clone)]
pub struct SyncContext {
    /// Current instant.
    pub now: Timestamp,
    /// The user's time zone.
    pub tz: TimeZone,
    /// Event expansion window start.
    pub window_start: Timestamp,
    /// Event expansion window end.
    pub window_end: Timestamp,
}

/// Task changes from one sync.
#[derive(Debug, Clone, PartialEq)]
pub enum TaskDelta {
    /// Replace every task of the account.
    Full(Vec<Task>),
    /// Apply changes.
    Partial {
        /// Inserted or updated tasks.
        upsert: Vec<Task>,
        /// Global ids of tasks that are gone (completed or deleted).
        remove: Vec<String>,
    },
}

/// What one sync produced.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Delta {
    /// Task changes, if the provider has tasks.
    pub tasks: Option<TaskDelta>,
    /// All events in the window, if the provider has events.
    pub events: Option<Vec<Event>>,
    /// Routine occurrences the provider knows were done.
    pub done: Vec<DoneRecord>,
    /// Global ids of tasks the source sent but we couldn't read. They are in
    /// neither list of `tasks`, and they are not done or deleted. An item
    /// without a readable id is only counted in the log.
    pub skipped: Vec<String>,
    /// The name of every project by id, if any may have changed. The source
    /// doesn't send the tasks of a renamed project again.
    pub projects: Option<HashMap<String, String>>,
}

/// A completed occurrence of a recurring task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoneRecord {
    /// Global task id.
    pub task_id: String,
    /// Title at completion.
    pub title: String,
    /// Day of the occurrence.
    pub date: jiff::civil::Date,
    /// Time of the occurrence.
    pub time: thyme_model::ClockTime,
}

/// An action on a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Close the task; a recurring task moves to its next occurrence.
    Close {
        /// Provider id.
        native_id: String,
        /// The occurrence it is for.
        occurrence: Option<Due>,
    },
    /// Move the due date.
    Reschedule {
        /// Provider id.
        native_id: String,
        /// New due.
        due: Due,
    },
}

impl Action {
    /// The provider id of the task it changes.
    pub fn native_id(&self) -> &str {
        match self {
            Self::Close { native_id, .. } | Self::Reschedule { native_id, .. } => native_id,
        }
    }
}

/// Provider errors. Messages never contain secrets or URLs.
#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    /// The credential is missing or rejected.
    #[error("credential rejected or missing")]
    Unauthorized,
    /// The network failed.
    #[error("network: {0}")]
    Network(String),
    /// Unexpected HTTP status.
    #[error("http status {0}")]
    Http(u16),
    /// Rate limited.
    #[error("rate limited")]
    RateLimited,
    /// The response could not be parsed.
    #[error("parse: {0}")]
    Parse(String),
    /// The provider rejected a command.
    #[error("rejected: {0}")]
    Rejected(String),
    /// The provider cannot do this.
    #[error("unsupported: {0}")]
    Unsupported(&'static str),
    /// The secret store failed.
    #[error(transparent)]
    Secret(#[from] thyme_auth::SecretError),
}

/// Every provider.
#[derive(Debug)]
pub enum AnyProvider {
    /// Todoist.
    Todoist(todoist::TodoistProvider),
    /// ICS URL.
    Ics(ics::IcsProvider),
    /// CalDAV server.
    Caldav(Box<caldav::CaldavProvider>),
    /// Demo fixtures.
    Demo(demo::DemoProvider),
}

impl ProviderError {
    /// Whether an action that failed like this certainly changed nothing.
    /// After any other error it may have been carried out.
    pub fn is_refusal(&self) -> bool {
        matches!(
            self,
            Self::Rejected(_) | Self::Unsupported(_) | Self::Secret(_)
        )
    }
}

impl AnyProvider {
    /// Account id.
    pub fn account(&self) -> &str {
        match self {
            Self::Todoist(p) => p.account(),
            Self::Ics(p) => p.account(),
            Self::Caldav(p) => p.account(),
            Self::Demo(p) => p.account(),
        }
    }

    /// Fetch changes.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn sync(&mut self, ctx: &SyncContext) -> Result<Delta, ProviderError> {
        match self {
            Self::Todoist(p) => p.sync(ctx).await,
            Self::Ics(p) => p.sync(ctx).await,
            Self::Caldav(p) => p.sync(ctx).await,
            Self::Demo(p) => Ok(p.sync(ctx)),
        }
    }

    /// Perform an action on a task of this account.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn act(&mut self, action: &Action, tz: &TimeZone) -> Result<(), ProviderError> {
        match self {
            Self::Todoist(p) => p.act(action, tz).await,
            Self::Ics(_) | Self::Caldav(_) => {
                Err(ProviderError::Unsupported("calendars are read-only"))
            }
            Self::Demo(p) => p.act(action),
        }
    }
}
