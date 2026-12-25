//! `lock.hidden_projects` matches names, which can change.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n[lock]\nhidden_projects = []\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

fn clinic() -> Value {
    json!({"id": "1", "content": "Call the clinic", "project_id": "p",
        "due": {"date": "2026-11-27"}})
}

fn hide(dir: &tempfile::TempDir, names: &[&str]) {
    let list = format!("hidden_projects = {names:?}");
    let text = CONFIG.replace("hidden_projects = []", &list);
    std::fs::write(dir.path().join("config.toml"), text).unwrap();
}

async fn start(server: &MockServer, dir: &tempfile::TempDir) -> Arc<Engine> {
    let store = MemoryStore::new();
    store
        .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
        .await
        .unwrap();
    let config = dir.path().join("config.toml");
    let opts = EngineOptions {
        clock: Clock::Manual(Arc::new(Mutex::new(
            "2026-11-27T10:00:00Z".parse().unwrap(),
        ))),
        cache_path: Some(dir.path().join("cache.sqlite")),
        config_path: Some(config.clone()),
        todoist_base: Some(server.uri()),
        ..EngineOptions::default()
    };
    let cfg = Config::from_toml(&std::fs::read_to_string(config).unwrap()).unwrap();
    let engine = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    engine.configure().await.unwrap();
    engine
}

struct Setup {
    server: MockServer,
    engine: Arc<Engine>,
    dir: tempfile::TempDir,
}

impl Setup {
    /// One task due today in the project "p"; "Private" is hidden.
    async fn new(projects: Value) -> Self {
        let server = MockServer::start().await;
        let dir = tempfile::tempdir().unwrap();
        hide(&dir, &["Private"]);
        let engine = start(&server, &dir).await;
        let s = Self {
            server,
            engine,
            dir,
        };
        s.sync(true, projects, json!([clinic()])).await;
        s
    }

    /// Stop the daemon, and start it again on the same cache.
    async fn restart(self) -> Self {
        let Self {
            server,
            engine,
            dir,
        } = self;
        drop(engine);
        let engine = start(&server, &dir).await;
        Self {
            server,
            engine,
            dir,
        }
    }

    async fn set_hidden(&self, names: &[&str]) {
        hide(&self.dir, names);
        self.engine.reload().await;
    }

    fn renamed(&self) -> Value {
        let status: Value = serde_json::from_str(&self.engine.status_json()).unwrap();
        status["renamed_hidden_projects"].clone()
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

fn p(name: &str) -> Value {
    json!([{"id": "p", "name": name}])
}

#[tokio::test(flavor = "current_thread")]
async fn a_hidden_project_stays_hidden_when_it_is_renamed() {
    let s = Setup::new(p("private")).await;
    assert!(!s.on_lock());
    assert_eq!(s.renamed(), json!([]));
    s.sync(false, p("Health"), json!([])).await;
    assert!(!s.on_lock());
    let says = json!([{"hidden_as": "Private", "name": "Health"}]);
    assert_eq!(s.renamed(), says);

    // Also after a restart, before and after its first sync, and for a
    // task that is new.
    let s = s.restart().await;
    assert!(!s.on_lock());
    assert_eq!(s.renamed(), says);
    let new = json!({"id": "2", "content": "Ring the clinic", "project_id": "p",
        "due": {"date": "2026-11-27"}});
    s.sync(true, p("Health"), json!([clinic(), new])).await;
    assert!(!s.on_lock());

    // Another change to the config keeps it hidden; the new name settles it.
    s.set_hidden(&["Private", "Work"]).await;
    assert!(!s.on_lock());
    s.set_hidden(&["Health"]).await;
    assert!(!s.on_lock());
    assert_eq!(s.renamed(), json!([]));
    // Only removing the name it is hidden by shows it.
    s.set_hidden(&["Work"]).await;
    assert!(s.on_lock());
}

#[tokio::test(flavor = "current_thread")]
async fn a_rename_while_the_daemon_is_off_does_not_show_a_hidden_project() {
    let s = Setup::new(p("Private")).await.restart().await;
    s.sync(true, p("Health"), json!([clinic()])).await;
    assert!(!s.on_lock());
}

#[tokio::test(flavor = "current_thread")]
async fn a_project_hidden_later_is_remembered_even_without_tasks() {
    let s = Setup::new(json!([{"id": "p", "name": "Home"}, {"id": "q", "name": "Empty"}])).await;
    s.set_hidden(&["Empty"]).await;
    s.sync(false, json!([{"id": "q", "name": "Full"}]), json!([]))
        .await;
    let moved = json!({"id": "1", "content": "Call the clinic", "project_id": "q",
        "due": {"date": "2026-11-27"}});
    s.sync(false, json!([]), json!([moved])).await;
    assert!(!s.on_lock());
}

#[tokio::test(flavor = "current_thread")]
async fn a_broken_config_forgets_nothing() {
    let s = Setup::new(p("Private")).await;
    s.sync(false, p("Health"), json!([])).await;
    let good = std::fs::read_to_string(s.dir.path().join("config.toml")).unwrap();
    std::fs::write(s.dir.path().join("config.toml"), "[lock").unwrap();
    s.engine.reload().await;
    assert!(!s.on_lock());

    // The daemon then starts without a usable config, and later gets it back.
    let opts = EngineOptions {
        cache_path: Some(s.dir.path().join("cache.sqlite")),
        config_error: Some("line 1".to_owned()),
        ..EngineOptions::default()
    };
    drop(Engine::new(Config::default(), opts, None).unwrap());
    std::fs::write(s.dir.path().join("config.toml"), good).unwrap();
    let s = s.restart().await;
    assert!(!s.on_lock());
}

#[tokio::test(flavor = "current_thread")]
async fn adding_the_new_name_on_the_settings_page_keeps_a_namesake_hidden() {
    // Two projects called "Private"; the one without the task is renamed.
    let both = json!([{"id": "p", "name": "Private"}, {"id": "q", "name": "Private"}]);
    let s = Setup::new(both).await;
    s.sync(false, json!([{"id": "q", "name": "Health"}]), json!([]))
        .await;
    let renamed = json!([{"hidden_as": "Private", "name": "Health"}]);
    assert_eq!(s.renamed(), renamed);
    let list = |names: Value| {
        let view: Value = serde_json::from_str(&s.engine.settings_json().unwrap()).unwrap();
        let changes = json!({"settings": {"lock.hidden_projects": names}}).to_string();
        let revision = view["revision"].as_str().unwrap();
        s.engine.apply_settings(revision, &changes).unwrap();
    };
    // What the page's button sends.
    list(json!(["Private", "Health"]));
    assert!(!s.on_lock());
    assert_eq!(s.renamed(), json!([]));
    // Why it must keep the old name.
    list(json!(["Health"]));
    assert!(s.on_lock());
}
