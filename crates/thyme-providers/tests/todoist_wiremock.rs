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
                zone: None,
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

async fn full_sync(items: serde_json::Value) -> Result<Vec<thyme_model::Task>, ProviderError> {
    let server = MockServer::start().await;
    let body = serde_json::json!({
        "sync_token": "t", "full_sync": true, "projects": [], "items": items
    });
    on_token(&server, "*", 200, &body.to_string(), 1).await;
    let delta = provider(&server).sync(&ctx()).await?;
    let Some(TaskDelta::Full(tasks)) = delta.tasks else {
        panic!("expected full")
    };
    Ok(tasks)
}

#[tokio::test(flavor = "current_thread")]
async fn odd_fields_with_a_clear_meaning_are_tolerated() {
    let tasks = full_sync(serde_json::json!([
        {"id": "1", "content": "a", "labels": null, "checked": null, "is_deleted": null,
         "priority": null, "due": null, "deadline": null, "duration": null, "project_id": null},
        {"id": "2", "content": "b", "labels": ["x"], "priority": 99,
         "duration": {"amount": -5, "unit": "minute"}, "deadline": {"date": null}},
        {"id": "3", "content": "c", "duration": "long", "priority": -1},
        {"id": "4", "content": "d", "duration": {"amount": 15, "unit": "minute"}},
    ]))
    .await
    .unwrap();
    let got: Vec<_> = tasks
        .iter()
        .map(|t| (t.title.as_str(), t.labels.len(), t.priority, t.duration_min))
        .collect();
    assert_eq!(
        got,
        [
            ("a", 0, 4, None),
            ("b", 1, 1, None),
            ("c", 0, 4, None),
            ("d", 0, 4, Some(15))
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn an_unreadable_item_is_skipped_and_the_rest_sync() {
    let tasks = full_sync(serde_json::json!([
        {"id": "1", "content": "good"},
        {"id": "2", "content": null},
        {"id": "3", "content": "x", "labels": "private"},
        {"id": "4", "content": "x", "project_id": 7},
        {"id": "5", "content": "x", "due": {"date": "2026-11-27", "is_recurring": "maybe"}},
        {"id": "6", "content": "x", "is_deleted": "yes"},
        {"content": "x"},
        "x",
    ]))
    .await
    .unwrap();
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].title, "good");
}

#[tokio::test(flavor = "current_thread")]
async fn a_full_sync_with_only_unreadable_items_is_an_error() {
    let err = full_sync(serde_json::json!([{"id": "1", "content": {"text": "secretword"}}]))
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::Parse(_)), "{err:?}");
    assert!(!format!("{err} {err:?}").contains("secretword"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_deleted_item_is_removed_even_when_the_rest_is_unreadable() {
    let server = MockServer::start().await;
    let body = serde_json::json!({
        "sync_token": "t", "full_sync": false,
        "items": [
            {"id": "1", "is_deleted": true, "content": null},
            {"id": "2", "checked": true, "labels": 3},
            {"id": "3", "content": null}
        ]
    });
    on_token(&server, "*", 200, &body.to_string(), 1).await;
    let d = provider(&server).sync(&ctx()).await.unwrap();
    let Some(TaskDelta::Partial { upsert, remove }) = d.tasks else {
        panic!("expected partial")
    };
    assert_eq!(upsert, []);
    assert_eq!(remove, ["todoist:1", "todoist:2"]);
    assert_eq!(d.skipped, ["todoist:3"]);
}

#[tokio::test(flavor = "current_thread")]
async fn odd_values_in_fields_we_can_do_without_keep_the_task() {
    let server = MockServer::start().await;
    let due = |date: &str, timezone: serde_json::Value| serde_json::json!({"date": date, "timezone": timezone, "string": 5});
    let body = |user: serde_json::Value| {
        serde_json::json!({
            "sync_token": "t", "full_sync": true, "user": user,
            "items": [
                {"id": "nobody", "content": "x", "responsible_uid": null},
                {"id": "unset", "content": "x", "responsible_uid": ""},
                {"id": "me", "content": "x", "responsible_uid": "1"},
                {"id": "other", "content": "x", "responsible_uid": "2"},
                {"id": "number", "content": "x", "responsible_uid": 1},
                {"id": "object", "content": "x", "responsible_uid": {"id": "1"}},
                {"id": "fixed", "content": "x", "due": due("2026-11-27T13:00:00Z", 7.into())},
                {"id": "floating", "content": "x", "due": due("2026-11-27T13:00:00", 7.into())},
            ]
        })
        .to_string()
    };
    // Unless we know who we are, any assignee may be someone else.
    for (user, theirs) in [
        (
            serde_json::json!({"id": "1"}),
            vec!["number", "object", "other"],
        ),
        (
            serde_json::json!(["odd"]),
            vec!["me", "number", "object", "other"],
        ),
    ] {
        server.reset().await;
        on_token(&server, "*", 200, &body(user), 1).await;
        let d = provider(&server).sync(&ctx()).await.unwrap();
        assert_eq!(d.skipped, Vec::<String>::new());
        let Some(TaskDelta::Full(tasks)) = d.tasks else {
            panic!("expected full")
        };
        assert_eq!(tasks.len(), 8);
        let mut assigned: Vec<&str> = tasks
            .iter()
            .filter(|t| t.assigned_to_other)
            .map(|t| t.native_id.as_str())
            .collect();
        assigned.sort_unstable();
        assert_eq!(assigned, theirs);
        let find = |id: &str| tasks.iter().find(|t| t.native_id == id).unwrap();
        let at = Some(Due::At("2026-11-27T13:00:00Z".parse().unwrap()));
        assert_eq!(find("fixed").due, at);
        assert!(find("fixed").due_zone.is_some());
        assert_eq!(find("floating").due_zone, None);
    }
}
