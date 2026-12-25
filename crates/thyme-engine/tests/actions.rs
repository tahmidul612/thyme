//! Actions change only the occurrence the user saw, against a small Todoist
//! that keeps state, can be slow, and can lose its answers.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ToSpan};
use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions, SnoozePreset};
use thyme_model::Due;
use thyme_model::config::Config;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

fn item(id: &str, due: &str, recurring: bool) -> Value {
    json!({"id": id, "content": id, "project_id": "p", "priority": 4,
        "due": {"date": due, "string": "every day", "is_recurring": recurring},
        "checked": false, "is_deleted": false})
}

#[derive(Default)]
struct Todoist {
    items: BTreeMap<String, Value>,
    /// Commands that ran.
    ran: Vec<Value>,
    seen: HashSet<String>,
    syncs: usize,
    sync_delay: u64,
    command_delay: u64,
    /// Run the next command, but answer 502.
    lose_answer: bool,
    /// Answer 502 without running it.
    refuse: bool,
    /// Every sync fails.
    down: bool,
}

impl Todoist {
    /// What closing does, here or on the phone.
    fn close(&mut self, id: &str) {
        let item = self.items.get_mut(id).unwrap();
        if item["due"]["is_recurring"] == true {
            let due = item["due"]["date"].as_str().unwrap().to_owned();
            let next = due[..10].parse::<Date>().unwrap() + 1.day();
            item["due"]["date"] = json!(format!("{next}{}", &due[10..]));
        } else {
            self.items.remove(id);
        }
    }

    fn due(&self, id: &str) -> &str {
        self.items[id]["due"]["date"].as_str().unwrap()
    }

    fn command(&mut self, c: &Value) {
        // As documented: a uuid that succeeded is skipped and answered "ok".
        if !self.seen.insert(c["uuid"].as_str().unwrap().to_owned()) {
            return;
        }
        let id = c["args"]["id"].as_str().unwrap().to_owned();
        if c["type"] == "item_close" {
            self.close(&id);
        } else {
            self.items.get_mut(&id).unwrap()["due"] = c["args"]["due"].clone();
        }
        self.ran.push(c.clone());
    }

    fn answer(&mut self, r: &Request) -> ResponseTemplate {
        let form: BTreeMap<String, String> =
            url::form_urlencoded::parse(&r.body).into_owned().collect();
        let Some(commands) = form.get("commands") else {
            self.syncs += 1;
            if self.down {
                return ResponseTemplate::new(503);
            }
            let items: Vec<&Value> = self.items.values().collect();
            return ResponseTemplate::new(200)
                .set_body_json(json!({"sync_token": "tok", "full_sync": true,
                    "projects": [{"id": "p", "name": "Home"}], "items": items}))
                .set_delay(Duration::from_millis(self.sync_delay));
        };
        let commands: Vec<Value> = serde_json::from_str(commands).unwrap();
        let mut status = serde_json::Map::new();
        for c in &commands {
            let uuid = c["uuid"].as_str().unwrap().to_owned();
            if self.refuse {
                return ResponseTemplate::new(502);
            }
            self.command(c);
            status.insert(uuid, json!("ok"));
        }
        if std::mem::take(&mut self.lose_answer) {
            return ResponseTemplate::new(502);
        }
        ResponseTemplate::new(200)
            .set_body_json(json!({"sync_token": "tok", "sync_status": status}))
            .set_delay(Duration::from_millis(self.command_delay))
    }
}

struct Answer(Arc<Mutex<Todoist>>);

impl Respond for Answer {
    fn respond(&self, r: &Request) -> ResponseTemplate {
        self.0.lock().unwrap().answer(r)
    }
}

struct Setup {
    todoist: Arc<Mutex<Todoist>>,
    now: Arc<Mutex<Timestamp>>,
    dir: tempfile::TempDir,
    engine: Arc<Engine>,
    _server: MockServer,
}

impl Setup {
    /// Friday 2026-11-27 at 10:00, synced a moment ago.
    async fn new(items: &[Value]) -> Self {
        let todoist = Arc::new(Mutex::new(Todoist {
            items: items
                .iter()
                .map(|i| (i["id"].as_str().unwrap().to_owned(), i.clone()))
                .collect(),
            command_delay: 30,
            ..Todoist::default()
        }));
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(Answer(todoist.clone()))
            .mount(&server)
            .await;
        let store = MemoryStore::new();
        store
            .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
            .await
            .unwrap();
        let now = Arc::new(Mutex::new("2026-11-27T10:00:00Z".parse().unwrap()));
        let dir = tempfile::tempdir().unwrap();
        let opts = EngineOptions {
            config_path: Some(dir.path().join("config.toml")),
            clock: Clock::Manual(now.clone()),
            todoist_base: Some(format!("{}/api/v1", server.uri())),
            ..EngineOptions::default()
        };
        let engine = Engine::new(
            Config::from_toml(CONFIG).unwrap(),
            opts,
            Some(AnyStore::Memory(store)),
        )
        .unwrap();
        engine.configure().await.unwrap();
        engine.sync_now().await;
        Self {
            todoist,
            now,
            dir,
            engine,
            _server: server,
        }
    }

    fn todoist(&self) -> std::sync::MutexGuard<'_, Todoist> {
        self.todoist.lock().unwrap()
    }

    fn later(&self, minutes: i64) {
        *self.now.lock().unwrap() += SignedDuration::from_mins(minutes);
    }

    fn ran(&self) -> usize {
        self.todoist().ran.len()
    }

    fn today(&self) -> Value {
        serde_json::from_str(&self.engine.today_json()).unwrap()
    }

    /// The id a client gets for the ranked task `title`.
    fn shown(&self, title: &str) -> String {
        let day = self.today();
        let ranked = day["ranked"].as_array().unwrap();
        let task = ranked.iter().find(|t| t["title"] == title).unwrap();
        task["task_id"].as_str().unwrap().to_owned()
    }

    /// Change Todoist from the phone while a sync that reports it is on its
    /// way, and wait until that sync has asked.
    async fn change_during_sync(&self, change: impl FnOnce(&mut Todoist)) {
        let before = {
            let mut t = self.todoist();
            change(&mut t);
            t.sync_delay = 150;
            t.syncs
        };
        let e = self.engine.clone();
        tokio::spawn(async move { e.sync_now().await });
        while self.todoist().syncs == before {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn two_clients_completing_at_once_close_one_occurrence() {
    let s = Setup::new(&[item("bins", "2026-11-27", true)]).await;
    let id = s.shown("bins");
    let e = &s.engine;
    // One client may use the plain id, as v0.1's did.
    let (a, b) = tokio::join!(e.complete(&id), e.complete("todoist:bins"));
    assert!(a && !b);
    assert_eq!(s.ran(), 1);
    assert_eq!(s.todoist().due("bins"), "2026-11-28");

    // A client that still shows the old day after the next sync.
    e.sync_now().await;
    assert!(!e.complete(&id).await);
    assert!(!e.complete("todoist:bins").await, "not due before tomorrow");
    assert_eq!(s.ran(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn two_catch_ups_at_once_move_each_task_once() {
    let s = Setup::new(&[
        item("a", "2026-11-27T08:00:00", true),
        item("b", "2026-11-27T08:30:00", true),
    ])
    .await;
    let (a, b) = tokio::join!(s.engine.catch_up(), s.engine.catch_up());
    assert_eq!(a + b, 2);
    assert_eq!(s.ran(), 2);
    assert_eq!(s.todoist().due("a"), "2026-11-28T08:00:00");
}

#[tokio::test(flavor = "current_thread")]
async fn a_change_the_running_sync_reports_stops_the_action() {
    let s = Setup::new(&[
        item("tea", "2026-11-27T08:00:00", true),
        item("bins", "2026-11-27", true),
        item("call", "2026-11-24", false),
    ])
    .await;
    let (bins, call) = (s.shown("bins"), s.shown("call"));
    s.change_during_sync(|t| {
        t.close("tea");
        t.close("bins");
        t.items
            .insert("call".into(), item("call", "2026-12-04", false));
    })
    .await;
    let e = &s.engine;
    let done = tokio::join!(
        e.complete(&bins),
        e.catch_up(),
        e.move_overdue(),
        e.snooze(&call, SnoozePreset::Tomorrow),
    );
    assert_eq!(done, (false, 0, 0, false));
    assert_eq!(s.ran(), 0);
    assert_eq!(s.todoist().due("call"), "2026-12-04");
}

#[tokio::test(flavor = "current_thread")]
async fn old_data_is_refreshed_before_acting() {
    // The laptop slept while the phone was used; nothing has synced since.
    let s = Setup::new(&[
        item("tea", "2026-11-27T08:00:00", true),
        item("bins", "2026-11-27", true),
        item("shop", "2026-11-27", true),
    ])
    .await;
    let (bins, shop) = (s.shown("bins"), s.shown("shop"));
    s.later(60);
    s.todoist().close("tea");
    s.todoist().close("bins");
    assert_eq!(s.engine.catch_up().await, 0);
    assert!(!s.engine.complete(&bins).await);
    assert_eq!(s.ran(), 0);
    assert_eq!(
        s.todoist().syncs,
        2,
        "one sync serves actions close together"
    );
    assert_eq!(s.today()["routine"]["missed"], 0, "the views know, too");
    assert!(s.engine.complete(&shop).await);

    // Without an answer to that sync, nothing is sent.
    s.engine.sync_now().await;
    s.later(60);
    s.todoist()
        .items
        .insert("x".into(), item("x", "2026-11-27", true));
    s.engine.sync_now().await;
    let x = s.shown("x");
    s.later(60);
    s.todoist().down = true;
    assert!(!s.engine.complete(&x).await);
    assert_eq!(s.ran(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_lost_answer_never_leads_to_a_second_close() {
    let s = Setup::new(&[item("bins", "2026-11-27", true)]).await;
    let id = s.shown("bins");
    s.todoist().lose_answer = true;
    assert!(!s.engine.complete(&id).await);
    // The next try looks first, and sees that the close had worked.
    assert!(!s.engine.complete(&id).await);
    assert_eq!(s.ran(), 1);
    assert_eq!(s.todoist().due("bins"), "2026-11-28");

    // The next day's occurrence closes normally.
    s.later(24 * 60);
    s.engine.sync_now().await;
    assert!(s.engine.complete(&s.shown("bins")).await);
    assert_eq!(s.todoist().due("bins"), "2026-11-29");
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_command_can_be_tried_again() {
    let s = Setup::new(&[item("bins", "2026-11-27", true)]).await;
    let id = s.shown("bins");
    s.todoist().refuse = true;
    assert!(!s.engine.complete(&id).await);
    assert!(!s.engine.complete(&id).await);
    s.todoist().refuse = false;
    assert!(s.engine.complete(&id).await);
    assert_eq!(s.ran(), 1);
}

/// The answer is lost, and the change is undone on the phone. Doing it again
/// is a new action, which Todoist must not take for the old one.
#[tokio::test(flavor = "current_thread")]
async fn an_action_repeated_after_an_undo_is_carried_out() {
    for synced_between in [true, false] {
        let s = Setup::new(&[
            item("bins", "2026-11-27", true),
            item("call", "2026-11-27", false),
            item("old", "2026-11-24", false),
        ])
        .await;
        let e = &s.engine;
        let undo = async |id: &str, was: Value| {
            if synced_between {
                e.sync_now().await;
            }
            s.todoist().items.insert(id.to_owned(), was);
            s.later(60);
            e.sync_now().await;
        };
        s.todoist().lose_answer = true;
        assert!(!e.complete(&s.shown("bins")).await);
        undo("bins", item("bins", "2026-11-27", true)).await;
        assert!(e.complete(&s.shown("bins")).await);
        assert_eq!(s.todoist().due("bins"), "2026-11-28");

        s.todoist().lose_answer = true;
        assert!(!e.snooze(&s.shown("call"), SnoozePreset::Tomorrow).await);
        undo("call", item("call", "2026-11-27", false)).await;
        assert!(e.snooze(&s.shown("call"), SnoozePreset::Tomorrow).await);
        assert_eq!(s.todoist().due("call"), "2026-11-28");

        s.todoist().lose_answer = true;
        assert_eq!(e.move_overdue().await, 0);
        undo("old", item("old", "2026-11-24", false)).await;
        assert_eq!(e.move_overdue().await, 1);
        assert_eq!(s.todoist().due("old"), "2026-11-27");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn an_expected_due_must_still_be_the_tasks() {
    let s = Setup::new(&[
        item("tea", "2026-11-27T08:00:00", true),
        item("call", "2026-11-27T09:00:00", false),
    ])
    .await;
    let at = |t: &str| Due::At(t.parse().unwrap());
    let e = &s.engine;
    let yesterday = at("2026-11-26T08:00:00Z");
    assert!(!e.complete_if_due("todoist:tea", Some(&yesterday)).await);
    assert!(
        !e.snooze_if_due("todoist:call", SnoozePreset::Tomorrow, Some(&yesterday))
            .await
    );
    assert_eq!(s.ran(), 0);
    assert!(
        e.complete_if_due("todoist:tea", Some(&at("2026-11-27T08:00:00Z")))
            .await
    );
    assert!(
        e.snooze_if_due(
            "todoist:call",
            SnoozePreset::Tomorrow,
            Some(&at("2026-11-27T09:00:00Z"))
        )
        .await
    );
    assert_eq!(s.ran(), 2);
}

#[tokio::test(flavor = "current_thread")]
async fn a_zone_change_during_a_snooze_does_not_mix_two_zones() {
    let s = Setup::new(&[item("call", "2026-11-27", false)]).await;
    let id = s.shown("call");
    // 16:00 in UTC, 11:00 in New York.
    s.later(6 * 60);
    let before = {
        let mut t = s.todoist();
        t.sync_delay = 150;
        t.syncs
    };
    let e = s.engine.clone();
    let snooze = tokio::spawn(async move { e.snooze(&id, SnoozePreset::LaterToday).await });
    while s.todoist().syncs == before {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let config = CONFIG.replace("UTC", "America/New_York");
    std::fs::write(s.dir.path().join("config.toml"), config).unwrap();
    s.engine.reload().await;
    assert!(snooze.await.unwrap());
    assert_eq!(s.todoist().due("call"), "2026-11-27T14:00:00");
}
