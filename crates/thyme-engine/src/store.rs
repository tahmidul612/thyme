//! SQLite cache: the last good tasks and events per account, account
//! health, the routine log and the lock control state. No secrets.

use std::path::Path;

use jiff::Timestamp;
use jiff::civil::Date;
use rusqlite::{Connection, OptionalExtension, params};
use thyme_model::views::SyncState;
use thyme_model::{ClockTime, Event, Task};

/// Store errors.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// SQLite failure.
    #[error("cache database: {0}")]
    Sql(#[from] rusqlite::Error),
    /// Bad JSON in a row.
    #[error("cache row: {0}")]
    Json(#[from] serde_json::Error),
}

/// One row of the routine log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    /// Task id.
    pub task_id: String,
    /// Day.
    pub date: Date,
    /// Time.
    pub time: ClockTime,
    /// Title.
    pub title: String,
    /// `true` done, `false` missed.
    pub done: bool,
}

/// Persisted health of one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthRow {
    /// Account id.
    pub account: String,
    /// Last state.
    pub state: SyncState,
    /// Last successful sync.
    pub last_ok: Option<Timestamp>,
}

/// The cache database.
#[derive(Debug)]
pub struct Store {
    conn: Connection,
}

const SCHEMA: &str = "
PRAGMA journal_mode = WAL;
PRAGMA synchronous = NORMAL;
CREATE TABLE IF NOT EXISTS tasks (account TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY (account, id));
CREATE TABLE IF NOT EXISTS events (account TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL, PRIMARY KEY (account, id));
CREATE TABLE IF NOT EXISTS health (account TEXT PRIMARY KEY, state TEXT NOT NULL, last_ok INTEGER);
CREATE TABLE IF NOT EXISTS routine_log (task_id TEXT NOT NULL, date TEXT NOT NULL, time TEXT NOT NULL, title TEXT NOT NULL, done INTEGER NOT NULL, PRIMARY KEY (task_id, date, time));
CREATE TABLE IF NOT EXISTS kv (key TEXT PRIMARY KEY, value TEXT NOT NULL);
";

fn state_str(s: SyncState) -> &'static str {
    match s {
        SyncState::Ok => "ok",
        SyncState::Stale => "stale",
        SyncState::Offline => "offline",
        SyncState::SecretsLocked => "secrets_locked",
        SyncState::NeedsSignin => "needs_signin",
    }
}

fn parse_state(s: &str) -> SyncState {
    match s {
        "stale" => SyncState::Stale,
        "offline" => SyncState::Offline,
        "secrets_locked" => SyncState::SecretsLocked,
        "needs_signin" => SyncState::NeedsSignin,
        _ => SyncState::Ok,
    }
}

impl Store {
    /// Open (or create) the cache at `path` with mode 0600.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(dir) = path.parent() {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            // 0700: the WAL and SHM side files follow the umask, so the
            // directory is what keeps task titles private.
            let _ = std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir);
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
        }
        let conn = Connection::open(path)?;
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Self::init(conn)
    }

    /// In-memory store (demo mode and tests).
    ///
    /// # Errors
    /// SQLite failures.
    pub fn in_memory() -> Result<Self, StoreError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    /// Replace all tasks of an account.
    ///
    /// # Errors
    /// SQLite or JSON failures.
    pub fn replace_tasks(&mut self, account: &str, tasks: &[&Task]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM tasks WHERE account = ?1", params![account])?;
        {
            let mut stmt =
                tx.prepare("INSERT INTO tasks (account, id, data) VALUES (?1, ?2, ?3)")?;
            for t in tasks {
                stmt.execute(params![account, t.id, serde_json::to_string(t)?])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Replace all events of an account.
    ///
    /// # Errors
    /// SQLite or JSON failures.
    pub fn replace_events(&mut self, account: &str, events: &[Event]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM events WHERE account = ?1", params![account])?;
        {
            let mut stmt = tx
                .prepare("INSERT OR REPLACE INTO events (account, id, data) VALUES (?1, ?2, ?3)")?;
            for e in events {
                stmt.execute(params![account, e.id, serde_json::to_string(e)?])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// All cached tasks.
    ///
    /// # Errors
    /// SQLite or JSON failures.
    pub fn load_tasks(&self) -> Result<Vec<Task>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT data FROM tasks")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    /// All cached events.
    ///
    /// # Errors
    /// SQLite or JSON failures.
    pub fn load_events(&self) -> Result<Vec<Event>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT data FROM events")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(serde_json::from_str(&r?)?);
        }
        Ok(out)
    }

    /// Drop cached rows of accounts not in `keep`.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn retain_accounts(&mut self, keep: &[&str]) -> Result<(), StoreError> {
        for table in ["tasks", "events", "health"] {
            let accounts: Vec<String> = {
                let mut stmt = self
                    .conn
                    .prepare(&format!("SELECT DISTINCT account FROM {table}"))?;
                stmt.query_map([], |r| r.get(0))?
                    .collect::<Result<_, _>>()?
            };
            for a in accounts.iter().filter(|a| !keep.contains(&a.as_str())) {
                self.conn.execute(
                    &format!("DELETE FROM {table} WHERE account = ?1"),
                    params![a],
                )?;
            }
        }
        Ok(())
    }

    /// Save account health.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn save_health(&self, row: &HealthRow) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO health (account, state, last_ok) VALUES (?1, ?2, ?3)",
            params![
                row.account,
                state_str(row.state),
                row.last_ok.map(Timestamp::as_second)
            ],
        )?;
        Ok(())
    }

    /// Load all account health rows.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn load_health(&self) -> Result<Vec<HealthRow>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT account, state, last_ok FROM health")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (account, state, last_ok) = r?;
            out.push(HealthRow {
                account,
                state: parse_state(&state),
                last_ok: last_ok.and_then(|s| Timestamp::from_second(s).ok()),
            });
        }
        Ok(out)
    }

    /// Record a routine outcome; a later `done` overrides `missed`.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn log_routine(&self, e: &LogEntry) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT INTO routine_log (task_id, date, time, title, done) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (task_id, date, time) DO UPDATE SET done = MAX(done, excluded.done), title = excluded.title",
            params![e.task_id, e.date.to_string(), e.time.to_string(), e.title, i32::from(e.done)],
        )?;
        Ok(())
    }

    /// Routine log entries from `since` on.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn routine_log_since(&self, since: Date) -> Result<Vec<LogEntry>, StoreError> {
        let mut stmt = self
            .conn
            .prepare("SELECT task_id, date, time, title, done FROM routine_log WHERE date >= ?1 ORDER BY date, time")?;
        let rows = stmt.query_map(params![since.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, i32>(4)?,
            ))
        })?;
        let mut out = Vec::new();
        for r in rows {
            let (task_id, date, time, title, done) = r?;
            let (Ok(date), Ok(time)) = (date.parse(), time.parse()) else {
                continue;
            };
            out.push(LogEntry {
                task_id,
                date,
                time,
                title,
                done: done != 0,
            });
        }
        Ok(out)
    }

    /// Forget log entries older than `before`.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn prune_log(&self, before: Date) -> Result<(), StoreError> {
        self.conn.execute(
            "DELETE FROM routine_log WHERE date < ?1",
            params![before.to_string()],
        )?;
        Ok(())
    }

    /// Read a value.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn kv_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM kv WHERE key = ?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    /// Write a value.
    ///
    /// # Errors
    /// SQLite failures.
    pub fn kv_set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO kv (key, value) VALUES (?1, ?2)",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn log_done_overrides_missed() {
        let s = Store::in_memory().unwrap();
        let mut e = LogEntry {
            task_id: "t".into(),
            date: date(2026, 11, 27),
            time: "08:00".parse().unwrap(),
            title: "x".into(),
            done: true,
        };
        s.log_routine(&e).unwrap();
        e.done = false;
        s.log_routine(&e).unwrap();
        assert!(s.routine_log_since(date(2026, 11, 1)).unwrap()[0].done);
    }

    #[test]
    fn cache_directory_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("thyme/c.sqlite");
        Store::open(&p).unwrap();
        let mode = std::fs::metadata(p.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
    }

    #[test]
    fn health_and_kv_persist_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.sqlite");
        {
            let s = Store::open(&p).unwrap();
            s.kv_set("lock", "{}").unwrap();
            s.save_health(&HealthRow {
                account: "a".into(),
                state: SyncState::Offline,
                last_ok: Some(Timestamp::UNIX_EPOCH),
            })
            .unwrap();
        }
        let s = Store::open(&p).unwrap();
        assert_eq!(s.kv_get("lock").unwrap().as_deref(), Some("{}"));
        assert_eq!(s.load_health().unwrap()[0].state, SyncState::Offline);
    }
}
