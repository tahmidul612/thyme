use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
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
use thyme_model::config::{AccountConfig, AccountKind, Config, DEFAULT_OPEN_WITH};
use thyme_model::ids::PAYLOAD_VERSION;
use thyme_model::views::RoutineState;
use thyme_model::views::{AccountStatus, LockState, Status, SyncInfo, SyncState};
use thyme_model::{ClockTime, Due, Event, Task};
use thyme_providers::demo::{DEMO_ACCOUNT, DemoProvider};
use thyme_providers::ics::IcsProvider;
use thyme_providers::todoist::TodoistProvider;
use thyme_providers::{Action, AnyProvider, Delta, ProviderError, SyncContext, TaskDelta};
use thyme_routine::DoneOccurrence;
use tokio::sync::{Notify, watch};

use crate::dedupe::{dedupe, detect_mirrors};
use crate::lockctl::{LockControl, Switch, next_occurrence};
use crate::sanitize::{sanitize, to_bounded_json};
use crate::store::{HealthRow, LogEntry, Store, StoreError};
use crate::views::{self, LockInput, ViewInput};

/// After this long without a good sync the data is stale.
const STALE_AFTER_MIN: i64 = 15;
/// Longest the scheduler sleeps without re-checking.
const MAX_SLEEP: Duration = Duration::from_secs(15 * 60);
/// Kv key of the lock control state.
const LOCK_KEY: &str = "lock_control";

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
}

impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            demo: false,
            config_path: None,
            cache_path: None,
            clock: Clock::System,
            todoist_base: None,
            allow_http: false,
            open_with_override: None,
            secret_connector: None,
        }
    }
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
    lock: LockControl,
    generation: u64,
    fingerprint: u64,
    store: Store,
    locked: Option<bool>,
    mirrors: HashSet<String>,
    // Tasks our own actions removed, kept until the account syncs again so
    // lock-screen exclusions still apply to their done records.
    closed: Vec<Task>,
    // Accounts that currently have a provider.
    connected: HashSet<String>,
    next_sync: Timestamp,
}

/// The engine. Cheap to share behind an `Arc`.
pub struct Engine {
    state: Mutex<State>,
    providers: tokio::sync::Mutex<Vec<AnyProvider>>,
    changed: watch::Sender<u64>,
    refresh: Notify,
    reconfigure: AtomicBool,
    opts: EngineOptions,
    secrets: tokio::sync::Mutex<Option<AnyStore>>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("demo", &self.opts.demo)
            .finish_non_exhaustive()
    }
}

fn zone(cfg: &Config) -> TimeZone {
    cfg.general
        .timezone
        .as_deref()
        .and_then(|n| TimeZone::get(n).ok())
        .unwrap_or_else(TimeZone::system)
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
        ProviderError::Network(_) => (SyncState::Offline, "Offline".to_owned()),
        ProviderError::RateLimited => (
            SyncState::Offline,
            "Rate limited, retrying later".to_owned(),
        ),
        other => (SyncState::Offline, other.to_string()),
    }
}

impl State {
    fn account_order(&self) -> Vec<&str> {
        self.cfg
            .accounts
            .iter()
            .map(|a| a.id.as_str())
            .chain([DEMO_ACCOUNT])
            .collect()
    }

    fn visible_events(&self) -> Vec<Event> {
        let mut skip: HashSet<String> = self.mirrors.clone();
        for a in &self.cfg.accounts {
            if a.mirror_of_todoist || a.disabled {
                skip.insert(a.id.clone());
            }
        }
        dedupe(self.events.clone(), &skip, &self.account_order())
    }

    fn done(&self) -> Vec<DoneOccurrence> {
        self.log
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
        if !demo && self.cfg.accounts.iter().all(|a| a.disabled) {
            return SyncInfo {
                state: SyncState::NeedsSignin,
                updated_min_ago: None,
                message: Some("No accounts yet: run `thyme account add`".to_owned()),
            };
        }
        let rank = |s: SyncState| match s {
            SyncState::SecretsLocked => 4,
            SyncState::NeedsSignin => 3,
            SyncState::Offline => 2,
            SyncState::Stale => 1,
            SyncState::Ok => 0,
        };
        let worst = self.health.values().max_by_key(|h| rank(h.state));
        let oldest = self.health.values().map(|h| h.last_ok).min().flatten();
        let ago = oldest.map(|t| now.duration_since(t).as_mins().max(0));
        let mut state = worst.map_or(SyncState::Ok, |h| h.state);
        let mut message = worst.and_then(|h| h.message.clone());
        if state == SyncState::Ok && (oldest.is_none() || ago.is_some_and(|m| m > STALE_AFTER_MIN))
        {
            state = SyncState::Stale;
            message = None;
        }
        SyncInfo {
            state,
            updated_min_ago: ago.and_then(|m| u64::try_from(m).ok()),
            message,
        }
    }

    fn lock_visible(&self, task_or_event_account: &str, project: Option<&str>) -> bool {
        if self
            .cfg
            .account(task_or_event_account)
            .is_some_and(|a| a.lock_hidden)
        {
            return false;
        }
        !project.is_some_and(|p| {
            self.cfg
                .lock
                .hidden_projects
                .iter()
                .any(|h| h.eq_ignore_ascii_case(p))
        })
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
    fn detect_done(&mut self, old: &Task, new: Option<&Task>, now: Timestamp) {
        if !old.recurring || !thyme_routine::is_routine_task(old, &self.cfg.routine) {
            return;
        }
        let Some(Due::At(old_ts)) = old.due else {
            return;
        };
        let advanced = match new.and_then(|n| n.due.as_ref()) {
            Some(Due::At(n)) => *n > old_ts,
            Some(Due::Date(d)) => *d > local_date(old_ts, &self.tz),
            None => new.is_none(),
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
                if let Some(td) = delta.tasks {
                    self.apply_tasks(account, td, now);
                }
                if let Some(events) = delta.events {
                    if let Err(e) = self.store.replace_events(account, &events) {
                        tracing::warn!(error = %e, "event cache write failed");
                    }
                    self.events.retain(|e| e.account != account);
                    self.events.extend(events);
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
                let todoist: Vec<&Task> = self.tasks.iter().collect();
                self.mirrors = detect_mirrors(&self.events, &todoist);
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

    fn apply_tasks(&mut self, account: &str, delta: TaskDelta, now: Timestamp) {
        let old: HashMap<String, Task> = self
            .tasks
            .iter()
            .filter(|t| t.account == account)
            .map(|t| (t.id.clone(), t.clone()))
            .collect();
        match delta {
            TaskDelta::Full(new) => {
                let new_ids: HashMap<&str, &Task> =
                    new.iter().map(|t| (t.id.as_str(), t)).collect();
                for (id, o) in &old {
                    self.detect_done(o, new_ids.get(id.as_str()).copied(), now);
                }
                self.tasks.retain(|t| t.account != account);
                self.tasks.extend(new);
            }
            TaskDelta::Partial { upsert, remove } => {
                for t in &upsert {
                    if let Some(o) = old.get(&t.id) {
                        self.detect_done(o, Some(t), now);
                    }
                }
                let ids: HashSet<String> =
                    upsert.iter().map(|t| t.id.clone()).chain(remove).collect();
                self.tasks.retain(|t| !ids.contains(&t.id));
                self.tasks.extend(upsert);
            }
        }
        let mine: Vec<&Task> = self.tasks.iter().filter(|t| t.account == account).collect();
        if let Err(e) = self.store.replace_tasks(account, &mine) {
            tracing::warn!(error = %e, "task cache write failed");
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
            (Some(p), false) => Store::open(p)?,
            _ => Store::in_memory()?,
        };
        let now = opts.clock.now();
        let tz = zone(&cfg);
        let tasks = store.load_tasks().unwrap_or_default();
        let events = store.load_events().unwrap_or_default();
        let since = local_date(now, &tz)
            .checked_sub(jiff::Span::new().days(14))
            .unwrap_or(local_date(now, &tz));
        let _ = store.prune_log(since);
        let log = store.routine_log_since(since).unwrap_or_default();
        let lock = store
            .kv_get(LOCK_KEY)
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
            tasks,
            events,
            health: HashMap::new(),
            log,
            lock,
            generation: 1,
            fingerprint: 0,
            store,
            locked: None,
            mirrors: HashSet::new(),
            closed: Vec::new(),
            connected: HashSet::new(),
            next_sync: now,
        };
        let engine = Arc::new(Self {
            state: Mutex::new(state),
            providers: tokio::sync::Mutex::new(Vec::new()),
            changed: watch::channel(1).0,
            refresh: Notify::new(),
            reconfigure: AtomicBool::new(false),
            opts,
            secrets: tokio::sync::Mutex::new(secrets),
        });
        {
            let mut st = engine.st();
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

    /// Build providers from the config and secrets.
    ///
    /// # Errors
    /// Only if the HTTP client cannot be built.
    pub async fn configure(&self) -> Result<(), EngineError> {
        let now = self.now();
        let (accounts, tz) = {
            let st = self.st();
            (st.cfg.accounts.clone(), st.tz.clone())
        };
        let mut providers = Vec::new();
        let mut health: HashMap<String, Health> = HashMap::new();
        if self.opts.demo {
            providers.push(AnyProvider::Demo(DemoProvider::new(
                local_date(now, &tz),
                &tz,
            )?));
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
            let mut secrets = self.secrets.lock().await;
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
                let secret = match secrets.as_ref() {
                    Some(s) => s.get(&SecretKey::new(&a.id)).await,
                    None => Err(match &unavailable {
                        Some(reason) => SecretError::Unavailable(reason.clone()),
                        None => SecretError::FallbackUnavailable,
                    }),
                };
                match secret {
                    Ok(Some(secret)) if !secret.is_empty() => {
                        providers.push(self.provider(a, secret)?);
                    }
                    Ok(_) => {
                        h.state = SyncState::NeedsSignin;
                        h.message = Some(format!("No secret stored for {}", a.id));
                    }
                    Err(e) => {
                        tracing::warn!(account = %a.id, error = %e, "secret unavailable");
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
        }
        let connected: HashSet<String> = providers.iter().map(|p| p.account().to_owned()).collect();
        *self.providers.lock().await = providers;
        {
            let mut st = self.st();
            st.connected = connected;
            st.health = health;
            let keep: Vec<String> = st.cfg.accounts.iter().map(|a| a.id.clone()).collect();
            let keep_refs: Vec<&str> = keep.iter().map(String::as_str).collect();
            if !self.opts.demo {
                if let Err(e) = st.store.retain_accounts(&keep_refs) {
                    tracing::warn!(error = %e, "cache cleanup failed");
                }
                st.tasks.retain(|t| keep.contains(&t.account));
                st.events.retain(|e| keep.contains(&e.account));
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
        if self.waiting_for_secret_store().await
            && let Err(e) = self.configure().await
        {
            tracing::warn!(error = %e, "reconfigure failed");
        }
        let ctx = self.sync_ctx();
        let mut providers = self.providers.lock().await;
        for p in providers.iter_mut() {
            let account = p.account().to_owned();
            let result = p.sync(&ctx).await;
            self.st().apply(&account, result, ctx.now);
        }
        drop(providers);
        let interval = self.interval();
        self.st().next_sync = ctx.now + interval;
        self.recompute();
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

    /// Whether the engine has no secret store yet, could open one, and has
    /// an enabled account waiting for it.
    async fn waiting_for_secret_store(&self) -> bool {
        if self.opts.demo
            || self.opts.secret_connector.is_none()
            || self.secrets.lock().await.is_some()
        {
            return false;
        }
        let st = self.st();
        st.cfg
            .accounts
            .iter()
            .any(|a| !a.disabled && !st.connected.contains(&a.id))
    }

    fn interval(&self) -> SignedDuration {
        let st = self.st();
        let mins = match st.locked {
            Some(true) => st.cfg.sync.locked_min,
            Some(false) => st.cfg.sync.active_min,
            None => st.cfg.sync.fallback_min,
        };
        SignedDuration::from_mins(i64::from(mins.max(1)))
    }

    fn with_input<R>(&self, f: impl FnOnce(&ViewInput<'_>, &State) -> R) -> R {
        let now = self.now();
        let st = self.st();
        let events = st.visible_events();
        let done = st.done();
        let sync = st.sync_info(now, self.opts.demo);
        let inp = ViewInput {
            now,
            tz: &st.tz,
            cfg: &st.cfg,
            tasks: &st.tasks,
            events: &events,
            done: &done,
            log: &st.log,
            sync: &sync,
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
            .filter(|e| st.lock_visible(&e.account, None))
            .collect();
        let tasks: Vec<Task> = st
            .tasks
            .iter()
            .filter(|t| st.lock_visible(&t.account, t.project.as_deref()))
            .cloned()
            .collect();
        let task_ids: HashSet<&str> = st
            .tasks
            .iter()
            .chain(st.closed.iter())
            .filter(|t| !st.lock_visible(&t.account, t.project.as_deref()))
            .map(|t| t.id.as_str())
            .collect();
        let done: Vec<DoneOccurrence> = st
            .done()
            .into_iter()
            .filter(|d| !task_ids.contains(d.task_id.as_str()))
            .filter(|d| {
                d.task_id
                    .split_once(':')
                    .is_none_or(|(acc, _)| st.lock_visible(acc, None))
            })
            .collect();
        let sync = st.sync_info(now, self.opts.demo);
        let inp = ViewInput {
            now,
            tz: &st.tz,
            cfg: &st.cfg,
            tasks: &tasks,
            events: &events,
            done: &done,
            log: &st.log,
            sync: &sync,
            generation: st.generation,
        };
        f(&inp, &st)
    }

    /// `Agenda1.Today()` JSON.
    pub fn today_json(&self) -> String {
        self.with_input(|inp, _| serde_json::to_string(&views::day_view(inp)).unwrap_or_default())
    }

    /// `Agenda1.Ahead(days)` JSON.
    pub fn ahead_json(&self, days: u32) -> String {
        self.with_input(|inp, _| {
            serde_json::to_string(&views::ahead_view(inp, days)).unwrap_or_default()
        })
    }

    /// `LockView1.Snapshot()` JSON: filtered, sanitised, bounded.
    pub fn snapshot_json(&self) -> String {
        self.with_lock_input(|inp, st| {
            let day = views::day_view(inp);
            let ahead = views::ahead_view(inp, 3);
            let state = st.lock.state(inp.now, &st.cfg.lock, &st.tz);
            let mut snap = views::lock_snapshot(inp, &day, &ahead, LockInput { state });
            sanitize(&mut snap);
            to_bounded_json(snap)
        })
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
        let fp = self.with_input(|inp, st| {
            let mut day = views::day_view(inp);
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
            format!("{:?}", st.lock.state(now, &st.cfg.lock, &st.tz)).hash(&mut h);
            h.finish()
        });
        let mut st = self.st();
        if fp != st.fingerprint {
            st.fingerprint = fp;
            st.generation += 1;
            let g = st.generation;
            drop(st);
            self.changed.send_replace(g);
        }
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
        if was == Some(true) && locked == Some(false) && st.lock.unlocked() {
            st.persist_lock();
        }
        drop(st);
        self.recompute();
    }

    fn find_task(&self, id: &str) -> Option<Task> {
        self.st().tasks.iter().find(|t| t.id == id).cloned()
    }

    async fn act(&self, task: &Task, action: Action) -> Result<(), ProviderError> {
        let tz = self.st().tz.clone();
        let mut providers = self.providers.lock().await;
        let p = providers
            .iter_mut()
            .find(|p| p.account() == task.account)
            .ok_or(ProviderError::Unsupported("account not connected"))?;
        p.act(&action, &tz).await
    }

    /// `Agenda1.Complete`.
    pub async fn complete(&self, task_id: &str) -> bool {
        let Some(task) = self.find_task(task_id) else {
            return false;
        };
        let result = self
            .act(
                &task,
                Action::Close {
                    native_id: task.native_id.clone(),
                },
            )
            .await;
        if let Err(e) = result {
            tracing::warn!(task = task_id, error = %e, "complete failed");
            return false;
        }
        tracing::info!(task = task_id, "completed");
        let now = self.now();
        {
            let mut st = self.st();
            if task.recurring && thyme_routine::is_routine_task(&task, &st.cfg.routine) {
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
        }
        self.after_action();
        true
    }

    /// `Agenda1.Snooze`.
    pub async fn snooze(&self, task_id: &str, preset: SnoozePreset) -> bool {
        let Some(task) = self.find_task(task_id) else {
            return false;
        };
        // Contract: recurring tasks are never rescheduled (their recurrence
        // could be lost). Checked here on the engine's own data, which also
        // covers tasks loaded from the cache before any provider sync.
        if task.recurring {
            tracing::info!(task = task_id, "snooze refused: recurring task");
            return false;
        }
        let due = {
            let st = self.st();
            snooze_due(&task, preset, self.now(), &st.tz)
        };
        let Some(due) = due else { return false };
        let action = Action::Reschedule {
            native_id: task.native_id.clone(),
            due: due.clone(),
        };
        if let Err(e) = self.act(&task, action).await {
            tracing::warn!(task = task_id, error = %e, "snooze failed");
            return false;
        }
        tracing::info!(task = task_id, "snoozed");
        if let Some(t) = self.st().tasks.iter_mut().find(|t| t.id == task.id) {
            t.due = Some(due);
        }
        self.after_action();
        true
    }

    /// `Agenda1.CatchUp`: advance every missed routine task to its next occurrence.
    pub async fn catch_up(&self) -> u32 {
        let ids = self.with_input(|inp, _| thyme_routine::catch_up_plan(&views::routine(inp)));
        let mut moved = 0u32;
        for id in ids {
            let Some(task) = self.find_task(&id) else {
                continue;
            };
            // Closing a one-off task would complete it for good.
            if !task.recurring {
                continue;
            }
            match self
                .act(
                    &task,
                    Action::Close {
                        native_id: task.native_id.clone(),
                    },
                )
                .await
            {
                Ok(()) => {
                    moved += 1;
                    let mut st = self.st();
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
                }
                Err(e) => tracing::warn!(task = %id, error = %e, "catch-up failed"),
            }
        }
        if moved > 0 {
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
        Ok(())
    }

    /// Re-read the config file. Providers are rebuilt only when the
    /// accounts changed or an enabled account has no provider yet; other
    /// settings apply at once. Returns whether providers were rebuilt.
    pub async fn reload(&self) -> bool {
        if !self.reload_config() {
            return false;
        }
        if let Err(e) = self.configure().await {
            tracing::warn!(error = %e, "reconfigure failed");
        }
        true
    }

    fn reload_config(&self) -> bool {
        let Some(path) = &self.opts.config_path else {
            return false;
        };
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                tracing::warn!(error = %e, "config unreadable; keeping the previous one");
                return false;
            }
        };
        match Config::from_toml(&text) {
            Ok(cfg) => {
                let mut st = self.st();
                // Rebuild providers (which drops Todoist's sync token and
                // its recurring map) only when the accounts changed, or when
                // an enabled account still has no provider (for example the
                // keyring was locked at start or a secret was just added).
                let rebuild = st.cfg.accounts != cfg.accounts
                    || cfg
                        .accounts
                        .iter()
                        .any(|a| !a.disabled && !st.connected.contains(&a.id));
                st.tz = zone(&cfg);
                st.cfg = cfg;
                rebuild
            }
            Err(e) => {
                tracing::warn!(error = %e, "config invalid; keeping the previous one");
                false
            }
        }
    }

    fn next_wake(&self) -> Timestamp {
        let now = self.now();
        let mut wake = self.st().next_sync;
        let b = self.with_input(|inp, st| {
            let mut b = views::boundaries(inp);
            b.extend(st.lock.boundaries(now, &st.cfg.lock, &st.tz));
            b
        });
        if let Some(m) = b.into_iter().filter(|b| *b > now).min() {
            wake = wake.min(m);
        }
        wake
    }

    /// The single scheduler loop: sync on the adaptive interval, wake on
    /// view boundaries (event starts, routine times, lock schedule,
    /// midnight), and react to `Refresh` and lock changes. Never returns.
    pub async fn run(self: Arc<Self>, mut locked: watch::Receiver<Option<bool>>) {
        self.set_locked(*locked.borrow());
        // Once the watcher's sender is gone, `changed()` fails at once on
        // every poll; stop polling it or the loop would spin.
        let mut watching = true;
        loop {
            let now = self.now();
            if now >= self.st().next_sync {
                self.sync_now().await;
            } else {
                self.recompute();
            }
            let wake = self.next_wake();
            let secs = u64::try_from(wake.duration_since(self.now()).as_secs().max(1)).unwrap_or(1);
            // Add a second so we land just after the boundary.
            let sleep = Duration::from_secs(secs + 1).min(MAX_SLEEP);
            tokio::select! {
                () = tokio::time::sleep(sleep) => {}
                () = self.refresh.notified() => {
                    if self.try_take_reconfigure() {
                        self.reload().await;
                    }
                    self.st().next_sync = self.now();
                }
                changed = locked.changed(), if watching => {
                    if changed.is_err() {
                        // The watcher ended; fall back to the fixed interval.
                        watching = false;
                        self.set_locked(None);
                    } else {
                        let v = *locked.borrow_and_update();
                        self.set_locked(v);
                    }
                }
            }
        }
    }

    fn try_take_reconfigure(&self) -> bool {
        self.reconfigure.swap(false, Ordering::AcqRel)
    }
}

/// The new due for a snooze.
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
}
