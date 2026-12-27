//! Screen lock state from logind's `LockedHint`, and resume-from-suspend
//! notifications. Both are best effort: without logind the engine uses the
//! fixed fallback interval.

use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use thyme_engine::Engine;
use tokio::sync::watch;
use zbus::OwnedObjectPath;
use zbus::{Connection, proxy};

#[proxy(
    interface = "org.freedesktop.login1.User",
    default_service = "org.freedesktop.login1"
)]
trait User {
    #[zbus(property)]
    fn display(&self) -> zbus::Result<(String, OwnedObjectPath)>;
}

#[proxy(
    interface = "org.freedesktop.login1.Session",
    default_service = "org.freedesktop.login1"
)]
trait Session {
    #[zbus(property)]
    fn locked_hint(&self) -> zbus::Result<bool>;
}

#[proxy(
    interface = "org.freedesktop.login1.Manager",
    default_service = "org.freedesktop.login1",
    default_path = "/org/freedesktop/login1"
)]
trait Manager {
    #[zbus(signal)]
    fn prepare_for_sleep(&self, start: bool) -> zbus::Result<()>;
}

async fn session_proxy(system: &Connection) -> zbus::Result<SessionProxy<'static>> {
    // `user/self` resolves to the caller's user, which works from a
    // systemd --user service (unlike `session/auto`).
    let user = UserProxy::builder(system)
        .path("/org/freedesktop/login1/user/self")
        .build()
        .await?;
    let (_, path) = user.display().await?;
    SessionProxy::builder(system).path(path).build().await
}

/// First wait before asking logind again; it doubles up to [`MAX_RETRY`].
const FIRST_RETRY: Duration = Duration::from_secs(10);
/// Longest wait between tries.
const MAX_RETRY: Duration = Duration::from_mins(10);

/// Watch `LockedHint`, sending `Some(locked)`; sends `None` and returns if
/// there is no system bus.
pub async fn watch_locked(tx: watch::Sender<Option<bool>>) {
    match Connection::system().await {
        Ok(system) => watch_locked_on(&system, tx, FIRST_RETRY).await,
        Err(e) => {
            tracing::info!(error = %e, "no system bus; using the fixed sync interval");
            tx.send_replace(None);
        }
    }
}

/// [`watch_locked`] on a given bus. At login the daemon can be up before
/// logind has a display session for the user, so a failure is retried.
pub async fn watch_locked_on(
    system: &Connection,
    tx: watch::Sender<Option<bool>>,
    first_retry: Duration,
) {
    let mut wait = first_retry;
    loop {
        let session = match session_proxy(system).await {
            Ok(s) => s.locked_hint().await.map(|v| (s, v)),
            Err(e) => Err(e),
        };
        match session {
            Ok((session, locked)) => {
                tx.send_replace(Some(locked));
                follow(&session, &tx).await;
                return;
            }
            Err(e) => {
                if wait == first_retry {
                    tracing::info!(error = %e, "no logind session yet; using the fixed sync interval");
                }
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = system.closed() => return,
                }
                wait = (wait * 2).min(MAX_RETRY);
            }
        }
    }
}

async fn follow(session: &SessionProxy<'_>, tx: &watch::Sender<Option<bool>>) {
    let mut changes = session.receive_locked_hint_changed().await;
    while let Some(change) = changes.next().await {
        if let Ok(v) = change.get().await {
            tracing::debug!(locked = v, "lock state changed");
            tx.send_replace(Some(v));
        }
    }
    tx.send_replace(None);
}

/// Request a sync after resume from suspend.
pub async fn watch_resume(engine: Arc<Engine>) {
    let Ok(system) = Connection::system().await else {
        return;
    };
    let Ok(manager) = ManagerProxy::new(&system).await else {
        return;
    };
    let Ok(mut stream) = manager.receive_prepare_for_sleep().await else {
        return;
    };
    while let Some(signal) = stream.next().await {
        if let Ok(args) = signal.args()
            && !args.start
        {
            tracing::info!("resumed; syncing");
            engine.request_sync();
        }
    }
}
