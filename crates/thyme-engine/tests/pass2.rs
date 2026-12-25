//! Regression tests for the pass-2 review (docs/planning/reviews/pass-2.md):
//! failure paths, clock changes and privacy.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde_json::Value;
use thyme_auth::{AnyStore, MemoryStore, Secret, SecretKey, SecretStore};
use thyme_engine::{Clock, Engine, EngineOptions};
use thyme_model::config::Config;
use tokio::sync::watch;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TODOIST: &str = "[[accounts]]\nid = \"todoist\"\nkind = \"todoist\"\nname = \"Todoist\"\n";
const CAL: &str = "[[accounts]]\nid = \"cal\"\nkind = \"ics\"\nname = \"Cal\"\n";

fn json(s: &str) -> Value {
    serde_json::from_str(s).unwrap()
}

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

fn toml(rest: &str) -> String {
    format!("[general]\ntimezone = \"Europe/London\"\n{rest}")
}

type Now = Arc<Mutex<Timestamp>>;

fn at(s: &str) -> Now {
    Arc::new(Mutex::new(ts(s)))
}

struct Setup {
    server: MockServer,
    now: Now,
    dir: tempfile::TempDir,
    // Shares its contents with the engine's store.
    store: MemoryStore,
}

impl Setup {
    async fn new(now: &str) -> Self {
        let server = MockServer::start().await;
        let store = MemoryStore::new();
        for (id, s) in [
            ("todoist", "test-token-not-real".to_owned()),
            ("cal", format!("{}/cal.ics", server.uri())),
        ] {
            store
                .put(&SecretKey::new(id), &Secret::new(s))
                .await
                .unwrap();
        }
        Self {
            server,
            now: at(now),
            dir: tempfile::tempdir().unwrap(),
            store,
        }
    }

    fn cache(&self) -> PathBuf {
        self.dir.path().join("cache.sqlite")
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config.toml")
    }

    fn opts(&self) -> EngineOptions {
        EngineOptions {
            clock: Clock::Manual(self.now.clone()),
            cache_path: Some(self.cache()),
            config_path: Some(self.config()),
            todoist_base: Some(format!("{}/api/v1", self.server.uri())),
            allow_http: true,
            ..EngineOptions::default()
        }
    }

    /// An engine with stored secrets, configured from `cfg`.
    async fn engine(&self, cfg: &str) -> Arc<Engine> {
        std::fs::write(self.config(), cfg).unwrap();
        let e = Engine::new(
            Config::from_toml(cfg).unwrap(),
            self.opts(),
            Some(AnyStore::Memory(self.store.clone())),
        )
        .unwrap();
        e.configure().await.unwrap();
        e
    }

    async fn todoist(&self, token: &str, body: Value) {
        Mock::given(method("POST"))
            .and(path("/api/v1/sync"))
            .and(body_string_contains(format!("sync_token={token}")))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&self.server)
            .await;
    }

    async fn calendar(&self, reply: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path("/cal.ics"))
            .respond_with(reply)
            .mount(&self.server)
            .await;
    }

    async fn requests(&self, needle: &str) -> usize {
        self.server
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| {
                r.url.path().contains(needle) || String::from_utf8_lossy(&r.body).contains(needle)
            })
            .count()
    }
}

fn item(id: &str, title: &str, project: &str, due: &str, recurring: bool) -> Value {
    serde_json::json!({"id": id, "content": title, "project_id": project, "priority": 4,
        "due": {"date": due, "string": "every day", "is_recurring": recurring},
        "checked": false, "is_deleted": false})
}

fn full(items: &[Value]) -> Value {
    serde_json::json!({"sync_token": "tok-1", "full_sync": true,
        "projects": [{"id": "p", "name": "Home"}, {"id": "h", "name": "Health"}], "items": items})
}

fn partial(items: &[Value]) -> Value {
    serde_json::json!({"sync_token": "tok-2", "full_sync": false, "projects": [], "items": items})
}

fn ics(title: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:20261127T150000Z\r\n\
         DTEND:20261127T160000Z\r\nSUMMARY:{title}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    ))
}

/// Spawn the scheduler; keep the sender alive.
fn run(e: &Arc<Engine>, locked: Option<bool>) -> watch::Sender<Option<bool>> {
    let (tx, rx) = watch::channel(locked);
    tokio::spawn(e.clone().run(rx));
    tx
}

/// Poll until `f` holds, for at most `secs`.
async fn until(secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = std::time::Instant::now() + Duration::from_secs(secs);
    while std::time::Instant::now() < end {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

fn quick(p: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(p).unwrap()
}

// --- cache ----------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_corrupt_cache_is_set_aside_not_fatal() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    std::fs::write(s.cache(), b"this is not a database, at all".repeat(100)).unwrap();
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["ranked"][0]["title"], "Call");
    assert!(s.dir.path().join("cache.sqlite.bad").exists());
    // The new file is a working cache.
    let n: i64 = quick(&s.cache())
        .query_row("SELECT count(*) FROM tasks", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_cache_with_an_older_schema_is_replaced() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    quick(&s.cache())
        .execute_batch("CREATE TABLE tasks (id TEXT PRIMARY KEY, title TEXT)")
        .unwrap();
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    let n: i64 = quick(&s.cache())
        .query_row(
            "SELECT count(*) FROM tasks WHERE account = 'todoist'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 1, "syncs must reach the cache");
}

#[tokio::test(flavor = "current_thread")]
async fn one_unreadable_cache_row_does_not_drop_the_rest() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    {
        let e = s.engine(&toml(TODOIST)).await;
        e.sync_now().await;
    }
    quick(&s.cache())
        .execute(
            "INSERT INTO tasks VALUES ('todoist', 'todoist:0', '{\"id\":\"old\"}')",
            [],
        )
        .unwrap();
    let e = s.engine(&toml(TODOIST)).await;
    assert_eq!(json(&e.today_json())["ranked"][0]["title"], "Call");
}

#[tokio::test(flavor = "current_thread")]
async fn an_unchanged_sync_does_not_rewrite_the_cache() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    s.todoist("tok", partial(&[])).await;
    s.calendar(ics("Dentist")).await;
    let e = s.engine(&toml(&format!("{TODOIST}{CAL}"))).await;
    e.sync_now().await;
    // Rows written behind the engine's back survive only if it leaves them.
    let db = quick(&s.cache());
    db.execute("INSERT INTO tasks VALUES ('todoist', 'probe', '{}')", [])
        .unwrap();
    db.execute("INSERT INTO events VALUES ('cal', 'probe', '{}')", [])
        .unwrap();
    e.sync_now().await;
    for table in ["tasks", "events"] {
        let n: i64 = db
            .query_row(
                &format!("SELECT count(*) FROM {table} WHERE id = 'probe'"),
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "{table} was rewritten");
    }
}

// --- config ---------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn disabling_an_account_hides_its_tasks() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    std::fs::write(s.config(), toml(&format!("{TODOIST}disabled = true\n"))).unwrap();
    e.reload().await;
    assert_eq!(json(&e.today_json())["ranked"], serde_json::json!([]));
}

#[tokio::test(flavor = "current_thread")]
async fn a_new_time_zone_moves_floating_todoist_times() {
    let s = Setup::new("2026-11-27T08:00:00Z").await;
    s.todoist(
        "*",
        full(&[item("1", "Call", "p", "2026-11-27T15:00:00", false)]),
    )
    .await;
    s.todoist("tok", partial(&[])).await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    let start = |e: &Engine| {
        json(&e.today_json())["timeline"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["kind"] == "task")
            .map(|t| t["start"].as_str().unwrap().to_owned())
    };
    assert_eq!(start(&e).as_deref(), Some("15:00"));
    std::fs::write(
        s.config(),
        toml(TODOIST).replace("Europe/London", "Europe/Berlin"),
    )
    .unwrap();
    e.reload().await;
    e.sync_now().await;
    assert_eq!(
        start(&e).as_deref(),
        Some("15:00"),
        "a 15:00 task stays at 15:00 local"
    );
}

// --- clock and scheduler --------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn syncs_go_on_after_the_clock_jumps_back() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    let e = s.engine(&toml(CAL)).await;
    let tx = run(&e, Some(false));
    assert!(until(5, || json(&e.today_json())["sync"]["state"] == "ok").await);
    let first = s.requests("cal.ics").await;
    // The hardware clock was five hours fast; NTP corrects it.
    *s.now.lock().unwrap() = ts("2026-11-27T05:00:00Z");
    // Any wake-up will do; without one the loop looks again within 15 min.
    tx.send_replace(Some(false));
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(
        s.requests("cal.ics").await > first,
        "no sync since the jump"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn unlocking_brings_the_next_sync_forward() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    let e = s.engine(&toml(CAL)).await;
    let tx = run(&e, Some(true));
    assert!(until(5, || json(&e.today_json())["sync"]["state"] == "ok").await);
    let first = s.requests("cal.ics").await;
    // Locked syncs run every 10 min, unlocked ones every 2.
    *s.now.lock().unwrap() = ts("2026-11-27T10:05:00Z");
    tx.send_replace(Some(false));
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(s.requests("cal.ics").await, first + 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_long_sync_interval_is_not_reported_as_stale() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    let e = s
        .engine(&toml(&format!("[sync]\nfallback_min = 60\n{CAL}")))
        .await;
    e.sync_now().await;
    *s.now.lock().unwrap() = ts("2026-11-27T10:50:00Z");
    assert_eq!(json(&e.today_json())["sync"]["state"], "ok");
    *s.now.lock().unwrap() = ts("2026-11-27T12:30:00Z");
    assert_eq!(json(&e.today_json())["sync"]["state"], "stale");
}

#[tokio::test(flavor = "current_thread")]
async fn a_slow_calendar_does_not_hold_up_a_task_action() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    s.calendar(ics("Dentist").set_delay(Duration::from_secs(4)))
        .await;
    let e = s.engine(&toml(&format!("{TODOIST}{CAL}"))).await;
    let syncing = tokio::spawn({
        let e = e.clone();
        async move { e.sync_now().await }
    });
    assert!(until(3, || json(&e.today_json())["ranked"][0]["title"] == "Call").await);
    let t = std::time::Instant::now();
    // The fixture sends no sync_status, so the command itself is rejected.
    e.complete("todoist:1").await;
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "waited {:?}",
        t.elapsed()
    );
    syncing.await.unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn the_lock_schedule_fires_during_a_slow_sync() {
    let s = Setup::new("2026-11-27T22:59:58Z").await;
    s.calendar(ics("Dentist").set_delay(Duration::from_secs(8)))
        .await;
    let e = s.engine(&toml(CAL)).await;
    e.set_lockscreen_at("off", "23:00").unwrap();
    let _tx = run(&e, Some(false));
    // Real time passes on the manual clock too.
    let now = s.now.clone();
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let mut t = now.lock().unwrap();
            *t += SignedDuration::from_millis(100);
        }
    });
    assert!(until(6, || json(&e.snapshot_json())["state"] == "off").await);
    assert_eq!(s.requests("cal.ics").await, 1, "still in the first sync");
}

// --- privacy --------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_hidden_routine_task_that_leaves_todoist_stays_off_the_lock_screen() {
    let s = Setup::new("2026-11-27T10:05:00Z").await;
    let due = |due: &str| item("1", "Take medication", "h", due, true);
    s.todoist("*", full(&[due("2026-11-27T10:00:00")])).await;
    // Done in the app, and then the series is deleted.
    s.todoist("tok-1", partial(&[due("2026-11-28T10:00:00")]))
        .await;
    s.todoist("tok-2", full(&[])).await;
    let e = s
        .engine(&toml(&format!(
            "[lock]\nhidden_projects = [\"Health\"]\n{TODOIST}"
        )))
        .await;
    e.sync_now().await;
    assert!(!e.snapshot_json().contains("medication"));
    e.sync_now().await;
    e.sync_now().await;
    assert!(
        e.today_json().contains("medication"),
        "done, on the desktop"
    );
    assert!(
        !e.snapshot_json().contains("medication"),
        "{}",
        e.snapshot_json()
    );
}

#[tokio::test(flavor = "current_thread")]
async fn hidden_projects_match_any_case_in_any_script() {
    let s = Setup::new("2026-11-27T10:05:00Z").await;
    let mut body = full(&[item("1", "Secret thing", "h", "2026-11-27", false)]);
    body["projects"][1]["name"] = "ÉTUDES".into();
    s.todoist("*", body).await;
    let e = s
        .engine(&toml(&format!(
            "[lock]\nhidden_projects = [\"études\"]\n{TODOIST}"
        )))
        .await;
    e.sync_now().await;
    assert!(!e.snapshot_json().contains("Secret thing"));
}

// --- secrets --------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_keyring_unlocked_later_is_picked_up_on_the_next_sync() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    s.store.set_locked(true);
    let e = s.engine(&toml(CAL)).await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["sync"]["state"], "secrets_locked");
    s.store.set_locked(false);
    e.sync_now().await;
    let v = json(&e.today_json());
    assert_eq!(v["sync"]["state"], "ok");
    assert_eq!(v["next"]["title"], "Dentist");
}

#[tokio::test(flavor = "current_thread")]
async fn a_replaced_token_is_used_after_a_refresh() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    Mock::given(method("POST"))
        .and(header("authorization", "Bearer new-token-not-real"))
        .respond_with(ResponseTemplate::new(200).set_body_json(full(&[])))
        .with_priority(1)
        .mount(&s.server)
        .await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&s.server)
        .await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["sync"]["state"], "needs_signin");
    s.store
        .put(
            &SecretKey::new("todoist"),
            &Secret::new("new-token-not-real"),
        )
        .await
        .unwrap();
    e.reload().await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["sync"]["state"], "ok");
}

#[tokio::test(flavor = "current_thread")]
async fn a_locked_keyring_does_not_drop_connected_accounts() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    s.todoist("*", full(&[])).await;
    let e = s.engine(&toml(CAL)).await;
    e.sync_now().await;
    s.store.set_locked(true);
    std::fs::write(s.config(), toml(&format!("{CAL}{TODOIST}"))).unwrap();
    e.reload().await;
    e.sync_now().await;
    let status = json(&e.status_json());
    let state = |id: &str| {
        status["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["id"] == id)
            .unwrap()["state"]
            .clone()
    };
    assert_eq!(state("cal"), "ok");
    assert_eq!(state("todoist"), "secrets_locked");
}

// --- untrusted and extreme values -----------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_calendar_address_that_is_gone_asks_for_a_new_one() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ResponseTemplate::new(404)).await;
    let e = s.engine(&toml(CAL)).await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["sync"]["state"], "needs_signin");
}

#[tokio::test(flavor = "current_thread")]
async fn a_huge_title_does_not_reach_the_payloads() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics(&"é".repeat(300_000))).await;
    let e = s.engine(&toml(CAL)).await;
    e.sync_now().await;
    assert!(e.today_json().len() < 20_000, "{}", e.today_json().len());
}

#[tokio::test(flavor = "current_thread")]
async fn extreme_config_numbers_do_not_panic() {
    let max = u32::MAX;
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    s.todoist(
        "*",
        full(&[
            item("1", "Call", "p", "2026-11-27T09:00:00", false),
            item("2", "Stretch", "p", "2026-11-27T09:00:00", true),
        ]),
    )
    .await;
    let e = s
        .engine(&toml(&format!(
            "[sync]\nactive_min = {max}\nlocked_min = {max}\nfallback_min = {max}\n\
             [lock]\nmorning_min = {max}\ndrift_every_s = {max}\n\
             [ranking]\ntop_n = {max}\nhorizon_days = {max}\ndefault_duration_min = {max}\n\
             [routine]\ngrace_min = {max}\n{TODOIST}{CAL}"
        )))
        .await;
    let (_tx, rx) = watch::channel(None);
    let scheduler = tokio::spawn(e.clone().run(rx));
    assert!(until(5, || json(&e.today_json())["sync"]["state"] == "ok").await);
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(!scheduler.is_finished(), "the scheduler died");
    e.set_lockscreen_at("on", "10:00").unwrap();
    *s.now.lock().unwrap() = ts("2026-11-28T10:00:01Z");
    e.recompute();
    assert_eq!(json(&e.snapshot_json())["state"], "morning");
    e.ahead_json(max);
}

// --- config and zone ------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_config_that_is_invalid_at_start_keeps_the_cache_and_says_why() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
        .await;
    {
        let e = s.engine(&toml(TODOIST)).await;
        e.sync_now().await;
    }
    std::fs::write(s.config(), toml(TODOIST).replace("name =", "label =")).unwrap();
    let mut opts = s.opts();
    opts.config_error = Some("line 6: unknown field `label`".to_owned());
    // Offline from here on: only the cache can show the task.
    opts.todoist_base = Some("http://127.0.0.1:9/api/v1".to_owned());
    let store = AnyStore::Memory(s.store.clone());
    let e = Engine::new(Config::default(), opts, Some(store)).unwrap();
    e.configure().await.unwrap();
    let v = json(&e.today_json());
    let message = v["sync"]["message"].as_str().unwrap();
    assert!(message.contains("label"), "{message}");
    // The lock-screen exclusions are unknown now, so nothing may show.
    assert!(!e.snapshot_json().contains("Call"));
    // Fixed: the cached task is back before any sync.
    std::fs::write(s.config(), toml(TODOIST)).unwrap();
    assert!(e.reload().await);
    let v = json(&e.today_json());
    assert_eq!(v["ranked"][0]["title"], "Call");
}

#[tokio::test(flavor = "current_thread")]
async fn a_typo_in_a_running_config_is_reported_and_clears() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.calendar(ics("Dentist")).await;
    let e = s.engine(&toml(CAL)).await;
    e.sync_now().await;
    std::fs::write(s.config(), toml(&format!("[lock]\nheadings = 1\n{CAL}"))).unwrap();
    assert!(!e.reload().await);
    let sync = json(&e.today_json())["sync"].clone();
    assert_eq!(sync["state"], "ok", "the previous config still works");
    assert_eq!(
        sync["message"],
        "Config file ignored, line 4: unknown field `headings`"
    );
    std::fs::write(s.config(), toml(CAL)).unwrap();
    e.reload().await;
    assert!(json(&e.today_json())["sync"]["message"].is_null());
}

#[tokio::test(flavor = "current_thread")]
async fn a_moving_laptop_follows_the_system_time_zone() {
    static ZONE: Mutex<&str> = Mutex::new("Europe/London");
    fn system() -> jiff::tz::TimeZone {
        jiff::tz::TimeZone::get(*ZONE.lock().unwrap()).unwrap()
    }
    let s = Setup::new("2026-11-27T08:00:00Z").await;
    s.todoist(
        "*",
        full(&[item("1", "Call", "p", "2026-11-27T15:00:00", false)]),
    )
    .await;
    s.todoist("tok", partial(&[])).await;
    std::fs::write(s.config(), TODOIST).unwrap();
    let mut opts = s.opts();
    opts.system_zone = system;
    let store = AnyStore::Memory(s.store.clone());
    let e = Engine::new(Config::from_toml(TODOIST).unwrap(), opts, Some(store)).unwrap();
    let tx = run(&e, Some(false));
    assert!(until(5, || json(&e.today_json())["sync"]["state"] == "ok").await);
    *ZONE.lock().unwrap() = "America/Toronto";
    tx.send_replace(Some(true)); // any wake-up
    assert!(until(5, || json(&e.today_json())["now"] == "03:00").await);
    assert!(
        until(5, || {
            json(&e.today_json())["timeline"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t["kind"] == "task" && t["start"] == "15:00")
        })
        .await,
        "a 15:00 task stays at 15:00 local"
    );
}

#[tokio::test(flavor = "current_thread")]
async fn adding_an_account_keeps_the_others_sync_token() {
    let s = Setup::new("2026-11-27T10:00:00Z").await;
    s.todoist("*", full(&[])).await;
    s.todoist("tok", partial(&[])).await;
    s.calendar(ics("Dentist")).await;
    let e = s.engine(&toml(TODOIST)).await;
    e.sync_now().await;
    std::fs::write(s.config(), toml(&format!("{TODOIST}{CAL}"))).unwrap();
    e.reload().await;
    e.sync_now().await;
    assert_eq!(json(&e.today_json())["next"]["title"], "Dentist");
    assert_eq!(s.requests("sync_token=*").await, 1, "one full sync only");
}

// --- a provider error between syncs ----------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_failed_sync_keeps_the_last_good_data_and_says_so() {
    // A server error, a refused token, a rate limit and a dead server.
    for (status, state) in [
        (Some(500), "stale"),
        (Some(401), "needs_signin"),
        (Some(429), "offline"),
        (None, "offline"),
    ] {
        let s = Setup::new("2026-11-27T10:00:00Z").await;
        s.todoist("*", full(&[item("1", "Call", "p", "2026-11-27", false)]))
            .await;
        s.calendar(ics("Dentist")).await;
        let cfg = toml(&format!("{TODOIST}{CAL}"));
        let e = s.engine(&cfg).await;
        e.sync_now().await;
        assert_eq!(json(&e.today_json())["sync"]["state"], "ok");

        s.server.reset().await;
        let mut restart = s.opts();
        if let Some(code) = status {
            Mock::given(wiremock::matchers::any())
                .respond_with(ResponseTemplate::new(code))
                .mount(&s.server)
                .await;
        } else {
            for (id, url) in [("cal", "http://127.0.0.1:9/cal.ics"), ("todoist", "x")] {
                s.store
                    .put(&SecretKey::new(id), &Secret::new(url))
                    .await
                    .unwrap();
            }
            restart.todoist_base = Some("http://127.0.0.1:9/api/v1".to_owned());
        }
        // The running engine (where the server still answers), then a
        // restart that only has the cache.
        let again = Engine::new(
            Config::from_toml(&cfg).unwrap(),
            restart,
            Some(AnyStore::Memory(s.store.clone())),
        )
        .unwrap();
        again.configure().await.unwrap();
        for e in [status.is_some().then_some(e), Some(again)]
            .into_iter()
            .flatten()
        {
            *s.now.lock().unwrap() = ts("2026-11-27T10:02:00Z");
            e.sync_now().await;
            let v = json(&e.today_json());
            assert_eq!(v["next"]["title"], "Dentist", "{status:?}");
            assert_eq!(v["ranked"][0]["title"], "Call", "{status:?}");
            assert_eq!(v["sync"]["state"], state, "{status:?}");
            assert!(v["sync"]["message"].is_string());
            for a in json(&e.status_json())["accounts"].as_array().unwrap() {
                assert_eq!(a["state"], state, "{a}");
                assert_eq!(a["updated_min_ago"], 2, "{a}");
            }
            let lock = json(&e.snapshot_json());
            assert_eq!(lock["stale"], true);
            assert_eq!(lock["next"]["title"], "Dentist");
        }
    }
}
