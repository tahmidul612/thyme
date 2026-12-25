//! `lock.hidden_projects` matches names, which can change.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n[lock]\nhidden_projects = [\"Private\"]\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

struct Setup {
    server: MockServer,
    engine: Arc<Engine>,
}

impl Setup {
    /// One task due today in the project "p".
    async fn new(projects: Value) -> Self {
        let server = MockServer::start().await;
        let store = MemoryStore::new();
        store
            .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
            .await
            .unwrap();
        let opts = EngineOptions {
            clock: Clock::Manual(Arc::new(Mutex::new(
                "2026-11-27T10:00:00Z".parse().unwrap(),
            ))),
            todoist_base: Some(server.uri()),
            ..EngineOptions::default()
        };
        let cfg = Config::from_toml(CONFIG).unwrap();
        let engine = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
        engine.configure().await.unwrap();
        let s = Self { server, engine };
        let task = json!({"id": "1", "content": "Call the clinic", "project_id": "p",
            "due": {"date": "2026-11-27"}});
        s.sync(true, projects, json!([task])).await;
        s
    }

    async fn sync(&self, full: bool, projects: Value, items: Value) {
        self.server.reset().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "sync_token": "t", "full_sync": full, "projects": projects, "items": items})))
            .mount(&self.server)
            .await;
        self.engine.sync_now().await;
    }

    fn on_lock(&self) -> bool {
        assert!(self.engine.today_json().contains("clinic"));
        self.engine.snapshot_json().contains("clinic")
    }
}

#[tokio::test(flavor = "current_thread")]
async fn renaming_a_project_to_a_hidden_name_hides_its_tasks() {
    let s = Setup::new(json!([{"id": "p", "name": "Home"}])).await;
    assert!(s.on_lock());
    // Todoist sends the project, not its tasks.
    s.sync(false, json!([{"id": "p", "name": "Private"}]), json!([]))
        .await;
    assert!(!s.on_lock());
    s.sync(false, json!([]), json!([])).await;
    assert!(!s.on_lock());
}

#[tokio::test(flavor = "current_thread")]
async fn a_task_in_an_unknown_project_is_hidden_until_the_name_is_known() {
    let s = Setup::new(json!([])).await;
    assert!(!s.on_lock());
    s.sync(false, json!([{"id": "p", "name": "Home"}]), json!([]))
        .await;
    assert!(s.on_lock());
}
