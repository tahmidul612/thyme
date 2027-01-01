//! D-Bus contract tests (`docs/api/dbus.md`) on a private `dbus-daemon`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::Value;
use thyme_engine::{Engine, EngineOptions};
use thyme_model::config::Config;
use thyme_model::ids::{
    AGENDA_IFACE, BUS_NAME, CONTROL_IFACE, LOCKVIEW_IFACE, OBJECT_PATH, SETTINGS_IFACE,
};
use zbus::Connection;

/// A private session bus, killed on drop.
struct PrivateBus {
    child: Child,
    address: String,
}

impl PrivateBus {
    fn start() -> Self {
        let mut child = Command::new("dbus-daemon")
            // No service activation: an installed thymed must never answer a test.
            .arg(concat!(
                "--config-file=",
                env!("CARGO_MANIFEST_DIR"),
                "/../../scripts/test-bus.conf"
            ))
            .args(["--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("dbus-daemon must be installed for the contract tests");
        let mut line = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        Self {
            child,
            address: line.trim().to_owned(),
        }
    }

    async fn connect(&self) -> Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .build()
            .await
            .unwrap()
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Fixture {
    bus: PrivateBus,
    _server: Connection,
    client: Connection,
    engine: Arc<Engine>,
}

async fn fixture() -> Fixture {
    let cfg = Config::from_toml("[general]\ntimezone = \"Europe/London\"\n").unwrap();
    let opts = EngineOptions {
        demo: true,
        open_with_override: Some("true {url}".into()),
        ..EngineOptions::default()
    };
    let engine = Engine::new(cfg, opts, None).unwrap();
    engine.configure().await.unwrap();
    engine.sync_now().await;
    serve(engine).await
}

async fn serve(engine: Arc<Engine>) -> Fixture {
    let bus = PrivateBus::start();
    let server = bus.connect().await;
    thymed::dbus::serve_and_claim(&server, &engine)
        .await
        .unwrap();
    tokio::spawn(thymed::dbus::forward_changes(
        server.clone(),
        engine.clone(),
    ));
    let client = bus.connect().await;
    Fixture {
        bus,
        _server: server,
        client,
        engine,
    }
}

async fn call<B, R>(c: &Connection, iface: &str, method: &str, body: &B) -> zbus::Result<R>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> serde::Deserialize<'d> + zbus::zvariant::Type,
{
    let reply = c
        .call_method(Some(BUS_NAME), OBJECT_PATH, Some(iface), method, body)
        .await?;
    reply.body().deserialize::<R>()
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn agenda_today_and_ahead_follow_the_contract() {
    let f = fixture().await;
    let today: String = call(&f.client, AGENDA_IFACE, "Today", &()).await.unwrap();
    let v = json(&today);
    assert_eq!(v["v"], 1);
    for key in [
        "generation",
        "now",
        "date",
        "weekday",
        "sync",
        "all_day",
        "next",
        "free_until",
        "timeline",
        "routine",
        "ranked",
        "folded",
        "drift_alerts",
        "month",
    ] {
        assert!(v.get(key).is_some(), "DayView misses {key}");
    }
    let ahead: String = call(&f.client, AGENDA_IFACE, "Ahead", &(30u32,))
        .await
        .unwrap();
    let v = json(&ahead);
    assert_eq!(
        v["days"].as_array().unwrap().len(),
        7,
        "days is clamped to 7"
    );
    for key in [
        "generation",
        "range_label",
        "summary",
        "days",
        "week",
        "someday_pick",
    ] {
        assert!(v.get(key).is_some(), "AheadView misses {key}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn lockview_snapshot_is_bounded_and_sanitised() {
    let f = fixture().await;
    let snap: String = call(&f.client, LOCKVIEW_IFACE, "Snapshot", &())
        .await
        .unwrap();
    assert!(snap.len() <= 16 * 1024);
    let v = json(&snap);
    assert_eq!(v["v"], 1);
    assert!(["day", "night", "off", "morning"].contains(&v["state"].as_str().unwrap()));
    assert!(!snap.contains("https://"), "no URLs on the lock screen");
    assert!(!snap.contains("\"id\""), "no ids on the lock screen");
}

fn interface_xml<'a>(xml: &'a str, name: &str) -> &'a str {
    let start = xml
        .find(&format!("<interface name=\"{name}\">"))
        .unwrap_or_else(|| panic!("{name} missing"));
    let end = xml[start..].find("</interface>").unwrap() + start;
    &xml[start..end]
}

#[tokio::test(flavor = "current_thread")]
async fn lockview_has_no_write_methods() {
    let f = fixture().await;
    let intro = zbus::fdo::IntrospectableProxy::builder(&f.client)
        .destination(BUS_NAME)
        .path(OBJECT_PATH)
        .build()
        .await
        .unwrap();
    let xml = intro.introspect().await.unwrap();
    let lock = interface_xml(&xml, LOCKVIEW_IFACE);
    let methods: Vec<&str> = lock
        .match_indices("<method name=\"")
        .map(|(i, m)| {
            let rest = &lock[i + m.len()..];
            &rest[..rest.find('"').unwrap()]
        })
        .collect();
    assert_eq!(
        methods,
        vec!["Snapshot"],
        "LockView1 must expose only Snapshot"
    );
    assert_eq!(lock.matches("<signal name=\"Changed\"").count(), 1);
    assert!(!lock.contains("<property"), "LockView1 has no properties");
    // The other interfaces are present under their contract names.
    interface_xml(&xml, AGENDA_IFACE);
    interface_xml(&xml, CONTROL_IFACE);
}

#[tokio::test(flavor = "current_thread")]
async fn complete_emits_changed_on_both_interfaces() {
    let f = fixture().await;
    let agenda_rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(AGENDA_IFACE)
        .member("Changed")
        .build()
        .unwrap();
    let lock_rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(LOCKVIEW_IFACE)
        .member("Changed")
        .build()
        .unwrap();
    let mut agenda_sig = zbus::MessageStream::for_match_rule(agenda_rule, &f.client, None)
        .await
        .unwrap();
    let mut lock_sig = zbus::MessageStream::for_match_rule(lock_rule, &f.client, None)
        .await
        .unwrap();

    let today = json(
        &call::<_, String>(&f.client, AGENDA_IFACE, "Today", &())
            .await
            .unwrap(),
    );
    let before = today["generation"].as_u64().unwrap();
    let id = today["ranked"][0]["task_id"].as_str().unwrap().to_owned();
    let ok: bool = call(&f.client, AGENDA_IFACE, "Complete", &(id.as_str(),))
        .await
        .unwrap();
    assert!(ok);

    let msg = tokio::time::timeout(Duration::from_secs(5), agenda_sig.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let g: u32 = msg.body().deserialize().unwrap();
    assert!(u64::from(g) > before);
    tokio::time::timeout(Duration::from_secs(5), lock_sig.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let _ = &f.engine;
}

/// The D-Bus error name of a method error reply, or `None` for any other
/// failure. zbus maps standard `org.freedesktop.DBus.Error.*` replies to
/// `Error::FDO` and everything else to `Error::MethodError`; the name on the
/// wire is the contract, whichever way the client wraps it.
fn error_name(err: &zbus::Error) -> Option<String> {
    use zbus::DBusError as _;
    match err {
        zbus::Error::MethodError(name, _, _) => Some(name.to_string()),
        zbus::Error::FDO(e) => Some(e.name().to_string()),
        _ => None,
    }
}

#[tokio::test(flavor = "current_thread")]
async fn snooze_rejects_unknown_preset() {
    let f = fixture().await;
    let err = call::<_, bool>(
        &f.client,
        AGENDA_IFACE,
        "Snooze",
        &("demo:t-call", "someday"),
    )
    .await
    .unwrap_err();
    assert_eq!(
        error_name(&err).as_deref(),
        Some("org.freedesktop.DBus.Error.InvalidArgs"),
        "{err:?}"
    );
    let ok: bool = call(
        &f.client,
        AGENDA_IFACE,
        "Snooze",
        &("demo:t-call", "next_week"),
    )
    .await
    .unwrap();
    assert!(ok);
}

#[tokio::test(flavor = "current_thread")]
async fn move_overdue_moves_what_today_says_it_would() {
    let f = fixture().await;
    let movable = async || {
        let s: String = call(&f.client, AGENDA_IFACE, "Today", &()).await.unwrap();
        json(&s)["overdue_movable"].as_u64().unwrap()
    };
    let before = movable().await;
    assert!(before > 0, "the demo has overdue tasks");
    let moved: u32 = call(&f.client, AGENDA_IFACE, "MoveOverdue", &())
        .await
        .unwrap();
    assert_eq!(u64::from(moved), before);
    assert_eq!(movable().await, 0);
}

#[tokio::test(flavor = "current_thread")]
async fn learning_is_reported_and_can_be_reset() {
    let f = fixture().await;
    let ok: bool = call(&f.client, AGENDA_IFACE, "Complete", &("demo:t-call",))
        .await
        .unwrap();
    assert!(ok);
    let events = async || {
        let s: String = call(&f.client, CONTROL_IFACE, "Status", &()).await.unwrap();
        json(&s)["learning"]["events"].as_u64()
    };
    assert_eq!(events().await, Some(1));
    let removed: bool = call(&f.client, AGENDA_IFACE, "ResetLearning", &())
        .await
        .unwrap();
    assert!(removed);
    assert_eq!(events().await, Some(0));
}

#[tokio::test(flavor = "current_thread")]
async fn control_changes_display_state_and_reports_status() {
    let f = fixture().await;
    let () = call(&f.client, CONTROL_IFACE, "SetLockscreen", &("off",))
        .await
        .unwrap();
    let snap = json(
        &call::<_, String>(&f.client, LOCKVIEW_IFACE, "Snapshot", &())
            .await
            .unwrap(),
    );
    assert_eq!(snap["state"], "off");
    let () = call(
        &f.client,
        CONTROL_IFACE,
        "SetLockscreenAt",
        &("on", "06:45"),
    )
    .await
    .unwrap();
    let status = json(
        &call::<_, String>(&f.client, CONTROL_IFACE, "Status", &())
            .await
            .unwrap(),
    );
    assert_eq!(status["v"], 1);
    assert_eq!(status["lock_state"], "off");
    assert_eq!(status["pending"][0]["state"], "on");
    assert_eq!(status["pending"][0]["at"], "06:45");
    assert!(status["accounts"].is_array());
    let () = call(&f.client, CONTROL_IFACE, "SetLockscreen", &("on",))
        .await
        .unwrap();
    let snap = json(
        &call::<_, String>(&f.client, LOCKVIEW_IFACE, "Snapshot", &())
            .await
            .unwrap(),
    );
    assert_ne!(snap["state"], "off");
    let err = call::<_, ()>(&f.client, CONTROL_IFACE, "SetLockscreenAt", &("on", "7pm"))
        .await
        .unwrap_err();
    assert_eq!(
        error_name(&err).as_deref(),
        Some("org.freedesktop.DBus.Error.InvalidArgs"),
        "{err:?}"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn catch_up_returns_count_and_join_refuses_unknown_event() {
    let f = fixture().await;
    let n: u32 = call(&f.client, AGENDA_IFACE, "CatchUp", &()).await.unwrap();
    assert!(n >= 1);
    let ok: bool = call(&f.client, AGENDA_IFACE, "Join", &("nope",))
        .await
        .unwrap();
    assert!(!ok);
    let () = call(&f.client, AGENDA_IFACE, "Refresh", &()).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn second_daemon_cannot_take_the_name() {
    let f = fixture().await;
    let other = zbus::connection::Builder::address(f.bus.address.as_str())
        .build()
        .await
        .unwrap();
    let engine = f.engine.clone();
    assert!(
        thymed::dbus::serve_and_claim(&other, &engine)
            .await
            .is_err()
    );
}

const SETTINGS: &str = r#"# mine
[lock]
titles = true # for now

[[accounts]]
id = "ics-family"
kind = "ics"
name = "Family"
email = "someone@example.com"
open_with = "firefox {url}"
"#;

/// A daemon with the config file `text` in a folder of its own.
async fn settings_fixture(text: &str) -> (Fixture, tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    std::fs::write(&path, text).unwrap();
    let opts = EngineOptions {
        config_path: Some(path.clone()),
        ..EngineOptions::default()
    };
    let cfg = Config::from_toml(text).unwrap_or_default();
    let engine = Engine::new(cfg, opts, None).unwrap();
    (serve(engine).await, dir, path)
}

async fn get(f: &Fixture) -> Value {
    json(
        &call::<_, String>(&f.client, SETTINGS_IFACE, "Get", &())
            .await
            .unwrap(),
    )
}

async fn apply(f: &Fixture, revision: &Value, changes: &str) -> Result<Value, String> {
    let args = (revision.as_str().unwrap(), changes);
    call::<_, String>(&f.client, SETTINGS_IFACE, "Apply", &args)
        .await
        .map(|s| json(&s))
        .map_err(|e| {
            let name = error_name(&e).unwrap();
            let name = name.strip_prefix("io.github.tahmidul612.Thyme.Error.");
            name.expect("a Settings1 error").to_owned()
        })
}

#[tokio::test(flavor = "current_thread")]
async fn settings_are_read_changed_and_in_effect_at_once() {
    let (f, _dir, path) = settings_fixture(SETTINGS).await;
    let v = get(&f).await;
    assert_eq!(v["v"], 1);
    assert_eq!(v["problem"], Value::Null);
    assert_eq!(v["settings"]["lock.titles"], true);
    assert_eq!(v["defaults"]["nudges.heads_up_min"], 10);
    assert_eq!(v["accounts"][0]["name"], "Family");
    for key in ["projects", "labels", "learning"] {
        assert!(v.get(key).is_some(), "SettingsView misses {key}");
    }
    // Private, or a command: neither shown nor changed here.
    let all = v.to_string();
    assert!(!all.contains("someone@example.com") && !all.contains("firefox"));

    let changes =
        r#"{"settings": {"lock.titles": false}, "accounts": {"ics-family": {"name": "Home"}}}"#;
    let new = apply(&f, &v["revision"], changes).await.unwrap();
    assert_eq!(new["settings"]["lock.titles"], false);
    assert_eq!(new["accounts"][0]["name"], "Home");
    assert_ne!(new["revision"], v["revision"]);
    let text = std::fs::read_to_string(&path).unwrap();
    let expected = SETTINGS
        .replace("true # for", "false # for")
        .replace("Family", "Home");
    assert_eq!(text, expected);
    // No Refresh in between.
    let snap: String = call(&f.client, LOCKVIEW_IFACE, "Snapshot", &())
        .await
        .unwrap();
    assert_eq!(json(&snap)["titles"], false);
}

#[tokio::test(flavor = "current_thread")]
async fn a_refused_change_leaves_the_file_alone() {
    let (f, _dir, path) = settings_fixture(SETTINGS).await;
    let old = get(&f).await["revision"].clone();
    let both = r#"{"settings": {"lock.titles": false, "review.day": "never"}}"#;
    assert_eq!(apply(&f, &old, both).await.unwrap_err(), "InvalidValue");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), SETTINGS);

    // Saved in an editor meanwhile.
    let edited = SETTINGS.replace("for now", "for ever");
    std::fs::write(&path, &edited).unwrap();
    let change = r#"{"settings": {"lock.titles": false}}"#;
    assert_eq!(apply(&f, &old, change).await.unwrap_err(), "Conflict");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), edited);

    // Broken in an editor: the settings in effect stay on show.
    std::fs::write(&path, "[lock]\nheadings = 1\n").unwrap();
    let v = get(&f).await;
    assert_eq!(v["problem"], "line 2: unknown field `headings`");
    assert_eq!(v["accounts"][0]["id"], "ics-family");
    let e = apply(&f, &v["revision"], change).await.unwrap_err();
    assert_eq!(e, "ConfigInvalid");
}

#[tokio::test(flavor = "current_thread")]
async fn settings_follow_a_symlink_and_say_when_they_cannot_be_saved() {
    let (f, dir, path) = settings_fixture(SETTINGS).await;
    let real = dir.path().join("dotfiles.toml");
    std::fs::rename(&path, &real).unwrap();
    std::os::unix::fs::symlink(&real, &path).unwrap();
    let change = r#"{"settings": {"lock.titles": false}}"#;
    let v = get(&f).await;
    let v = apply(&f, &v["revision"], change).await.unwrap();
    assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
    let text = std::fs::read_to_string(&real).unwrap();
    assert!(text.contains("titles = false"));

    // The link leads nowhere: writing would replace it by a plain file.
    std::fs::remove_file(&real).unwrap();
    assert!(get(&f).await["problem"].is_string());
    let e = apply(&f, &v["revision"], change).await.unwrap_err();
    assert_eq!(e, "NotSaved");
    assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());

    let demo = fixture().await;
    let v = get(&demo).await;
    let e = apply(&demo, &v["revision"], change).await.unwrap_err();
    assert_eq!(e, "NotSaved");
}

#[tokio::test(flavor = "current_thread")]
async fn a_first_change_makes_the_file() {
    let (f, dir, path) = settings_fixture("").await;
    std::fs::remove_file(&path).unwrap();
    let v = get(&f).await;
    let change = r#"{"settings": {"nudges.drift": true}}"#;
    apply(&f, &v["revision"], change).await.unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text, "[nudges]\ndrift = true\n");
    drop(dir);
}

#[tokio::test(flavor = "current_thread")]
async fn nothing_reaches_the_settings_while_the_screen_is_locked() {
    let (f, _dir, path) = settings_fixture(SETTINGS).await;
    let v = get(&f).await;
    let change = r#"{"settings": {"lock.titles": false}}"#;
    f.engine.set_locked(Some(true));
    let revision = v["revision"].as_str().unwrap();
    let results = [
        call::<_, String>(&f.client, SETTINGS_IFACE, "Get", &()).await,
        call(&f.client, SETTINGS_IFACE, "Apply", &(revision, change)).await,
        call(&f.client, SETTINGS_IFACE, "Calendars", &("ics-family",)).await,
    ];
    for r in results {
        assert_eq!(
            error_name(&r.unwrap_err()).as_deref(),
            Some("io.github.tahmidul612.Thyme.Error.ScreenLocked")
        );
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), SETTINGS);
    f.engine.set_locked(Some(false));
    apply(&f, &v["revision"], change).await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn the_lock_screen_interface_does_not_lead_to_the_settings() {
    let (f, _dir, path) = settings_fixture(SETTINGS).await;
    for method in ["Get", "Calendars"] {
        let r = call::<_, String>(&f.client, LOCKVIEW_IFACE, method, &("",)).await;
        assert_eq!(
            error_name(&r.unwrap_err()).as_deref(),
            Some("org.freedesktop.DBus.Error.UnknownMethod")
        );
    }
    let v = get(&f).await;
    let args = (
        v["revision"].as_str().unwrap(),
        r#"{"settings": {"lock.titles": false}}"#,
    );
    let r = call::<_, String>(&f.client, LOCKVIEW_IFACE, "Apply", &args).await;
    assert_eq!(
        error_name(&r.unwrap_err()).as_deref(),
        Some("org.freedesktop.DBus.Error.UnknownMethod")
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), SETTINGS);
    // And the snapshot carries nothing to call it with.
    let snap: String = call(&f.client, LOCKVIEW_IFACE, "Snapshot", &())
        .await
        .unwrap();
    assert!(!snap.contains("revision") && !snap.contains("Settings"));
}
