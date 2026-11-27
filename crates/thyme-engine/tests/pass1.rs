//! Regression tests for the pass-1 review (docs/planning/reviews/pass-1.md),
//! one per engine finding. View-level cases (H4, H5, L1, L6) live in
//! `src/views.rs`; parser and ranker cases live in their crates.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde_json::Value;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions, SnoozePreset};
use thyme_model::config::Config;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

async fn demo(now: &str, toml: &str) -> Arc<Engine> {
    let clock = Clock::Manual(Arc::new(Mutex::new(now.parse::<Timestamp>().unwrap())));
    let cfg =
        Config::from_toml(&format!("[general]\ntimezone = \"Europe/London\"\n{toml}")).unwrap();
    let e = Engine::new(
        cfg,
        EngineOptions {
            demo: true,
            clock,
            ..EngineOptions::default()
        },
        None,
    )
    .unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    e
}

#[tokio::test(flavor = "current_thread")]
async fn h1_earlier_day_miss_carries_its_day_label_and_sorts_first() {
    // Friday 27 Nov 10:42; "Water the plants" was due Wed 25 Nov 18:00.
    let e = demo("2026-11-27T10:42:00Z", "").await;
    let items = json(&e.today_json())["routine"]["items"]
        .as_array()
        .unwrap()
        .clone();
    let plants = items
        .iter()
        .find(|i| i["title"] == "Water the plants")
        .unwrap();
    assert_eq!(plants["state"], "missed");
    assert_eq!(plants["time"], "18:00");
    assert_eq!(plants["day_label"], "Wed");
    assert_eq!(
        items[0]["title"], "Water the plants",
        "carried-over misses come first"
    );
    // Today's items carry no day label.
    assert!(
        items
            .iter()
            .filter(|i| i["title"] != "Water the plants")
            .all(|i| i["day_label"].is_null())
    );
    let lock = json(&e.snapshot_json());
    assert_eq!(lock["routine"]["items"][0]["day_label"], "Wed");
}

#[tokio::test(flavor = "current_thread")]
async fn h3_catch_up_leaves_one_off_routine_project_tasks_alone() {
    let e = demo(
        "2026-11-27T10:00:00Z",
        "[routine]\nprojects = [\"Personal\"]\n",
    )
    .await;
    let before = json(&e.today_json());
    assert!(
        before["routine"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["title"] == "Call a friend" && i["state"] == "missed")
    );
    e.catch_up().await;
    let after = json(&e.today_json());
    assert!(
        after["routine"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["title"] == "Call a friend"),
        "a one-off task must not be closed by catch-up"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn m2_snooze_refuses_recurring_tasks_in_the_engine() {
    let e = demo("2026-11-27T10:00:00Z", "").await;
    assert!(
        !e.snooze("demo:t-laundry", SnoozePreset::LaterToday).await,
        "Laundry repeats weekly"
    );
    assert!(e.snooze("demo:t-call", SnoozePreset::LaterToday).await);
}

#[tokio::test(flavor = "current_thread")]
async fn l8_folded_counts_someday_tasks() {
    let e = demo("2026-11-27T10:00:00Z", "").await;
    let v = json(&e.today_json());
    let ranked = v["ranked"].as_array().unwrap().len() as u64;
    let folded = v["folded"].as_u64().unwrap();
    // Every non-routine demo task is either ranked or folded.
    // 18 demo tasks, 9 of them routine (recurring with a time).
    assert_eq!(ranked + folded, 9, "ranked {ranked} + folded {folded}");
}

#[tokio::test(flavor = "current_thread")]
async fn l6_views_carry_the_daemon_clock_and_zone() {
    let e = demo("2026-07-01T09:30:00Z", "").await;
    let v = json(&e.today_json());
    assert_eq!(v["tz"], "Europe/London");
    assert_eq!(
        v["now_epoch"],
        "2026-07-01T09:30:00Z"
            .parse::<Timestamp>()
            .unwrap()
            .as_second()
    );
    assert_eq!(v["utc_offset_min"], 60, "BST");
    assert_eq!(v["now"], "10:30");
    let lock = json(&e.snapshot_json());
    assert_eq!(lock["tz"], "Europe/London");
    assert_eq!(lock["now_epoch"], v["now_epoch"]);
}

// --- Todoist fixture server cases -----------------------------------------

const FULL: &str = r#"{"sync_token":"tok-1","full_sync":true,"projects":[{"id":"p","name":"Home"}],
 "items":[{"id":"r1","content":"Evening stretch","project_id":"p","priority":1,
           "due":{"date":"2026-11-27T18:00:00","timezone":null,"string":"every day at 6pm","is_recurring":true},
           "checked":false,"is_deleted":false}]}"#;
const MOVED: &str = r#"{"sync_token":"tok-2","full_sync":false,"projects":[],
 "items":[{"id":"r1","content":"Evening stretch","project_id":"p","priority":1,
           "due":{"date":"2026-11-28T18:00:00","timezone":null,"string":"every day at 6pm","is_recurring":true},
           "checked":false,"is_deleted":false}]}"#;

async fn todoist_engine(
    now: Arc<Mutex<Timestamp>>,
    server: &MockServer,
    config: Option<std::path::PathBuf>,
) -> Arc<Engine> {
    let store = MemoryStore::new();
    store
        .put(
            &SecretKey::new("todoist"),
            &Secret::new("test-token-not-real"),
        )
        .await
        .unwrap();
    let cfg = Config::from_toml("[general]\ntimezone = \"Europe/London\"\n[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n").unwrap();
    let opts = EngineOptions {
        clock: Clock::Manual(now),
        todoist_base: Some(format!("{}/api/v1", server.uri())),
        config_path: config,
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    e
}

async fn mount_sequence(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=*"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FULL))
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=tok-1"))
        .respond_with(ResponseTemplate::new(200).set_body_string(MOVED))
        .mount(server)
        .await;
}

fn routine_state(e: &Engine, title: &str) -> Option<String> {
    json(&e.today_json())["routine"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["title"] == title)
        .map(|i| i["state"].as_str().unwrap().to_owned())
}

#[tokio::test(flavor = "current_thread")]
async fn l9_a_morning_postpone_is_not_logged_as_done() {
    let server = MockServer::start().await;
    mount_sequence(&server).await;
    let now = Arc::new(Mutex::new(
        "2026-11-27T09:00:00Z".parse::<Timestamp>().unwrap(),
    ));
    let e = todoist_engine(now, &server, None).await;
    e.sync_now().await;
    assert_eq!(
        routine_state(&e, "Evening stretch").as_deref(),
        Some("next")
    );
    // Moved to tomorrow in the Todoist app at 09:00, long before 18:00.
    e.sync_now().await;
    assert_eq!(
        routine_state(&e, "Evening stretch"),
        None,
        "not shown as done"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn l9_an_advance_around_its_time_is_logged_as_done() {
    let server = MockServer::start().await;
    mount_sequence(&server).await;
    let now = Arc::new(Mutex::new(
        "2026-11-27T17:50:00Z".parse::<Timestamp>().unwrap(),
    ));
    let e = todoist_engine(now, &server, None).await;
    e.sync_now().await;
    e.sync_now().await;
    assert_eq!(
        routine_state(&e, "Evening stretch").as_deref(),
        Some("done")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn l5_refresh_with_unchanged_accounts_keeps_the_sync_token() {
    let server = MockServer::start().await;
    mount_sequence(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let cfg_path = dir.path().join("config.toml");
    std::fs::write(&cfg_path, "[general]\ntimezone = \"Europe/London\"\n[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n").unwrap();
    let now = Arc::new(Mutex::new(
        "2026-11-27T09:00:00Z".parse::<Timestamp>().unwrap(),
    ));
    let e = todoist_engine(now, &server, Some(cfg_path.clone())).await;
    e.sync_now().await;
    // A display setting changes: no rebuild, the next sync is incremental.
    std::fs::write(&cfg_path, "[general]\ntimezone = \"Europe/London\"\n[lock]\ntitles = false\n[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n").unwrap();
    assert!(!e.reload().await);
    e.sync_now().await;
    let bodies: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| String::from_utf8_lossy(&r.body).into_owned())
        .collect();
    assert_eq!(
        bodies.iter().filter(|b| b.contains("sync_token=*")).count(),
        1,
        "one full sync only"
    );
    assert!(bodies.iter().any(|b| b.contains("sync_token=tok-1")));
    assert_eq!(
        json(&e.snapshot_json())["titles"],
        false,
        "the new display setting applies"
    );
    // An account change does rebuild.
    std::fs::write(&cfg_path, "[general]\ntimezone = \"Europe/London\"\n[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Tasks\"\n").unwrap();
    assert!(e.reload().await);
}
