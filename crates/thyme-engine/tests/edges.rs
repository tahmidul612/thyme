//! Views across daylight-saving changes, midnight and awkward data: every
//! quarter hour of the days around a change must give coherent payloads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fmt::Write;
use std::sync::{Arc, Mutex};

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn cal(events: &[(&str, &str, &str)]) -> String {
    let mut s = "BEGIN:VCALENDAR\r\n".to_owned();
    for (i, (title, start, rest)) in events.iter().enumerate() {
        let _ = write!(
            s,
            "BEGIN:VEVENT\r\nUID:{i}\r\nSUMMARY:{title}\r\nDTSTART{start}\r\n{rest}\r\nEND:VEVENT\r\n"
        );
    }
    s + "END:VCALENDAR\r\n"
}

async fn engine(zone: &str, now: &str, feed: String) -> (Arc<Engine>, Arc<Mutex<Timestamp>>) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cal.ics"))
        .respond_with(ResponseTemplate::new(200).set_body_string(feed))
        .mount(&server)
        .await;
    let store = MemoryStore::new();
    store
        .put(
            &SecretKey::new("cal"),
            &Secret::new(format!("{}/cal.ics", server.uri())),
        )
        .await
        .unwrap();
    let now = Arc::new(Mutex::new(now.parse::<Timestamp>().unwrap()));
    let cfg = Config::from_toml(&format!(
        "[general]\ntimezone = \"{zone}\"\n[[accounts]]\nid = \"cal\"\nkind = \"ics\"\nname = \"Cal\"\n"
    ))
    .unwrap();
    let opts = EngineOptions {
        clock: Clock::Manual(now.clone()),
        allow_http: true,
        ..EngineOptions::default()
    };
    let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
    e.configure().await.unwrap();
    e.sync_now().await;
    (e, now)
}

/// Things that hold at any moment of any day.
fn check(e: &Engine, now: Timestamp) {
    let v = json(&e.today_json());
    let at = format!("at {now}: {v}");
    assert_eq!(v["now_epoch"], now.as_second());
    let line = v["timeline"].as_array().unwrap();
    for t in line {
        assert_ne!(t["end"], "00:00", "{at}");
        assert!(t["start"].as_str().unwrap().len() == 5, "{at}");
    }
    if v["next"].is_object() {
        assert!(
            (0..=24 * 60).contains(&v["next"]["in_min"].as_i64().unwrap()),
            "{at}"
        );
    }
    let a = json(&e.ahead_json(7));
    let days: Vec<&str> = a["days"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["date"].as_str().unwrap())
        .collect();
    assert!(
        days.windows(2).all(|w| w[0] < w[1]) && days.len() == 7,
        "{at}"
    );
    assert!(e.snapshot_json().len() <= 16 * 1024);
}

fn titles(v: &Value, key: &str) -> Vec<String> {
    v[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test(flavor = "current_thread")]
async fn dst_changes_and_midnights_give_coherent_views() {
    // Toronto springs forward on 8 March 2026 at 02:00 and falls back on
    // 1 November at 02:00; Santiago's clocks skip midnight itself.
    for (zone, day) in [
        ("America/Toronto", "2026-03-08"),
        ("America/Toronto", "2026-11-01"),
        ("America/Santiago", "2026-09-06"),
        ("Pacific/Apia", "2026-12-31"),
    ] {
        let d = day.replace('-', "");
        let tz = format!(";TZID={zone}:{d}");
        let feed = cal(&[
            ("Early", &format!("{tz}T013000"), "DURATION:PT1H"),
            ("In the gap", &format!("{tz}T023000"), "DURATION:PT30M"),
            ("Morning", &format!("{tz}T090000"), "DURATION:PT1H"),
            ("Late", &format!("{tz}T233000"), "DURATION:PT2H"),
            ("Whole day", &format!(";VALUE=DATE:{d}"), "DURATION:P1D"),
            ("Long trip", &format!(";VALUE=DATE:{d}"), "DURATION:P5D"),
            ("Instant", &format!("{tz}T120000"), "CLASS:PUBLIC"),
        ]);
        let noon: Timestamp = format!("{day}T12:00:00Z").parse().unwrap();
        let (e, now) = engine(zone, &noon.to_string(), feed).await;
        let mut t = noon - SignedDuration::from_hours(36);
        let end = noon + SignedDuration::from_hours(60);
        while t < end {
            *now.lock().unwrap() = t;
            e.recompute();
            check(&e, t);
            t += SignedDuration::from_mins(15);
        }
        // 13:00 UTC is a waking hour of the day itself in every zone but Apia.
        if zone != "Pacific/Apia" {
            *now.lock().unwrap() = noon + SignedDuration::from_hours(3);
            let v = json(&e.today_json());
            assert_eq!(v["date"], day);
            assert_eq!(titles(&v, "all_day"), ["Whole day", "Long trip"], "{zone}");
            let line = titles(&v, "timeline");
            for want in ["Early", "In the gap", "Morning", "Late", "Instant"] {
                assert!(line.iter().any(|t| t == want), "{zone} {want}: {line:?}");
            }
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_repeated_hour_stays_in_order() {
    // 05:30Z is 01:30 EDT, 06:10Z is 01:10 EST: later, but earlier on the wall.
    let feed = cal(&[
        ("Second", ":20261101T061000Z", "DURATION:PT20M"),
        ("First", ":20261101T053000Z", "DURATION:PT20M"),
    ]);
    let (e, _) = engine("America/Toronto", "2026-11-01T04:30:00Z", feed).await;
    let v = json(&e.today_json());
    assert_eq!(v["next"]["title"], "First");
    assert_eq!(titles(&v, "timeline"), ["First", "Second"]);
}

#[tokio::test(flavor = "current_thread")]
async fn rtl_bidi_emoji_and_empty_titles() {
    let feed = cal(&[
        (
            "\u{202E}evil\u{202C} שלום",
            ":20261127T100000Z",
            "DURATION:PT1H",
        ),
        ("👩‍👩‍👧‍👦 family 🧊", ":20261127T110000Z", "DURATION:PT1H"),
        ("", ":20261127T120000Z", "DURATION:PT1H"),
        ("\u{200B}\u{202E}", ":20261127T130000Z", "DURATION:PT1H"),
        (
            "https://example.invalid/x",
            ":20261127T140000Z",
            "DURATION:PT1H",
        ),
    ]);
    let (e, _) = engine("Europe/London", "2026-11-27T09:00:00Z", feed).await;
    let snap = json(&e.snapshot_json());
    assert!(!snap.to_string().contains('\u{202E}'));
    for t in titles(&snap, "timeline") {
        assert!(!t.is_empty(), "a block without a title");
    }
}
