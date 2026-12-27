use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::future::Future;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp};
use thyme_auth::{AnyStore, Secret, SecretError, SecretKey, SecretStore};
use thyme_model::clock::plus;
use thyme_model::config::{AccountConfig, AccountKind, Config, DEFAULT_OPEN_WITH};
use thyme_model::ids::PAYLOAD_VERSION;
use thyme_model::views::RoutineState;
use thyme_model::views::{
    AccountStatus, LearningStatus, LockSnapshot, LockState, Status, SyncInfo, SyncState,
};
use thyme_model::{ClockTime, Due, Event, Task};
use thyme_providers::caldav::CaldavProvider;
use thyme_providers::demo::{DEMO_ACCOUNT, DemoProvider};
use thyme_providers::ics::IcsProvider;
use thyme_providers::todoist::TodoistProvider;
use thyme_providers::{Action, AnyProvider, Delta, ProviderError, SyncContext, TaskDelta};
use thyme_rank::LearnedModel;
use thyme_routine::DoneOccurrence;
use tokio::sync::{Notify, mpsc, watch};

use crate::dedupe::{Source, dedupe, detect_mirrors};
use crate::hidden::{HiddenProjects, ProjectNames};
use crate::learning::Learning;
use crate::lockctl::{LockControl, Switch, next_occurrence};
use crate::nudges::{
    Batch, Feedback, NudgeAction, NudgeInput, Nudger, Op, event_on_lock, still_applies,
    task_on_lock,
};
use crate::review::{Coverage, is_movable, moved_to_today};
use crate::sanitize::{clean, sanitize, to_bounded_json};
use crate::settings::{self, SettingsError, SettingsView};
use crate::store::{HealthRow, LogEntry, Store, StoreError};
use crate::views::{self, LockInput, Seen, ViewInput};

/// After this long without a good sync the data is stale, unless the
/// configured interval is longer.
const STALE_AFTER_MIN: i64 = 15;
/// Days of routine log kept.
const LOG_DAYS: i64 = 14;
/// Longest title kept from a provider, in characters. Titles are untrusted
/// and go into every payload.
const MAX_TITLE_CHARS: usize = 500;
/// How long a sync may run before the views are recomputed without it.
const SYNC_GRACE: Duration = Duration::from_secs(2);
/// Longest the scheduler sleeps without re-checking.
const MAX_SLEEP: Duration = Duration::from_mins(15);
/// Before an action, data older than this is synced again: it could be from
/// before the computer slept.
const ACT_ON_DATA_FROM: SignedDuration = SignedDuration::from_secs(10);
/// How long a `Settings1` call waits for the lock state right after the start.
/// Short of the 5 s after which the settings page gives up.
const LOCK_STATE_GRACE: Duration = Duration::from_secs(2);
/// How long [`Engine::calendars_json`] waits for an account to be connected:
/// the page asks right after it turned one on.
const CONNECT_WAIT: Duration = Duration::from_secs(4);
/// Longest a `CalDAV` server may take to list its calendars. Below the 25 s
/// after which D-Bus clients give up.
const CALENDARS_WAIT: Duration = Duration::from_secs(20);
/// Most project or label names offered on the settings page.
const MAX_NAMES: usize = 300;
/// Kv key of the lock control state.
const LOCK_KEY: &str = "lock_control";
/// Kv key of the projects that matched a hidden name.
const HIDDEN_KEY: &str = "hidden_projects";
/// Kv key of the ledger of sent nudges.
const NUDGES_KEY: &str = "nudges";
/// How long after the start nudges and the settings wait for the lock state.
const LOCK_STATE_WAIT: SignedDuration = SignedDuration::from_mins(1);
/// Kv key of the days the routine log covers.
const COVERAGE_KEY: &str = "log_coverage";

/// Engine errors surfaced to callers.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// A caller passed a bad argument.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
    /// The cache failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// A provider could not be built.
    #[error(transparent)]
    Provider(#[from] ProviderError),
}

/// The source of "now". Tests use a manual clock.
#[derive(Debug, Clone)]
pub enum Clock {
    /// Wall clock.
    System,
    /// Fixed, settable time.
    Manual(Arc<Mutex<Timestamp>>),
}

impl Clock {
    /// Current instant.
    pub fn now(&self) -> Timestamp {
        match self {
            Self::System => Timestamp::now(),
            Self::Manual(t) => *t.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }
}

/// Snooze presets of `Agenda1.Snooze`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnoozePreset {
    /// About three hours later today.
    LaterToday,
    /// Tomorrow.
    Tomorrow,
    /// Next Monday.
    NextWeek,
}

impl SnoozePreset {
    /// Parse a contract preset name.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "later_today" => Some(Self::LaterToday),
            "tomorrow" => Some(Self::Tomorrow),
            "next_week" => Some(Self::NextWeek),
            _ => None,
        }
    }
}

type ConnectFuture = Pin<Box<dyn Future<Output = Result<AnyStore, SecretError>> + Send>>;

/// Opens the secret store. The engine calls it again, before each
/// configure and each scheduled sync, for as long as it has no store, so
/// a Secret Service that starts after the daemon (as at login) is picked up.
#[derive(Clone)]
pub struct SecretConnector(Arc<dyn Fn() -> ConnectFuture + Send + Sync>);

impl SecretConnector {
    /// Wrap an async function that opens the store.
    pub fn new<F, Fut>(f: F) -> Self
    where
        F: Fn() -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<AnyStore, SecretError>> + Send + 'static,
    {
        Self(Arc::new(move || Box::pin(f())))
    }

    async fn connect(&self) -> Result<AnyStore, SecretError> {
        (self.0)().await
    }
}

impl std::fmt::Debug for SecretConnector {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretConnector")
    }
}

/// Engine options.
#[derive(Debug, Clone)]
pub struct EngineOptions {
    /// Serve demo data only.
    pub demo: bool,
    /// Config file to (re)load on `Refresh`.
    pub config_path: Option<PathBuf>,
    /// Cache database; in memory when `None`.
    pub cache_path: Option<PathBuf>,
    /// Learned ranking file; in memory when `None`.
    pub learned_path: Option<PathBuf>,
    /// Clock.
    pub clock: Clock,
    /// Todoist API base override (tests).
    pub todoist_base: Option<String>,
    /// Allow `http://` calendar URLs (tests).
    pub allow_http: bool,
    /// Override every account's `open_with` (tests).
    pub open_with_override: Option<String>,
    /// Opens the secret store when the engine has none: at the first
    /// configure and again until it succeeds.
    pub secret_connector: Option<SecretConnector>,
    /// The system time zone, re-read while running, for when the config sets
    /// none.
    pub system_zone: fn() -> TimeZone,
    /// Whether [`Engine::run`] will be told the lock state. Until it is, or
    /// for a minute at most, the settings count as locked.
    pub watches_lock: bool,
    /// Why the config file could not be read at start, if it could not. The
    /// engine then runs without accounts, says so, and keeps the cache.
    pub config_error: Option<String>,
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            demo: false,
            config_path: None,
            cache_path: None,
            learned_path: None,
            clock: Clock::System,
            todoist_base: None,
            allow_http: false,
            open_with_override: None,
            secret_connector: None,
            system_zone: TimeZone::system,
            watches_lock: false,
            config_error: None,
        }
    }
}

/// One connected account. Each provider has its own lock, so an action on
/// one account never waits for another account's download.
#[derive(Debug, Clone)]
struct Slot {
    account: AccountConfig,
    provider: Arc<tokio::sync::Mutex<Connection>>,
}

#[derive(Debug)]
struct Connection {
    provider: AnyProvider,
    /// When what we hold was last known to match the source; `None` before
    /// the first sync and after an action with an unknown outcome.
    synced: Option<Timestamp>,
}

/// How an action went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Acted {
    Done,
    /// Nothing was sent: the task is no longer what the action was meant for.
    Outdated,
    Failed,
    /// The account could not be reached.
    Unreachable,
}

#[derive(Debug, Clone)]
struct Health {
    kind: &'static str,
    name: String,
    state: SyncState,
    last_ok: Option<Timestamp>,
    message: Option<String>,
}

struct State {
    cfg: Config,
    tz: TimeZone,
    tasks: Vec<Task>,
    events: Vec<Event>,
    health: HashMap<String, Health>,
    log: Vec<LogEntry>,
    coverage: Coverage,
    // The projects of each account as last synced or cached.
    projects: ProjectNames,
    hidden: HiddenProjects,
    lock: LockControl,
    generation: u64,
    fingerprint: u64,
    store: Store,
    locked: Option<bool>,
    mirrors: HashSet<Source>,
    // Tasks our own actions removed, kept until the account syncs again so
    // lock-screen exclusions still apply to their done records.
    closed: Vec<Task>,
    // Accounts that currently have a provider.
    connected: HashSet<String>,
    // When the last sync round started; `None` asks for one now.
    last_sync: Option<Timestamp>,
    // Accounts whose cached tasks or events differ from memory.
    unsaved_tasks: HashSet<String>,
    unsaved_events: HashSet<String>,
    // Accounts whose cached tasks don't say which zone they were read in
    // (v0.1), so a later time in the next sync proves nothing.
    zone_unknown: HashSet<String>,
    // Why the config file is not in effect.
    config_error: Option<String>,
    // What a config that is already in use still asks of the providers.
    rebuild: Rebuild,
    learning: Learning,
    // When the session last became unlocked, or was first seen unlocked.
    unlocked_at: Option<Timestamp>,
    // Nudges wait until then for the lock state.
    nudges_from: Option<Timestamp>,
    // When the nudges need another look.
    nudge_wake: Option<Timestamp>,
}

/// What a config reload asks of the providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Rebuild {
    /// Nothing.
    No,
    /// Connect accounts that are new, changed or not connected.
    Missing,
    /// Everything: times already fetched were read in another zone.
    All,
}

/// The engine. Cheap to share behind an `Arc`.
pub struct Engine {
    state: Mutex<State>,
    providers: Mutex<Vec<Slot>>,
    changed: watch::Sender<u64>,
    refresh: Notify,
    // The next wake-up may be earlier than the scheduler thinks.
    replan: Notify,
    // The lock state was reported.
    lock_told: Notify,
    // Lock before `state`.
    nudges: Mutex<Nudges>,
    reconfigure: AtomicBool,
    configured: AtomicBool,
    opts: EngineOptions,
    secrets: tokio::sync::Mutex<Option<AnyStore>>,
}

/// The nudge planner and the way to the sender, once there is one.
struct Nudges {
    nudger: Nudger,
    out: Option<mpsc::UnboundedSender<Batch>>,
    // The meeting Do Not Disturb is held for.
    dnd: Option<String>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("demo", &self.opts.demo)
            .finish_non_exhaustive()
    }
}

fn zone(cfg: &Config, system: fn() -> TimeZone) -> TimeZone {
    cfg.general
        .timezone
        .as_deref()
        .and_then(|n| TimeZone::get(n).ok())
        .unwrap_or_else(system)
}

fn cap_title(t: &mut String) {
    if let Some((i, _)) = t.char_indices().nth(MAX_TITLE_CHARS) {
        t.truncate(i);
        t.push('…');
    }
}

fn local_date(ts: Timestamp, tz: &TimeZone) -> Date {
    ts.to_zoned_datetime(tz.clone()).date()
}

fn clock_of(ts: Timestamp, tz: &TimeZone) -> ClockTime {
    let t = ts.to_zoned_datetime(tz.clone()).time();
    ClockTime::new(t.hour(), t.minute()).unwrap_or(ClockTime(t))
}

fn error_state(e: &ProviderError) -> (SyncState, String) {
    match e {
        ProviderError::Unauthorized => (SyncState::NeedsSignin, "Sign-in needed".to_owned()),
        ProviderError::Secret(_) => (SyncState::SecretsLocked, "Keyring locked".to_owned()),
        // A calendar address that was reset answers 404 for good; only a new
        // address helps.
        ProviderError::Http(s @ (404 | 410)) => (
            SyncState::NeedsSignin,
            format!("Not found ({s}): check the address"),
        ),
        ProviderError::Network(_) => (SyncState::Offline, "Offline".to_owned()),
        ProviderError::RateLimited => (
            SyncState::Offline,
            "Rate limited, retrying later".to_owned(),
        ),
        // The server answered, but with nothing usable: not offline, and what
        // we show is the last good sync.
        other => (SyncState::Stale, format!("Sync failed ({other})")),
    }
}

impl State {
    /// The learned ranking, unless the config turns it off.
    fn model(&self) -> Option<&LearnedModel> {
        self.cfg.ranking.learn.then(|| self.learning.model())
    }

    /// Until when the lock state is still being waited for, if it is.
    fn lock_state_due(&self, now: Timestamp) -> Option<Timestamp> {
        self.nudges_from
            .filter(|t| now < *t && t.duration_since(now) <= LOCK_STATE_WAIT)
    }

    fn learning_status(&self) -> LearningStatus {
        LearningStatus {
            enabled: self.cfg.ranking.learn,
            active: self.model().is_some_and(LearnedModel::is_active),
            events: self.learning.model().events(),
        }
    }

    fn account_order(&self) -> Vec<&str> {
        self.cfg
            .accounts
            .iter()
            .map(|a| a.id.as_str())
            .chain([DEMO_ACCOUNT])
            .collect()
    }

    fn visible_events(&self) -> Vec<Event> {
        let off = |id: &str| {
            let account = self.cfg.account(id);
            account.is_some_and(|a| a.mirror_of_todoist || a.disabled)
        };
        let events = self.events.iter().filter(|e| !off(&e.account));
        dedupe(
            events.cloned().collect(),
            &self.mirrors,
            &self.account_order(),
        )
    }

    /// Someone else's task that the user doesn't want to see.
    fn is_theirs(&self, t: &Task) -> bool {
        t.assigned_to_other && !self.cfg.general.show_others_tasks
    }

    /// The tasks to show. Every view, notification and catch-up starts here.
    fn visible_tasks(&self) -> Cow<'_, [Task]> {
        if !self.tasks.iter().any(|t| self.is_theirs(t)) {
            return Cow::Borrowed(&self.tasks);
        }
        let shown = self.tasks.iter().filter(|t| !self.is_theirs(t));
        Cow::Owned(shown.cloned().collect())
    }

    /// The routine log without the tasks that are not shown.
    fn visible_log(&self) -> Cow<'_, [LogEntry]> {
        let all = self.tasks.iter().chain(&self.closed);
        let theirs: HashSet<&str> = all
            .filter(|t| self.is_theirs(t))
            .map(|t| t.id.as_str())
            .collect();
        if theirs.is_empty() {
            return Cow::Borrowed(&self.log);
        }
        let shown = self.log.iter();
        let shown = shown.filter(|e| !theirs.contains(e.task_id.as_str()));
        Cow::Owned(shown.cloned().collect())
    }

    fn done(&self) -> Vec<DoneOccurrence> {
        self.visible_log()
            .iter()
            .filter(|e| e.done)
            .map(|e| DoneOccurrence {
                task_id: e.task_id.clone(),
                title: e.title.clone(),
                date: e.date,
                time: e.time,
            })
            .collect()
    }

    fn sync_info(&self, now: Timestamp, demo: bool) -> SyncInfo {
        let config_error = self
            .config_error
            .as_ref()
            .map(|e| format!("Config file ignored, {e}"));
        if !demo && self.cfg.accounts.iter().all(|a| a.disabled) {
            return SyncInfo {
                state: SyncState::NeedsSignin,
                updated_min_ago: None,
                message: config_error
                    .or_else(|| Some("No accounts yet: run `thyme account add`".to_owned())),
            };
        }
        let rank = |s: SyncState| match s {
            SyncState::SecretsLocked => 4,
            SyncState::NeedsSignin => 3,
            SyncState::Offline => 2,
            SyncState::Stale => 1,
            SyncState::Ok => 0,
        };
        // The first of the worst in config order, so the message is stable.
        let worst = self
            .account_order()
            .into_iter()
            .rev()
            .filter_map(|id| self.health.get(id))
            .max_by_key(|h| rank(h.state));
        let oldest = self.health.values().map(|h| h.last_ok).min().flatten();
        let ago = oldest.map(|t| now.duration_since(t).as_mins().max(0));
        let mut state = worst.map_or(SyncState::Ok, |h| h.state);
        let mut message = worst.and_then(|h| h.message.clone());
        if state == SyncState::Ok
            && (oldest.is_none() || ago.is_some_and(|m| m > self.stale_after_min()))
        {
            state = SyncState::Stale;
            message = None;
        }
        SyncInfo {
            state,
            updated_min_ago: ago.and_then(|m| u64::try_from(m).ok()),
            message: message.or(config_error),
        }
    }

    fn stale_after_min(&self) -> i64 {
        let s = &self.cfg.sync;
        let longest = s.active_min.max(s.locked_min).max(s.fallback_min);
        STALE_AFTER_MIN.max(i64::from(longest) + 5)
    }

    fn interval(&self) -> SignedDuration {
        let mins = match self.locked {
            Some(true) => self.cfg.sync.locked_min,
            Some(false) => self.cfg.sync.active_min,
            None => self.cfg.sync.fallback_min,
        };
        SignedDuration::from_mins(i64::from(mins.max(1)))
    }

    /// When the next sync is due, from the last one and the current interval
    /// (so an unlock shortens the wait). A last sync in the future means the
    /// clock was set back; waiting for it could take hours.
    fn next_sync(&self, now: Timestamp) -> Timestamp {
        match self.last_sync {
            Some(last) if last <= now => plus(last, self.interval()),
            _ => now,
        }
    }

    fn enabled(&self, account: &str) -> bool {
        self.cfg.account(account).is_some_and(|a| !a.disabled)
    }

    /// Load cached tasks and events of enabled accounts for which `want` holds.
    fn load_cached(&mut self, want: impl Fn(&str) -> bool) {
        let read = |r: &StoreError| tracing::warn!(error = %r, "cache read failed");
        let tasks = self
            .store
            .load_tasks()
            .inspect_err(read)
            .unwrap_or_default();
        let events = self
            .store
            .load_events()
            .inspect_err(read)
            .unwrap_or_default();
        let ok = |a: &str| self.enabled(a) && want(a);
        let mut tasks: Vec<Task> = tasks.into_iter().filter(|t| ok(&t.account)).collect();
        let events: Vec<Event> = events.into_iter().filter(|e| ok(&e.account)).collect();
        let accounts: HashSet<String> = tasks.iter().map(|t| t.account.clone()).collect();
        for account in accounts {
            // Saved before the zone changed while we were not running.
            let saved = self.store.tasks_zone(&account).ok().flatten();
            let Some(from) = saved.and_then(|z| TimeZone::get(&z).ok()) else {
                self.zone_unknown.insert(account);
                continue;
            };
            if from != self.tz {
                for t in tasks.iter_mut().filter(|t| t.account == account) {
                    t.move_zone(&from, &self.tz);
                }
                self.unsaved_tasks.insert(account);
            }
        }
        for t in &tasks {
            if let (Some(id), Some(name)) = (&t.project_id, &t.project) {
                let names = self.projects.entry(t.account.clone()).or_default();
                names.insert(id.clone(), name.clone());
            }
        }
        self.tasks.extend(tasks);
        self.events.extend(events);
        self.find_mirrors();
        self.update_hidden();
    }

    /// Change the user's zone. Floating times keep their clock time, so they
    /// don't look rescheduled when they are next read in the new zone.
    fn set_zone(&mut self, tz: TimeZone) {
        for t in &mut self.tasks {
            t.move_zone(&self.tz, &tz);
            self.unsaved_tasks.insert(t.account.clone());
        }
        self.tz = tz;
    }

    /// Call after the config or a project's name changed.
    fn update_hidden(&mut self) {
        // With an unreadable config we don't know what is to be hidden.
        if self.config_error.is_some()
            || !self
                .hidden
                .update(&self.cfg.lock.hidden_projects, &self.projects)
        {
            return;
        }
        match serde_json::to_string(&self.hidden) {
            Ok(json) => {
                if let Err(e) = self.store.kv_set(HIDDEN_KEY, &json) {
                    tracing::warn!(error = %e, "could not save which projects are hidden");
                }
            }
            Err(e) => tracing::warn!(error = %e, "could not serialise the hidden projects"),
        }
    }

    /// Give the tasks we hold the current names of their projects; the lock
    /// screen hides by name.
    fn rename_projects(&mut self, account: &str, names: &HashMap<String, String>) {
        self.projects.insert(account.to_owned(), names.clone());
        self.update_hidden();
        for t in self.tasks.iter_mut().filter(|t| t.account == account) {
            if let Some(id) = &t.project_id
                && t.project.as_ref() != names.get(id)
            {
                t.project = names.get(id).cloned();
                self.unsaved_tasks.insert(account.to_owned());
            }
        }
    }

    fn set_due(&mut self, task_id: &str, due: Due) {
        if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            if matches!(due, Due::Date(_)) {
                t.due_zone = None;
            }
            t.due = Some(due);
        }
    }

    fn find_mirrors(&mut self) {
        let tasks: Vec<&Task> = self.tasks.iter().collect();
        self.mirrors = detect_mirrors(&self.events, &tasks);
    }

    /// Remember that the routine log covers `today`.
    fn note_coverage(&mut self, today: Date) {
        let keep_from = views::add_days(today, -LOG_DAYS);
        if self.coverage.note(today, keep_from)
            && let Ok(json) = serde_json::to_string(&self.coverage)
            && let Err(e) = self.store.kv_set(COVERAGE_KEY, &json)
        {
            tracing::warn!(error = %e, "could not save which days are logged");
        }
    }

    /// Forget routine log entries older than [`LOG_DAYS`].
    fn prune_log(&mut self, today: Date) {
        let Ok(since) = today.checked_sub(jiff::Span::new().days(LOG_DAYS)) else {
            return;
        };
        if self.log.iter().any(|e| e.date < since) {
            self.log.retain(|e| e.date >= since);
            if let Err(e) = self.store.prune_log(since) {
                tracing::warn!(error = %e, "routine log cleanup failed");
            }
        }
    }

    /// Whether a done record may show on the lock screen. Its task may be
    /// gone (the last occurrence of a series) and the record does not say
    /// which project it was in, so with hidden projects an unknown task
    /// stays hidden, as does one whose account was removed.
    fn done_lock_visible(&self, task_id: &str, demo: bool) -> bool {
        if let Some(t) = self
            .tasks
            .iter()
            .chain(&self.closed)
            .find(|t| t.id == task_id)
        {
            return task_on_lock(&self.cfg, &self.hidden, t);
        }
        let account = task_id.rsplit_once(':').map_or("", |(a, _)| a);
        self.cfg.lock.hidden_projects.is_empty()
            && (demo || self.cfg.account(account).is_some_and(|a| !a.lock_hidden))
    }

    fn persist_lock(&self) {
        match serde_json::to_string(&self.lock) {
            Ok(json) => {
                if let Err(e) = self.store.kv_set(LOCK_KEY, &json) {
                    tracing::warn!(error = %e, "could not persist lock control");
                }
            }
            Err(e) => tracing::warn!(error = %e, "could not serialise lock control"),
        }
    }

    fn log(&mut self, entry: LogEntry) {
        if let Err(e) = self.store.log_routine(&entry) {
            tracing::warn!(error = %e, "routine log write failed");
        }
        match self
            .log
            .iter_mut()
            .find(|x| x.task_id == entry.task_id && x.date == entry.date && x.time == entry.time)
        {
            Some(x) => x.done |= entry.done,
            None => self.log.push(entry),
        }
    }

    /// A routine task whose due moved forward was completed (or caught up).
    /// One that is gone was more likely deleted.
    fn detect_done(&mut self, old: &Task, new: &Task, now: Timestamp) {
        if !old.recurring || !thyme_routine::is_routine_task(old, &self.cfg.routine) {
            return;
        }
        if self.is_theirs(new) || self.zone_unknown.contains(&old.account) {
            return;
        }
        let Some(Due::At(old_ts)) = old.due else {
            return;
        };
        let advanced = match &new.due {
            Some(Due::At(n)) => *n > old_ts,
            Some(Due::Date(d)) => *d > local_date(old_ts, &self.tz),
            None => false,
        };
        // A due that moves forward is a completion elsewhere, or a postpone;
        // the sync data cannot tell them apart. Postponing usually happens
        // ahead of time, so only count it as done from an hour before its
        // time on (a postpone after that is still logged as done: see the
        // engine notes).
        let near = now >= thyme_model::clock::minus(old_ts, SignedDuration::from_hours(1));
        if advanced && near && local_date(old_ts, &self.tz) == local_date(now, &self.tz) {
            let entry = LogEntry {
                task_id: old.id.clone(),
                date: local_date(old_ts, &self.tz),
                time: clock_of(old_ts, &self.tz),
                title: old.title.clone(),
                done: true,
            };
            self.log(entry);
        }
    }

    fn apply(&mut self, account: &str, result: Result<Delta, ProviderError>, now: Timestamp) {
        let Some(h) = self.health.get_mut(account) else {
            return;
        };
        match result {
            Ok(delta) => {
                h.state = SyncState::Ok;
                self.closed.retain(|t| t.account != account);
                h.last_ok = Some(now);
                h.message = None;
                if let Some(names) = &delta.projects {
                    self.rename_projects(account, names);
                }
                if let Some(td) = delta.tasks {
                    self.note_coverage(local_date(now, &self.tz));
                    self.apply_tasks(account, td, &delta.skipped, now);
                    self.zone_unknown.remove(account);
                }
                if let Some(mut events) = delta.events {
                    for e in &mut events {
                        cap_title(&mut e.title);
                    }
                    let same = self
                        .events
                        .iter()
                        .filter(|e| e.account == account)
                        .eq(events.iter());
                    if !same {
                        self.unsaved_events.insert(account.to_owned());
                    }
                    if self.unsaved_events.contains(account) {
                        match self.store.replace_events(account, &events) {
                            Ok(()) => {
                                self.unsaved_events.remove(account);
                            }
                            Err(e) => tracing::warn!(error = %e, "event cache write failed"),
                        }
                    }
                    if !same {
                        self.events.retain(|e| e.account != account);
                        self.events.extend(events);
                    }
                }
                for d in delta.done {
                    self.log(LogEntry {
                        task_id: d.task_id,
                        date: d.date,
                        time: d.time,
                        title: d.title,
                        done: true,
                    });
                }
                self.find_mirrors();
            }
            Err(e) => {
                let (state, message) = error_state(&e);
                tracing::warn!(account, error = %e, "sync failed");
                h.state = state;
                h.message = Some(message);
            }
        }
        if let Some(h) = self.health.get(account) {
            let row = HealthRow {
                account: account.to_owned(),
                state: h.state,
                last_ok: h.last_ok,
            };
            if let Err(e) = self.store.save_health(&row) {
                tracing::warn!(error = %e, "health write failed");
            }
        }
    }

    /// `skipped` tasks were sent but could not be read: they keep the last
    /// version we have.
    fn apply_tasks(&mut self, account: &str, delta: TaskDelta, skipped: &[String], now: Timestamp) {
        let old: HashMap<String, Task> = self
            .tasks
            .iter()
            .filter(|t| t.account == account)
            .map(|t| (t.id.clone(), t.clone()))
            .collect();
        let before: Vec<Task> = self
            .tasks
            .iter()
            .filter(|t| t.account == account)
            .cloned()
            .collect();
        match delta {
            TaskDelta::Full(mut new) => {
                for t in &mut new {
                    cap_title(&mut t.title);
                }
                new.extend(before.iter().filter(|t| skipped.contains(&t.id)).cloned());
                let new_ids: HashMap<&str, &Task> =
                    new.iter().map(|t| (t.id.as_str(), t)).collect();
                for (id, o) in &old {
                    if let Some(t) = new_ids.get(id.as_str()) {
                        self.detect_done(o, t, now);
                    }
                }
                self.tasks.retain(|t| t.account != account);
                self.tasks.extend(new);
            }
            TaskDelta::Partial { mut upsert, remove } => {
                for t in &mut upsert {
                    cap_title(&mut t.title);
                }
                for t in &upsert {
                    if let Some(o) = old.get(&t.id) {
                        self.detect_done(o, t, now);
                    }
                }
                let ids: HashSet<String> =
                    upsert.iter().map(|t| t.id.clone()).chain(remove).collect();
                self.tasks.retain(|t| !ids.contains(&t.id));
                self.tasks.extend(upsert);
            }
        }
        let mine = self.tasks.iter().filter(|t| t.account == account);
        if self.unsaved_tasks.contains(account) || !mine.eq(before.iter()) {
            self.save_tasks(account);
        }
    }

    /// Write the tasks of `account` to the cache; a later sync tries again if
    /// that fails.
    fn save_tasks(&mut self, account: &str) {
        let mine: Vec<&Task> = self.tasks.iter().filter(|t| t.account == account).collect();
        match self
            .store
            .replace_tasks(account, &mine, self.tz.iana_name())
        {
            Ok(()) => {
                self.unsaved_tasks.remove(account);
            }
            Err(e) => {
                self.unsaved_tasks.insert(account.to_owned());
                tracing::warn!(error = %e, "task cache write failed");
            }
        }
    }
}

impl Engine {
    /// Build an engine. Call [`Engine::configure`] before serving.
    ///
    /// # Errors
    /// Cache failures.
    pub fn new(
        cfg: Config,
        opts: EngineOptions,
        secrets: Option<AnyStore>,
    ) -> Result<Arc<Self>, EngineError> {
        let store = match (&opts.cache_path, opts.demo) {
            (Some(p), false) => Store::open_or_recover(p)?,
            _ => Store::in_memory()?,
        };
        let now = opts.clock.now();
        let tz = zone(&cfg, opts.system_zone);
        let since = local_date(now, &tz)
            .checked_sub(jiff::Span::new().days(LOG_DAYS))
            .unwrap_or(local_date(now, &tz));
        let _ = store.prune_log(since);
        let log = store.routine_log_since(since).unwrap_or_default();
        let lock = store
            .kv_get(LOCK_KEY)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let nudger = Nudger::load(store.kv_get(NUDGES_KEY).ok().flatten().as_deref());
        let coverage = store
            .kv_get(COVERAGE_KEY)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_else(|| Coverage::from_log(log.iter().map(|e| e.date)));
        let hidden = store
            .kv_get(HIDDEN_KEY)
            .ok()
            .flatten()
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default();
        let health_rows: HashMap<String, HealthRow> = store
            .load_health()
            .unwrap_or_default()
            .into_iter()
            .map(|h| (h.account.clone(), h))
            .collect();
        let state = State {
            cfg,
            tz,
            tasks: Vec::new(),
            events: Vec::new(),
            health: HashMap::new(),
            log,
            coverage,
            projects: ProjectNames::new(),
            hidden,
            lock,
            generation: 1,
            fingerprint: 0,
            store,
            locked: None,
            mirrors: HashSet::new(),
            closed: Vec::new(),
            connected: HashSet::new(),
            last_sync: None,
            unsaved_tasks: HashSet::new(),
            unsaved_events: HashSet::new(),
            zone_unknown: HashSet::new(),
            config_error: opts.config_error.clone(),
            rebuild: Rebuild::No,
            learning: Learning::load(opts.learned_path.clone().filter(|_| !opts.demo)),
            unlocked_at: None,
            nudges_from: opts
                .watches_lock
                .then(|| plus(opts.clock.now(), LOCK_STATE_WAIT)),
            nudge_wake: None,
        };
        let engine = Arc::new(Self {
            state: Mutex::new(state),
            providers: Mutex::new(Vec::new()),
            changed: watch::channel(1).0,
            refresh: Notify::new(),
            replan: Notify::new(),
            lock_told: Notify::new(),
            nudges: Mutex::new(Nudges {
                nudger,
                out: None,
                dnd: None,
            }),
            reconfigure: AtomicBool::new(false),
            configured: AtomicBool::new(false),
            opts,
            secrets: tokio::sync::Mutex::new(secrets),
        });
        {
            let mut st = engine.st();
            st.load_cached(|_| true);
            let accounts = st.cfg.accounts.clone();
            for a in accounts.iter().filter(|a| !a.disabled) {
                let prev = health_rows.get(&a.id);
                st.health.insert(
                    a.id.clone(),
                    Health {
                        kind: a.kind.as_str(),
                        name: a.name.clone(),
                        state: prev.map_or(SyncState::Stale, |h| h.state),
                        last_ok: prev.and_then(|h| h.last_ok),
                        message: None,
                    },
                );
            }
        }
        Ok(engine)
    }

    fn st(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn slots(&self) -> MutexGuard<'_, Vec<Slot>> {
        self.providers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) -> Timestamp {
        self.opts.clock.now()
    }

    /// Whether this engine serves demo data.
    pub fn is_demo(&self) -> bool {
        self.opts.demo
    }

    /// Subscribe to generation changes.
    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// Build providers from the config and secrets. Accounts that are already
    /// connected and unchanged keep their provider. [`Engine::run`] calls
    /// this first if nobody has.
    ///
    /// # Errors
    /// Only if the HTTP client cannot be built.
    pub async fn configure(&self) -> Result<(), EngineError> {
        self.configure_with(false).await
    }

    /// [`Engine::configure`]; `all` also replaces connected providers.
    #[expect(clippy::too_many_lines, reason = "one pass over the accounts")]
    async fn configure_with(&self, all: bool) -> Result<(), EngineError> {
        self.configured.store(true, Ordering::Release);
        let now = self.now();
        let (accounts, tz) = {
            let st = self.st();
            (st.cfg.accounts.clone(), st.tz.clone())
        };
        let slot = |account: AccountConfig, p: AnyProvider| Slot {
            account,
            provider: Arc::new(tokio::sync::Mutex::new(Connection {
                provider: p,
                synced: None,
            })),
        };
        let mut providers: Vec<Slot> = Vec::new();
        let mut health: HashMap<String, Health> = HashMap::new();
        if self.opts.demo {
            let demo = DemoProvider::new(local_date(now, &tz), &tz)?;
            providers.push(slot(demo_account(), AnyProvider::Demo(demo)));
            health.insert(
                DEMO_ACCOUNT.to_owned(),
                Health {
                    kind: "demo",
                    name: "Demo".to_owned(),
                    state: SyncState::Ok,
                    last_ok: None,
                    message: None,
                },
            );
        } else {
            let current = self.slots().clone();
            let mut secrets = self.secrets.lock().await;
            let mut broken = false;
            let unavailable = if accounts.iter().any(|a| !a.disabled) {
                self.open_secret_store(&mut secrets).await
            } else {
                None
            };
            for a in accounts.iter().filter(|a| !a.disabled) {
                let mut h = {
                    let st = self.st();
                    st.health.get(&a.id).cloned().unwrap_or(Health {
                        kind: a.kind.as_str(),
                        name: a.name.clone(),
                        state: SyncState::Stale,
                        last_ok: None,
                        message: None,
                    })
                };
                h.name.clone_from(&a.name);
                let existing = current.iter().find(|s| s.account == *a);
                if let Some(s) = existing
                    && !all
                    && h.state != SyncState::NeedsSignin
                {
                    providers.push(s.clone());
                    health.insert(a.id.clone(), h);
                    continue;
                }
                let secret = match secrets.as_ref() {
                    Some(s) => s.get(&SecretKey::new(&a.id)).await,
                    None => Err(match &unavailable {
                        Some(reason) => SecretError::Unavailable(reason.clone()),
                        None => SecretError::FallbackUnavailable,
                    }),
                };
                match secret {
                    Ok(Some(secret)) if !secret.is_empty() => {
                        providers.push(slot(a.clone(), self.provider(a, secret)?));
                    }
                    Err(SecretError::NotText) => {
                        h.state = SyncState::NeedsSignin;
                        h.message = Some(format!("The secret stored for {} is not text", a.id));
                    }
                    Ok(_) => {
                        h.state = SyncState::NeedsSignin;
                        h.message = Some(format!("No secret stored for {}", a.id));
                    }
                    Err(e) => {
                        tracing::warn!(account = %a.id, error = %e, "secret unavailable");
                        broken |= !matches!(e, SecretError::Locked);
                        // It has worked with the secret it holds.
                        if let Some(s) = existing {
                            providers.push(s.clone());
                            health.insert(a.id.clone(), h);
                            continue;
                        }
                        h.state = SyncState::SecretsLocked;
                        let what = if matches!(e, SecretError::Locked) {
                            "locked"
                        } else {
                            "unavailable"
                        };
                        h.message = Some(format!("Keyring {what}"));
                    }
                }
                health.insert(a.id.clone(), h);
            }
            // The service went away (it restarted, say): open a new session
            // on the next try instead of failing on the old one for good.
            if broken && self.opts.secret_connector.is_some() {
                *secrets = None;
            }
        }
        let connected: HashSet<String> = providers.iter().map(|s| s.account.id.clone()).collect();
        *self.slots() = providers;
        {
            let mut st = self.st();
            st.connected = connected;
            let had = std::mem::replace(&mut st.health, health);
            if !self.opts.demo {
                let keep: Vec<String> = st.cfg.accounts.iter().map(|a| a.id.clone()).collect();
                let keep: Vec<&str> = keep.iter().map(String::as_str).collect();
                // With an unreadable config we know no accounts; that is no
                // reason to forget their data.
                if st.config_error.is_none()
                    && let Err(e) = st.store.retain_accounts(&keep)
                {
                    tracing::warn!(error = %e, "cache cleanup failed");
                }
                let State { tasks, events, .. } = &mut *st;
                // By the accounts of this round. `Settings1` may have changed
                // the config since; the next round is for that.
                let on = |id: &str| accounts.iter().any(|a| a.id == id && !a.disabled);
                tasks.retain(|t| on(&t.account));
                events.retain(|e| on(&e.account));
                if st.cfg.accounts.iter().any(|a| !had.contains_key(&a.id)) {
                    st.load_cached(|a| !had.contains_key(a));
                }
            }
        }
        self.recompute();
        Ok(())
    }

    fn sync_ctx(&self) -> SyncContext {
        let now = self.now();
        let tz = self.st().tz.clone();
        let today = local_date(now, &tz);
        let day = |n: i64| {
            today
                .checked_add(jiff::Span::new().days(n))
                .ok()
                .and_then(|d| d.to_zoned_datetime(tz.clone()).ok())
                .map_or(now, |z| z.timestamp())
        };
        SyncContext {
            now,
            window_start: day(-7),
            window_end: day(9),
            tz,
        }
    }

    /// Sync every provider once.
    pub async fn sync_now(&self) {
        if self.secrets_came_back().await
            && let Err(e) = self.configure().await
        {
            tracing::warn!(error = %e, "reconfigure failed");
        }
        let ctx = self.sync_ctx();
        // One at a time: each feed may be several MB.
        let slots = self.slots().clone();
        for s in slots {
            // Held until the result is applied, so an action on this account
            // cannot land between the two and be undone.
            let mut conn = s.provider.lock().await;
            self.sync_account(&s.account.id, &mut conn, &ctx).await;
        }
        self.st().last_sync = Some(ctx.now);
        self.recompute();
    }

    /// Sync one account and apply the result. Returns whether it worked.
    async fn sync_account(&self, account: &str, conn: &mut Connection, ctx: &SyncContext) -> bool {
        let mut result = conn.provider.sync(ctx).await;
        let ok = result.is_ok();
        conn.synced = ok.then_some(ctx.now);
        let mut st = self.st();
        // The zone changed while we were waiting for the answer.
        if st.tz != ctx.tz
            && let Ok(Delta {
                tasks: Some(TaskDelta::Full(tasks) | TaskDelta::Partial { upsert: tasks, .. }),
                ..
            }) = &mut result
        {
            for t in tasks {
                t.move_zone(&ctx.tz, &st.tz);
            }
        }
        st.apply(account, result, ctx.now);
        ok
    }

    /// Build the provider for one account from its secret.
    fn provider(&self, a: &AccountConfig, secret: Secret) -> Result<AnyProvider, EngineError> {
        Ok(match a.kind {
            AccountKind::Todoist => AnyProvider::Todoist(match &self.opts.todoist_base {
                Some(base) => TodoistProvider::with_base(&a.id, secret, base.clone())?,
                None => TodoistProvider::new(&a.id, secret)?,
            }),
            AccountKind::Ics => {
                let p = IcsProvider::new(&a.id, &a.name, a.calendar_color.clone(), secret)?;
                AnyProvider::Ics(if self.opts.allow_http {
                    p.allow_http()
                } else {
                    p
                })
            }
            AccountKind::Caldav => {
                let p = CaldavProvider::new(a.clone(), secret);
                AnyProvider::Caldav(Box::new(if self.opts.allow_http {
                    p.allow_http()
                } else {
                    p
                }))
            }
        })
    }

    /// Open the secret store through the connector if there is none yet.
    /// Returns why it is still missing, when the connector said.
    async fn open_secret_store(&self, secrets: &mut Option<AnyStore>) -> Option<String> {
        if secrets.is_some() {
            return None;
        }
        let c = self.opts.secret_connector.as_ref()?;
        match c.connect().await {
            Ok(s) => {
                tracing::info!("secret service connected");
                *secrets = Some(s);
                None
            }
            Err(e) => Some(e.to_string()),
        }
    }

    /// Whether an enabled account is waiting for its secret and trying again
    /// could work: there is no store yet but one can be opened, or the store
    /// is unlocked by now. Asks without prompting, because it runs before
    /// every sync.
    async fn secrets_came_back(&self) -> bool {
        let waiting = {
            let st = self.st();
            !self.opts.demo
                && st.health.iter().any(|(id, h)| {
                    h.state == SyncState::SecretsLocked && !st.connected.contains(id)
                })
        };
        if !waiting {
            return false;
        }
        let can_open = self.opts.secret_connector.is_some();
        let mut secrets = self.secrets.lock().await;
        match secrets.as_ref() {
            None => can_open,
            Some(s) => match s.is_locked().await {
                Ok(locked) => !locked,
                Err(_) if can_open => {
                    *secrets = None;
                    true
                }
                Err(_) => false,
            },
        }
    }

    fn with_input<R>(&self, f: impl FnOnce(&ViewInput<'_>, &State) -> R) -> R {
        let now = self.now();
        let st = self.st();
        let events = st.visible_events();
        let tasks = st.visible_tasks();
        let log = st.visible_log();
        let done = st.done();
        let sync = st.sync_info(now, self.opts.demo);
        let inp = ViewInput {
            now,
            tz: &st.tz,
            cfg: &st.cfg,
            tasks: &tasks,
            events: &events,
            done: &done,
            log: &log,
            coverage: &st.coverage,
            hidden: &st.hidden,
            sync: &sync,
            model: st.model(),
            generation: st.generation,
        };
        f(&inp, &st)
    }

    fn with_lock_input<R>(&self, f: impl FnOnce(&ViewInput<'_>, &State) -> R) -> R {
        let now = self.now();
        let st = self.st();
        let events: Vec<Event> = st
            .visible_events()
            .into_iter()
            .filter(|e| event_on_lock(&st.cfg, e))
            .collect();
        let log = st.visible_log();
        let tasks: Vec<Task> = st
            .visible_tasks()
            .iter()
            .filter(|t| task_on_lock(&st.cfg, &st.hidden, t))
            .cloned()
            .collect();
        let done: Vec<DoneOccurrence> = st
            .done()
            .into_iter()
            .filter(|d| st.done_lock_visible(&d.task_id, self.opts.demo))
            .collect();
        let sync = st.sync_info(now, self.opts.demo);
        let inp = ViewInput {
            now,
            tz: &st.tz,
            cfg: &st.cfg,
            tasks: &tasks,
            events: &events,
            done: &done,
            log: &log,
            coverage: &st.coverage,
            hidden: &st.hidden,
            sync: &sync,
            model: st.model(),
            generation: st.generation,
        };
        f(&inp, &st)
    }

    /// `Agenda1.Today()` JSON.
    pub fn today_json(&self) -> String {
        self.with_input(|inp, _| {
            serde_json::to_string(&views::client_day_view(inp)).unwrap_or_default()
        })
    }

    /// `Agenda1.Ahead(days)` JSON.
    pub fn ahead_json(&self, days: u32) -> String {
        self.with_input(|inp, _| {
            serde_json::to_string(&views::ahead_view(inp, days)).unwrap_or_default()
        })
    }

    /// `LockView1.Snapshot()` JSON: filtered, sanitised, bounded.
    pub fn snapshot_json(&self) -> String {
        to_bounded_json(self.snapshot())
    }

    fn snapshot(&self) -> LockSnapshot {
        self.with_lock_input(|inp, st| {
            let day = views::day_view(inp);
            let ahead = views::ahead_view(inp, 3);
            let state = st.lock.state(inp.now, &st.cfg.lock, &st.tz);
            let mut snap = views::lock_snapshot(inp, &day, &ahead, LockInput { state });
            sanitize(&mut snap);
            snap
        })
    }

    /// The snapshot without what changes every minute, to tell whether the
    /// lock screen has to pull it again.
    fn snapshot_key(&self) -> String {
        let mut snap = self.snapshot();
        snap.generation = 0;
        snap.now.clear();
        snap.now_epoch = 0;
        if let Some(n) = &mut snap.next {
            n.in_min = 0;
        }
        for r in &mut snap.ranked {
            r.reason.clear();
        }
        // "Title not checked · 5 h 42 late"
        if let Some(alert) = &mut snap.drift_alert
            && let Some(i) = alert.rfind(" · ")
        {
            alert.truncate(i);
        }
        serde_json::to_string(&snap).unwrap_or_default()
    }

    /// Current lock display state.
    pub fn lock_state(&self) -> LockState {
        let now = self.now();
        let st = self.st();
        st.lock.state(now, &st.cfg.lock, &st.tz)
    }

    /// `Control1.Status()` JSON.
    pub fn status_json(&self) -> String {
        let now = self.now();
        let st = self.st();
        let mut accounts: Vec<AccountStatus> = st
            .health
            .iter()
            .map(|(id, h)| AccountStatus {
                id: id.clone(),
                kind: h.kind.to_owned(),
                name: h.name.clone(),
                state: h.state,
                updated_min_ago: h
                    .last_ok
                    .and_then(|t| u64::try_from(now.duration_since(t).as_mins()).ok()),
            })
            .collect();
        accounts.sort_by(|a, b| a.id.cmp(&b.id));
        let status = Status {
            v: PAYLOAD_VERSION,
            lock_state: st.lock.state(now, &st.cfg.lock, &st.tz),
            pending: st.lock.pending_view(&st.tz),
            sync: st.sync_info(now, self.opts.demo),
            accounts,
            demo: self.opts.demo,
            learning: st.learning_status(),
            renamed_hidden_projects: st
                .hidden
                .renamed(&st.cfg.lock.hidden_projects, &st.projects),
        };
        serde_json::to_string(&status).unwrap_or_default()
    }

    /// Recompute the views; bump the generation and notify when they changed.
    pub fn recompute(&self) {
        let now = self.now();
        {
            let mut st = self.st();
            let morning = st.cfg.lock.morning_min;
            if st.lock.fire(now, morning) {
                st.persist_lock();
            }
            let today = local_date(now, &st.tz);
            st.prune_log(today);
        }
        let missed: Vec<LogEntry> = self.with_input(|inp, _| {
            views::routine(inp)
                .into_iter()
                .filter(|o| {
                    o.state == RoutineState::Missed && o.source == thyme_routine::Source::Task
                })
                .filter_map(|o| {
                    let task = inp.tasks.iter().find(|t| t.id == o.id)?;
                    let Some(Due::At(ts)) = task.due else {
                        return None;
                    };
                    Some(LogEntry {
                        task_id: o.id,
                        date: local_date(ts, inp.tz),
                        time: clock_of(ts, inp.tz),
                        title: o.title,
                        done: false,
                    })
                })
                .collect()
        });
        {
            let mut st = self.st();
            for m in missed {
                if !st
                    .log
                    .iter()
                    .any(|x| x.task_id == m.task_id && x.date == m.date && x.time == m.time)
                {
                    st.log(m);
                }
            }
        }
        // What it shows also depends on its own settings.
        let lock_screen = self.snapshot_key();
        let fp = self.with_input(|inp, _| {
            let mut day = views::client_day_view(inp);
            let mut ahead = views::ahead_view(inp, 7);
            day.generation = 0;
            day.now.clear();
            day.now_epoch = 0;
            day.sync.updated_min_ago = None;
            if let Some(n) = &mut day.next {
                n.in_min = 0;
            }
            // Minute-by-minute text (lateness, gap sizes) is not a rollover.
            for d in &mut day.drift_alerts {
                d.late.clear();
            }
            for r in &mut day.ranked {
                r.reason.clear();
            }
            ahead.generation = 0;
            let mut h = DefaultHasher::new();
            serde_json::to_string(&day).unwrap_or_default().hash(&mut h);
            serde_json::to_string(&ahead)
                .unwrap_or_default()
                .hash(&mut h);
            lock_screen.hash(&mut h);
            h.finish()
        });
        let bumped = {
            let mut st = self.st();
            let changed = fp != st.fingerprint;
            if changed {
                st.fingerprint = fp;
                st.generation += 1;
            }
            changed.then_some(st.generation)
        };
        if let Some(g) = bumped {
            self.changed.send_replace(g);
        }
        self.nudge();
    }

    fn nudges(&self) -> MutexGuard<'_, Nudges> {
        self.nudges.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Start deciding on nudges and get the work for the sender.
    pub fn connect_nudges(&self) -> mpsc::UnboundedReceiver<Batch> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.nudges().out = Some(tx);
        rx
    }

    /// Stop nudging; the sender then takes down what it has shown.
    pub fn disconnect_nudges(&self) {
        self.nudges().out = None;
    }

    fn with_nudge_input<R>(&self, f: impl FnOnce(&NudgeInput<'_>) -> R) -> R {
        self.with_input(|inp, st| {
            let nudge = NudgeInput {
                view: *inp,
                lock: st.lock.state(inp.now, &st.cfg.lock, &st.tz),
                locked: st.locked,
                unlocked_at: st.unlocked_at,
            };
            f(&nudge)
        })
    }

    /// Decide on nudges and pass the work on.
    fn nudge(&self) {
        let mut n = self.nudges();
        let Some(out) = n.out.clone() else { return };
        {
            let now = self.now();
            let mut st = self.st();
            // A longer wait means the clock was set back.
            let wait = st.lock_state_due(now);
            // Do Not Disturb still has to be ended.
            let idle = n.nudger.idle(&st.cfg) && n.dnd.is_none();
            if wait.is_some() || idle {
                st.nudge_wake = wait.filter(|_| st.cfg.nudges.any());
                return;
            }
            st.nudges_from = None;
        }
        let step = self.with_nudge_input(|inp| n.nudger.step(inp));
        self.st().nudge_wake = step.wake;
        if step.save {
            self.save_nudges(&n.nudger);
        }
        let ended = n.dnd.is_some() && step.dnd.is_none();
        n.dnd.clone_from(&step.dnd);
        if !step.ops.is_empty() || step.dnd.is_some() || ended {
            let _ = out.send(Batch {
                ops: step.ops,
                dnd: step.dnd,
            });
        }
    }

    fn save_nudges(&self, nudger: &Nudger) {
        if let Err(e) = self.st().store.kv_set(NUDGES_KEY, &nudger.to_json()) {
            tracing::warn!(error = %e, "could not save which nudges were sent");
        }
    }

    /// Take in what the sender reports. Returns the action to run when the
    /// user pressed a button.
    pub fn nudge_feedback(&self, feedback: &Feedback) -> Option<NudgeAction> {
        let mut n = self.nudges();
        match feedback {
            Feedback::Action { serial, key } => return n.nudger.action(*serial, key).cloned(),
            Feedback::Closed(serial) => n.nudger.closed(*serial),
            Feedback::Undelivered(serial) => {
                n.nudger.undelivered(*serial);
                self.save_nudges(&n.nudger);
            }
        }
        None
    }

    /// Run a notification's button through the same paths as `Agenda1`, if it
    /// is still about the item it was offered for. Returns whether it worked.
    pub async fn nudge_action(&self, action: NudgeAction) -> bool {
        // Some desktops show buttons over the lock screen; ours is
        // display-only, so an unknown state counts as locked.
        let ok = self
            .with_nudge_input(|inp| inp.locked == Some(false) && still_applies(&inp.view, &action));
        if !ok {
            tracing::info!(action = action.key(), "notification button out of date");
            return false;
        }
        let done = match &action {
            NudgeAction::Join { event_id, .. } => self.join(event_id),
            // Checked again there: a running sync may move the task on.
            NudgeAction::Done { task_id, due } => {
                self.complete_if_due(task_id, Some(&Due::At(*due))).await
            }
            NudgeAction::Snooze { task_id, due } => {
                let due = Due::At(*due);
                self.snooze_if_due(task_id, SnoozePreset::LaterToday, Some(&due))
                    .await
            }
        };
        if !done {
            let mut n = self.nudges();
            let op: Option<Op> = self.with_nudge_input(|inp| {
                // Nothing to report when the item was done or moved meanwhile.
                still_applies(&inp.view, &action)
                    .then(|| n.nudger.problem(inp, &action))
                    .flatten()
            });
            if let (Some(op), Some(out)) = (op, &n.out) {
                let _ = out.send(Batch {
                    ops: vec![op],
                    dnd: n.dnd.clone(),
                });
            }
        }
        done
    }

    /// Ask the scheduler to reload the config and sync now.
    pub fn request_refresh(&self) {
        self.reconfigure.store(true, Ordering::Release);
        self.refresh.notify_one();
    }

    /// Ask the scheduler to sync now, without reloading the config
    /// (resume from suspend, network up).
    pub fn request_sync(&self) {
        self.refresh.notify_one();
    }

    /// Report the screen lock state (`None` when unknown).
    pub fn set_locked(&self, locked: Option<bool>) {
        let mut st = self.st();
        let was = st.locked;
        st.locked = locked;
        if locked.is_some() {
            st.nudges_from = None;
        }
        if locked == Some(false) && was != locked {
            st.unlocked_at = Some(self.now());
        }
        if was == Some(true) && locked == Some(false) && st.lock.unlocked() {
            st.persist_lock();
        }
        drop(st);
        self.lock_told.notify_waiters();
        self.recompute();
    }

    /// Wait a moment for the lock state if the daemon has just started. D-Bus
    /// starts it for a `Settings1` call, which would otherwise come too early.
    pub async fn lock_state_told(&self) {
        let told = async {
            loop {
                let next = self.lock_told.notified();
                if self.st().lock_state_due(self.now()).is_none() {
                    return;
                }
                next.await;
            }
        };
        let _ = tokio::time::timeout(LOCK_STATE_GRACE, told).await;
    }

    /// The connection of `account`, locked. The accounts may be reconnected
    /// while we wait, so check that it is still the one in use.
    async fn connection(&self, account: &str) -> Option<tokio::sync::OwnedMutexGuard<Connection>> {
        let current = || {
            let slots = self.slots();
            let slot = slots.iter().find(|s| s.account.id == account);
            slot.map(|s| s.provider.clone())
        };
        loop {
            let provider = current()?;
            let conn = provider.clone().lock_owned().await;
            if current().is_some_and(|p| Arc::ptr_eq(&p, &provider)) {
                return Some(conn);
            }
        }
    }

    /// Change a task at its provider, if it is still the one the user meant.
    ///
    /// `expected` is the occurrence the user saw; `None`
    /// takes the one we hold when the call arrives. Everything that decides
    /// happens under the account's lock, after a sync if our data is old:
    /// `plan` says what to send (`None` for nothing), and `apply` makes the
    /// same change here. The next action or sync starts from its result.
    async fn act<T>(
        &self,
        task_id: &str,
        expected: Option<Seen>,
        plan: impl FnOnce(&Task, &TimeZone) -> Option<(Action, T)>,
        apply: impl FnOnce(&mut State, &Task, T),
    ) -> Acted {
        let find = |seen: Option<&Seen>| {
            let st = self.st();
            let mut tasks = st.tasks.iter();
            tasks
                .find(|t| t.id == task_id && seen.is_none_or(|s| t.due == s.0))
                .cloned()
        };
        let Some(seen) = find(expected.as_ref()) else {
            tracing::info!(task = task_id, "action out of date");
            return Acted::Outdated;
        };
        let Some(mut conn) = self.connection(&seen.account).await else {
            tracing::warn!(task = task_id, "action failed: account not connected");
            return Acted::Failed;
        };
        let ctx = self.sync_ctx();
        let age = conn.synced.map(|t| ctx.now.duration_since(t));
        if !age.is_some_and(|a| (SignedDuration::ZERO..=ACT_ON_DATA_FROM).contains(&a)) {
            let ok = self.sync_account(&seen.account, &mut conn, &ctx).await;
            self.recompute();
            if !ok {
                return Acted::Unreachable;
            }
        }
        // One zone for working out a time and for writing it: it may have
        // changed while we waited.
        let tz = self.st().tz.clone();
        let planned =
            find(Some(&Seen(seen.due.clone()))).and_then(|t| plan(&t, &tz).map(|(a, x)| (t, a, x)));
        let Some((task, action, extra)) = planned else {
            tracing::info!(task = task_id, "action out of date");
            return Acted::Outdated;
        };
        if let Err(e) = conn.provider.act(&action, &tz).await {
            tracing::warn!(task = task_id, error = %e, "action failed");
            if !e.is_refusal() {
                // It may have worked. The sync before the next action tells;
                // sending the same command id again would not: if the user
                // has undone it since, Todoist answers "ok" and does nothing.
                conn.synced = None;
                self.refresh.notify_one();
            }
            return match e {
                ProviderError::Network(_)
                | ProviderError::RateLimited
                | ProviderError::Unauthorized => Acted::Unreachable,
                _ => Acted::Failed,
            };
        }
        let mut st = self.st();
        apply(&mut st, &task, extra);
        // The next sync may not mention our own change, and after a restart
        // the old due date would look like one that was done elsewhere.
        st.save_tasks(&task.account);
        Acted::Done
    }

    /// What to learn if `action` on `task` succeeds. Call it before the
    /// action, which changes the task. `None` with learning off and for
    /// routine tasks.
    fn lesson(&self, task: &Task, action: thyme_rank::Action) -> Option<thyme_rank::Event> {
        self.with_input(|inp, _| {
            inp.model?;
            Some(thyme_rank::Event {
                features: views::features(inp, task)?,
                action,
                at: inp.now,
            })
        })
    }

    /// `Agenda1.ResetLearning`: rank by the plain rules again. Returns
    /// `false` if the saved state could not be removed.
    pub fn reset_learning(&self) -> bool {
        let removed = self.st().learning.reset();
        tracing::info!("learned ranking reset");
        self.recompute();
        removed
    }

    /// `Agenda1.Complete`.
    pub async fn complete(&self, task_id: &str) -> bool {
        self.complete_if_due(task_id, None).await
    }

    /// [`Engine::complete`], only if the task is due at `expected`, when
    /// given. Otherwise the id from a view says which occurrence was meant.
    pub async fn complete_if_due(&self, task_id: &str, expected: Option<&Due>) -> bool {
        let (id, shown) = views::split_occurrence(task_id);
        let expected = expected.map(|d| Seen(Some(d.clone()))).or(shown);
        let unnamed = expected.is_none();
        let plan = |task: &Task, _: &TimeZone| {
            // A plain id doesn't say which occurrence was meant. No view
            // offers a repeating task before its day, so then it was an
            // earlier one, which is done.
            if unnamed && task.recurring && self.is_after_today(task) {
                return None;
            }
            let close = Action::Close {
                native_id: task.native_id.clone(),
            };
            Some((close, self.lesson(task, thyme_rank::Action::Completed)))
        };
        let now = self.now();
        let apply = |st: &mut State, task: &Task, lesson: Option<thyme_rank::Event>| {
            if let Some(l) = &lesson {
                st.learning.record(l);
            }
            if task.recurring && thyme_routine::is_routine_task(task, &st.cfg.routine) {
                let time = match task.due {
                    Some(Due::At(ts)) if local_date(ts, &st.tz) == local_date(now, &st.tz) => {
                        clock_of(ts, &st.tz)
                    }
                    _ => clock_of(now, &st.tz),
                };
                let date = local_date(now, &st.tz);
                st.log(LogEntry {
                    task_id: task.id.clone(),
                    date,
                    time,
                    title: task.title.clone(),
                    done: true,
                });
            }
            // It leaves the views now; a recurring task returns with its next date at the next sync.
            st.tasks.retain(|t| t.id != task.id);
            st.closed.push(task.clone());
        };
        if self.act(id, expected, plan, apply).await != Acted::Done {
            return false;
        }
        tracing::info!(task = id, "completed");
        self.after_action();
        true
    }

    fn is_after_today(&self, task: &Task) -> bool {
        let now = self.now();
        let st = self.st();
        let today = local_date(now, &st.tz);
        match task.due {
            Some(Due::At(ts)) => local_date(ts, &st.tz) > today,
            Some(Due::Date(d)) => d > today,
            None => false,
        }
    }

    /// `Agenda1.Snooze`.
    pub async fn snooze(&self, task_id: &str, preset: SnoozePreset) -> bool {
        self.snooze_if_due(task_id, preset, None).await
    }

    /// [`Engine::snooze`] with the check of [`Engine::complete_if_due`].
    pub async fn snooze_if_due(
        &self,
        task_id: &str,
        preset: SnoozePreset,
        expected: Option<&Due>,
    ) -> bool {
        let (id, shown) = views::split_occurrence(task_id);
        let expected = expected.map(|d| Seen(Some(d.clone()))).or(shown);
        let plan = |task: &Task, tz: &TimeZone| {
            // Contract: recurring tasks are never rescheduled (their
            // recurrence could be lost).
            if task.recurring {
                tracing::info!(task = id, "snooze refused: recurring task");
                return None;
            }
            let due = snooze_due(task, preset, self.now(), tz)?;
            let lesson = self.lesson(task, thyme_rank::Action::Snoozed);
            Some((reschedule(task, &due), (due, lesson)))
        };
        let apply = |st: &mut State, task: &Task, (due, lesson)| {
            if let Some(l) = &lesson {
                st.learning.record(l);
            }
            st.set_due(&task.id, due);
        };
        if self.act(id, expected, plan, apply).await != Acted::Done {
            return false;
        }
        tracing::info!(task = id, "snoozed");
        self.after_action();
        true
    }

    /// `Agenda1.CatchUp`: advance every missed routine task to its next occurrence.
    pub async fn catch_up(&self) -> u32 {
        let missed =
            || self.with_input(|inp, _| thyme_routine::catch_up_plan(&views::routine(inp)));
        let mut moved = 0u32;
        for (id, seen) in self.as_seen_now(missed()) {
            let plan = |task: &Task, _: &TimeZone| {
                // Closing a one-off task would complete it for good.
                (task.recurring && missed().contains(&task.id)).then(|| {
                    let close = Action::Close {
                        native_id: task.native_id.clone(),
                    };
                    (close, ())
                })
            };
            let apply = |st: &mut State, task: &Task, ()| {
                if let Some(Due::At(ts)) = task.due {
                    let entry = LogEntry {
                        task_id: task.id.clone(),
                        date: local_date(ts, &st.tz),
                        time: clock_of(ts, &st.tz),
                        title: task.title.clone(),
                        done: false,
                    };
                    st.log(entry);
                }
                st.tasks.retain(|t| t.id != task.id);
                st.closed.push(task.clone());
            };
            if self.act(&id, Some(seen), plan, apply).await == Acted::Done {
                moved += 1;
            }
        }
        if moved > 0 {
            self.after_action();
        }
        moved
    }

    /// Each task with its occurrence as we hold it now.
    fn as_seen_now(&self, ids: Vec<String>) -> Vec<(String, Seen)> {
        let st = self.st();
        let due = |id: &String| Some(st.tasks.iter().find(|t| t.id == *id)?.due.clone());
        ids.into_iter()
            .filter_map(|id| due(&id).map(|d| (id, Seen(d))))
            .collect()
    }

    /// `Agenda1.MoveOverdue`: move every overdue one-off task to today.
    /// Returns how many the provider accepted.
    pub async fn move_overdue(&self) -> u32 {
        // Today's due date for a task that may move.
        let target = |t: &Task, st: &State, tz: &TimeZone| {
            let now = self.now();
            let today = local_date(now, tz);
            let due = t.due.as_ref()?;
            is_movable(t, &st.cfg, now, today).then(|| moved_to_today(due, now, today, tz))
        };
        let overdue: Vec<(String, String, Seen)> = {
            let st = self.st();
            let tasks = st.tasks.iter().filter(|t| target(t, &st, &st.tz).is_some());
            tasks
                .map(|t| (t.account.clone(), t.id.clone(), Seen(t.due.clone())))
                .collect()
        };
        let mut moved = 0u32;
        // Each attempt can take until the timeout, so an account that cannot
        // be reached twice is left for later.
        let mut unreachable: HashMap<String, u32> = HashMap::new();
        for (account, id, seen) in overdue {
            if unreachable.get(&account).is_some_and(|n| *n >= 2) {
                continue;
            }
            let plan = |t: &Task, tz: &TimeZone| {
                let due = target(t, &self.st(), tz)?;
                Some((reschedule(t, &due), due))
            };
            let apply = |st: &mut State, t: &Task, due| st.set_due(&t.id, due);
            match self.act(&id, Some(seen), plan, apply).await {
                Acted::Done => moved += 1,
                Acted::Unreachable => *unreachable.entry(account).or_default() += 1,
                Acted::Outdated | Acted::Failed => {}
            }
        }
        if moved > 0 {
            tracing::info!(moved, "overdue tasks moved to today");
            self.after_action();
        }
        moved
    }

    fn after_action(&self) {
        self.recompute();
        // Re-read the provider soon so recurring tasks come back with their next date.
        self.refresh.notify_one();
    }

    /// `Agenda1.Join`: open the event's meeting link. Returns whether a
    /// handler was started.
    pub fn join(&self, event_id: &str) -> bool {
        let argv = {
            let st = self.st();
            let events = st.visible_events();
            let Some(event) = events.iter().find(|e| e.id == event_id) else {
                return false;
            };
            let Some(url) = event.url.as_deref() else {
                return false;
            };
            let account = st.cfg.account(&event.account);
            let template = self
                .opts
                .open_with_override
                .clone()
                .or_else(|| account.and_then(|a| a.open_with.clone()))
                .unwrap_or_else(|| DEFAULT_OPEN_WITH.to_owned());
            crate::join::command(&template, url, account.and_then(|a| a.email.as_deref()))
        };
        let Some(argv) = argv else { return false };
        let Some((program, rest)) = argv.split_first() else {
            return false;
        };
        let child = tokio::process::Command::new(program)
            .args(rest)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(false)
            .spawn();
        match child {
            Ok(mut child) => {
                tracing::info!(event = event_id, "join handler started");
                tokio::spawn(async move {
                    let _ = child.wait().await;
                });
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "join handler failed to start");
                false
            }
        }
    }

    /// `Control1.SetLockscreen`.
    ///
    /// # Errors
    /// [`EngineError::InvalidArgument`] for a state other than `on`/`off`.
    pub fn set_lockscreen(&self, state: &str) -> Result<(), EngineError> {
        let s = Switch::parse(state).ok_or_else(|| {
            EngineError::InvalidArgument(format!("state must be on or off, got {state:?}"))
        })?;
        {
            let mut st = self.st();
            st.lock.set(s);
            st.persist_lock();
        }
        tracing::info!(state, "lockscreen set");
        self.recompute();
        Ok(())
    }

    /// `Control1.SetLockscreenAt`.
    ///
    /// # Errors
    /// [`EngineError::InvalidArgument`] for a bad state or time.
    pub fn set_lockscreen_at(&self, state: &str, at: &str) -> Result<(), EngineError> {
        let s = Switch::parse(state).ok_or_else(|| {
            EngineError::InvalidArgument(format!("state must be on or off, got {state:?}"))
        })?;
        let t: ClockTime = at
            .parse()
            .map_err(|e: thyme_model::clock::ClockTimeError| {
                EngineError::InvalidArgument(e.to_string())
            })?;
        let now = self.now();
        {
            let mut st = self.st();
            let ts = next_occurrence(now, t, &st.tz)
                .ok_or_else(|| EngineError::InvalidArgument("time does not exist".to_owned()))?;
            st.lock.set_at(s, ts);
            st.persist_lock();
        }
        tracing::info!(state, at, "lockscreen scheduled");
        self.recompute();
        self.replan.notify_one();
        Ok(())
    }

    /// Re-read the config file. Providers are rebuilt only when the accounts
    /// or the time zone changed, or an enabled account has no provider or
    /// needs signing in; other settings apply at once. Returns whether
    /// providers were rebuilt.
    pub async fn reload(&self) -> bool {
        let new = self.reload_config();
        let owed = std::mem::replace(&mut self.st().rebuild, Rebuild::No);
        let rebuild = new.max(owed);
        if rebuild == Rebuild::No {
            return false;
        }
        if let Err(e) = self.configure_with(rebuild == Rebuild::All).await {
            tracing::warn!(error = %e, "reconfigure failed");
        }
        true
    }

    fn reload_config(&self) -> Rebuild {
        let Some(path) = &self.opts.config_path else {
            return Rebuild::No;
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                tracing::warn!(error = %e, "config unreadable; keeping the previous one");
                self.st().config_error = Some(e.to_string());
                return Rebuild::No;
            }
        };
        match Config::from_toml(&text) {
            Ok(cfg) => {
                let mut st = self.st();
                let tz = zone(&cfg, self.opts.system_zone);
                // A provider rebuild drops Todoist's sync token, so it needs
                // a reason: the accounts changed, one has no provider (the
                // keyring was locked, or a secret was just added), or its
                // credential was refused and may have been replaced. In a new
                // zone every floating due has to be read again.
                let rebuild = if tz != st.tz {
                    Rebuild::All
                } else if st.cfg.accounts != cfg.accounts
                    || cfg.accounts.iter().filter(|a| !a.disabled).any(|a| {
                        !st.connected.contains(&a.id)
                            || st
                                .health
                                .get(&a.id)
                                .is_some_and(|h| h.state == SyncState::NeedsSignin)
                    })
                {
                    Rebuild::Missing
                } else {
                    Rebuild::No
                };
                if tz != st.tz {
                    st.set_zone(tz);
                }
                st.cfg = cfg;
                st.config_error = None;
                st.update_hidden();
                rebuild
            }
            Err(e) => {
                // Not `e`: it quotes the line, which may hold a misplaced secret.
                let e = e.summary(&text);
                tracing::warn!(error = %e, "config invalid; keeping the previous one");
                self.st().config_error = Some(e);
                Rebuild::No
            }
        }
    }

    /// `Settings1.Get`: the config file for the settings page.
    ///
    /// # Errors
    /// [`SettingsError::ScreenLocked`].
    pub fn settings_json(&self) -> Result<String, SettingsError> {
        self.settings_open()?;
        let file = self.config_file();
        let (revision, read) = match &file {
            Ok(f) => (f.revision(), f.config()),
            Err(e) => (String::new(), Err(e.clone())),
        };
        let st = self.st();
        let (cfg, problem) = match &read {
            Ok(cfg) => (cfg, None),
            Err(e) => (&st.cfg, Some(e.to_string())),
        };
        let open = st.tasks.iter().filter_map(|t| t.project.as_deref());
        let projects: BTreeSet<&str> = st
            .projects
            .values()
            .flat_map(|p| p.values().map(String::as_str))
            .chain(open)
            .collect();
        let labels = st.tasks.iter().flat_map(|t| &t.labels);
        let labels: BTreeSet<&str> = labels.map(String::as_str).collect();
        let view = SettingsView::new(
            revision,
            problem,
            cfg,
            |id| st.health.get(id).map(|h| h.state),
            projects.into_iter().take(MAX_NAMES).collect(),
            labels.into_iter().take(MAX_NAMES).collect(),
            st.hidden.renamed(&cfg.lock.hidden_projects, &st.projects),
            st.learning_status(),
        );
        serde_json::to_string(&view).map_err(|e| SettingsError::NotSaved(e.to_string()))
    }

    /// `Settings1.Apply`: change the config file and use it at once. Accounts
    /// are reconnected in the background. Returns the new
    /// [`Engine::settings_json`].
    ///
    /// # Errors
    /// See [`SettingsError`]; the file is then as it was.
    pub fn apply_settings(&self, revision: &str, changes: &str) -> Result<String, SettingsError> {
        self.settings_open()?;
        self.config_file()?.apply(revision, changes)?;
        tracing::info!("settings changed");
        let rebuild = self.reload_config();
        {
            let mut st = self.st();
            st.rebuild = st.rebuild.max(rebuild);
        }
        self.recompute();
        self.replan.notify_one();
        if rebuild != Rebuild::No {
            self.request_refresh();
        }
        self.settings_json()
    }

    /// `Settings1.Calendars`: ask a `CalDAV` account's server for its calendars.
    ///
    /// # Errors
    /// See [`SettingsError`].
    pub async fn calendars_json(&self, account: &str) -> Result<String, SettingsError> {
        self.settings_open()?;
        let failed = |why: &str| SettingsError::Unavailable(why.to_owned());
        let listed = tokio::time::timeout(CALENDARS_WAIT, async {
            let mut conn = self
                .connection_soon(account)
                .await
                .ok_or_else(|| failed("the account is not connected"))?;
            let AnyProvider::Caldav(p) = &mut conn.provider else {
                return Err(failed("not a CalDAV account"));
            };
            p.calendars().await.map_err(|e| failed(&e.to_string()))
        });
        let listed = listed
            .await
            .map_err(|_| failed("the server did not answer in time"))??;
        // The answer can take seconds.
        self.settings_open()?;
        let st = self.st();
        let settings = st.cfg.account(account);
        let calendars: Vec<serde_json::Value> = listed
            .iter()
            .map(|c| {
                let id = &c.calendar.id;
                let own = settings.and_then(|a| a.calendar(id));
                serde_json::json!({
                    "id": id,
                    "name": clean(&c.name),
                    "calendar_color": c.color,
                    "own": c.calendar.own,
                    "lock_hidden": own.and_then(|s| s.lock_hidden).unwrap_or(!c.calendar.own),
                    "disabled": own.is_some_and(|s| s.disabled),
                })
            })
            .collect();
        Ok(serde_json::json!({"v": PAYLOAD_VERSION, "calendars": calendars}).to_string())
    }

    /// [`Engine::connection`], waiting for an account that was just turned on.
    async fn connection_soon(
        &self,
        account: &str,
    ) -> Option<tokio::sync::OwnedMutexGuard<Connection>> {
        let end = tokio::time::Instant::now() + CONNECT_WAIT;
        loop {
            let conn = self.connection(account).await;
            let on = || self.st().cfg.account(account).is_some_and(|a| !a.disabled);
            if conn.is_some() || !on() || tokio::time::Instant::now() >= end {
                return conn;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Nothing on the lock screen may reach the settings, whoever asks.
    fn settings_open(&self) -> Result<(), SettingsError> {
        let st = self.st();
        if st.locked == Some(true) || st.lock_state_due(self.now()).is_some() {
            return Err(SettingsError::ScreenLocked);
        }
        Ok(())
    }

    fn config_file(&self) -> Result<settings::File, SettingsError> {
        match &self.opts.config_path {
            Some(path) => settings::File::read(path),
            None => Err(SettingsError::NotSaved(
                "there is no config file in demo mode".to_owned(),
            )),
        }
    }

    /// Follow the system time zone (a laptop that travels) when the config
    /// sets none. Returns whether it changed.
    fn follow_system_zone(&self) -> bool {
        let mut st = self.st();
        let tz = zone(&st.cfg, self.opts.system_zone);
        if tz == st.tz {
            return false;
        }
        tracing::info!(zone = views::zone_name(&tz), "time zone changed");
        st.set_zone(tz);
        true
    }

    fn next_wake(&self, syncing: bool) -> Timestamp {
        let now = self.now();
        let mut wake = if syncing {
            plus(now, SignedDuration::from_hours(1))
        } else {
            self.st().next_sync(now)
        };
        let b = self.with_input(|inp, st| {
            let mut b = views::boundaries(inp);
            b.extend(st.lock.boundaries(now, &st.cfg.lock, &st.tz));
            b.extend(st.nudge_wake);
            b
        });
        if let Some(m) = b.into_iter().filter(|b| *b > now).min() {
            wake = wake.min(m);
        }
        wake
    }

    /// One round of provider work for the scheduler.
    async fn work(self: Arc<Self>, all: bool) {
        if self.try_take_reconfigure() {
            self.reload().await;
        }
        if (all || !self.configured.load(Ordering::Acquire))
            && let Err(e) = self.configure_with(all).await
        {
            tracing::warn!(error = %e, "configure failed");
        }
        self.sync_now().await;
    }

    /// The single scheduler loop: sync on the adaptive interval, wake on
    /// view boundaries (event starts, routine times, lock schedule,
    /// midnight), and react to `Refresh` and lock changes. Never returns.
    ///
    /// Provider work runs beside the timers, never in front of them: a feed
    /// that hangs or a keyring prompt left open must not hold up midnight or
    /// a scheduled `lockscreen off`.
    pub async fn run(self: Arc<Self>, mut locked: watch::Receiver<Option<bool>>) {
        let first = *locked.borrow();
        if first.is_none() {
            // Not known *yet*: what may be shown depends on it.
            self.st().nudges_from = Some(plus(self.now(), LOCK_STATE_WAIT));
        }
        self.set_locked(first);
        // Once the watcher's sender is gone, `changed()` fails at once on
        // every poll; stop polling it or the loop would spin.
        let mut watching = true;
        let mut job = None;
        let mut new_zone = false;
        // Whether the views were recomputed since the last timer or job start.
        let mut fresh = true;
        loop {
            new_zone |= self.follow_system_zone();
            let now = self.now();
            if job.is_none() && (new_zone || self.st().next_sync(now) <= now) {
                job = Some(Box::pin(self.clone().work(new_zone)));
                new_zone = false;
                // The job ends in a recompute; only do one here if it is slow.
                fresh = false;
            } else if !fresh {
                self.recompute();
                fresh = true;
            }
            let sleep = if fresh {
                let wake = self.next_wake(job.is_some());
                let secs = u64::try_from(wake.duration_since(self.now()).as_secs().max(1));
                // Add a second so we land just after the boundary.
                Duration::from_secs(secs.unwrap_or(1).saturating_add(1)).min(MAX_SLEEP)
            } else {
                SYNC_GRACE
            };
            tokio::select! {
                () = async {
                    match job.as_mut() {
                        Some(j) => j.await,
                        None => std::future::pending().await,
                    }
                } => {
                    job = None;
                    fresh = true;
                }
                () = tokio::time::sleep(sleep) => fresh = false,
                () = self.refresh.notified(), if job.is_none() => {
                    self.st().last_sync = None;
                }
                () = self.replan.notified() => {}
                changed = locked.changed(), if watching => {
                    let v = if changed.is_err() {
                        // The watcher ended; fall back to the fixed interval.
                        watching = false;
                        None
                    } else {
                        *locked.borrow_and_update()
                    };
                    self.st().nudges_from = None;
                    self.set_locked(v);
                }
            }
        }
    }

    fn try_take_reconfigure(&self) -> bool {
        self.reconfigure.swap(false, Ordering::AcqRel)
    }
}

/// The account behind the demo provider.
fn demo_account() -> AccountConfig {
    AccountConfig {
        id: DEMO_ACCOUNT.to_owned(),
        // Never read for a demo slot.
        kind: AccountKind::Todoist,
        name: "Demo".to_owned(),
        email: None,
        open_with: None,
        calendar_color: None,
        lock_hidden: false,
        mirror_of_todoist: false,
        disabled: false,
        url: None,
        username: None,
        calendars: Vec::new(),
    }
}

/// The new due for a snooze.
fn reschedule(task: &Task, due: &Due) -> Action {
    Action::Reschedule {
        native_id: task.native_id.clone(),
        due: due.clone(),
        zone: task.due_zone.clone(),
    }
}

fn snooze_due(task: &Task, preset: SnoozePreset, now: Timestamp, tz: &TimeZone) -> Option<Due> {
    let today = local_date(now, tz);
    let time = match task.due {
        Some(Due::At(ts)) => Some(ts.to_zoned_datetime(tz.clone()).time()),
        _ => None,
    };
    let at_date = |d: Date| -> Option<Due> {
        Some(match time {
            Some(t) => Due::At(
                d.to_datetime(t)
                    .to_zoned_datetime(tz.clone())
                    .ok()?
                    .timestamp(),
            ),
            None => Due::Date(d),
        })
    };
    match preset {
        SnoozePreset::LaterToday => {
            let later = now + SignedDuration::from_hours(3);
            let secs = later.as_second();
            let rounded =
                Timestamp::from_second(secs + (1800 - secs.rem_euclid(1800)) % 1800).ok()?;
            let z = rounded.to_zoned_datetime(tz.clone());
            if z.date() != today || z.hour() >= 22 {
                let nine = today
                    .tomorrow()
                    .ok()?
                    .at(9, 0, 0, 0)
                    .to_zoned_datetime(tz.clone())
                    .ok()?;
                Some(Due::At(nine.timestamp()))
            } else {
                Some(Due::At(rounded))
            }
        }
        SnoozePreset::Tomorrow => at_date(today.tomorrow().ok()?),
        SnoozePreset::NextWeek => {
            let ahead = 7 - i64::from(today.weekday().to_monday_zero_offset());
            at_date(today.checked_add(jiff::Span::new().days(ahead)).ok()?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(due: Option<Due>) -> Task {
        Task {
            id: "a:1".into(),
            account: "a".into(),
            native_id: "1".into(),
            title: "x".into(),
            project: None,
            labels: vec![],
            priority: 4,
            due,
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
    fn snooze_presets() {
        let tz = TimeZone::get("Europe/London").unwrap();
        let now: Timestamp = "2026-11-27T10:10:00Z".parse().unwrap(); // Friday
        assert_eq!(
            snooze_due(&task(None), SnoozePreset::LaterToday, now, &tz),
            Some(Due::At("2026-11-27T13:30:00Z".parse().unwrap()))
        );
        assert_eq!(
            snooze_due(&task(None), SnoozePreset::Tomorrow, now, &tz),
            Some(Due::Date(jiff::civil::date(2026, 11, 28)))
        );
        assert_eq!(
            snooze_due(&task(None), SnoozePreset::NextWeek, now, &tz),
            Some(Due::Date(jiff::civil::date(2026, 11, 30)))
        );
        let timed = task(Some(Due::At("2026-11-27T16:00:00Z".parse().unwrap())));
        assert_eq!(
            snooze_due(&timed, SnoozePreset::Tomorrow, now, &tz),
            Some(Due::At("2026-11-28T16:00:00Z".parse().unwrap()))
        );
        let late: Timestamp = "2026-11-27T20:00:00Z".parse().unwrap();
        assert_eq!(
            snooze_due(&task(None), SnoozePreset::LaterToday, late, &tz),
            Some(Due::At("2026-11-28T09:00:00Z".parse().unwrap()))
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_routine_log_is_pruned_while_running() {
        let now = Arc::new(Mutex::new("2026-11-01T10:00:00Z".parse().unwrap()));
        let opts = EngineOptions {
            clock: Clock::Manual(now.clone()),
            ..EngineOptions::default()
        };
        let e = Engine::new(Config::default(), opts, None).unwrap();
        e.st().log(LogEntry {
            task_id: "a:1".into(),
            date: jiff::civil::date(2026, 11, 1),
            time: "08:00".parse().unwrap(),
            title: "x".into(),
            done: true,
        });
        e.recompute();
        assert_eq!(e.st().log.len(), 1);
        *now.lock().unwrap() = "2026-11-20T10:00:00Z".parse().unwrap();
        e.recompute();
        assert_eq!(e.st().log.len(), 0);
    }
}
