//! The daemon's engine and D-Bus surface against a local fixture server, for
//! `scripts/bench/resources.sh`. Secrets come from memory, plain http is
//! allowed, and logind is not watched; everything else is what `thymed` runs.
//!
//! Usage: `bench_daemon http://127.0.0.1:PORT CACHE_FILE`
#![allow(clippy::unwrap_used, clippy::expect_used)]

use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Engine, EngineOptions};
use thyme_model::config::Config;
use tokio::sync::watch;

const CONFIG: &str = r#"
[[accounts]]
id = "todoist"
kind = "todoist"
name = "Todoist"

[[accounts]]
id = "ics-big"
kind = "ics"
name = "Big"
"#;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut args = std::env::args().skip(1);
    let base = args.next().expect("fixture server URL");
    let cache = args.next().expect("cache file");
    let store = MemoryStore::new();
    for (id, secret) in [
        ("todoist", "bench-token-not-real".to_owned()),
        ("ics-big", format!("{base}/cal.ics")),
    ] {
        store
            .put(&SecretKey::new(id), &Secret::new(secret))
            .await
            .unwrap();
    }
    let opts = EngineOptions {
        cache_path: Some(cache.into()),
        todoist_base: Some(format!("{base}/api/v1")),
        allow_http: true,
        ..EngineOptions::default()
    };
    let engine = Engine::new(
        Config::from_toml(CONFIG).unwrap(),
        opts,
        Some(AnyStore::Memory(store)),
    )
    .unwrap();
    engine.configure().await.unwrap();
    let conn = zbus::Connection::session().await.unwrap();
    thymed::dbus::serve_and_claim(&conn, &engine).await.unwrap();
    tokio::spawn(thymed::dbus::forward_changes(conn.clone(), engine.clone()));
    // Unlocked: the 2-minute interval, the most active state.
    let (_lock, rx) = watch::channel(Some(false));
    engine.run(rx).await;
}
