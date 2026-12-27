//! The install scripts under a temporary HOME, with `systemctl` and
//! `kpackagetool6` replaced by stubs that keep their state in files.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Logs each call; `active` and `enabled` are files in $STUB.
const SYSTEMCTL: &str = r#"#!/usr/bin/env bash
shift # --user
echo "$*" >>"$STUB/log"
case "$1" in
  is-active) [[ -e "$STUB/active" ]] ;;
  enable) touch "$STUB/enabled"; [[ "$2" != --now ]] || touch "$STUB/active" ;;
  restart) touch "$STUB/active" ;;
  disable) rm -f "$STUB/enabled" "$STUB/active" ;;
esac
"#;

/// A long list, as on a desktop with many packages, with ours first.
const KPACKAGETOOL: &str = r#"#!/usr/bin/env bash
db="$STUB/$(tr / _ <<<"$2")"; touch "$db"
case "$3" in
  --list) cat "$db"; for i in $(seq 20000); do echo "org.example.package$i"; done ;;
  --install) id="$(basename "$4")"; ! grep -qx "$id" "$db" || { echo exists >&2; exit 4; }; echo "$id" >>"$db" ;;
  --upgrade) grep -qx "$(basename "$4")" "$db" ;;
  --remove) grep -qx "$4" "$db" && { grep -vx "$4" "$db" >"$db.new"; mv "$db.new" "$db"; } ;;
esac
"#;

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        for d in ["stub/bin", "built", "me&co"] {
            std::fs::create_dir_all(dir.path().join(d)).unwrap();
        }
        let h = Self { dir };
        for (f, text) in [
            ("stub/bin/systemctl", SYSTEMCTL),
            ("stub/bin/kpackagetool6", KPACKAGETOOL),
            ("built/thymed", "#!/bin/sh\n"),
            ("built/thyme", "#!/bin/sh\n"),
        ] {
            let p = h.path(f);
            std::fs::write(&p, text).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        h
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    fn run(&self, script: &str, args: &[&str]) -> Output {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = std::env::var("PATH").unwrap();
        Command::new("bash")
            .arg(root.join("scripts").join(script))
            .args(args)
            .env_clear()
            .env(
                "PATH",
                format!("{}:{path}", self.path("stub/bin").display()),
            )
            .env("HOME", self.path("me&co"))
            .env("STUB", self.path("stub"))
            .output()
            .unwrap()
    }

    fn ok(&self, script: &str, args: &[&str]) -> String {
        let o = self.run(script, args);
        let text = String::from_utf8_lossy(&o.stdout).into_owned();
        let err = String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success(), "{script} {args:?}: {text}{err}");
        text
    }

    /// Every file under HOME with its content.
    fn files(&self) -> BTreeMap<PathBuf, String> {
        let mut out = BTreeMap::new();
        let mut todo = vec![self.path("me&co")];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    todo.push(p);
                } else {
                    let text = std::fs::read_to_string(&p).unwrap();
                    out.insert(p, text);
                }
            }
        }
        out
    }
}

#[test]
fn install_dev_is_idempotent_and_uninstalls_cleanly() {
    let h = Home::new();
    let built = h.path("built");
    let args = ["--bin-dir", built.to_str().unwrap()];
    h.ok("install-dev.sh", &args);
    let first = h.files();
    assert_eq!(first.len(), 4, "{first:?}");
    let unit = first
        .iter()
        .find(|(p, _)| p.ends_with("systemd/user/thymed.service"))
        .unwrap()
        .1;
    let exec = format!("ExecStart={}/.local/bin/thymed", h.path("me&co").display());
    assert!(unit.contains(&exec), "{unit}");
    assert!(!h.path("stub/enabled").exists(), "never enables by itself");
    h.ok("install-dev.sh", &args);
    assert_eq!(h.files(), first);

    // User data survives an uninstall; everything we placed goes.
    let cfg = h.path("me&co/.config/thyme/config.toml");
    std::fs::create_dir_all(cfg.parent().unwrap()).unwrap();
    std::fs::write(&cfg, "").unwrap();
    h.ok("install-dev.sh", &["--uninstall"]);
    assert_eq!(h.files().into_keys().collect::<Vec<_>>(), [cfg]);
    h.ok("install-dev.sh", &["--uninstall"]);
}

#[test]
fn enable_also_enables_a_daemon_that_is_already_running() {
    let h = Home::new();
    let built = h.path("built");
    // D-Bus activation started it; that does not enable it at login.
    std::fs::write(h.path("stub/active"), "").unwrap();
    h.ok(
        "install-dev.sh",
        &["--enable", "--bin-dir", built.to_str().unwrap()],
    );
    assert!(h.path("stub/enabled").exists());
    let log = std::fs::read_to_string(h.path("stub/log")).unwrap();
    assert!(log.contains("restart thymed.service"), "{log}");
    h.ok("install-dev.sh", &["--uninstall"]);
    assert!(!h.path("stub/enabled").exists() && !h.path("stub/active").exists());
}

#[test]
fn install_plasma_is_idempotent_and_refuses_unknown_options() {
    let h = Home::new();
    assert!(h.ok("install-plasma-dev.sh", &[]).contains("installed "));
    let again = h.ok("install-plasma-dev.sh", &[]);
    assert_eq!(again.matches("upgraded ").count(), 2, "{again}");
    // A mistyped option must not install.
    let o = h.run("install-plasma-dev.sh", &["--removee"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(
        h.ok("install-plasma-dev.sh", &["--remove"])
            .matches("removed ")
            .count(),
        2
    );
    h.ok("install-plasma-dev.sh", &["--remove"]);
}
