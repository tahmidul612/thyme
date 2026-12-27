//! The real `thymed` binary on a private bus, on the paths where something
//! around it is broken (docs/planning/reviews/pass-2.md).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_panics_doc,
    clippy::unused_self // D-Bus properties are methods
)]

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use thyme_model::ids::{BUS_NAME, CONTROL_IFACE, OBJECT_PATH, SETTINGS_IFACE};
use zbus::{Connection, connection};

const ACCOUNT: &str = "[[accounts]]\nid = \"cal\"\nkind = \"ics\"\nname = \"Cal\"\n";

struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn bus() -> (Kill, String) {
    let mut child = Command::new("dbus-daemon")
        // No service activation: an installed thymed must never answer a test.
        .arg(concat!(
            "--config-file=",
            env!("CARGO_MANIFEST_DIR"),
            "/../../scripts/test-bus.conf"
        ))
        .args(["--nofork", "--print-address=1"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("dbus-daemon");
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    (Kill(child), line.trim().to_owned())
}

fn thymed(addr: &str, home: &Path) -> Kill {
    std::fs::create_dir_all(home.join("config/thyme")).unwrap();
    std::fs::write(home.join("config/thyme/config.toml"), ACCOUNT).unwrap();
    Kill(
        Command::new(env!("CARGO_BIN_EXE_thymed"))
            .arg("--no-logind")
            .env_clear()
            .env("DBUS_SESSION_BUS_ADDRESS", addr)
            .env("HOME", home)
            .env("XDG_CONFIG_HOME", home.join("config"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("TZ", "Europe/London")
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    )
}

async fn connect(addr: &str) -> Connection {
    connection::Builder::address(addr).build().await.unwrap()
}

/// `Status()`, retried for up to 5 s.
async fn status(c: &Connection) -> Option<Value> {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        let call = c.call_method(
            Some(BUS_NAME),
            OBJECT_PATH,
            Some(CONTROL_IFACE),
            "Status",
            &(),
        );
        if let Ok(Ok(r)) = tokio::time::timeout(Duration::from_secs(1), call).await {
            let s: String = r.body().deserialize().unwrap();
            return serde_json::from_str(&s).ok();
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    None
}

#[tokio::test(flavor = "current_thread")]
async fn a_corrupt_cache_does_not_stop_the_daemon() {
    let home = tempfile::tempdir().unwrap();
    let (_bus, addr) = bus();
    std::fs::create_dir_all(home.path().join("cache/thyme")).unwrap();
    std::fs::write(
        home.path().join("cache/thyme/cache.sqlite"),
        "junk".repeat(3000),
    )
    .unwrap();
    let _d = thymed(&addr, home.path());
    assert!(status(&connect(&addr).await).await.is_some());
}

#[tokio::test(flavor = "current_thread")]
async fn a_silent_secret_service_does_not_keep_the_daemon_off_the_bus() {
    // As with a keyring prompt nobody answers: calls to it never return.
    let home = tempfile::tempdir().unwrap();
    let (_bus, addr) = bus();
    let silent = connect(&addr).await;
    silent
        .request_name("org.freedesktop.secrets")
        .await
        .unwrap();
    let _d = thymed(&addr, home.path());
    assert!(status(&connect(&addr).await).await.is_some());
}

#[tokio::test(flavor = "current_thread")]
async fn the_daemon_exits_when_its_bus_goes_away() {
    let home = tempfile::tempdir().unwrap();
    let (bus, addr) = bus();
    let mut d = thymed(&addr, home.path());
    assert!(status(&connect(&addr).await).await.is_some());
    drop(bus);
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if let Some(code) = d.0.try_wait().unwrap() {
            assert!(code.success(), "{code}");
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("still running without a bus");
}

struct FakeUser;

#[zbus::interface(name = "org.freedesktop.login1.User")]
impl FakeUser {
    #[zbus(property)]
    fn display(&self) -> (String, zbus::OwnedObjectPath) {
        ("1".into(), "/session/1".try_into().unwrap())
    }
}

struct FakeSession;

#[zbus::interface(name = "org.freedesktop.login1.Session")]
impl FakeSession {
    #[zbus(property)]
    fn locked_hint(&self) -> bool {
        true
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_logind_session_that_appears_late_is_found() {
    let (_bus, addr) = bus();
    let (tx, mut rx) = tokio::sync::watch::channel(None);
    let client = connect(&addr).await;
    tokio::spawn(async move {
        thymed::logind::watch_locked_on(&client, tx, Duration::from_millis(50)).await;
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(*rx.borrow(), None);
    let _logind = connection::Builder::address(addr.as_str())
        .name("org.freedesktop.login1")
        .serve_at("/org/freedesktop/login1/user/self", FakeUser)
        .serve_at("/session/1", FakeSession)
        .build()
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(5), rx.wait_for(|v| *v == Some(true)))
        .await
        .expect("the lock state never arrived")
        .unwrap();
}

struct SlowUser;

#[zbus::interface(name = "org.freedesktop.login1.User")]
impl SlowUser {
    #[zbus(property)]
    async fn display(&self) -> (String, zbus::OwnedObjectPath) {
        tokio::time::sleep(Duration::from_millis(500)).await;
        ("1".into(), "/session/1".try_into().unwrap())
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_settings_stay_closed_until_the_lock_state_is_known() {
    // D-Bus can start the daemon for a call made from a locked screen.
    let home = tempfile::tempdir().unwrap();
    let (_bus, addr) = bus();
    let (_system, system) = bus();
    let _logind = connection::Builder::address(system.as_str())
        .name("org.freedesktop.login1")
        .serve_at("/org/freedesktop/login1/user/self", SlowUser)
        .serve_at("/session/1", FakeSession)
        .build()
        .await
        .unwrap();
    let _d = Kill(
        Command::new(env!("CARGO_BIN_EXE_thymed"))
            .env_clear()
            .env("DBUS_SESSION_BUS_ADDRESS", &addr)
            .env("DBUS_SYSTEM_BUS_ADDRESS", &system)
            .env("HOME", home.path())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let c = connect(&addr).await;
    let get = || {
        c.call_method(
            Some(BUS_NAME),
            OBJECT_PATH,
            Some(SETTINGS_IFACE),
            "Get",
            &(),
        )
    };
    let end = Instant::now() + Duration::from_secs(5);
    let error = loop {
        match get().await {
            Ok(_) => panic!("the settings were open on a locked screen"),
            Err(e) if e.to_string().contains("ServiceUnknown") => {}
            Err(e) => break e,
        }
        assert!(Instant::now() < end, "the daemon never came up");
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert!(error.to_string().contains("ScreenLocked"), "{error}");
}

#[test]
fn a_mistake_in_the_config_does_not_put_the_line_in_the_log() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("config/thyme");
    std::fs::create_dir_all(&dir).unwrap();
    let config = "[lock]\nurl = \"https://calendar.example/private-abc123/basic.ics\"\n";
    std::fs::write(dir.join("config.toml"), config).unwrap();
    // No bus at this address, so it stops right after reading the config.
    let out = Command::new(env!("CARGO_BIN_EXE_thymed"))
        .arg("--no-logind")
        .env_clear()
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent/bus")
        .env("HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path().join("config"))
        .env("XDG_CACHE_HOME", home.path().join("cache"))
        .output()
        .unwrap();
    let log = String::from_utf8_lossy(&out.stderr);
    assert!(log.contains("line 2: unknown field `url`"), "{log}");
    assert!(!log.contains("abc123"), "{log}");
}
