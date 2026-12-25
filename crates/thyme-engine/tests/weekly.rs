//! Honest counts: skipped tasks, the weekly review, and moving overdue
//! tasks to today.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

fn item(id: &str, due: Option<&str>, recurring: bool) -> Value {
    let due = due.map(|d| json!({"date": d, "string": "every day", "is_recurring": recurring}));
    json!({"id": id, "content": id, "project_id": "p", "priority": 4, "due": due,
        "duration": {"amount": 60, "unit": "minute"}, "checked": false, "is_deleted": false})
}

struct Setup {
    server: MockServer,
    now: Arc<Mutex<Timestamp>>,
    dir: tempfile::TempDir,
}

impl Setup {
    async fn new(now: &str, items: &[Value]) -> Self {
        let s = Self {
            server: MockServer::start().await,
            now: Arc::new(Mutex::new(now.parse().unwrap())),
            dir: tempfile::tempdir().unwrap(),
        };
        s.serve(items).await;
        s
    }

    fn set_now(&self, now: &str) {
        *self.now.lock().unwrap() = now.parse().unwrap();
    }

    /// Answer every sync from now on with these items, as a full sync.
    async fn serve(&self, items: &[Value]) {
        self.server.reset().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/sync"))
            .and(body_string_contains("sync_token="))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "sync_token": "tok", "full_sync": true,
                "projects": [{"id": "p", "name": "Home"}], "items": items})))
            .mount(&self.server)
            .await;
    }

    /// A daemon start: the cache is kept from the previous one.
    async fn engine(&self, extra: &str) -> Arc<Engine> {
        let store = MemoryStore::new();
        store
            .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
            .await
            .unwrap();
        let opts = EngineOptions {
            clock: Clock::Manual(self.now.clone()),
            cache_path: Some(self.dir.path().join("cache.sqlite")),
            todoist_base: Some(format!("{}/api/v1", self.server.uri())),
            ..EngineOptions::default()
        };
        let cfg = Config::from_toml(&format!("{CONFIG}{extra}")).unwrap();
        let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
        e.configure().await.unwrap();
        e.sync_now().await;
        e
    }
}

fn today(e: &Engine) -> Value {
    serde_json::from_str(&e.today_json()).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn a_task_that_became_unreadable_is_kept_and_not_logged_as_done() {
    let tea = item("tea", Some("2026-11-27T10:00:00"), true);
    let call = item("call", Some("2026-11-27"), false);
    let s = Setup::new("2026-11-27T10:05:00Z", &[tea.clone(), call.clone()]).await;
    let before = today(&*s.engine("").await);
    assert_eq!(before["routine"]["total"], 1);

    let mut unreadable = tea;
    unreadable["labels"] = json!("not a list");
    s.serve(&[unreadable, call.clone()]).await;
    let e = s.engine("").await;
    assert_eq!(today(&e)["routine"], before["routine"]);
    // It is still there after another start, too.
    let e2 = s.engine("").await;
    assert_eq!(today(&e2)["routine"], before["routine"]);

    // Once the source stops sending it, it is gone.
    s.serve(&[call]).await;
    e.sync_now().await;
    assert_eq!(today(&e)["routine"]["done"], 1);
}
