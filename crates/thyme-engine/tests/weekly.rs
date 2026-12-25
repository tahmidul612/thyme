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

fn review(e: &Engine) -> Value {
    let ahead: Value = serde_json::from_str(&e.ahead_json(3)).unwrap();
    ahead["review"].clone()
}

/// A week of a daily routine item, one sync a day at 11:00: done on time,
/// or left until the next day.
#[tokio::test(flavor = "current_thread")]
async fn the_review_counts_the_week_and_says_which_days_are_logged() {
    let tea = |day: u32| item("tea", Some(&format!("2026-11-{day}T10:00:00")), true);
    let s = Setup::new("2026-11-22T09:00:00Z", &[tea(22)]).await;
    let e = s.engine("").await;
    // The install day, a Sunday: a review, but no day is fully logged.
    let first = review(&e);
    assert_eq!(first["range_label"], "Mon 16 – Sun 22");
    assert_eq!(first["logged_days"], 0);

    for day in [23, 24, 26, 27, 28] {
        s.set_now(&format!("2026-11-{day}T09:00:00Z"));
        s.serve(&[tea(day)]).await;
        e.sync_now().await;
        assert_eq!(review(&e), Value::Null, "only on the review day");
        s.set_now(&format!("2026-11-{day}T11:00:00Z"));
        // Missed on the 24th, and the machine was off on the 25th.
        s.serve(&[tea(if day == 24 { day } else { day + 1 })]).await;
        e.sync_now().await;
    }
    drop(e);

    s.set_now("2026-11-29T11:00:00Z");
    s.serve(&[
        tea(30),
        item("one-off", Some("2026-11-20"), false),
        item("bins", Some("2026-11-27"), true),
        item("someday", None, false),
        item("shelf", None, false),
        item("mon", Some("2026-11-30"), false),
        item("tue-a", Some("2026-12-01"), false),
        item("tue-b", Some("2026-12-01T15:00:00"), false),
        item("after", Some("2026-12-07"), false),
    ])
    .await;
    // A restart keeps the log and the days it covers.
    let e = s.engine("").await;
    assert_eq!(
        review(&e),
        json!({
            "range_label": "Mon 23 – Sun 29",
            "done": 5, "missed": 1, "logged_days": 6, "incomplete": true,
            "note": "Next week is heaviest on Tuesday (2 chores · 2 h).",
            "triage": 2, "unscheduled": 2,
            "next_week": {
                "range_label": "Mon 30 – Sun 6",
                // 3 h of 7 × 8 h.
                "load_pct": 5,
                "heaviest": {"date": "2026-12-01", "label": "Tuesday", "load_pct": 25,
                    "load_label": "2 chores · 2 h"}
            }
        })
    );
}

#[tokio::test(flavor = "current_thread")]
async fn the_review_day_is_configurable_and_an_empty_week_has_no_heaviest_day() {
    let s = Setup::new("2026-11-27T09:00:00Z", &[]).await;
    let r = review(&*s.engine("[review]\nday = \"fri\"\n").await);
    assert_eq!(r["range_label"], "Sat 21 – Fri 27");
    assert_eq!(r["next_week"]["range_label"], "Sat 28 – Fri 4");
    assert_eq!(r["next_week"]["load_pct"], 0);
    assert_eq!(r["next_week"]["heaviest"], Value::Null);
    assert_eq!(r["note"], "Nothing planned for next week yet.");
}
