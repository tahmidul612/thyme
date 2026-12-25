//! Todoist over the unified API v1 with a personal token.
//!
//! - Reads: `POST /api/v1/sync` with `sync_token` (`*` for a full sync) and
//!   `resource_types=["items","projects","user"]`. The sync token lives in memory,
//!   so each daemon start does one full sync.
//! - Writes: sync `commands` (`item_close`, `item_update`), which are
//!   idempotent by uuid and report per-command `sync_status`.
//! - `item_close` on a recurring task schedules its next occurrence (API
//!   docs), which is how catch-up advances missed routine items.
//! - Rescheduling a recurring task is refused: the docs do not say whether a
//!   due update keeps the recurrence, and losing it would be destructive.

use std::collections::HashMap;

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde::Deserialize;
use serde_json::json;
use thyme_auth::Secret;
use thyme_model::domain::global_id;
use thyme_model::{Due, Task};

use crate::net::{client, net_err, status_err};
use crate::{Action, Delta, ProviderError, SyncContext, TaskDelta};

/// Production API base.
pub const API_BASE: &str = "https://api.todoist.com/api/v1";

/// Todoist provider for one account.
#[derive(Debug)]
pub struct TodoistProvider {
    account: String,
    base: String,
    token: Secret,
    http: reqwest::Client,
    sync_token: Option<String>,
    projects: HashMap<String, String>,
    // The account's own user id.
    user: Option<String>,
    // Recurring flag per native id, to refuse destructive reschedules.
    recurring: HashMap<String, bool>,
}

#[derive(Debug, Deserialize)]
struct SyncResponse {
    sync_token: String,
    #[serde(default)]
    full_sync: bool,
    // Read one by one, so an odd item doesn't fail the sync. Projects stay
    // strict: the lock-screen exclusions match on their names.
    #[serde(default)]
    items: Vec<serde_json::Value>,
    #[serde(default)]
    projects: Vec<RawProject>,
    // Only the id is read; it comes with the profile.
    #[serde(default, deserialize_with = "or_none")]
    user: Option<RawUser>,
    #[serde(default)]
    sync_status: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Deserialize)]
struct RawProject {
    id: String,
    name: String,
    #[serde(default)]
    is_deleted: bool,
}

#[derive(Debug, Deserialize)]
struct RawUser {
    id: String,
}

#[derive(Debug, Deserialize)]
struct RawDue {
    date: String,
    #[serde(default, deserialize_with = "or_none")]
    timezone: Option<String>,
    #[serde(default, deserialize_with = "or_none")]
    string: Option<String>,
    #[serde(default)]
    is_recurring: bool,
}

#[derive(Debug, Deserialize)]
struct RawDuration {
    amount: u32,
    unit: String,
}

#[derive(Debug, Deserialize)]
struct RawDeadline {
    date: String,
}

/// An active item. A missing or null field has its default. An odd
/// priority, duration, deadline, zone or due text is dropped, because the task
/// is still right without it, and an odd assignee is someone else. Anything
/// else odd refuses the item: a wrong due date misleads,
/// and labels and projects decide what the lock screen hides.
#[derive(Debug, Deserialize)]
struct RawItem {
    id: String,
    content: String,
    #[serde(default)]
    project_id: Option<String>,
    #[serde(default)]
    labels: Option<Vec<String>>,
    /// Who does it, in a shared project; null or empty for nobody.
    #[serde(default)]
    responsible_uid: serde_json::Value,
    #[serde(default, deserialize_with = "or_none")]
    priority: Option<i64>,
    #[serde(default)]
    due: Option<RawDue>,
    #[serde(default, deserialize_with = "or_none")]
    deadline: Option<RawDeadline>,
    #[serde(default, deserialize_with = "or_none")]
    duration: Option<RawDuration>,
}

/// `None` for a value of the wrong shape.
fn or_none<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(d)?;
    Ok(serde_json::from_value(value).ok())
}

/// One entry of `items`.
enum Item {
    Active(Box<RawItem>),
    /// Completed or deleted; holds the id.
    Gone(String),
    Unreadable,
}

impl Item {
    fn read(value: serde_json::Value) -> Self {
        let flag = |name| match value.get(name) {
            None | Some(serde_json::Value::Null) => Some(false),
            Some(v) => v.as_bool(),
        };
        let (Some(checked), Some(deleted)) = (flag("checked"), flag("is_deleted")) else {
            return Self::Unreadable;
        };
        if checked || deleted {
            return match value.get("id").and_then(|id| id.as_str()) {
                Some(id) => Self::Gone(id.to_owned()),
                None => Self::Unreadable,
            };
        }
        serde_json::from_value(value).map_or(Self::Unreadable, |item| Self::Active(Box::new(item)))
    }
}

/// Parse a Todoist due date: `YYYY-MM-DD` (all day), a floating
/// `YYYY-MM-DDTHH:MM:SS[.ffffff]` (local wall time), or a UTC `…Z`.
pub fn parse_due(date: &str, tz: &TimeZone) -> Option<Due> {
    if date.len() == 10 {
        return date.parse::<Date>().ok().map(Due::Date);
    }
    if date.ends_with('Z') {
        return date.parse::<Timestamp>().ok().map(Due::At);
    }
    let dt: DateTime = date.parse().ok()?;
    dt.to_zoned_datetime(tz.clone())
        .ok()
        .map(|z| Due::At(z.timestamp()))
}

impl RawItem {
    fn into_task(
        self,
        account: &str,
        user: Option<&str>,
        projects: &HashMap<String, String>,
        tz: &TimeZone,
    ) -> Task {
        let (due, recurring, recurrence, due_zone) = match self.due {
            Some(d) => {
                // Only a fixed date ends in "Z"; Todoist sends its zone too.
                let fixed = d.date.ends_with('Z') || d.timezone.is_some();
                let due_zone =
                    fixed.then(|| d.timezone.clone().unwrap_or_else(|| "UTC".to_owned()));
                let tz = d
                    .timezone
                    .as_deref()
                    .and_then(|n| TimeZone::get(n).ok())
                    .unwrap_or_else(|| tz.clone());
                (parse_due(&d.date, &tz), d.is_recurring, d.string, due_zone)
            }
            None => (None, false, None, None),
        };
        let duration_min = self.duration.and_then(|d| match d.unit.as_str() {
            "minute" => Some(d.amount),
            _ => None,
        });
        Task {
            id: global_id(account, &self.id),
            account: account.to_owned(),
            native_id: self.id,
            title: self.content,
            project: self
                .project_id
                .as_ref()
                .and_then(|p| projects.get(p).cloned()),
            project_id: self.project_id,
            // Unless it is clearly us, any assignee counts as another.
            assigned_to_other: match &self.responsible_uid {
                serde_json::Value::Null => false,
                serde_json::Value::String(id) => !id.is_empty() && user != Some(id),
                _ => true,
            },
            labels: self.labels.unwrap_or_default(),
            // API priority 4 is the most urgent (p1 in the apps).
            priority: match self.priority {
                Some(4..) => 1,
                Some(3) => 2,
                Some(2) => 3,
                _ => 4,
            },
            due,
            deadline: self.deadline.and_then(|d| d.date.get(..10)?.parse().ok()),
            duration_min,
            recurring,
            recurrence: if recurring { recurrence } else { None },
            due_zone,
        }
    }
}

impl TodoistProvider {
    /// Provider against the production API.
    ///
    /// # Errors
    /// Fails if the HTTP client cannot be built.
    pub fn new(account: impl Into<String>, token: Secret) -> Result<Self, ProviderError> {
        Self::with_base(account, token, API_BASE)
    }

    /// Provider against another base URL (tests).
    ///
    /// # Errors
    /// Fails if the HTTP client cannot be built.
    pub fn with_base(
        account: impl Into<String>,
        token: Secret,
        base: impl Into<String>,
    ) -> Result<Self, ProviderError> {
        let base: String = base.into();
        // Plain http only for a local test server.
        let https_only = base.starts_with("https://");
        Ok(Self {
            account: account.into(),
            http: client(https_only)?,
            base,
            token,
            sync_token: None,
            projects: HashMap::new(),
            user: None,
            recurring: HashMap::new(),
        })
    }

    /// Account id.
    pub fn account(&self) -> &str {
        &self.account
    }

    async fn post_sync(&self, form: &[(&str, String)]) -> Result<SyncResponse, ProviderError> {
        let resp = self
            .http
            .post(format!("{}/sync", self.base))
            .bearer_auth(self.token.expose())
            .form(form)
            .send()
            .await
            .map_err(net_err)?;
        if !resp.status().is_success() {
            return Err(status_err(resp.status()));
        }
        resp.json::<SyncResponse>()
            .await
            .map_err(|e| ProviderError::Parse(e.without_url().to_string()))
    }

    async fn fetch(&self, sync_token: &str) -> Result<SyncResponse, ProviderError> {
        self.post_sync(&[
            ("sync_token", sync_token.to_owned()),
            (
                "resource_types",
                r#"["items","projects","user"]"#.to_owned(),
            ),
        ])
        .await
    }

    /// Incremental sync; the first call is a full sync, and so is the retry
    /// when Todoist refuses the sync token.
    ///
    /// # Errors
    /// See [`ProviderError`].
    pub async fn sync(&mut self, ctx: &SyncContext) -> Result<Delta, ProviderError> {
        let resp = match &self.sync_token {
            None => self.fetch("*").await?,
            Some(token) => match self.fetch(token).await {
                // The docs give no error for a stale token, only 400 for a
                // bad request. Forget the token and ask for everything once.
                // Auth, rate-limit and server errors keep it.
                Err(ProviderError::Http(400)) => {
                    tracing::warn!(account = %self.account, "sync token refused; starting a full sync");
                    self.sync_token = None;
                    self.fetch("*").await?
                }
                other => other?,
            },
        };
        let mut active = Vec::new();
        let mut gone = Vec::new();
        let mut unreadable = 0usize;
        let mut skipped = Vec::new();
        for value in resp.items {
            // The id is safe to log; the error text could quote the title.
            let id = value.get("id").and_then(|id| id.as_str());
            let id = id.map(str::to_owned);
            match Item::read(value) {
                Item::Active(item) => active.push(item),
                Item::Gone(id) => gone.push(id),
                Item::Unreadable => {
                    unreadable += 1;
                    let short = id
                        .as_deref()
                        .map(|id| id.chars().take(40).collect::<String>());
                    tracing::debug!(account = %self.account, id = ?short, "skipped an unreadable item");
                    skipped.extend(id.map(|id| global_id(&self.account, &id)));
                }
            }
        }
        if unreadable > 0 {
            // After a full sync the skipped tasks are missing from the views.
            tracing::warn!(
                account = %self.account,
                skipped = unreadable,
                read = active.len(),
                full_sync = resp.full_sync,
                "skipped unreadable Todoist items"
            );
            if resp.full_sync && active.is_empty() {
                return Err(ProviderError::Parse("no readable items".to_owned()));
            }
        }
        if resp.full_sync {
            self.projects.clear();
            self.recurring.clear();
        }
        if let Some(user) = resp.user {
            self.user = Some(user.id);
        }
        if resp.full_sync && self.user.is_none() {
            // Every assigned task then counts as someone else's and is hidden.
            tracing::warn!(account = %self.account, "Todoist did not say who the user is; assigned tasks can't be told apart");
        }
        let renamed = resp.full_sync || !resp.projects.is_empty();
        for p in resp.projects {
            if p.is_deleted {
                self.projects.remove(&p.id);
            } else {
                self.projects.insert(p.id, p.name);
            }
        }
        let mut remove = Vec::new();
        for id in gone {
            self.recurring.remove(&id);
            remove.push(global_id(&self.account, &id));
        }
        let mut upsert = Vec::new();
        for item in active {
            let task = item.into_task(&self.account, self.user.as_deref(), &self.projects, &ctx.tz);
            self.recurring
                .insert(task.native_id.clone(), task.recurring);
            upsert.push(task);
        }
        self.sync_token = Some(resp.sync_token);
        let tasks = if resp.full_sync {
            TaskDelta::Full(upsert)
        } else {
            TaskDelta::Partial { upsert, remove }
        };
        Ok(Delta {
            tasks: Some(tasks),
            events: None,
            done: Vec::new(),
            skipped,
            projects: renamed.then(|| self.projects.clone()),
        })
    }

    /// Close or reschedule a task.
    ///
    /// # Errors
    /// [`ProviderError::Unsupported`] for rescheduling a recurring task;
    /// [`ProviderError::Rejected`] when the command fails.
    pub async fn act(&mut self, action: &Action, tz: &TimeZone) -> Result<(), ProviderError> {
        let uuid = uuid::Uuid::new_v4().to_string();
        let command = match action {
            Action::Close { native_id } => {
                json!({"type": "item_close", "uuid": uuid, "args": {"id": native_id}})
            }
            Action::Reschedule {
                native_id,
                due,
                zone,
            } => {
                if self.recurring.get(native_id).copied().unwrap_or(false) {
                    return Err(ProviderError::Unsupported(
                        "rescheduling a recurring Todoist task could drop its recurrence",
                    ));
                }
                let due = match (due, zone) {
                    (Due::Date(d), _) => json!({"date": d.to_string()}),
                    // Fixed: UTC, with its zone.
                    (Due::At(ts), Some(zone)) => {
                        json!({"date": ts.to_string(), "timezone": zone})
                    }
                    // Floating: local wall time, as the apps create it.
                    (Due::At(ts), None) => {
                        let local = ZonedDateTime::new(*ts, tz.clone()).datetime();
                        json!({"date": local.strftime("%Y-%m-%dT%H:%M:%S").to_string()})
                    }
                };
                json!({"type": "item_update", "uuid": uuid, "args": {"id": native_id, "due": due}})
            }
        };
        let resp = self
            .post_sync(&[("commands", json!([command]).to_string())])
            .await?;
        match resp.sync_status.get(&uuid) {
            Some(serde_json::Value::String(s)) if s == "ok" => Ok(()),
            Some(other) => Err(ProviderError::Rejected(
                other
                    .get("error")
                    .and_then(|e| e.as_str())
                    .unwrap_or("command failed")
                    .to_owned(),
            )),
            None => Err(ProviderError::Parse("no sync_status".to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_day_floating_and_utc_dues() {
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        assert_eq!(
            parse_due("2026-11-27", &tz),
            Some(Due::Date(jiff::civil::date(2026, 11, 27)))
        );
        let floating = parse_due("2026-11-27T08:00:00.000000", &tz).unwrap();
        assert_eq!(
            floating,
            Due::At("2026-11-27T07:00:00Z".parse().unwrap()),
            "floating time is local wall time"
        );
        assert_eq!(
            parse_due("2026-11-27T13:00:00.000000Z", &tz),
            Some(Due::At("2026-11-27T13:00:00Z".parse().unwrap()))
        );
        assert_eq!(parse_due("garbage", &tz), None);
    }

    #[test]
    fn maps_api_priority_to_user_facing_numbers() {
        let tz = TimeZone::UTC;
        let raw: RawItem =
            serde_json::from_str(r#"{"id":"1","content":"x","priority":4}"#).unwrap();
        assert_eq!(raw.into_task("a", None, &HashMap::new(), &tz).priority, 1);
        let raw: RawItem =
            serde_json::from_str(r#"{"id":"1","content":"x","priority":1}"#).unwrap();
        assert_eq!(raw.into_task("a", None, &HashMap::new(), &tz).priority, 4);
    }
}
