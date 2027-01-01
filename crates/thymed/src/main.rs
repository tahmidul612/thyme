//! `thymed`: the Thyme daemon.

use std::path::PathBuf;
use std::time::Duration;

use anyhow::{Context, Result};
use clap::Parser;
use thyme_auth::{AnyStore, KeyringStore};
use thyme_engine::{Engine, EngineOptions, SecretConnector, paths};
use thyme_model::config::Config;
use thyme_model::ids::BUS_NAME;
use thymed::notify;
use tokio::sync::watch;

/// Thyme daemon: syncs tasks and calendars and serves them on the session bus.
#[derive(Debug, Parser)]
#[command(name = "thymed", version)]
struct Args {
    /// Serve invented demo data; no network, keyring or cache is used.
    #[arg(long)]
    demo: bool,
    /// Config file (default: `$XDG_CONFIG_HOME/thyme/config.toml`).
    #[arg(long, value_name = "PATH")]
    config: Option<PathBuf>,
    /// Do not watch logind (use the fixed sync interval).
    #[arg(long)]
    no_logind: bool,
}

/// The config, and why it could not be used if it could not. A missing file
/// is an empty config.
fn load_config(path: Option<&PathBuf>) -> (Config, Option<String>) {
    let Some(path) = path else {
        return (Config::default(), None);
    };
    match std::fs::read_to_string(path) {
        Ok(text) => match Config::from_toml(&text) {
            Ok(c) => (c, None),
            Err(e) => {
                // Not `e`: it quotes the line, which may hold a misplaced secret.
                let e = e.summary(&text);
                tracing::error!(error = %e, "config invalid; using defaults");
                (Config::default(), Some(e))
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Config::default(), None),
        Err(e) => {
            tracing::error!(error = %e, "config unreadable; using defaults");
            (Config::default(), Some(e.to_string()))
        }
    }
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("THYME_LOG")
                .unwrap_or_else(|_| "info".into()),
        )
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .without_time()
        .init();
    let args = Args::parse();

    let config_path = args.config.clone().or_else(paths::config_file);
    let (mut cfg, config_error) = load_config(config_path.as_ref());
    if args.demo {
        // Demo keeps the user's display settings but no accounts.
        cfg.accounts.clear();
    }
    // The Secret Service can start after us at login; the engine keeps
    // retrying through this connector until it answers.
    let secret_connector = (!args.demo).then(|| {
        SecretConnector::new(|| async { KeyringStore::connect().await.map(AnyStore::Keyring) })
    });
    let opts = EngineOptions {
        demo: args.demo,
        config_path: if args.demo { None } else { config_path },
        cache_path: if args.demo { None } else { paths::cache_db() },
        learned_path: if args.demo {
            None
        } else {
            paths::learned_file()
        },
        secret_connector,
        config_error,
        watches_lock: !args.no_logind,
        ..EngineOptions::default()
    };
    let engine = Engine::new(cfg, opts, None).context("starting the engine")?;
    if args.demo {
        engine.configure().await.context("configuring the demo")?;
    }
    // Otherwise `run` connects the accounts, once we are on the bus: reading
    // secrets can wait on a keyring prompt, and clients (and systemd's start
    // timeout) must not wait with it. Until then the cached views are served.

    let conn = zbus::Connection::session()
        .await
        .context("connecting to the session bus")?;
    thymed::dbus::serve_and_claim(&conn, &engine)
        .await
        .with_context(|| format!("claiming {BUS_NAME} (is another thymed running?)"))?;
    tracing::info!(demo = args.demo, name = BUS_NAME, "serving");

    let (lock_tx, lock_rx) = watch::channel(None);
    if args.no_logind {
        drop(lock_tx);
    } else {
        tokio::spawn(thymed::logind::watch_locked(lock_tx));
        tokio::spawn(thymed::logind::watch_resume(engine.clone()));
    }
    tokio::spawn(thymed::dbus::forward_changes(conn.clone(), engine.clone()));

    let (told, feedback) = tokio::sync::mpsc::unbounded_channel();
    let sender = tokio::spawn(notify::run(
        conn.clone(),
        notify::icon(&notify::data_dirs()),
        engine.connect_nudges(),
        told,
    ));
    tokio::spawn(notify::answer(engine.clone(), feedback));

    let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
    tokio::select! {
        () = engine.clone().run(lock_rx) => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("interrupted"),
        _ = term.recv() => tracing::info!("terminated"),
        // Without the bus nobody can reach us, and a new session starts its
        // own daemon; staying would only keep syncing in the background.
        () = conn.closed() => tracing::info!("the session bus is gone"),
    }
    // Take down our notifications: their buttons would do nothing now. If this
    // hangs, leaving the bus still ends Do Not Disturb.
    engine.disconnect_nudges();
    let _ = tokio::time::timeout(Duration::from_secs(2), sender).await;
    Ok(())
}
