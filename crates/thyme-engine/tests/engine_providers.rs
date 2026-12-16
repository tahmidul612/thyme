//! Engine with real providers against local fixture servers. Secrets come
//! from an in-memory store; nothing touches the keyring or the network.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde_json::Value;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretError, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions, SecretConnector};
use thyme_model::config::Config;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TODOIST: &str = include_str!("../../thyme-providers/fixtures/todoist_full.json");
const ICS: &str = include_str!("../../thyme-providers/fixtures/calendar.ics");

async fn server(status: u16) -> MockServer {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(status).set_body_string(TODOIST))
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/cal.ics"))
        .respond_with(ResponseTemplate::new(200).set_body_string(ICS))
        .mount(&s)
        .await;
    s
}

fn cfg(extra: &str) -> Config {
    Config::from_toml(&format!(
        "[general]\ntimezone = \"Europe/London\"\n\
         [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n\
         [[accounts]]\nid = \"ics-a\"\nkind = \"ics\"\nname = \"Personal\"\n\
         [[accounts]]\nid = \"ics-b\"\nkind = \"ics\"\nname = \"Copy\"\n{extra}"
    ))
    .unwrap()
}

async fn engine(s: &MockServer, cfg: Config, with_secrets: bool) -> Arc<Engine> {
    let store = MemoryStore::new();
    if with_secrets {
        store
            .put(
                &SecretKey::new("todoist"),
                &Secret::new("test-token-not-real"),
            )
            .await
            .unwrap();
        for id in ["ics-a", "ics-b"] {
            store
                .put(
                    &SecretKey::new(id),
                    &Secret::new(format!("{}/cal.ics", s.uri())),
                )
                .await
                .unwrap();
        }
    }
    let clock = Clock::Manual(Arc::new(Mutex::new(
        "2026-11-27T12:00:00Z".parse::<Timestamp>().unwrap(),
    )));
    let opts = EngineOptions {
        clock,
        todoist_base: Some(format!("{}/api/v1", s.uri())),
        allow_http: true,
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    e
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn todoist_and_ics_flow_into_today_with_duplicates_merged() {
    let s = server(200).await;
    let e = engine(&s, cfg(""), true).await;
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "ok");
    let ranked: Vec<&str> = v["ranked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["title"].as_str().unwrap())
        .collect();
    assert!(ranked.contains(&"Call the plumber"), "{ranked:?}");
    // Both ICS accounts serve the same feed: each event appears once.
    let calls = v["timeline"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|t| t["title"] == "Planning call")
        .count();
    assert_eq!(calls, 1);
    // The recurring Todoist task with a time is routine, not ranked.
    assert!(
        v["routine"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Water the plants")
    );
    let status = json(&e.status_json());
    assert_eq!(status["accounts"].as_array().unwrap().len(), 3);
}

#[tokio::test(flavor = "current_thread")]
async fn mirror_calendar_is_skipped() {
    let s = server(200).await;
    let e = engine(&s, cfg("mirror_of_todoist = true\n"), true).await;
    let v = json(&e.today_json());
    // ics-b is a mirror, ics-a still provides the events.
    assert!(
        v["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["title"] == "Planning call")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn rejected_token_reports_needs_signin() {
    let s = server(401).await;
    let e = engine(&s, cfg(""), true).await;
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "needs_signin");
    assert_eq!(json(&e.snapshot_json())["stale"], true);
}

#[tokio::test(flavor = "current_thread")]
async fn missing_secrets_report_needs_signin_and_no_store_reports_locked() {
    let s = server(200).await;
    let e = engine(&s, cfg(""), false).await;
    assert_eq!(json(&e.today_json())["sync"]["state"], "needs_signin");

    let opts = EngineOptions {
        clock: Clock::Manual(Arc::new(Mutex::new(Timestamp::UNIX_EPOCH))),
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg(""), opts, None).unwrap();
    e.configure().await.unwrap();
    assert_eq!(json(&e.today_json())["sync"]["state"], "secrets_locked");
}

#[tokio::test(flavor = "current_thread")]
async fn secret_service_that_starts_late_is_picked_up_on_the_next_sync() {
    // The daemon can start before the Secret Service at login. The engine
    // must keep retrying the connector instead of staying locked for good.
    let s = server(200).await;
    let up = Arc::new(AtomicBool::new(false));
    let attempts = Arc::new(AtomicUsize::new(0));
    let uri = s.uri();
    let connector = {
        let (up, attempts) = (up.clone(), attempts.clone());
        SecretConnector::new(move || {
            let (up, attempts, uri) = (up.clone(), attempts.clone(), uri.clone());
            async move {
                attempts.fetch_add(1, Ordering::SeqCst);
                if !up.load(Ordering::SeqCst) {
                    return Err(SecretError::Unavailable("not running yet".to_owned()));
                }
                let store = MemoryStore::new();
                store
                    .put(
                        &SecretKey::new("todoist"),
                        &Secret::new("test-token-not-real"),
                    )
                    .await?;
                for id in ["ics-a", "ics-b"] {
                    store
                        .put(&SecretKey::new(id), &Secret::new(format!("{uri}/cal.ics")))
                        .await?;
                }
                Ok(AnyStore::Memory(store))
            }
        })
    };
    let opts = EngineOptions {
        clock: Clock::Manual(Arc::new(Mutex::new(
            "2026-11-27T12:00:00Z".parse::<Timestamp>().unwrap(),
        ))),
        todoist_base: Some(format!("{}/api/v1", s.uri())),
        allow_http: true,
        secret_connector: Some(connector),
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg(""), opts, None).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "secrets_locked");
    assert!(v["ranked"].as_array().unwrap().is_empty());
    let tried = attempts.load(Ordering::SeqCst);
    assert!(
        tried >= 2,
        "configure and the sync should both try: {tried}"
    );

    // The Secret Service comes up; the next scheduled sync connects.
    up.store(true, Ordering::SeqCst);
    e.sync_now().await;
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "ok");
    assert!(
        v["ranked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Call the plumber")
    );

    // Once connected, later syncs do not reconnect.
    let connected_after = attempts.load(Ordering::SeqCst);
    e.sync_now().await;
    assert_eq!(attempts.load(Ordering::SeqCst), connected_after);
}

#[tokio::test(flavor = "current_thread")]
async fn no_accounts_serves_empty_views_with_a_hint() {
    let opts = EngineOptions::default();
    let e = Engine::new(Config::default(), opts, None).unwrap();
    e.configure().await.unwrap();
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "needs_signin");
    assert!(
        v["sync"]["message"]
            .as_str()
            .unwrap()
            .contains("thyme account add")
    );
    assert_eq!(json(&e.snapshot_json())["v"], 1);
}

#[tokio::test(flavor = "current_thread")]
async fn cache_survives_restart_offline() {
    let s = server(200).await;
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache.sqlite");
    let store = MemoryStore::new();
    store
        .put(
            &SecretKey::new("todoist"),
            &Secret::new("test-token-not-real"),
        )
        .await
        .unwrap();
    let clock = Clock::Manual(Arc::new(Mutex::new(
        "2026-11-27T12:00:00Z".parse::<Timestamp>().unwrap(),
    )));
    let only_todoist = Config::from_toml("[general]\ntimezone = \"Europe/London\"\n[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n").unwrap();
    {
        let opts = EngineOptions {
            clock: clock.clone(),
            cache_path: Some(cache.clone()),
            todoist_base: Some(format!("{}/api/v1", s.uri())),
            ..EngineOptions::default()
        };
        let e = Engine::new(only_todoist.clone(), opts, Some(AnyStore::Memory(store))).unwrap();
        e.configure().await.unwrap();
        e.sync_now().await;
    }
    drop(s);
    // Restart with no secrets at all: the cached tasks still show.
    let opts = EngineOptions {
        clock,
        cache_path: Some(cache),
        ..EngineOptions::default()
    };
    let e = Engine::new(only_todoist, opts, None).unwrap();
    e.configure().await.unwrap();
    let v = json(&e.today_json());
    assert!(
        v["ranked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Call the plumber")
    );
}
