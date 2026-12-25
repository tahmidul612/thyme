//! Todoist provider against a local wiremock server with hand-written fixtures.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::Timestamp;
use jiff::tz::TimeZone;
use thyme_auth::Secret;
use thyme_model::Due;
use thyme_providers::todoist::TodoistProvider;
use thyme_providers::{Action, ProviderError, SyncContext, TaskDelta};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FULL: &str = include_str!("../fixtures/todoist_full.json");
const PARTIAL: &str = include_str!("../fixtures/todoist_partial.json");
const TOKEN: &str = "test-token-not-real";

fn ctx() -> SyncContext {
    let now: Timestamp = "2026-11-27T10:00:00Z".parse().unwrap();
    SyncContext {
        now,
        tz: TimeZone::get("Europe/London").unwrap(),
        window_start: now,
        window_end: now,
    }
}

fn provider(server: &MockServer) -> TodoistProvider {
    TodoistProvider::with_base(
        "todoist",
        Secret::new(TOKEN),
        format!("{}/api/v1", server.uri()),
    )
    .unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn full_then_partial_sync_maps_items() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", format!("Bearer {TOKEN}").as_str()))
        .and(body_string_contains("sync_token=*"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FULL))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("sync_token=fixture-sync-token-1"))
        .respond_with(ResponseTemplate::new(200).set_body_string(PARTIAL))
        .expect(1)
        .mount(&server)
        .await;

    let mut p = provider(&server);
    let d = p.sync(&ctx()).await.unwrap();
    let Some(TaskDelta::Full(tasks)) = d.tasks else {
        panic!("expected full")
    };
    assert_eq!(tasks.len(), 3, "checked item is dropped");
    let plants = tasks.iter().find(|t| t.native_id == "i-1").unwrap();
    assert!(plants.recurring);
    assert_eq!(plants.project.as_deref(), Some("Routine"));
    assert_eq!(plants.duration_min, Some(10));
    assert_eq!(plants.priority, 4);
    assert_eq!(
        plants.due,
        Some(Due::At("2026-11-27T08:00:00Z".parse().unwrap()))
    );
    let plumber = tasks.iter().find(|t| t.native_id == "i-2").unwrap();
    assert_eq!(plumber.priority, 1);
    assert_eq!(plumber.deadline, Some(jiff::civil::date(2026, 11, 30)));

    let d = p.sync(&ctx()).await.unwrap();
    let Some(TaskDelta::Partial { upsert, remove }) = d.tasks else {
        panic!("expected partial")
    };
    assert_eq!(upsert[0].title, "Call the plumber again");
    assert_eq!(
        upsert[0].project.as_deref(),
        Some("Home"),
        "project map survives"
    );
    assert_eq!(remove, vec!["todoist:i-3".to_owned()]);
}

#[tokio::test(flavor = "current_thread")]
async fn close_sends_item_close_command_and_checks_status() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(body_string_contains("item_close"))
        .respond_with(|req: &wiremock::Request| {
            let body = String::from_utf8_lossy(&req.body);
            let decoded: Vec<(String, String)> = url_pairs(&body);
            let cmds = decoded
                .iter()
                .find(|(k, _)| k == "commands")
                .unwrap()
                .1
                .clone();
            let v: serde_json::Value = serde_json::from_str(&cmds).unwrap();
            let uuid = v[0]["uuid"].as_str().unwrap().to_owned();
            assert_eq!(v[0]["args"]["id"], "i-1");
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "sync_token": "t", "full_sync": false, "sync_status": {uuid: "ok"}
            }))
        })
        .expect(1)
        .mount(&server)
        .await;
    let mut p = provider(&server);
    p.act(
        &Action::Close {
            native_id: "i-1".into(),
        },
        &TimeZone::UTC,
    )
    .await
    .unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn command_error_is_reported() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(|req: &wiremock::Request| {
            let body = String::from_utf8_lossy(&req.body);
            let cmds = url_pairs(&body).into_iter().find(|(k, _)| k == "commands").unwrap().1;
            let v: serde_json::Value = serde_json::from_str(&cmds).unwrap();
            let uuid = v[0]["uuid"].as_str().unwrap().to_owned();
            ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "sync_token": "t", "sync_status": {uuid: {"error_tag": "ITEM_NOT_FOUND", "error_code": 22, "error": "Item not found", "http_code": 404}}
            }))
        })
        .mount(&server)
        .await;
    let mut p = provider(&server);
    let err = p
        .act(
            &Action::Close {
                native_id: "nope".into(),
            },
            &TimeZone::UTC,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Rejected(ref m) if m == "Item not found"));
}

#[tokio::test(flavor = "current_thread")]
async fn reschedule_of_recurring_task_is_refused_without_a_request() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FULL))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(body_string_contains("item_update"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&server)
        .await;
    let mut p = provider(&server);
    p.sync(&ctx()).await.unwrap();
    let err = p
        .act(
            &Action::Reschedule {
                native_id: "i-1".into(),
                due: Due::Date(jiff::civil::date(2026, 11, 28)),
            },
            &TimeZone::UTC,
        )
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Unsupported(_)));
}

#[tokio::test(flavor = "current_thread")]
async fn unauthorized_maps_to_needs_signin_error() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_json(serde_json::json!({
            "error_tag": "UNAUTHORIZED", "error_code": 477, "error": "Unauthorized", "http_code": 401
        })))
        .mount(&server)
        .await;
    let mut p = provider(&server);
    assert!(matches!(
        p.sync(&ctx()).await.unwrap_err(),
        ProviderError::Unauthorized
    ));
}

fn url_pairs(body: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(body.as_bytes())
        .into_owned()
        .collect()
}

/// Answer the next `times` syncs that send `token`, in mounting order.
async fn on_token(server: &MockServer, token: &str, status: u16, body: &str, times: u64) {
    Mock::given(method("POST"))
        .and(body_string_contains(format!("sync_token={token}&")))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .up_to_n_times(times)
        .expect(times)
        .mount(server)
        .await;
}

const BAD_REQUEST: &str = r#"{"error_tag":"INVALID_ARGUMENT_VALUE","error_code":20,"error":"Invalid argument value","http_code":400}"#;

#[tokio::test(flavor = "current_thread")]
async fn a_refused_sync_token_starts_one_full_sync() {
    let server = MockServer::start().await;
    on_token(&server, "*", 200, FULL, 2).await;
    on_token(&server, "fixture-sync-token-1", 400, BAD_REQUEST, 1).await;
    let mut p = provider(&server);
    p.sync(&ctx()).await.unwrap();
    let d = p.sync(&ctx()).await.unwrap();
    assert!(matches!(d.tasks, Some(TaskDelta::Full(t)) if t.len() == 3));
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_retry_is_reported_and_the_old_token_is_dropped() {
    let server = MockServer::start().await;
    on_token(&server, "*", 200, FULL, 1).await;
    on_token(&server, "fixture-sync-token-1", 400, BAD_REQUEST, 1).await;
    // The retry, then the next two syncs: one request each.
    on_token(&server, "*", 400, BAD_REQUEST, 2).await;
    on_token(&server, "*", 200, FULL, 1).await;
    let mut p = provider(&server);
    p.sync(&ctx()).await.unwrap();
    for _ in 0..2 {
        let err = p.sync(&ctx()).await.unwrap_err();
        assert!(matches!(err, ProviderError::Http(400)), "{err:?}");
    }
    p.sync(&ctx()).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn other_errors_keep_the_sync_token() {
    let server = MockServer::start().await;
    on_token(&server, "*", 200, FULL, 1).await;
    for status in [401, 403, 429, 500, 503] {
        on_token(&server, "fixture-sync-token-1", status, "{}", 1).await;
    }
    on_token(&server, "fixture-sync-token-1", 200, PARTIAL, 1).await;
    let mut p = provider(&server);
    p.sync(&ctx()).await.unwrap();
    for _ in 0..5 {
        p.sync(&ctx()).await.unwrap_err();
    }
    let d = p.sync(&ctx()).await.unwrap();
    assert!(matches!(d.tasks, Some(TaskDelta::Partial { .. })));
}
