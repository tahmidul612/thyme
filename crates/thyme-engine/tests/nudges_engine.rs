//! Nudges through the engine: the ledger, the scheduler and the buttons.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::Timestamp;
use serde_json::json;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::nudges::{Batch, Feedback, Nudge, NudgeAction, Op, Slot};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use thyme_model::views::LockState;
use tokio::sync::{mpsc, watch};
use wiremock::matchers::{body_string_contains, method};
use wiremock::{Mock, MockServer, ResponseTemplate};

const HEAD: &str = "[general]\ntimezone = \"UTC\"\n";
const TODOIST: &str = "[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

type Now = Arc<Mutex<Timestamp>>;

fn at(s: &str) -> Now {
    Arc::new(Mutex::new(s.parse().unwrap()))
}

fn set(now: &Now, s: &str) {
    *now.lock().unwrap() = s.parse().unwrap();
}

/// One P1 task due at 09:00, synced from a mock Todoist.
async fn todoist(server: &MockServer) {
    let sync = json!({"sync_token": "tok", "full_sync": true,
        "projects": [{"id": "p", "name": "Home"}],
        "items": [{"id": "1", "content": "Pay rent", "project_id": "p", "priority": 4,
            "due": {"date": "2026-11-27T09:00:00", "string": "", "is_recurring": false},
            "checked": false, "is_deleted": false}]});
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=*"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync))
        .mount(server)
        .await;
}

async fn engine(server: &MockServer, now: &Now, cache: &Path) -> Arc<Engine> {
    let cfg = format!("{HEAD}[nudges]\ndrift = true\n{TODOIST}");
    engine_with(server, now, cache, &cfg, Some(false)).await
}

/// With `cfg` in a file next to the cache, for a later `reload`.
async fn engine_with(
    server: &MockServer,
    now: &Now,
    cache: &Path,
    cfg: &str,
    locked: Option<bool>,
) -> Arc<Engine> {
    let store = MemoryStore::new();
    let feed = format!("{}/cal.ics", server.uri());
    for (id, secret) in [("todoist", "not-real"), ("cal", feed.as_str())] {
        store
            .put(&SecretKey::new(id), &Secret::new(secret))
            .await
            .unwrap();
    }
    let config_path = cache.with_file_name("config.toml");
    std::fs::write(&config_path, cfg).unwrap();
    let opts = EngineOptions {
        clock: Clock::Manual(now.clone()),
        cache_path: Some(cache.to_owned()),
        config_path: Some(config_path),
        todoist_base: Some(format!("{}/api/v1", server.uri())),
        allow_http: true,
        ..EngineOptions::default()
    };
    let cfg = Config::from_toml(cfg).unwrap();
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    e.set_locked(locked);
    e.sync_now().await;
    e
}

fn next(rx: &mut mpsc::UnboundedReceiver<Batch>) -> Option<Batch> {
    rx.try_recv().ok()
}

/// The next batch, which must show one notification.
fn next_shown(rx: &mut mpsc::UnboundedReceiver<Batch>) -> Nudge {
    let b = next(rx).unwrap();
    let [Op::Show(n)] = &b.ops[..] else {
        panic!("{b:?}");
    };
    n.clone()
}

fn press(e: &Engine, on: &Nudge, key: &str) -> Option<NudgeAction> {
    let (serial, key) = (on.serial, key.to_owned());
    e.nudge_feedback(&Feedback::Action { serial, key })
}

#[tokio::test(flavor = "current_thread")]
async fn sent_once_across_a_restart() {
    let server = MockServer::start().await;
    todoist(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache.sqlite");
    let now = at("2026-11-27T09:16:00Z");
    let e = engine(&server, &now, &cache).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    let b = next(&mut rx).unwrap();
    assert!(matches!(&b.ops[..], [Op::Show(n)] if n.summary == "Pay rent"));
    e.recompute();
    assert_eq!(next(&mut rx), None);
    drop(e);
    let e = engine(&server, &now, &cache).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    assert_eq!(next(&mut rx), None, "the ledger survives a restart");
}

#[tokio::test(flavor = "current_thread")]
async fn done_completes_the_task_and_closes_the_alert() {
    let server = MockServer::start().await;
    todoist(&server).await;
    // Todoist confirms each command by its uuid.
    Mock::given(method("POST"))
        .and(body_string_contains("item_close"))
        .respond_with(|r: &wiremock::Request| {
            let body = String::from_utf8_lossy(&r.body).into_owned();
            let commands = url::form_urlencoded::parse(body.as_bytes())
                .find(|(k, _)| k == "commands")
                .unwrap()
                .1
                .into_owned();
            let commands: serde_json::Value = serde_json::from_str(&commands).unwrap();
            let uuid = commands[0]["uuid"].as_str().unwrap().to_owned();
            let status = serde_json::Map::from_iter([(uuid, json!("ok"))]);
            ResponseTemplate::new(200)
                .set_body_json(json!({"sync_token": "tok", "sync_status": status}))
        })
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let now = at("2026-11-27T09:16:00Z");
    let e = engine(&server, &now, &dir.path().join("c.sqlite")).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    let alert = next_shown(&mut rx);
    let done = press(&e, &alert, "done").unwrap();

    // Not over a lock screen.
    e.set_locked(Some(true));
    assert!(!e.nudge_action(done.clone()).await);
    e.set_locked(Some(false));

    assert!(e.nudge_action(done.clone()).await);
    let b = next(&mut rx).unwrap();
    assert_eq!(b.ops, [Op::Close(Slot::Drift)]);
    assert!(!e.nudge_action(done).await, "a second press does nothing");
    assert_eq!(next(&mut rx), None);
}

#[tokio::test(flavor = "current_thread")]
async fn a_button_that_fails_says_so() {
    let server = MockServer::start().await;
    todoist(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let now = at("2026-11-27T09:16:00Z");
    let e = engine(&server, &now, &dir.path().join("c.sqlite")).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    let alert = next_shown(&mut rx);
    let snooze = press(&e, &alert, "snooze").unwrap();
    // No mock answers the write, so it gets a 404.
    assert!(!e.nudge_action(snooze).await);
    let b = next(&mut rx).unwrap();
    assert!(
        matches!(&b.ops[..], [Op::Show(n)] if n.slot == Slot::Problem
            && n.summary == "Not snoozed" && n.lines[0] == "Pay rent"),
        "{b:?}"
    );
}

/// It used to hold until the daemon stopped, because with nothing turned on
/// the planner isn't stepped.
#[tokio::test(flavor = "current_thread")]
async fn turning_everything_off_during_a_meeting_ends_do_not_disturb() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:m\r\nSUMMARY:Standup\r\n\
             DTSTART:20261127T093000Z\r\nDTEND:20261127T103000Z\r\n\
             URL:https://meet.google.com/abc\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        ))
        .mount(&server)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let now = at("2026-11-27T09:40:00Z");
    let cfg = |dnd: bool| {
        format!(
            "{HEAD}[nudges]\ndnd = {dnd}\n\
             [[accounts]]\nid = \"cal\"\nkind = \"ics\"\nname = \"Cal\"\n"
        )
    };
    let cache = dir.path().join("c.sqlite");
    let e = engine_with(&server, &now, &cache, &cfg(true), Some(false)).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    assert!(next(&mut rx).unwrap().dnd.is_some());
    std::fs::write(dir.path().join("config.toml"), cfg(false)).unwrap();
    e.reload().await;
    e.recompute();
    assert_eq!(next(&mut rx), Some(Batch::default()), "the release");
    e.recompute();
    assert_eq!(next(&mut rx), None, "once");
}

/// Without logind the screen may be locked, and some desktops show
/// notifications over the lock screen.
#[tokio::test(flavor = "current_thread")]
async fn no_buttons_while_the_lock_state_is_unknown() {
    let server = MockServer::start().await;
    todoist(&server).await;
    let dir = tempfile::tempdir().unwrap();
    let now = at("2026-11-27T09:16:00Z");
    let e = engine(&server, &now, &dir.path().join("c.sqlite")).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    let alert = next_shown(&mut rx);
    let done = press(&e, &alert, "done").unwrap();
    e.set_locked(None);
    let b = next(&mut rx).unwrap();
    assert!(
        matches!(&b.ops[..], [Op::Update(n)] if n.actions.is_empty()),
        "{b:?}"
    );
    // Pressed just before.
    let requests = server.received_requests().await.unwrap().len();
    assert!(!e.nudge_action(done).await);
    assert_eq!(server.received_requests().await.unwrap().len(), requests);
    assert_eq!(next(&mut rx), None);
}

#[tokio::test(flavor = "current_thread")]
async fn a_failure_notice_does_not_keep_a_hidden_title() {
    let server = MockServer::start().await;
    todoist(&server).await;
    for locked in [Some(true), None] {
        let dir = tempfile::tempdir().unwrap();
        let now = at("2026-11-27T09:16:00Z");
        let cfg = format!(
            "{HEAD}[lock]\nhidden_projects = [\"Home\"]\n[nudges]\ndrift = true\n{TODOIST}"
        );
        let cache = dir.path().join("c.sqlite");
        let e = engine_with(&server, &now, &cache, &cfg, Some(false)).await;
        let mut rx = e.connect_nudges();
        e.recompute();
        let alert = next_shown(&mut rx);
        let done = press(&e, &alert, "done").unwrap();
        assert!(!e.nudge_action(done).await);
        let b = next(&mut rx).unwrap();
        assert!(matches!(&b.ops[..], [Op::Show(n)] if n.lines[0] == "Pay rent"));
        e.set_locked(locked);
        let b = next(&mut rx).unwrap();
        assert_eq!(
            b.ops,
            [Op::Close(Slot::Drift), Op::Close(Slot::Problem)],
            "{locked:?}"
        );
    }
}

/// "rent" is late at 09:16 and "clinic", which the lock screen hides, from
/// 09:21. Both alerts have the same slot.
async fn two_alerts(server: &MockServer, dir: &Path, now: &Now) -> Arc<Engine> {
    let item = |id: &str, project: &str, due: &str| {
        json!({"id": id, "content": id, "project_id": project, "priority": 4,
            "due": {"date": due, "string": "", "is_recurring": false},
            "checked": false, "is_deleted": false})
    };
    let sync = json!({"sync_token": "tok", "full_sync": true,
        "projects": [{"id": "p", "name": "Home"}, {"id": "h", "name": "Health"}],
        "items": [item("rent", "p", "2026-11-27T09:00:00"),
            item("clinic", "h", "2026-11-27T09:05:00")]});
    Mock::given(method("POST"))
        .and(body_string_contains("sync_token=*"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync))
        .mount(server)
        .await;
    let cfg =
        format!("{HEAD}[lock]\nhidden_projects = [\"Health\"]\n[nudges]\ndrift = true\n{TODOIST}");
    engine_with(server, now, &dir.join("c.sqlite"), &cfg, Some(false)).await
}

/// The sender can be behind: it reports on the first alert while the second
/// is waiting to be shown.
#[tokio::test(flavor = "current_thread")]
async fn a_late_report_does_not_lose_the_newer_alert() {
    let server = MockServer::start().await;
    for report in [Feedback::Closed, Feedback::Undelivered] {
        let dir = tempfile::tempdir().unwrap();
        let now = at("2026-11-27T09:16:00Z");
        let e = two_alerts(&server, dir.path(), &now).await;
        let mut rx = e.connect_nudges();
        e.recompute();
        let first = next_shown(&mut rx);
        set(&now, "2026-11-27T09:21:00Z");
        e.recompute();
        let second = next_shown(&mut rx);
        assert!(second.private && second.slot == first.slot);
        e.nudge_feedback(&report(first.serial));
        e.set_locked(Some(true));
        let b = next(&mut rx).expect("a private alert goes when the screen locks");
        assert_eq!(b.ops, [Op::Close(Slot::Drift)]);
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_press_on_the_old_alert_does_not_act_on_the_new_one() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let now = at("2026-11-27T09:16:00Z");
    let e = two_alerts(&server, dir.path(), &now).await;
    let mut rx = e.connect_nudges();
    e.recompute();
    let rent = next_shown(&mut rx);
    assert_eq!(rent.summary, "rent");
    // It is done elsewhere just as the other becomes late.
    server.reset().await;
    let sync = json!({"sync_token": "tok2", "full_sync": false, "projects": [],
        "items": [{"id": "rent", "content": "rent", "project_id": "p", "priority": 4,
            "due": null, "checked": true, "is_deleted": false}]});
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200).set_body_json(sync))
        .mount(&server)
        .await;
    set(&now, "2026-11-27T09:21:00Z");
    e.sync_now().await;
    let b = next(&mut rx).unwrap();
    let Some(Op::Show(clinic)) = b.ops.last() else {
        panic!("{b:?}");
    };
    assert_eq!(clinic.summary, "clinic");
    assert_eq!(press(&e, &rent, "done"), None);
    assert!(press(&e, clinic, "done").is_some());
}

/// The task moves on while the press waits for a running sync.
#[tokio::test(flavor = "current_thread")]
async fn a_button_does_not_touch_the_next_occurrence() {
    let sync = |due: &str| {
        json!({"sync_token": "tok", "full_sync": true,
            "projects": [{"id": "p", "name": "Home"}],
            "items": [{"id": "1", "content": "Pay rent", "project_id": "p", "priority": 4,
                "due": {"date": due, "string": "", "is_recurring": false},
                "checked": false, "is_deleted": false}]})
    };
    for key in ["done", "snooze"] {
        let server = MockServer::start().await;
        todoist(&server).await;
        let dir = tempfile::tempdir().unwrap();
        let now = at("2026-11-27T09:16:00Z");
        let e = engine(&server, &now, &dir.path().join("c.sqlite")).await;
        let mut rx = e.connect_nudges();
        e.recompute();
        let alert = next_shown(&mut rx);
        let action = press(&e, &alert, key).unwrap();
        server.reset().await;
        Mock::given(method("POST"))
            .and(body_string_contains("sync_token="))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_delay(Duration::from_millis(300))
                    .set_body_json(sync("2026-11-28T09:00:00")),
            )
            .mount(&server)
            .await;
        let ((), worked) = tokio::join!(e.sync_now(), async {
            tokio::time::sleep(Duration::from_millis(100)).await;
            e.nudge_action(action).await
        });
        assert!(!worked);
        for r in server.received_requests().await.unwrap() {
            let body = String::from_utf8_lossy(&r.body).into_owned();
            assert!(!body.contains("commands="), "{key} was sent: {body}");
        }
        assert_eq!(next(&mut rx).unwrap().ops, [Op::Close(Slot::Drift)]);
        assert_eq!(next(&mut rx), None, "nothing failed: it was done already");
    }
}

fn demo(now: &Now, nudges: &str) -> Arc<Engine> {
    let opts = EngineOptions {
        demo: true,
        clock: Clock::Manual(now.clone()),
        ..EngineOptions::default()
    };
    Engine::new(
        Config::from_toml(&format!("{HEAD}{nudges}")).unwrap(),
        opts,
        None,
    )
    .unwrap()
}

const SUMMARY: &str = "[nudges]\nsummary = true\nsummary_at = \"20:58\"\n";

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn the_scheduler_wakes_for_a_nudge() {
    let now = at("2026-11-27T20:57:00Z");
    let e = demo(&now, SUMMARY);
    let mut rx = e.connect_nudges();
    let (_tx, locked) = watch::channel(Some(false));
    tokio::spawn(e.clone().run(locked));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(next(&mut rx), None);
    set(&now, "2026-11-27T20:58:01Z");
    // The next sync is two minutes after the first.
    tokio::time::sleep(Duration::from_mins(1)).await;
    let b = next(&mut rx).unwrap();
    assert!(matches!(&b.ops[..], [Op::Show(n)] if n.slot == Slot::Summary));
}

#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn nudges_wait_for_the_lock_state_at_start() {
    let now = at("2026-11-27T20:58:30Z");
    let e = demo(&now, SUMMARY);
    let mut rx = e.connect_nudges();
    let (tx, locked) = watch::channel(None);
    tokio::spawn(e.clone().run(locked));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(next(&mut rx), None, "it may be locked");
    tx.send_replace(Some(true));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(next(&mut rx), None, "it is");
    tx.send_replace(Some(false));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(next(&mut rx).is_some());

    // Without an answer they start after a minute.
    let e = demo(&now, SUMMARY);
    let mut rx = e.connect_nudges();
    let (_tx, locked) = watch::channel(None);
    tokio::spawn(e.clone().run(locked));
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(next(&mut rx), None);
    set(&now, "2026-11-27T20:59:31Z");
    tokio::time::sleep(Duration::from_mins(1)).await;
    assert!(next(&mut rx).is_some());
}

/// `lockscreen off --at` used to wait for the next sync, up to 10 minutes.
#[tokio::test(flavor = "current_thread", start_paused = true)]
async fn a_new_lock_schedule_is_on_time() {
    let now = at("2026-11-27T22:00:00Z");
    let e = demo(&now, "[sync]\nlocked_min = 60\n");
    let (_tx, locked) = watch::channel(Some(true));
    tokio::spawn(e.clone().run(locked));
    tokio::time::sleep(Duration::from_secs(5)).await;
    e.set_lockscreen_at("off", "22:01").unwrap();
    // Let the scheduler plan before the clock moves on.
    tokio::time::sleep(Duration::from_secs(1)).await;
    set(&now, "2026-11-27T22:01:10Z");
    tokio::time::sleep(Duration::from_secs(65)).await;
    assert_eq!(e.lock_state(), LockState::Off);
}
