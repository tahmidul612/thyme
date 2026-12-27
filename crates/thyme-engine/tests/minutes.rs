//! `Changed` is for news, not for the passing of time: the demo's busy day,
//! one minute at a time, in every lock-screen state.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;

/// The minutes off the quarter hour at which the demo's day really changes.
/// On the quarter hour, the suggested slots move.
const NEWS: [&str; 8] = [
    "07:46", // the stretch is missed, after 15 min of grace
    "09:20", // the team sync can be joined
    "13:16", // the walk is missed
    "16:01", // the invoice is overdue
    "16:50", // the design review can be joined
    "18:31", // tomorrow's climbing is less than 24 h away, so it is next
    "19:46", // the tidy-up is missed
    "22:16", // the reading is missed
];

/// Run the day; `prepare` puts the lock screen into `state` by 00:01.
async fn day(state: &str, lock: &str, prepare: impl FnOnce(&Engine), also: &[&str]) {
    let start: Timestamp = "2026-11-27T00:00:00Z".parse().unwrap();
    let now = Arc::new(Mutex::new(start));
    let cfg = format!("[general]\ntimezone = \"UTC\"\n[lock]\n{lock}");
    let opts = EngineOptions {
        demo: true,
        clock: Clock::Manual(now.clone()),
        ..EngineOptions::default()
    };
    let e = Engine::new(Config::from_toml(&cfg).unwrap(), opts, None).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    prepare(&e);

    let mut news = e.subscribe();
    news.borrow_and_update();
    let mut fired = Vec::new();
    for minute in 1..24 * 60 {
        *now.lock().unwrap() = start + SignedDuration::from_mins(minute);
        if minute % 10 == 0 {
            e.sync_now().await;
        } else {
            e.recompute();
        }
        if minute % 60 == 5 {
            let snapshot: Value = serde_json::from_str(&e.snapshot_json()).unwrap();
            assert_eq!(snapshot["state"], state);
        }
        if news.has_changed().unwrap() {
            news.borrow_and_update();
            if minute % 15 != 0 {
                fired.push(format!("{:02}:{:02}", minute / 60, minute % 60));
            }
        }
    }
    let mut expected: Vec<&str> = NEWS.iter().chain(also).copied().collect();
    expected.sort_unstable();
    assert_eq!(fired, expected, "{state}");
}

#[tokio::test(flavor = "current_thread")]
async fn a_busy_day_announces_only_news() {
    day("day", "", |_| (), &[]).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_night_announces_only_news() {
    let hours = "night_start = \"00:00\"\nnight_end = \"23:59\"\n";
    day("night", hours, |_| (), &["23:59"]).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_day_turned_off_announces_only_news() {
    let off = |e: &Engine| e.set_lockscreen("off").unwrap();
    day("off", "", off, &[]).await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_morning_announces_only_news() {
    let on = |e: &Engine| e.set_lockscreen_at("on", "00:01").unwrap();
    day("morning", "morning_min = 1500\n", on, &["00:01"]).await;
}
