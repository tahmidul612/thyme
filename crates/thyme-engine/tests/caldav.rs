//! A `CalDAV` account in the engine: every calendar shows on the desktop,
//! only the allowed ones on the lock screen.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn on(s: &MockServer, verb: &str, at: &str, inner: &str) {
    let body = format!(
        "<d:multistatus xmlns:d='DAV:' xmlns:c='urn:ietf:params:xml:ns:caldav'>{inner}</d:multistatus>"
    );
    Mock::given(method(verb))
        .and(path(at))
        .respond_with(ResponseTemplate::new(207).set_body_string(body))
        .mount(s)
        .await;
}

fn found(href: &str, props: &str) -> String {
    format!(
        "<d:response><d:href>{href}</d:href><d:propstat><d:prop>{props}</d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
    )
}

async fn server() -> MockServer {
    let s = MockServer::start().await;
    on(&s, "PROPFIND", "/dav/", &found("/dav/", "<d:current-user-principal><d:href>/me/</d:href></d:current-user-principal><c:calendar-home-set><d:href>/cal/</d:href></c:calendar-home-set>")).await;
    let calendar = |id: &str, owner: &str| {
        found(
            &format!("/cal/{id}/"),
            &format!(
                "<d:resourcetype><c:calendar/></d:resourcetype><d:displayname>{id}</d:displayname><d:owner><d:href>{owner}</d:href></d:owner>"
            ),
        )
    };
    let list = calendar("own", "/me/") + &calendar("diary", "/me/") + &calendar("team", "/boss/");
    on(&s, "PROPFIND", "/cal/", &list).await;
    for (id, hour) in [("own", 14), ("diary", 15), ("team", 16)] {
        let ics = format!(
            "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:{id}\nSUMMARY:Event {id}\nDTSTART:20261127T{hour}0000Z\nDURATION:PT30M\nEND:VEVENT\nEND:VCALENDAR"
        );
        on(
            &s,
            "REPORT",
            &format!("/cal/{id}/"),
            &found(
                "/x.ics",
                &format!("<c:calendar-data>{ics}</c:calendar-data>"),
            ),
        )
        .await;
    }
    s
}

async fn engine(s: &MockServer, extra: &str) -> Arc<Engine> {
    engine_with_file(s, extra, None).await
}

/// With `file`, the config is saved there first.
async fn engine_with_file(s: &MockServer, extra: &str, file: Option<PathBuf>) -> Arc<Engine> {
    let text = format!(
        "[general]\ntimezone = \"Europe/London\"\n[[accounts]]\nid = \"cloud\"\nkind = \"caldav\"\nname = \"Cloud\"\nurl = \"{}/dav/\"\nusername = \"someone\"\n{extra}",
        s.uri()
    );
    let cfg = Config::from_toml(&text).unwrap();
    if let Some(path) = &file {
        std::fs::write(path, &text).unwrap();
    }
    let store = MemoryStore::new();
    store
        .put(&SecretKey::new("cloud"), &Secret::new("not-real"))
        .await
        .unwrap();
    let now: Timestamp = "2026-11-27T12:00:00Z".parse().unwrap();
    let opts = EngineOptions {
        clock: Clock::Manual(Arc::new(Mutex::new(now))),
        allow_http: true,
        config_path: file,
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    e
}

/// Which of the three events a view names.
fn shown(json: &str) -> Vec<&'static str> {
    ["own", "diary", "team"]
        .into_iter()
        .filter(|id| json.contains(&format!("Event {id}")))
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn shared_and_hidden_calendars_stay_off_the_lock_screen() {
    let s = server().await;
    let e = engine(&s, "").await;
    assert_eq!(shown(&e.today_json()), ["own", "diary", "team"]);
    assert_eq!(shown(&e.snapshot_json()), ["own", "diary"]);

    let e = engine(
        &s,
        "[[accounts.calendars]]\nid = \"diary\"\nlock_hidden = true\n[[accounts.calendars]]\nid = \"team\"\nlock_hidden = false\n",
    )
    .await;
    assert_eq!(shown(&e.today_json()), ["own", "diary", "team"]);
    assert_eq!(shown(&e.snapshot_json()), ["own", "team"]);

    let e = engine(&s, "lock_hidden = true\n").await;
    assert_eq!(shown(&e.today_json()), ["own", "diary", "team"]);
    assert_eq!(shown(&e.snapshot_json()), Vec::<&str>::new());
}

#[tokio::test]
async fn the_settings_page_lists_every_calendar_of_the_server() {
    let s = server().await;
    let extra = "[[accounts.calendars]]\nid = \"diary\"\nlock_hidden = true\ndisabled = true\n";
    let e = engine(&s, extra).await;
    let list = e.calendars_json("cloud").await.unwrap();
    let v: serde_json::Value = serde_json::from_str(&list).unwrap();
    let row = |id: &str| {
        let all = v["calendars"].as_array().unwrap();
        let c = all.iter().find(|c| c["id"] == id).unwrap();
        (
            c["own"].as_bool().unwrap(),
            c["lock_hidden"].as_bool().unwrap(),
            c["disabled"].as_bool().unwrap(),
        )
    };
    assert_eq!(row("own"), (true, false, false));
    assert_eq!(row("diary"), (true, true, true));
    assert_eq!(row("team"), (false, true, false), "not the user's own");
    assert!(!list.contains("not-real") && !list.contains("http"));
    let gone = e.calendars_json("nope").await.unwrap_err();
    assert!(matches!(gone, thyme_engine::SettingsError::Unavailable(_)));
}

#[tokio::test]
async fn an_account_that_was_just_turned_on_can_list_its_calendars() {
    let s = server().await;
    let dir = tempfile::tempdir().unwrap();
    let e = engine_with_file(&s, "", Some(dir.path().join("config.toml"))).await;
    let apply = |disabled: bool| {
        let view: serde_json::Value = serde_json::from_str(&e.settings_json().unwrap()).unwrap();
        let changes = serde_json::json!({"accounts": {"cloud": {"disabled": disabled}}});
        let revision = view["revision"].as_str().unwrap();
        e.apply_settings(revision, &changes.to_string()).unwrap();
    };
    apply(true);
    e.reload().await;
    let start = std::time::Instant::now();
    assert!(e.calendars_json("cloud").await.is_err());
    assert!(
        start.elapsed() < std::time::Duration::from_secs(1),
        "no wait while it is off"
    );
    apply(false);
    // The daemon reconnects in the background.
    let (list, _) = tokio::join!(e.calendars_json("cloud"), async {
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
        e.reload().await
    });
    assert!(list.unwrap().contains("team"));
}
