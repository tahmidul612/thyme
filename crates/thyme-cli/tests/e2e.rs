//! End to end: the real `thymed --demo` and `thyme` binaries on a private
//! session bus, with HOME and XDG dirs pointed at a temp dir.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Kill(Child);

impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn thyme_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_thyme"))
}

fn thymed_bin() -> Option<PathBuf> {
    let p = thyme_bin().with_file_name("thymed");
    p.exists().then_some(p)
}

fn env_cmd(bin: &Path, bus: &str, home: &Path) -> Command {
    let mut c = Command::new(bin);
    c.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default())
        .env("DBUS_SESSION_BUS_ADDRESS", bus)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .env("TZ", "Europe/London");
    c
}

fn run(bin: &Path, bus: &str, home: &Path, args: &[&str]) -> Output {
    env_cmd(bin, bus, home).args(args).output().unwrap()
}

#[test]
fn demo_daemon_serves_the_done_criteria_commands() {
    let Some(thymed) = thymed_bin() else {
        eprintln!("skipping: build thymed first (cargo test --workspace does)");
        return;
    };
    let home = tempfile::tempdir().unwrap();
    let mut bus = Command::new("dbus-daemon")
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
    let mut addr = String::new();
    BufReader::new(bus.stdout.take().unwrap())
        .read_line(&mut addr)
        .unwrap();
    let _bus = Kill(bus);
    let addr = addr.trim().to_owned();

    let daemon = env_cmd(&thymed, &addr, home.path())
        .args(["--demo", "--no-logind"])
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let _daemon = Kill(daemon);

    let thyme = thyme_bin();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let out = run(&thyme, &addr, home.path(), &["status", "--json"]);
        if out.status.success() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "daemon did not come up: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        std::thread::sleep(Duration::from_millis(100));
    }

    let today = run(&thyme, &addr, home.path(), &["today"]);
    assert!(today.status.success());
    let text = String::from_utf8(today.stdout).unwrap();
    assert!(text.contains("Do next"), "{text}");
    assert!(text.contains("#1 "), "{text}");

    // A reader that stops at once (`thyme today | head -0`) is not a crash.
    for args in [
        &["today"][..],
        &["today", "--json"],
        &["ahead"],
        &["status"],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let status = env_cmd(&thyme, &addr, home.path())
            .args(args)
            .stdout(writer)
            .status()
            .unwrap();
        assert!(status.success(), "{args:?}: {status}");
    }

    let ahead = run(&thyme, &addr, home.path(), &["ahead"]);
    assert!(ahead.status.success());
    assert!(
        String::from_utf8(ahead.stdout)
            .unwrap()
            .contains("Tomorrow")
    );

    let lock = run(
        &thyme,
        &addr,
        home.path(),
        &["lockscreen", "off", "--at", "06:45"],
    );
    assert!(
        lock.status.success(),
        "{}",
        String::from_utf8_lossy(&lock.stderr)
    );
    let status = run(&thyme, &addr, home.path(), &["status", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&status.stdout).unwrap();
    assert_eq!(v["pending"][0]["state"], "off");
    assert_eq!(v["pending"][0]["at"], "06:45");

    let bad = run(&thyme, &addr, home.path(), &["lockscreen", "sideways"]);
    assert!(!bad.status.success());

    let reset = run(&thyme, &addr, home.path(), &["learning", "reset"]);
    assert!(reset.status.success());
    let status = run(&thyme, &addr, home.path(), &["status"]);
    let text = String::from_utf8(status.stdout).unwrap();
    assert!(
        text.contains("Learned ranking: not active yet, 0 events"),
        "{text}"
    );

    // Demo mode never writes a cache, config or learned ranking.
    assert!(!home.path().join(".local/state").exists());
    assert!(!home.path().join("cache").exists());
    assert!(!home.path().join("config").exists());
}
