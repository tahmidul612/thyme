//! `Settings1` in the engine: a change reaches the providers too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use serde_json::Value;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Engine, EngineOptions};
use thyme_model::config::Config;

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[tokio::test]
async fn a_changed_account_is_reconnected_by_the_next_round() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    let text = "[[accounts]]\nid = \"cal\"\nkind = \"ics\"\nname = \"Cal\"\n";
    std::fs::write(&path, text).unwrap();
    let store = MemoryStore::new();
    let secret = Secret::new("https://calendar.invalid/secret.ics");
    store.put(&SecretKey::new("cal"), &secret).await.unwrap();
    let opts = EngineOptions {
        config_path: Some(path),
        ..EngineOptions::default()
    };
    let cfg = Config::from_toml(text).unwrap();
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    let accounts = || json(&e.status_json())["accounts"].as_array().unwrap().len();
    assert_eq!(accounts(), 1);

    let view = json(&e.settings_json().unwrap());
    let off = r#"{"accounts": {"cal": {"disabled": true}}}"#;
    let view = e.apply_settings(view["revision"].as_str().unwrap(), off);
    let view = view.unwrap();
    assert!(!view.contains("calendar.invalid"), "no secret comes back");
    // The file is what we use already, but the providers are still behind.
    assert!(e.reload().await);
    assert_eq!(accounts(), 0);
    assert!(!e.reload().await, "nothing left to do");
}
