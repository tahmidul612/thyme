//! Peak memory of the `CalDAV` client on hostile answers just under the size
//! cap. The systemd unit stops the daemon at 64 MB. The server runs here and
//! the client in its own process, because a peak belongs to a process.
#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::tz::TimeZone;
use thyme_auth::Secret;
use thyme_model::config::Config;
use thyme_providers::SyncContext;
use thyme_providers::caldav::CaldavProvider;
use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

const URL: &str = "THYME_TEST_CALDAV_URL";
/// The client's cap on one answer.
const CAP: usize = 4 * 1024 * 1024;

/// `VmHWM` in KiB: the most memory this process ever had resident.
fn peak_kib() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap();
    let line = status.lines().find(|l| l.starts_with("VmHWM:")).unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

async fn client(url: &str) {
    let config = format!(
        "[[accounts]]\nid = \"c\"\nkind = \"caldav\"\nname = \"C\"\nurl = \"{url}\"\nusername = \"u\"\n"
    );
    let account = Config::from_toml(&config).unwrap().accounts.remove(0);
    let ctx = SyncContext {
        now: "2026-11-27T12:00:00Z".parse().unwrap(),
        tz: TimeZone::UTC,
        window_start: "2026-11-26T00:00:00Z".parse().unwrap(),
        window_end: "2026-12-05T00:00:00Z".parse().unwrap(),
    };
    let mut p = CaldavProvider::new(account, Secret::new("x")).allow_http();
    let before = peak_kib();
    let events = p.sync(&ctx).await.map(|d| d.events.unwrap().len());
    let events = events.map_err(|e| e.to_string());
    println!("grew={} {events:?}", peak_kib() - before);
}

/// `head`, then `unit` up to the cap, then `tail`, in a multistatus.
fn fill(head: &str, unit: &str, tail: &str) -> String {
    let open = "<d:multistatus xmlns:d='DAV:' xmlns:c='urn:ietf:params:xml:ns:caldav'>";
    let close = "</d:multistatus>";
    let room = CAP - open.len() - head.len() - tail.len() - close.len();
    let mut out = String::with_capacity(CAP);
    out += open;
    out += head;
    out += &unit.repeat(room / unit.len());
    out += tail;
    out += close;
    out
}

#[tokio::test(flavor = "current_thread")]
async fn hostile_answers_stay_small_in_memory() {
    if let Ok(url) = std::env::var(URL) {
        return client(&url).await;
    }
    let object = "<d:response><d:href>/o</d:href><d:propstat><d:prop><c:calendar-data>";
    let end = "</c:calendar-data></d:prop></d:propstat></d:response>";
    let ics = "BEGIN:VCALENDAR&#13;\nBEGIN:VEVENT&#13;\nDTSTART:20261127&#13;\n";
    let ics_end = "\nEND:VEVENT\nEND:VCALENDAR";
    let small = format!("{object}{ics}UID:u&#13;\nRRULE:FREQ=DAILY&#13;\n{ics_end}{end}");
    let mut over = Vec::new();
    for (name, body) in [
        ("many objects", fill("", &small, "")),
        (
            "one long text",
            fill(
                &format!("{object}{ics}"),
                "A:&#13;\n",
                &format!("{ics_end}{end}"),
            ),
        ),
        ("tiny elements", fill("", "<a/>", "")),
        ("nested", fill("", "<a>", "")),
        ("attributes", fill("<a ", "b='' ", "/>")),
        (
            "attributes on many",
            fill(
                "",
                &format!(
                    "<a {}/>",
                    (0..90)
                        .map(|i| format!("a{i}='' "))
                        .collect::<Vec<_>>()
                        .concat()
                ),
                "",
            ),
        ),
        ("namespaces", fill("", "<x xmlns='u'/>", "")),
        ("comments", fill("", "<!---->", "")),
    ] {
        let s = MockServer::start().await;
        let found = "<d:multistatus xmlns:d='DAV:' xmlns:c='urn:ietf:params:xml:ns:caldav'><d:response><d:href>/cal/a/</d:href><d:propstat><d:prop><c:calendar-home-set><d:href>/cal/</d:href></c:calendar-home-set><d:resourcetype><c:calendar/></d:resourcetype></d:prop></d:propstat></d:response></d:multistatus>";
        for (verb, body) in [("PROPFIND", found), ("REPORT", &body)] {
            Mock::given(method(verb))
                .respond_with(ResponseTemplate::new(207).set_body_string(body))
                .mount(&s)
                .await;
        }
        let url = format!("{}/dav/", s.uri());
        let out = tokio::task::spawn_blocking(move || {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--nocapture",
                    "--exact",
                    "hostile_answers_stay_small_in_memory",
                ])
                .env(URL, url)
                .output()
                .unwrap()
        })
        .await
        .unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        let line = out.split("grew=").nth(1).unwrap().lines().next().unwrap();
        println!("{name}: {line}");
        let grew: usize = line.split(' ').next().unwrap().parse().unwrap();
        if grew > 32 * 1024 {
            over.push(format!("{name}: {line}"));
        }
    }
    assert!(over.is_empty(), "{over:?}");
}
