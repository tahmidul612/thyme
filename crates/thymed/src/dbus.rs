//! `Agenda1`, `LockView1`, `Control1` and `Settings1`. Contract: `docs/api/dbus.md`.
//
// The `#[interface]` macro generates undocumented signal helpers.
#![allow(missing_docs)]
// D-Bus method arguments arrive owned.
#![allow(clippy::needless_pass_by_value)]

use std::sync::Arc;

use thyme_engine::{Engine, SettingsError, SnoozePreset};
use thyme_model::ids::{BUS_NAME, OBJECT_PATH};
use zbus::object_server::SignalEmitter;
use zbus::{Connection, fdo, interface};

/// `io.github.tahmidul612.Thyme.Agenda1`: read and act (panel, popup, desktop, CLI).
#[derive(Debug, Clone)]
pub struct Agenda {
    engine: Arc<Engine>,
}

#[interface(name = "io.github.tahmidul612.Thyme.Agenda1")]
impl Agenda {
    /// A `DayView` JSON string.
    fn today(&self) -> String {
        self.engine.today_json()
    }

    /// An `AheadView` JSON string; `days` is clamped to 1–7.
    fn ahead(&self, days: u32) -> String {
        self.engine.ahead_json(days)
    }

    /// Close a task at its provider.
    async fn complete(&self, task_id: String) -> bool {
        self.engine.complete(&task_id).await
    }

    /// Snooze a task: `later_today`, `tomorrow` or `next_week`.
    async fn snooze(&self, task_id: String, preset: String) -> fdo::Result<bool> {
        let p = SnoozePreset::parse(&preset)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("unknown preset {preset:?}")))?;
        Ok(self.engine.snooze(&task_id, p).await)
    }

    /// Move missed routine occurrences to their next occurrence.
    async fn catch_up(&self) -> u32 {
        self.engine.catch_up().await
    }

    /// Move every overdue task that doesn't repeat to today.
    async fn move_overdue(&self) -> u32 {
        self.engine.move_overdue().await
    }

    /// Open the event's meeting link; clients never see the URL.
    fn join(&self, event_id: String) -> bool {
        self.engine.join(&event_id)
    }

    /// Forget the learned ranking.
    fn reset_learning(&self) -> bool {
        self.engine.reset_learning()
    }

    /// Request an immediate sync (and a config reload).
    fn refresh(&self) {
        self.engine.request_refresh();
    }

    /// Emitted after any change to the views.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>, generation: u32) -> zbus::Result<()>;
}

/// `io.github.tahmidul612.Thyme.LockView1`: read-only. It must never gain a
/// method that writes.
#[derive(Debug, Clone)]
pub struct LockView {
    engine: Arc<Engine>,
}

#[interface(name = "io.github.tahmidul612.Thyme.LockView1")]
impl LockView {
    /// The sanitised `LockSnapshot` JSON (at most 16 KiB).
    fn snapshot(&self) -> String {
        self.engine.snapshot_json()
    }

    /// Pull `Snapshot()` again.
    #[zbus(signal)]
    async fn changed(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// `io.github.tahmidul612.Thyme.Control1`: display control only.
#[derive(Debug, Clone)]
pub struct Control {
    engine: Arc<Engine>,
}

fn invalid(e: &thyme_engine::EngineError) -> fdo::Error {
    fdo::Error::InvalidArgs(e.to_string())
}

#[interface(name = "io.github.tahmidul612.Thyme.Control1")]
impl Control {
    /// `on` or `off`, now.
    fn set_lockscreen(&self, state: String) -> fdo::Result<()> {
        self.engine.set_lockscreen(&state).map_err(|e| invalid(&e))
    }

    /// One-shot at the next `HH:MM`; replaces a pending one for that state.
    fn set_lockscreen_at(&self, state: String, at: String) -> fdo::Result<()> {
        self.engine
            .set_lockscreen_at(&state, &at)
            .map_err(|e| invalid(&e))
    }

    /// Status JSON.
    fn status(&self) -> String {
        self.engine.status_json()
    }
}

/// `io.github.tahmidul612.Thyme.Settings1`: reads and edits the config file
/// for the settings page. It must never carry a secret.
#[derive(Debug, Clone)]
pub struct Settings {
    engine: Arc<Engine>,
}

/// `Settings1` errors by their D-Bus names.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "io.github.tahmidul612.Thyme.Error")]
pub enum SettingsFault {
    #[zbus(error)]
    ZBus(zbus::Error),
    Conflict(String),
    InvalidValue(String),
    ConfigInvalid(String),
    NotSaved(String),
    Unavailable(String),
    ScreenLocked(String),
}

impl From<SettingsError> for SettingsFault {
    fn from(e: SettingsError) -> Self {
        let text = e.to_string();
        match e {
            SettingsError::Conflict => Self::Conflict(text),
            SettingsError::InvalidValue(_) => Self::InvalidValue(text),
            SettingsError::ConfigInvalid(_) => Self::ConfigInvalid(text),
            SettingsError::NotSaved(_) => Self::NotSaved(text),
            SettingsError::Unavailable(_) => Self::Unavailable(text),
            SettingsError::ScreenLocked => Self::ScreenLocked(text),
        }
    }
}

#[interface(name = "io.github.tahmidul612.Thyme.Settings1")]
impl Settings {
    /// A `SettingsView` JSON string.
    async fn get(&self) -> Result<String, SettingsFault> {
        self.engine.lock_state_told().await;
        Ok(self.engine.settings_json()?)
    }

    /// Make `changes` (JSON) if the file is still `revision`.
    async fn apply(&self, revision: String, changes: String) -> Result<String, SettingsFault> {
        self.engine.lock_state_told().await;
        Ok(self.engine.apply_settings(&revision, &changes)?)
    }

    /// A `CalendarsView` JSON string, from the account's server.
    async fn calendars(&self, account_id: String) -> Result<String, SettingsFault> {
        self.engine.lock_state_told().await;
        Ok(self.engine.calendars_json(&account_id).await?)
    }
}

/// Register the interfaces on `conn` at the object path.
///
/// # Errors
/// D-Bus failures.
pub async fn serve(conn: &Connection, engine: &Arc<Engine>) -> zbus::Result<()> {
    let server = conn.object_server();
    server
        .at(
            OBJECT_PATH,
            Agenda {
                engine: engine.clone(),
            },
        )
        .await?;
    server
        .at(
            OBJECT_PATH,
            LockView {
                engine: engine.clone(),
            },
        )
        .await?;
    server
        .at(
            OBJECT_PATH,
            Control {
                engine: engine.clone(),
            },
        )
        .await?;
    server
        .at(
            OBJECT_PATH,
            Settings {
                engine: engine.clone(),
            },
        )
        .await?;
    Ok(())
}

/// Serve and claim the well-known name.
///
/// # Errors
/// D-Bus failures, including the name being owned by another process.
pub async fn serve_and_claim(conn: &Connection, engine: &Arc<Engine>) -> zbus::Result<()> {
    serve(conn, engine).await?;
    conn.request_name_with_flags(BUS_NAME, zbus::fdo::RequestNameFlags::DO_NOT_QUEUE)
        .await?;
    Ok(())
}

/// Forward engine generation changes as `Changed` signals. Runs until the
/// engine is dropped.
pub async fn forward_changes(conn: Connection, engine: Arc<Engine>) {
    let mut rx = engine.subscribe();
    drop(engine);
    while rx.changed().await.is_ok() {
        let generation = *rx.borrow_and_update();
        // The contract's generation is a u32; wrap rather than fail.
        let g = u32::try_from(generation % (u64::from(u32::MAX) + 1)).unwrap_or(0);
        let Ok(emitter) = SignalEmitter::new(&conn, OBJECT_PATH) else {
            continue;
        };
        if let Err(e) = Agenda::changed(&emitter, g).await {
            tracing::warn!(error = %e, "Agenda1.Changed failed");
        }
        if let Err(e) = LockView::changed(&emitter).await {
            tracing::warn!(error = %e, "LockView1.Changed failed");
        }
    }
}
