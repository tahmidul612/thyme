//! Engine behaviour on demo data with a manual clock.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde_json::Value;
use thyme_engine::{Clock, Engine, EngineOptions, SnoozePreset};
use thyme_model::config::Config;

fn engine_at(now: &str, cfg: Config) -> (Arc<Engine>, Arc<Mutex<Timestamp>>) {
    let t = Arc::new(Mutex::new(now.parse::<Timestamp>().unwrap()));
    let opts = EngineOptions {
        demo: true,
        clock: Clock::Manual(t.clone()),
        open_with_override: Some("true {url}".into()),
        ..EngineOptions::default()
    };
    (Engine::new(cfg, opts, None).unwrap(), t)
}

fn london() -> Config {
    Config::from_toml("[general]\ntimezone = \"Europe/London\"\n").unwrap()
}

async fn ready(now: &str, cfg: Config) -> (Arc<Engine>, Arc<Mutex<Timestamp>>) {
    let (e, t) = engine_at(now, cfg);
    e.configure().await.unwrap();
    e.sync_now().await;
    (e, t)
}

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn today_has_every_block() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let v = json(&e.today_json());
    assert_eq!(v["v"], 1);
    assert_eq!(v["date"], "2026-11-27");
    assert_eq!(v["now"], "10:00");
    assert_eq!(v["sync"]["state"], "ok");
    assert_eq!(v["next"]["title"], "Dentist check-up");
    assert_eq!(v["free_until"], "11:00");
    assert!(v["ranked"].as_array().unwrap().len() >= 3);
    assert_eq!(v["routine"]["done"], 2);
    assert!(
        v["routine"]["missed"].as_u64().unwrap() >= 1,
        "morning stretch at 07:30 is missed"
    );
    assert_eq!(v["all_day"][0]["detail"], "day 3 of 5");
    assert!(
        v["drift_alerts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["title"] == "Morning stretch")
    );
    assert!(
        v["month"]["busy"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d == "2026-11-27")
    );
    // Routine tasks never appear among ranked tasks.
    assert!(
        !v["ranked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["title"] == "Read")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn ahead_is_clamped_and_labelled() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let v = json(&e.ahead_json(30));
    assert_eq!(v["days"].as_array().unwrap().len(), 7);
    assert_eq!(v["days"][0]["label"], "Tomorrow");
    assert_eq!(v["days"][0]["short"], "Sat 28");
    assert_eq!(v["week"].as_array().unwrap().len(), 7);
    assert_eq!(v["week"][4]["is_today"], true);
    let v = json(&e.ahead_json(0));
    assert_eq!(v["days"].as_array().unwrap().len(), 1);
    let v = json(&e.ahead_json(3));
    assert_eq!(v["range_label"], "Sat 28 – Mon 30");
    assert!(
        v["days"][1]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["kind"] == "bin")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn complete_removes_task_and_bumps_generation() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let mut rx = e.subscribe();
    let before = *rx.borrow_and_update();
    let v = json(&e.today_json());
    let id = v["ranked"][0]["task_id"].as_str().unwrap().to_owned();
    assert!(e.complete(&id).await);
    assert!(rx.has_changed().unwrap());
    assert!(*rx.borrow() > before);
    let v = json(&e.today_json());
    assert!(
        !v["ranked"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["task_id"] == id.as_str())
    );
    assert!(!e.complete("demo:does-not-exist").await);
}

#[tokio::test(flavor = "current_thread")]
async fn snooze_moves_task_to_tomorrow() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    assert!(e.snooze("demo:t-review", SnoozePreset::Tomorrow).await);
    let v = json(&e.ahead_json(1));
    assert!(
        v["days"][0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["title"] == "Review the draft outline")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn catch_up_moves_missed_routine_items() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let moved = e.catch_up().await;
    assert!(
        moved >= 2,
        "stretch (today) and plants (earlier day), got {moved}"
    );
    let v = json(&e.today_json());
    assert_eq!(v["routine"]["missed"], 0);
}

#[tokio::test(flavor = "current_thread")]
async fn lock_snapshot_is_bounded_and_has_no_ids_or_urls() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let s = e.snapshot_json();
    assert!(s.len() <= 16 * 1024);
    assert!(!s.contains("demo:"), "no ids");
    assert!(!s.contains("meet.google"), "no urls");
    let v = json(&s);
    assert_eq!(v["state"], "day");
    assert!(v["ranked"].as_array().unwrap().len() <= 5);
    assert!(v["ahead"]["days"].as_array().unwrap().len() <= 3);
    assert_eq!(v["date_label"], "Friday 27 November");
}

#[tokio::test(flavor = "current_thread")]
async fn titles_off_replaces_every_title_with_its_kind() {
    let cfg =
        Config::from_toml("[general]\ntimezone = \"Europe/London\"\n[lock]\ntitles = false\n")
            .unwrap();
    let (e, _) = ready("2026-11-27T10:00:00Z", cfg).await;
    let s = e.snapshot_json();
    for secret in [
        "Dentist",
        "Lunch with Sam",
        "Morning stretch",
        "Call a friend",
        "Long weekend",
    ] {
        assert!(!s.contains(secret), "{secret} leaked with titles off");
    }
    let v = json(&s);
    assert_eq!(v["titles"], false);
    assert_eq!(v["next"]["title"], "Event");
}

#[tokio::test(flavor = "current_thread")]
async fn hidden_projects_never_reach_the_lock_screen() {
    let cfg = Config::from_toml("[general]\ntimezone = \"Europe/London\"\n[lock]\nhidden_projects = [\"Work\", \"Routine\"]\n").unwrap();
    let (e, _) = ready("2026-11-27T10:00:00Z", cfg).await;
    let s = e.snapshot_json();
    assert!(!s.contains("Send the sample invoice"));
    assert!(!s.contains("Morning stretch"));
    // Still visible to the desktop.
    assert!(e.today_json().contains("Send the sample invoice"));
}

#[tokio::test(flavor = "current_thread")]
async fn lockscreen_off_then_scheduled_on_gives_morning() {
    let (e, t) = ready("2026-11-27T22:00:00Z", london()).await;
    e.set_lockscreen("off").unwrap();
    assert_eq!(json(&e.snapshot_json())["state"], "off");
    e.set_lockscreen_at("on", "06:45").unwrap();
    let st = json(&e.status_json());
    assert_eq!(st["pending"][0]["state"], "on");
    assert_eq!(st["pending"][0]["at"], "06:45");
    *t.lock().unwrap() = "2026-11-28T06:46:00Z".parse().unwrap();
    e.recompute();
    assert_eq!(json(&e.snapshot_json())["state"], "morning");
    assert_eq!(
        json(&e.status_json())["pending"].as_array().unwrap().len(),
        0
    );
    e.set_locked(Some(true));
    e.set_locked(Some(false));
    assert_eq!(
        json(&e.snapshot_json())["state"],
        "day",
        "first unlock ends the morning view"
    );
    assert!(e.set_lockscreen("dim").is_err());
    assert!(e.set_lockscreen_at("on", "25:00").is_err());
}

#[tokio::test(flavor = "current_thread")]
async fn generation_is_stable_without_changes() {
    let (e, t) = ready("2026-11-27T10:00:00Z", london()).await;
    let g = *e.subscribe().borrow();
    // A minute passes with no boundary: no Changed.
    *t.lock().unwrap() = "2026-11-27T10:01:00Z".parse().unwrap();
    e.recompute();
    assert_eq!(*e.subscribe().borrow(), g);
    // The dentist starts: the view rolls over.
    *t.lock().unwrap() = "2026-11-27T11:00:30Z".parse().unwrap();
    e.recompute();
    assert!(*e.subscribe().borrow() > g);
}

#[tokio::test(flavor = "current_thread")]
async fn join_opens_only_events_with_links() {
    let (e, _) = ready("2026-11-27T09:25:00Z", london()).await;
    let v = json(&e.today_json());
    assert_eq!(v["next"]["title"], "Team sync");
    assert_eq!(v["next"]["joinable"], true);
    let id = v["next"]["event_id"].as_str().unwrap().to_owned();
    assert!(e.join(&id));
    assert!(!e.join("demo:e-dentist"));
}

/// CPU time of the current thread, in clock ticks (usually 10 ms).
fn thread_cpu_ticks() -> u64 {
    let stat = std::fs::read_to_string("/proc/thread-self/stat").unwrap();
    // Fields after the parenthesised command name: utime is 14th, stime 15th.
    let rest = &stat[stat.rfind(')').unwrap() + 2..];
    let f: Vec<&str> = rest.split_whitespace().collect();
    f[11].parse::<u64>().unwrap() + f[12].parse::<u64>().unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn run_loop_sleeps_when_the_lock_watcher_is_gone() {
    let (e, _) = ready("2026-11-27T10:00:00Z", london()).await;
    let (tx, rx) = tokio::sync::watch::channel(None);
    drop(tx); // as with --no-logind
    let before = thread_cpu_ticks();
    let _ = tokio::time::timeout(std::time::Duration::from_millis(500), e.clone().run(rx)).await;
    let used = thread_cpu_ticks() - before;
    assert!(
        used < 10,
        "scheduler burned {used} ticks in 500 ms: busy loop"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn completed_task_in_hidden_project_stays_off_the_lock_screen() {
    let cfg = Config::from_toml(
        "[general]\ntimezone = \"Europe/London\"\n[lock]\nhidden_projects = [\"Routine\"]\n",
    )
    .unwrap();
    let (e, _) = ready("2026-11-27T10:00:00Z", cfg).await;
    assert!(e.complete("demo:r-tidy").await);
    let s = e.snapshot_json();
    assert!(!s.contains("Ten-minute tidy"), "{s}");
    assert!(
        e.today_json().contains("Ten-minute tidy"),
        "still done on the desktop"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn timeline_marks_joinable_events_and_colours_suggestions() {
    let (e, _) = ready("2026-11-27T09:25:00Z", london()).await;
    let v = json(&e.today_json());
    let tl = v["timeline"].as_array().unwrap();
    let sync = tl.iter().find(|t| t["title"] == "Team sync").unwrap();
    assert_eq!(sync["joinable"], true);
    let design = tl.iter().find(|t| t["title"] == "Design review").unwrap();
    assert_eq!(design["joinable"], false, "starts at 17:00, too far ahead");
    assert!(
        tl.iter()
            .filter(|t| t["kind"] == "suggested")
            .all(|t| t["color"] == "#ea8b60")
    );
    let snap = json(&e.snapshot_json());
    assert!(snap["morning"]["top3"][0]["title"].is_string());
    assert!(snap["morning"]["top3"][0]["detail"].is_string());
}
