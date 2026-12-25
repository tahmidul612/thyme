//! The learned ranking in the engine: what it learns from, its file, and
//! that no trouble with the file reaches the user.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions, SnoozePreset};
use thyme_model::config::Config;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";
const LEARNING_OFF: &str = "[ranking]\nlearn = false\n";

/// A saved model of a user who does quick tasks first.
const QUICK_FIRST: &str = r#"{"version":1,"events":100,"last_event":null,"bias":0.0,
    "multipliers":[1.0,1.0,1.0,1.0,1.0,1.0,1.0,3.0],"means":[0.5,0.0,0.0,1.0,0.0,0.0,0.0,0.3]}"#;

fn item(id: &str, due: &str, minutes: u32, recurring: bool) -> Value {
    json!({"id": id, "content": format!("Title {id}"), "project_id": "p", "priority": 4,
        "due": {"date": due, "string": "every day", "is_recurring": recurring},
        "duration": {"amount": minutes, "unit": "minute"},
        "checked": false, "is_deleted": false})
}

/// Answers every sent command with `status`.
fn commands(status: &'static Value) -> impl Fn(&Request) -> ResponseTemplate {
    move |r: &Request| {
        let form: std::collections::HashMap<String, String> =
            url::form_urlencoded::parse(&r.body).into_owned().collect();
        let sent: Value = serde_json::from_str(&form["commands"]).unwrap();
        let results: serde_json::Map<String, Value> = sent
            .as_array()
            .unwrap()
            .iter()
            .map(|c| (c["uuid"].as_str().unwrap().to_owned(), status.clone()))
            .collect();
        ResponseTemplate::new(200)
            .set_body_json(json!({"sync_token": "tok", "sync_status": results}))
    }
}

struct Setup {
    server: MockServer,
    dir: tempfile::TempDir,
}

impl Setup {
    /// A Todoist account with `items`, on Friday 2026-11-27 at 10:00.
    async fn new(items: &[Value], accepts: bool) -> Self {
        static OK: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| json!("ok"));
        static REFUSED: std::sync::LazyLock<Value> =
            std::sync::LazyLock::new(|| json!({"error_code": 20, "error": "refused"}));
        let server = MockServer::start().await;
        let sync = || Mock::given(method("POST")).and(path("/api/v1/sync"));
        sync()
            .and(body_string_contains("commands="))
            .respond_with(commands(if accepts { &OK } else { &REFUSED }))
            .mount(&server)
            .await;
        sync()
            .and(body_string_contains("sync_token="))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "sync_token": "tok", "full_sync": true,
                "projects": [{"id": "p", "name": "Home"}], "items": items})))
            .mount(&server)
            .await;
        Self {
            server,
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn file(&self) -> PathBuf {
        self.dir.path().join("state/thyme/learned-ranking.json")
    }

    fn save(&self, text: &[u8]) {
        std::fs::create_dir_all(self.file().parent().unwrap()).unwrap();
        std::fs::write(self.file(), text).unwrap();
    }

    fn saved(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.file()).unwrap()).unwrap()
    }

    async fn engine(&self, extra: &str) -> Arc<Engine> {
        let store = MemoryStore::new();
        store
            .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
            .await
            .unwrap();
        let opts = EngineOptions {
            clock: Clock::Manual(Arc::new(Mutex::new(
                "2026-11-27T10:00:00Z".parse().unwrap(),
            ))),
            learned_path: Some(self.file()),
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

fn learning(e: &Engine) -> Value {
    serde_json::from_str::<Value>(&e.status_json()).unwrap()["learning"].clone()
}

fn titles(v: &Value) -> Vec<&str> {
    let ranked = v["ranked"].as_array().unwrap();
    ranked
        .iter()
        .map(|r| r["title"].as_str().unwrap())
        .collect()
}

/// The rules put `old` first; [`QUICK_FIRST`] puts `quick` first.
fn old_and_quick() -> [Value; 2] {
    [
        item("old", "2026-11-24", 30, false),
        item("quick", "2026-11-27", 10, false),
    ]
}

#[tokio::test(flavor = "current_thread")]
async fn completing_and_snoozing_teach_it_and_survive_a_restart() {
    let s = Setup::new(&old_and_quick(), true).await;
    let e = s.engine("").await;
    assert_eq!(
        learning(&e),
        json!({"enabled": true, "active": false, "events": 0})
    );
    assert!(!s.file().exists(), "nothing learned, nothing written");

    assert!(e.snooze("todoist:old", SnoozePreset::Tomorrow).await);
    // Learned from the task as it was, three days overdue. Tomorrow would
    // be a share of about 0.70.
    let due = s.saved()["means"][0].as_f64().unwrap();
    assert!((due - (0.2 + 0.8 * 17.0 / 21.0)).abs() < 1e-9, "{due}");

    assert!(e.complete("todoist:quick").await);
    assert_eq!(learning(&e)["events"], 2);
    let mode = std::fs::metadata(s.file()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    assert!(!std::fs::read_to_string(s.file()).unwrap().contains("Title"));

    drop(e);
    assert_eq!(learning(&*s.engine("").await)["events"], 2);
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_action_teaches_nothing() {
    let s = Setup::new(&old_and_quick(), false).await;
    let e = s.engine("").await;
    assert!(!e.complete("todoist:old").await);
    assert!(!e.snooze("todoist:old", SnoozePreset::Tomorrow).await);
    assert_eq!(learning(&e)["events"], 0);
    assert!(!s.file().exists());
}

#[tokio::test(flavor = "current_thread")]
async fn routine_tasks_teach_nothing() {
    let items = [item("tea", "2026-11-27T09:00:00", 5, true)];
    let s = Setup::new(&items, true).await;
    let e = s.engine("").await;
    assert_eq!(today(&e)["routine"]["total"], 1);
    assert!(e.complete("todoist:tea").await);
    assert_eq!(learning(&e)["events"], 0);
}

#[tokio::test(flavor = "current_thread")]
async fn a_learned_order_shows_everywhere_until_reset_or_turned_off() {
    let s = Setup::new(&old_and_quick(), true).await;
    s.save(QUICK_FIRST.as_bytes());

    let off = s.engine(LEARNING_OFF).await;
    assert_eq!(titles(&today(&off)), ["Title old", "Title quick"]);
    assert_eq!(
        learning(&off),
        json!({"enabled": false, "active": false, "events": 100})
    );
    assert!(off.complete("todoist:old").await);
    assert_eq!(
        s.saved()["events"],
        100,
        "off means it learns nothing either"
    );

    let on = s.engine("").await;
    assert_eq!(
        learning(&on),
        json!({"enabled": true, "active": true, "events": 100})
    );
    assert_eq!(titles(&today(&on)), ["Title quick", "Title old"]);
    let lock: Value = serde_json::from_str(&on.snapshot_json()).unwrap();
    assert_eq!(titles(&lock), ["Title quick", "Title old"]);

    let mut changes = on.subscribe();
    changes.borrow_and_update();
    assert!(on.reset_learning());
    assert!(changes.has_changed().unwrap(), "clients are told to reload");
    assert_eq!(titles(&today(&on)), ["Title old", "Title quick"]);
    assert_eq!(learning(&on)["events"], 0);
    assert!(!s.file().exists());
    assert!(on.reset_learning(), "nothing left to remove is fine");
}

#[tokio::test(flavor = "current_thread")]
async fn a_bad_file_means_the_plain_rules() {
    let s = Setup::new(&old_and_quick(), true).await;
    for bad in [
        &b"{\"version\":1"[..],
        b"\xff\xfe\x00",
        b"{\"version\":99}",
        b"",
    ] {
        s.save(bad);
        let e = s.engine("").await;
        assert_eq!(titles(&today(&e)), ["Title old", "Title quick"]);
        assert_eq!(learning(&e)["events"], 0);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn an_unwritable_folder_stops_neither_the_engine_nor_an_action() {
    let s = Setup::new(&old_and_quick(), true).await;
    // A file where the folder should be: fails for every user, even root.
    std::fs::write(s.dir.path().join("state"), b"").unwrap();
    let e = s.engine("").await;
    assert!(e.complete("todoist:old").await);
    assert!(e.snooze("todoist:quick", SnoozePreset::Tomorrow).await);
    assert_eq!(learning(&e)["events"], 2, "still learned for this run");
    assert_eq!(titles(&today(&e)), ["Title quick"]);
    assert!(
        !e.reset_learning(),
        "it could not check that the file is gone"
    );
    assert_eq!(learning(&e)["events"], 0);
}

#[tokio::test(flavor = "current_thread")]
async fn demo_mode_neither_reads_nor_writes_the_file() {
    let s = Setup::new(&[], true).await;
    s.save(QUICK_FIRST.as_bytes());
    let opts = EngineOptions {
        demo: true,
        learned_path: Some(s.file()),
        ..EngineOptions::default()
    };
    let e = Engine::new(Config::default(), opts, None).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    assert_eq!(learning(&e)["events"], 0);
    let id = today(&e)["ranked"][0]["task_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(e.complete(&id).await);
    assert!(e.reset_learning());
    assert_eq!(std::fs::read(s.file()).unwrap(), QUICK_FIRST.as_bytes());
}

#[tokio::test(flavor = "current_thread")]
async fn the_overdue_count_covers_folded_tasks_and_repeats_are_marked() {
    let mut items: Vec<Value> = (0..7)
        .map(|i| item(&format!("o{i}"), "2026-11-24", 30, false))
        .collect();
    items.push(item("bins", "2026-11-20", 30, true));
    items.push(item("timed", "2026-11-27T09:00:00", 30, false));
    items.push(item("today", "2026-11-27", 30, false));
    items.push(item("later", "2026-11-27T15:00:00", 30, false));
    // Routine: it has its own missed count.
    items.push(item("tea", "2026-11-27T08:00:00", 5, true));
    let s = Setup::new(&items, true).await;

    let v = today(&*s.engine("").await);
    assert_eq!(v["ranked"].as_array().unwrap().len(), 5);
    assert_eq!(v["overdue"], 9);

    // With everything ranked, the count and the flags agree.
    let v = today(&*s.engine("[ranking]\ntop_n = 50\n").await);
    let ranked = v["ranked"].as_array().unwrap();
    let flagged = ranked.iter().filter(|r| r["overdue"] == true).count();
    assert_eq!(v["overdue"], flagged);
    for r in ranked {
        assert_eq!(r["recurring"], r["title"] == "Title bins", "{r}");
    }
}
