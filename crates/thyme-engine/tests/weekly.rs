//! Honest counts: skipped tasks, the weekly review, and moving overdue
//! tasks to today.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::{Arc, Mutex};

use jiff::Timestamp;
use serde_json::{Value, json};
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions, SnoozePreset};
use thyme_model::config::Config;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

const CONFIG: &str = "[general]\ntimezone = \"UTC\"\n\
    [[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";

fn item(id: &str, due: Option<&str>, recurring: bool) -> Value {
    let due = due.map(|d| json!({"date": d, "string": "every day", "is_recurring": recurring}));
    json!({"id": id, "content": id, "project_id": "p", "priority": 4, "due": due,
        "duration": {"amount": 60, "unit": "minute"}, "checked": false, "is_deleted": false})
}

fn sent(r: &Request) -> Vec<Value> {
    url::form_urlencoded::parse(&r.body)
        .find(|(k, _)| k == "commands")
        .map_or_else(Vec::new, |(_, v)| serde_json::from_str(&v).unwrap())
}

struct Setup {
    server: MockServer,
    now: Arc<Mutex<Timestamp>>,
    dir: tempfile::TempDir,
}

impl Setup {
    async fn new(now: &str, items: &[Value]) -> Self {
        let s = Self {
            server: MockServer::start().await,
            now: Arc::new(Mutex::new(now.parse().unwrap())),
            dir: tempfile::tempdir().unwrap(),
        };
        s.serve(items).await;
        s
    }

    fn set_now(&self, now: &str) {
        *self.now.lock().unwrap() = now.parse().unwrap();
    }

    /// Answer every sync from now on with these items, as a full sync.
    async fn serve(&self, items: &[Value]) {
        self.server.reset().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/sync"))
            .and(body_string_contains("sync_token="))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "sync_token": "tok", "full_sync": true,
                "projects": [{"id": "p", "name": "Home"}],
                "user": {"id": "1", "email": "me@example.com"}, "items": items})))
            .mount(&self.server)
            .await;
    }

    /// Accept commands, except for the task ids in `refuse`.
    async fn accept(&self, refuse: &'static [&'static str]) {
        let answer = move |r: &Request| {
            let mut status = serde_json::Map::new();
            for c in sent(r) {
                let refused = refuse.contains(&c["args"]["id"].as_str().unwrap());
                let result = if refused {
                    json!({"error_code": 20, "error": "refused"})
                } else {
                    json!("ok")
                };
                status.insert(c["uuid"].as_str().unwrap().to_owned(), result);
            }
            ResponseTemplate::new(200)
                .set_body_json(json!({"sync_token": "tok", "sync_status": status}))
        };
        Mock::given(method("POST"))
            .and(body_string_contains("commands="))
            .respond_with(answer)
            .mount(&self.server)
            .await;
    }

    /// The (id, new due) of every reschedule that was sent, in order.
    async fn moves(&self) -> Vec<(String, String)> {
        let requests = self.server.received_requests().await.unwrap();
        let all = requests.iter().flat_map(sent);
        all.map(|c| {
            assert_eq!(c["type"], "item_update", "{c}");
            let text = |v: &Value| v.as_str().unwrap().to_owned();
            (text(&c["args"]["id"]), text(&c["args"]["due"]["date"]))
        })
        .collect()
    }

    fn write_config(&self, zone: &str, extra: &str) {
        let text = CONFIG.replace("UTC", zone) + extra;
        std::fs::write(self.dir.path().join("config.toml"), text).unwrap();
    }

    /// Change `general.show_others_tasks` in the running engine.
    async fn show_others(&self, e: &Engine, on: bool) {
        let path = self.dir.path().join("config.toml");
        let general = format!("[general]\nshow_others_tasks = {on}\n");
        std::fs::write(path, CONFIG.replace("[general]\n", &general)).unwrap();
        e.reload().await;
        e.recompute();
    }

    /// A daemon start: the cache is kept from the previous one.
    async fn engine(&self, extra: &str) -> Arc<Engine> {
        self.write_config("UTC", extra);
        let e = self.start().await;
        e.sync_now().await;
        e
    }

    /// The same without the first sync, with the config as it is.
    async fn start(&self) -> Arc<Engine> {
        let store = MemoryStore::new();
        store
            .put(&SecretKey::new("todoist"), &Secret::new("not-a-token"))
            .await
            .unwrap();
        let opts = EngineOptions {
            clock: Clock::Manual(self.now.clone()),
            cache_path: Some(self.dir.path().join("cache.sqlite")),
            config_path: Some(self.dir.path().join("config.toml")),
            todoist_base: Some(format!("{}/api/v1", self.server.uri())),
            ..EngineOptions::default()
        };
        let text = std::fs::read_to_string(self.dir.path().join("config.toml")).unwrap();
        let cfg = Config::from_toml(&text).unwrap();
        let e = Engine::new(cfg, opts, Some(AnyStore::Memory(store))).unwrap();
        e.configure().await.unwrap();
        e
    }
}

fn today(e: &Engine) -> Value {
    serde_json::from_str(&e.today_json()).unwrap()
}

#[tokio::test(flavor = "current_thread")]
async fn a_task_that_became_unreadable_is_kept_and_not_logged_as_done() {
    let tea = item("tea", Some("2026-11-27T10:00:00"), true);
    let call = item("call", Some("2026-11-27"), false);
    let s = Setup::new("2026-11-27T10:05:00Z", &[tea.clone(), call.clone()]).await;
    let before = today(&*s.engine("").await);
    assert_eq!(before["routine"]["total"], 1);

    let mut unreadable = tea;
    unreadable["labels"] = json!("not a list");
    s.serve(&[unreadable, call.clone()]).await;
    let e = s.engine("").await;
    assert_eq!(today(&e)["routine"], before["routine"]);
    // It is still there after another start, too.
    let e2 = s.engine("").await;
    assert_eq!(today(&e2)["routine"], before["routine"]);

    // Once the source stops sending it, it is gone.
    s.serve(&[call]).await;
    e.sync_now().await;
    assert_eq!(today(&e)["routine"]["total"], 0);
}

fn review(e: &Engine) -> Value {
    let ahead: Value = serde_json::from_str(&e.ahead_json(3)).unwrap();
    ahead["review"].clone()
}

/// A week of a daily routine item, one sync a day at 11:00: done on time,
/// or left until the next day.
#[tokio::test(flavor = "current_thread")]
async fn the_review_counts_the_week_and_says_which_days_are_logged() {
    let tea = |day: u32| item("tea", Some(&format!("2026-11-{day}T10:00:00")), true);
    let s = Setup::new("2026-11-22T09:00:00Z", &[tea(22)]).await;
    let e = s.engine("").await;
    // The install day, a Sunday: a review, but no day is fully logged.
    let first = review(&e);
    assert_eq!(first["range_label"], "Mon 16 – Sun 22");
    assert_eq!(first["logged_days"], 0);

    for day in [23, 24, 26, 27, 28] {
        s.set_now(&format!("2026-11-{day}T09:00:00Z"));
        s.serve(&[tea(day)]).await;
        e.sync_now().await;
        assert_eq!(review(&e), Value::Null, "only on the review day");
        s.set_now(&format!("2026-11-{day}T11:00:00Z"));
        // Missed on the 24th, and the machine was off on the 25th.
        s.serve(&[tea(if day == 24 { day } else { day + 1 })]).await;
        e.sync_now().await;
    }
    drop(e);

    s.set_now("2026-11-29T11:00:00Z");
    s.serve(&[
        tea(30),
        item("one-off", Some("2026-11-20"), false),
        item("bins", Some("2026-11-27"), true),
        item("someday", None, false),
        item("shelf", None, false),
        item("mon", Some("2026-11-30"), false),
        item("tue-a", Some("2026-12-01"), false),
        item("tue-b", Some("2026-12-01T15:00:00"), false),
        item("after", Some("2026-12-07"), false),
    ])
    .await;
    // A restart keeps the log and the days it covers.
    let e = s.engine("").await;
    assert_eq!(
        review(&e),
        json!({
            "range_label": "Mon 23 – Sun 29",
            "done": 5, "missed": 1, "logged_days": 6, "incomplete": true,
            "note": "Next week is heaviest on Tuesday (2 chores · 2 h).",
            "triage": 2, "overdue_movable": 1, "unscheduled": 2,
            "next_week": {
                "range_label": "Mon 30 – Sun 6",
                // 3 h of 7 × 8 h.
                "load_pct": 5,
                "heaviest": {"date": "2026-12-01", "label": "Tuesday", "load_pct": 25,
                    "load_label": "2 chores · 2 h"}
            }
        })
    );
}

#[tokio::test(flavor = "current_thread")]
async fn the_review_day_is_configurable_and_an_empty_week_has_no_heaviest_day() {
    let s = Setup::new("2026-11-27T09:00:00Z", &[]).await;
    let r = review(&*s.engine("[review]\nday = \"fri\"\n").await);
    assert_eq!(r["range_label"], "Sat 21 – Fri 27");
    assert_eq!(r["next_week"]["range_label"], "Sat 28 – Fri 4");
    assert_eq!(r["next_week"]["load_pct"], 0);
    assert_eq!(r["next_week"]["heaviest"], Value::Null);
    assert_eq!(r["note"], "Nothing planned for next week yet.");
}

#[tokio::test(flavor = "current_thread")]
async fn moving_overdue_tasks_touches_only_one_offs_and_survives_a_refusal() {
    let s = Setup::new(
        "2026-11-27T12:00:00Z",
        &[
            item("day", Some("2026-11-24"), false),
            item("refused", Some("2026-11-24"), false),
            item("evening", Some("2026-11-25T18:30:00"), false),
            item("morning", Some("2026-11-25T08:00:00"), false),
            item("earlier-today", Some("2026-11-27T09:00:00"), false),
            // None of these may move.
            item("today", Some("2026-11-27"), false),
            item("later-today", Some("2026-11-27T15:00:00"), false),
            item("tomorrow", Some("2026-11-28"), false),
            item("undated", None, false),
            item("bins", Some("2026-11-24"), true),
            item("tea", Some("2026-11-26T08:00:00"), true),
        ],
    )
    .await;
    s.accept(&["refused"]).await;
    let e = s.engine("").await;
    let v = today(&e);
    assert_eq!(
        (v["overdue"].as_u64(), v["overdue_movable"].as_u64()),
        (Some(6), Some(5))
    );
    assert_eq!(s.moves().await, [], "never by itself");

    assert_eq!(e.move_overdue().await, 4);
    let mut moves = s.moves().await;
    moves.sort();
    let expected = [
        ("day", "2026-11-27"),
        ("earlier-today", "2026-11-27"),
        ("evening", "2026-11-27T18:30:00"),
        ("morning", "2026-11-27"),
        ("refused", "2026-11-27"),
    ];
    assert_eq!(moves, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
    let v = today(&e);
    assert_eq!(
        (v["overdue"].as_u64(), v["overdue_movable"].as_u64()),
        (Some(2), Some(1))
    );
    let status: Value = serde_json::from_str(&e.status_json()).unwrap();
    assert_eq!(
        status["learning"]["events"], 0,
        "a bulk move teaches nothing"
    );

    // Only the refused one is left to try.
    assert_eq!(e.move_overdue().await, 0);
    assert_eq!(s.moves().await.len(), 6);
}

#[tokio::test(flavor = "current_thread")]
async fn moving_gives_up_on_an_account_that_cannot_be_reached() {
    let items: Vec<Value> = (0..10)
        .map(|i| item(&format!("t{i}"), Some("2026-11-24"), false))
        .collect();
    let s = Setup::new("2026-11-27T12:00:00Z", &items).await;
    let e = s.engine("").await;
    s.server.reset().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(429))
        .mount(&s.server)
        .await;
    assert_eq!(e.move_overdue().await, 0);
    let requests = s.server.received_requests().await.unwrap().len();
    assert_eq!(requests, 2, "two attempts, not ten");
    assert_eq!(today(&e)["overdue"], 10, "nothing is shown as moved");
}

/// 14:30 in UTC is 09:30 in New York: every floating time gets later.
#[tokio::test(flavor = "current_thread")]
async fn a_new_time_zone_does_not_make_undone_routines_done() {
    let mut call = item("call", Some("2026-11-29T14:00:00Z"), true);
    call["due"]["timezone"] = json!("Europe/London");
    let items = [
        item("pills", Some("2026-11-29T14:00:00"), true),
        item("walk", Some("2026-11-29T15:00:00"), true),
        call,
    ];
    let routine = |e: &Engine| {
        let r = &today(e)["routine"];
        let rows = r["items"].as_array().unwrap().iter();
        let rows: Vec<String> = rows
            .map(|i| format!("{} {} {}", i["title"], i["time"], i["state"]).replace('"', ""))
            .collect();
        (r["done"].as_u64().unwrap(), rows)
    };
    // The fixed-zone one keeps its instant, the others their clock time.
    let there = (
        0,
        vec![
            "call 09:00 missed".to_owned(),
            "pills 14:00 next".to_owned(),
            "walk 15:00 upcoming".to_owned(),
        ],
    );
    for restart in [false, true] {
        let s = Setup::new("2026-11-29T14:30:00Z", &items).await;
        let mut e = s.engine("").await;
        assert_eq!(routine(&e).0, 0);
        s.write_config("America/New_York", "");
        if restart {
            drop(e);
            e = s.start().await;
        } else {
            e.reload().await;
        }
        assert_eq!(routine(&e), there, "before the sync, restart {restart}");
        e.sync_now().await;
        assert_eq!(routine(&e), there, "after it, restart {restart}");
        assert_eq!(review(&e)["done"], 0);

        // Doing it still counts.
        let mut after = items.clone();
        after[0]["due"]["date"] = json!("2026-11-30T14:00:00");
        s.set_now("2026-11-29T18:30:00Z");
        s.serve(&after).await;
        e.sync_now().await;
        assert_eq!(routine(&e).0, 1, "restart {restart}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn tasks_assigned_to_someone_else_are_not_moved() {
    let assigned = |id: &str, to: Value| {
        let mut i = item(id, Some("2026-11-24"), false);
        i["responsible_uid"] = to;
        i
    };
    let s = Setup::new(
        "2026-11-27T12:00:00Z",
        &[
            assigned("theirs", json!("999")),
            assigned("mine", json!("1")),
            assigned("nobodys", json!(null)),
            assigned("unset", json!("")),
        ],
    )
    .await;
    s.accept(&[]).await;
    let e = s.engine("").await;
    s.show_others(&e, true).await;
    let v = today(&e);
    assert_eq!(v["overdue"], 4, "shown, because the user asked for it");
    assert_eq!(v["overdue_movable"], 3);
    assert_eq!(e.move_overdue().await, 3);
    let moved: Vec<String> = s.moves().await.into_iter().map(|(id, _)| id).collect();
    assert!(!moved.contains(&"theirs".to_owned()), "{moved:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn tasks_assigned_to_someone_else_are_shown_only_on_request() {
    let to = |mut i: Value, who: &str| {
        i["responsible_uid"] = json!(who);
        i
    };
    let items = |bins_due: &str| {
        [
            to(item("their-call", Some("2026-11-24"), false), "999"),
            to(item("their-bins", Some(bins_due), true), "999"),
            to(item("my-call", Some("2026-11-24"), false), "1"),
            to(item("my-tea", Some("2026-11-27T10:00:00"), true), "1"),
            item("open-call", Some("2026-11-24"), false),
        ]
    };
    let s = Setup::new("2026-11-27T12:00:00Z", &items("2026-11-27T10:00:00")).await;
    s.accept(&[]).await;
    let all = |e: &Engine| e.today_json() + &e.ahead_json(7) + &e.snapshot_json();

    let e = s.engine("").await;
    let v = today(&e);
    assert_eq!(
        (&v["overdue"], &v["routine"]["missed"]),
        (&json!(2), &json!(1))
    );
    let text = all(&e);
    assert!(!text.contains("their-"), "{text}");
    for mine in ["my-call", "my-tea", "open-call"] {
        assert!(text.contains(mine), "{mine} is missing");
    }

    // The setting works both ways at once, without a new sync.
    s.show_others(&e, true).await;
    let v = today(&e);
    assert_eq!(
        (&v["overdue"], &v["routine"]["missed"]),
        (&json!(3), &json!(2))
    );
    assert!(e.snapshot_json().contains("their-call"));
    s.show_others(&e, false).await;
    assert!(!all(&e).contains("their-"));

    // They complete theirs: no trace of it in my day.
    s.serve(&items("2026-11-28T10:00:00")).await;
    s.accept(&[]).await;
    e.sync_now().await;
    let v = today(&e);
    assert_eq!(v["routine"]["total"], 1, "{}", v["routine"]);
    assert!(!all(&e).contains("their-"));

    // Catching up ticks off only mine.
    s.serve(&items("2026-11-27T10:00:00")).await;
    s.accept(&[]).await;
    e.sync_now().await;
    assert_eq!(e.catch_up().await, 1);
    let requests = s.server.received_requests().await.unwrap();
    let closed: Vec<Value> = requests.iter().flat_map(sent).collect();
    assert_eq!(closed.len(), 1, "{closed:?}");
    assert_eq!(closed[0]["args"]["id"], "my-tea");
}

#[tokio::test(flavor = "current_thread")]
async fn hiding_something_on_the_lock_screen_tells_its_clients() {
    let s = Setup::new(
        "2026-11-27T12:00:00Z",
        &[
            item("call", Some("2026-11-27"), false),
            item("tea", Some("2026-11-27T10:00:00"), true),
        ],
    )
    .await;
    let e = s.engine("").await;
    let mut news = e.subscribe();
    let mut changed = || {
        let c = news.has_changed().unwrap();
        news.borrow_and_update();
        c
    };
    changed();
    let mut settings = async |extra: &str| {
        s.write_config("UTC", extra);
        e.reload().await;
        e.recompute();
        changed()
    };
    assert!(settings("[lock]\ntitles = false\n").await);
    assert!(settings("[lock]\nhidden_projects = [\"Home\"]\n").await);
    assert!(!settings("[lock]\nhidden_projects = [\"Home\"]\n").await);
    assert!(settings("").await);
    // Time alone is no news: the drift alert only gets later.
    for minute in 1..10 {
        s.set_now(&format!("2026-11-27T12:0{minute}:00Z"));
        assert!(!settings("").await, "minute {minute}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_restart_right_after_catching_up_does_not_log_it_as_done() {
    let tea = |due: &str| item("tea", Some(due), true);
    let s = Setup::new("2026-11-29T12:00:00Z", &[tea("2026-11-29T10:00:00")]).await;
    s.accept(&[]).await;
    let e = s.engine("").await;
    assert_eq!(e.catch_up().await, 1);
    drop(e);
    // The next daemon reads the cache, then hears of the new date.
    s.serve(&[tea("2026-11-30T10:00:00")]).await;
    let r = review(&*s.engine("").await);
    assert_eq!((&r["done"], &r["missed"]), (&json!(0), &json!(1)));
}

#[tokio::test(flavor = "current_thread")]
async fn a_routine_deleted_while_the_daemon_was_off_was_not_done() {
    let items = [
        item("tea", Some("2026-11-29T10:00:00"), true),
        item("walk", Some("2026-11-29T10:30:00"), true),
    ];
    let s = Setup::new("2026-11-29T10:05:00Z", &items).await;
    drop(s.engine("").await);
    s.serve(&items[1..]).await;
    let e = s.engine("").await;
    assert_eq!(review(&e)["done"], 0);
    assert_eq!(today(&e)["routine"]["total"], 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_fixed_zone_task_keeps_its_zone_when_it_moves() {
    let fixed = |id: &str, due: &str| {
        let mut i = item(id, Some(due), false);
        i["due"]["timezone"] = json!("America/New_York");
        i
    };
    let s = Setup::new(
        "2026-11-27T10:00:00Z",
        &[
            fixed("evening", "2026-11-26T20:00:00Z"),
            fixed("passed", "2026-11-26T08:00:00Z"),
            fixed("later", "2026-11-28T09:00:00Z"),
        ],
    )
    .await;
    s.accept(&[]).await;
    let e = s.engine("").await;
    assert_eq!(e.move_overdue().await, 2);
    assert!(e.snooze("todoist:later", SnoozePreset::NextWeek).await);
    let requests = s.server.received_requests().await.unwrap();
    let dues: Vec<Value> = requests
        .iter()
        .flat_map(sent)
        .map(|c| c["args"]["due"].clone())
        .collect();
    // As the sync API documents it: UTC, with the zone beside it.
    assert_eq!(
        dues,
        [
            json!({"date": "2026-11-27T20:00:00Z", "timezone": "America/New_York"}),
            json!({"date": "2026-11-27"}),
            json!({"date": "2026-11-30T09:00:00Z", "timezone": "America/New_York"}),
        ]
    );
}

/// A cache from v0.1 doesn't say which zone its times were read in.
#[tokio::test(flavor = "current_thread")]
async fn the_first_sync_on_an_old_cache_logs_nothing_as_done() {
    // 09:30 in London; in Tokyo it is 18:30, in New York 04:30.
    let mut call = item("call", Some("2026-11-29T09:00:00Z"), true);
    call["due"]["timezone"] = json!("Europe/London");
    let items = [
        item("pills", Some("2026-11-29T09:00:00"), true),
        item("walk", Some("2026-11-29T10:00:00"), true),
        call,
    ];
    for (zone, change_later) in [
        ("America/New_York", false),
        ("Asia/Tokyo", false),
        // Started without a network, then the zone changes, then online.
        ("Asia/Tokyo", true),
        ("America/New_York", true),
    ] {
        let s = Setup::new("2026-11-29T09:30:00Z", &items).await;
        drop(s.engine("").await);
        let cache = rusqlite::Connection::open(s.dir.path().join("cache.sqlite")).unwrap();
        cache
            .execute_batch(
                "DELETE FROM kv WHERE key LIKE 'tasks_zone:%';
                 UPDATE tasks SET data = json_remove(data, '$.due_zone', '$.project_id')",
            )
            .unwrap();
        drop(cache);
        let e = if change_later {
            let e = s.start().await;
            s.write_config(zone, "");
            e.reload().await;
            e
        } else {
            s.write_config(zone, "");
            s.start().await
        };
        e.sync_now().await;
        assert_eq!(review(&e)["done"], 0, "{zone}, later: {change_later}");

        // Only the first sync is special.
        let mut after = items.clone();
        after[2]["due"]["date"] = json!("2026-11-30T09:00:00Z");
        s.serve(&after).await;
        e.sync_now().await;
        assert_eq!(review(&e)["done"], 1, "{zone}, later: {change_later}");
    }
}
