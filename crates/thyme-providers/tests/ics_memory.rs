//! Peak memory of the ICS parser on feeds just under the download cap. The
//! systemd unit stops the daemon at 64 MB. Each feed runs in its own process,
//! because a peak belongs to the whole process.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::tz::TimeZone;
use thyme_providers::SyncContext;
use thyme_providers::ics::{FeedMeta, MAX_BYTES, parse_feed};

/// `VmHWM` in KiB: the most memory this process ever had resident.
fn peak_kib() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

const EVENT: &str = "BEGIN:VEVENT\nUID:u\nDTSTART:20261127\n";

/// Name, start of the feed, and the part that fills the rest.
const FEEDS: &[(&str, &str, &str)] = &[
    ("tiny lines", "", "a\n"),
    ("tiny lines in an event", EVENT, "a:\n"),
    ("folded lines", EVENT, "\n a"),
    ("one long line", EVENT, "a"),
    ("params", "BEGIN:VEVENT\nDTSTART", ";a="),
    (
        "dates",
        "BEGIN:VEVENT\nDTSTART:20261127\nEXDATE:20261128",
        ",20261128",
    ),
    ("date lines", EVENT, "RDATE:20261128\n"),
    ("empty events", "", "BEGIN:VEVENT\nEND:VEVENT\n"),
    (
        "short events",
        "",
        "BEGIN:VEVENT\nDTSTART:20261127\nEND:VEVENT\n",
    ),
    (
        "overrides",
        "",
        "BEGIN:VEVENT\nUID:u\nRECURRENCE-ID:20261127\nEND:VEVENT\n",
    ),
    (
        "rule parts",
        "BEGIN:VEVENT\nDTSTART:20261127\nRRULE:FREQ=YEARLY;BYDAY=MO",
        ",MO",
    ),
    (
        "text",
        "BEGIN:VEVENT\nDTSTART:20261127\nDESCRIPTION:",
        "\\n",
    ),
];

/// Memory the parser adds for one feed, in KiB.
fn measure(head: &str, unit: &str) -> usize {
    let ctx = SyncContext {
        now: "2026-11-27T12:00:00Z".parse().unwrap(),
        tz: TimeZone::UTC,
        window_start: "2026-11-26T00:00:00Z".parse().unwrap(),
        window_end: "2026-12-05T00:00:00Z".parse().unwrap(),
    };
    let meta = FeedMeta {
        account: "a",
        calendar: "c",
        color: None,
        calendar_ref: None,
    };
    let mut text = String::with_capacity(MAX_BYTES);
    text.push_str(head);
    while text.len() + unit.len() + 12 < MAX_BYTES {
        text.push_str(unit);
    }
    text.push_str("\nEND:VEVENT\n");
    // The text is resident by now, so this counts the parser only.
    let before = peak_kib();
    parse_feed(&text, &meta, &ctx);
    peak_kib() - before
}

#[test]
fn hostile_feeds_stay_small_in_memory() {
    const CASE: &str = "THYME_TEST_MEMORY_CASE";
    if let Ok(name) = std::env::var(CASE) {
        let (_, head, unit) = FEEDS.iter().find(|f| f.0 == name).unwrap();
        println!("grew={}", measure(head, unit));
        return;
    }
    let mut over = Vec::new();
    for (name, _, _) in FEEDS {
        let out = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--nocapture",
                "--exact",
                "hostile_feeds_stay_small_in_memory",
            ])
            .env(CASE, name)
            .output()
            .unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        let grew = out.split("grew=").nth(1).unwrap();
        let grew: usize = grew.lines().next().unwrap().parse().unwrap();
        println!("{name}: {grew} KiB");
        if grew > 24 * 1024 {
            over.push(format!("{name}: {grew} KiB"));
        }
    }
    assert!(over.is_empty(), "{over:?}");
}
