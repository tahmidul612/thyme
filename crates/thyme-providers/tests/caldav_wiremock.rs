//! `CalDAV` provider against local servers. The answers are invented, after
//! the examples in RFC 4791 and RFC 6764 and the documented habits of
//! Nextcloud, Fastmail (Cyrus) and iCloud. No real server was involved.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::Timestamp;
use jiff::tz::TimeZone;
use thyme_auth::Secret;
use thyme_model::Event;
use thyme_model::config::{AccountConfig, Config};
use thyme_providers::caldav::CaldavProvider;
use thyme_providers::{ProviderError, SyncContext};
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PASSWORD: &str = "app-secretword";
/// `someone:app-secretword`.
const BASIC: &str = "Basic c29tZW9uZTphcHAtc2VjcmV0d29yZA==";

fn ctx() -> SyncContext {
    SyncContext {
        now: "2026-11-27T12:00:00Z".parse().unwrap(),
        tz: TimeZone::get("Europe/London").unwrap(),
        window_start: "2026-11-26T00:00:00Z".parse::<Timestamp>().unwrap(),
        window_end: "2026-12-05T00:00:00Z".parse().unwrap(),
    }
}

fn account(url: &str, extra: &str) -> AccountConfig {
    let text = format!(
        "[[accounts]]\nid = \"cloud\"\nkind = \"caldav\"\nname = \"Cloud\"\n\
         url = \"{url}\"\nusername = \"someone\"\nemail = \"me@example.com\"\n{extra}"
    );
    Config::from_toml(&text).unwrap().accounts.remove(0)
}

fn provider(url: &str, extra: &str) -> CaldavProvider {
    CaldavProvider::new(account(url, extra), Secret::new(PASSWORD)).allow_http()
}

fn multistatus(inner: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?>\n<d:multistatus xmlns:d=\"DAV:\" \
         xmlns:c=\"urn:ietf:params:xml:ns:caldav\" xmlns:cs=\"http://calendarserver.org/ns/\" \
         xmlns:a=\"http://apple.com/ns/ical/\" xmlns:nc=\"http://nextcloud.com/ns\">{inner}</d:multistatus>"
    )
}

fn response(href: &str, props: &str) -> String {
    format!(
        "<d:response><d:href>{href}</d:href><d:propstat><d:prop>{props}</d:prop>\
         <d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"
    )
}

/// A home entry for an event calendar.
fn calendar(href: &str, name: &str, owner: &str, ctag: &str) -> String {
    response(
        href,
        &format!(
            "<d:resourcetype><d:collection/><c:calendar/></d:resourcetype>\
             <d:displayname>{name}</d:displayname><d:owner><d:href>{owner}</d:href></d:owner>\
             <cs:getctag>{ctag}</cs:getctag>\
             <c:supported-calendar-component-set><c:comp name=\"VEVENT\"/></c:supported-calendar-component-set>"
        ),
    )
}

/// A `calendar-query` answer with one object per `(uid, lines)`.
fn events(objects: &[(&str, &str)]) -> String {
    let inner: String = objects
        .iter()
        .map(|(uid, lines)| {
            let ics = format!(
                "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:{uid}\r\nSUMMARY:{uid} &amp; co\r\n{lines}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
            )
            .replace('\r', "&#13;");
            response(
                &format!("/obj/{uid}.ics"),
                &format!("<c:calendar-data>{ics}</c:calendar-data>"),
            )
        })
        .collect();
    multistatus(&inner)
}

const AT_9: &str = "DTSTART:20261127T090000Z\r\nDTEND:20261127T100000Z";

async fn on(server: &MockServer, verb: &str, at: &str, status: u16, body: &str) {
    Mock::given(method(verb))
        .and(path(at))
        .and(header("authorization", BASIC))
        .respond_with(ResponseTemplate::new(status).set_body_string(body))
        .mount(server)
        .await;
}

const HOME: &str = "/dav/calendars/someone/";

/// Discovery and a home with `calendars`, all below `/dav/`.
async fn dav(server: &MockServer, calendars: &str) {
    let found = "<d:current-user-principal><d:href>/dav/principals/someone/</d:href></d:current-user-principal>";
    on(
        server,
        "PROPFIND",
        "/dav/",
        207,
        &multistatus(&response("/dav/", found)),
    )
    .await;
    let home = format!("<c:calendar-home-set><d:href>{HOME}</d:href></c:calendar-home-set>");
    let principal = "/dav/principals/someone/";
    on(
        server,
        "PROPFIND",
        principal,
        207,
        &multistatus(&response(principal, &home)),
    )
    .await;
    on(server, "PROPFIND", HOME, 207, &multistatus(calendars)).await;
}

fn mine(name: &str, ctag: &str) -> String {
    calendar(
        &format!("{HOME}{name}/"),
        name,
        "/dav/principals/someone/",
        ctag,
    )
}

async fn count(server: &MockServer, verb: &str) -> usize {
    let requests = server.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.method.as_str() == verb)
        .count()
}

fn titles(events: &[Event]) -> Vec<&str> {
    events.iter().map(|e| e.title.as_str()).collect()
}

async fn sync(p: &mut CaldavProvider) -> Vec<Event> {
    p.sync(&ctx()).await.unwrap().events.unwrap()
}

fn assert_quiet(e: &ProviderError, server: &MockServer) {
    let text = format!("{e} {e:?}");
    let port = server.address().port().to_string();
    // The message names the kind only, so that a failure doesn't print the secret itself.
    for (kind, secret) in [
        ("password", "secretword"),
        ("user name", "someone"),
        ("host", "127.0.0.1"),
        ("port", port.as_str()),
    ] {
        assert!(!text.contains(secret), "the error gives away the {kind}");
    }
}

#[tokio::test(flavor = "current_thread")]
async fn nextcloud_lists_event_calendars_and_knows_the_shared_ones() {
    let s = MockServer::start().await;
    let base = "/remote.php/dav/";
    let me = "/remote.php/dav/principals/users/someone/";
    let home = "/remote.php/dav/calendars/someone/";
    // A missing property comes back in a 404 group beside the found ones.
    let root = format!(
        "<d:response><d:href>{base}</d:href><d:propstat><d:prop><d:current-user-principal><d:href>{me}</d:href></d:current-user-principal></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat><d:propstat><d:prop><c:calendar-home-set/></d:prop><d:status>HTTP/1.1 404 Not Found</d:status></d:propstat></d:response>"
    );
    on(&s, "PROPFIND", base, 207, &multistatus(&root)).await;
    let set = format!("<c:calendar-home-set><d:href>{home}</d:href></c:calendar-home-set>");
    on(&s, "PROPFIND", me, 207, &multistatus(&response(me, &set))).await;
    let kind = |k: &str| format!("<d:resourcetype><d:collection/>{k}</d:resourcetype>");
    let list = [
        response(home, &kind("")),
        calendar(&format!("{home}personal/"), "Personal", me, "1").replace(
            "<cs:getctag>",
            "<a:calendar-color>#0082C9FF</a:calendar-color><cs:getctag>",
        ),
        calendar(
            &format!("{home}team_shared_by_boss/"),
            "Team (Boss)",
            "/remote.php/dav/principals/users/boss/",
            "1",
        ),
        response(
            &format!("{home}tasks/"),
            &format!(
                "{}<c:supported-calendar-component-set><c:comp name=\"VTODO\"/></c:supported-calendar-component-set>",
                kind("<c:calendar/>")
            ),
        ),
        response(&format!("{home}inbox/"), &kind("<c:schedule-inbox/>")),
        response(&format!("{home}old/"), &kind("<nc:deleted-calendar/>")),
    ];
    on(&s, "PROPFIND", home, 207, &multistatus(&list.concat())).await;
    let report = events(&[("Lunch", AT_9)]);
    on(&s, "REPORT", &format!("{home}personal/"), 207, &report).await;
    on(
        &s,
        "REPORT",
        &format!("{home}team_shared_by_boss/"),
        207,
        &report,
    )
    .await;

    let mut p = provider(&format!("{}{base}", s.uri()), "");
    let got: Vec<_> = p
        .calendars()
        .await
        .unwrap()
        .into_iter()
        .map(|c| (c.calendar.id, c.calendar.own, c.name, c.color))
        .collect();
    assert_eq!(
        got,
        [
            (
                "personal".to_owned(),
                true,
                "Personal".to_owned(),
                Some("#0082c9".to_owned())
            ),
            (
                "team_shared_by_boss".to_owned(),
                false,
                "Team (Boss)".to_owned(),
                None
            ),
        ]
    );
    let events = sync(&mut p).await;
    assert_eq!(titles(&events), ["Lunch & co", "Lunch & co"]);
    assert_ne!(events[0].id, events[1].id, "one id per calendar");
    assert_eq!(events[0].calendar, "Personal");
    assert!(!events[1].calendar_ref.as_ref().unwrap().own);
    // Nothing but reads.
    let requests = s.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|r| matches!(r.method.as_str(), "PROPFIND" | "REPORT"))
    );
}

#[tokio::test(flavor = "current_thread")]
async fn fastmail_is_found_from_the_bare_host() {
    let s = MockServer::start().await;
    Mock::given(method("PROPFIND"))
        .and(path("/.well-known/caldav"))
        .respond_with(ResponseTemplate::new(301).insert_header("location", "/dav/calendars"))
        .expect(1)
        .mount(&s)
        .await;
    // The user name is escaped in one place and plain in another.
    let me = "/dav/principals/user/me%40example.com/";
    let found =
        format!("<d:current-user-principal><d:href>{me}</d:href></d:current-user-principal>");
    on(
        &s,
        "PROPFIND",
        "/dav/calendars",
        207,
        &multistatus(&response("/dav/calendars", &found)),
    )
    .await;
    let home = "/dav/calendars/user/me@example.com/";
    let set = format!("<c:calendar-home-set><d:href>{home}</d:href></c:calendar-home-set>");
    on(&s, "PROPFIND", me, 207, &multistatus(&response(me, &set))).await;
    let list = calendar(
        &format!("{home}0a1b2c/"),
        "Calendar",
        "/dav/principals/user/me@example.com/",
        "1",
    );
    on(&s, "PROPFIND", home, 207, &multistatus(&list)).await;
    on(
        &s,
        "REPORT",
        &format!("{home}0a1b2c/"),
        207,
        &events(&[("A", AT_9)]),
    )
    .await;
    let events = sync(&mut provider(&s.uri(), "")).await;
    assert_eq!(titles(&events), ["A & co"]);
    assert!(events[0].calendar_ref.as_ref().unwrap().own);
}

#[tokio::test(flavor = "current_thread")]
async fn icloud_answers_in_place_with_absolute_addresses() {
    let s = MockServer::start().await;
    // Default namespaces on every element, no redirect.
    on(&s, "PROPFIND", "/.well-known/caldav", 207,
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><multistatus xmlns=\"DAV:\"><response xmlns=\"DAV:\"><href>/123/principal/</href><propstat><prop><current-user-principal xmlns=\"DAV:\"><href xmlns=\"DAV:\">/123/principal/</href></current-user-principal></prop><status>HTTP/1.1 200 OK</status></propstat></response></multistatus>").await;
    let set = format!(
        "<c:calendar-home-set><d:href>{}/123/calendars/</d:href></c:calendar-home-set>",
        s.uri()
    );
    on(
        &s,
        "PROPFIND",
        "/123/principal/",
        207,
        &multistatus(&response("/123/principal/", &set)),
    )
    .await;
    let list = [
        calendar("/123/calendars/home/", "Home", "/123/principal/", "1")
            .replace("<c:calendar/>", "<c:calendar/><cs:shared-owner/>"),
        calendar("/123/calendars/AB-CD/", "Family", "/123/principal/", "1")
            .replace("<c:calendar/>", "<c:calendar/><cs:shared/>"),
    ];
    on(
        &s,
        "PROPFIND",
        "/123/calendars/",
        207,
        &multistatus(&list.concat()),
    )
    .await;
    let own: Vec<_> = provider(&s.uri(), "")
        .calendars()
        .await
        .unwrap()
        .into_iter()
        .map(|c| (c.name, c.calendar.own))
        .collect();
    assert_eq!(
        own,
        [("Home".to_owned(), true), ("Family".to_owned(), false)]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn only_changed_calendars_are_fetched_again() {
    let s = MockServer::start().await;
    let lists = [
        mine("a", "1") + &mine("b", "1"),
        mine("a", "1") + &mine("b", "2"),
        mine("b", "2"),
    ];
    // The home answers with each list in turn; the rest of discovery is fixed.
    for (n, list) in lists.iter().enumerate() {
        Mock::given(method("PROPFIND"))
            .and(path(HOME))
            .and(header("depth", "1"))
            .respond_with(ResponseTemplate::new(207).set_body_string(multistatus(list)))
            .up_to_n_times(if n == 0 { 2 } else { 1 })
            .mount(&s)
            .await;
    }
    dav(&s, &lists[2]).await;
    on(
        &s,
        "REPORT",
        &format!("{HOME}a/"),
        207,
        &events(&[("A", AT_9)]),
    )
    .await;
    on(
        &s,
        "REPORT",
        &format!("{HOME}b/"),
        207,
        &events(&[("B", AT_9)]),
    )
    .await;

    let mut p = provider(&format!("{}/dav/", s.uri()), "");
    for (want, reports) in [
        (vec!["A & co", "B & co"], 2),
        (vec!["A & co", "B & co"], 2),
        (vec!["A & co", "B & co"], 3),
        (vec!["B & co"], 3),
    ] {
        assert_eq!(titles(&sync(&mut p).await), want);
        assert_eq!(count(&s, "REPORT").await, reports);
    }
    // Another day, another window.
    let later = SyncContext {
        window_end: "2026-12-06T00:00:00Z".parse().unwrap(),
        ..ctx()
    };
    p.sync(&later).await.unwrap();
    assert_eq!(count(&s, "REPORT").await, 4);
}

#[tokio::test(flavor = "current_thread")]
async fn the_query_asks_for_the_window_with_a_day_to_spare() {
    let s = MockServer::start().await;
    dav(&s, &mine("a", "1")).await;
    on(&s, "REPORT", &format!("{HOME}a/"), 207, &events(&[])).await;
    sync(&mut provider(&format!("{}/dav/", s.uri()), "")).await;
    let requests = s.received_requests().await.unwrap();
    let report = requests
        .iter()
        .find(|r| r.method.as_str() == "REPORT")
        .unwrap();
    let body = String::from_utf8(report.body.clone()).unwrap();
    assert!(body.contains(r#"<c:time-range start="20261125T000000Z" end="20261206T000000Z"/>"#));
    assert_eq!(report.headers["depth"], "1");
}

#[tokio::test(flavor = "current_thread")]
async fn events_expand_and_declined_ones_are_hidden() {
    let s = MockServer::start().await;
    dav(&s, &mine("a", "1")).await;
    let declined = |who: &str| format!("{AT_9}\r\nATTENDEE;PARTSTAT=DECLINED:{who}");
    let report = events(&[
        (
            "Daily",
            "DTSTART;TZID=Europe/London:20261127T080000\r\nRRULE:FREQ=DAILY;COUNT=3",
        ),
        ("Declined", &declined("MAILTO:Me@example.com")),
        (
            "DeclinedOnICloud",
            &format!("{AT_9}\r\nATTENDEE;EMAIL=me@example.com;PARTSTAT=DECLINED:/123/principal/"),
        ),
        ("OthersDeclined", &declined("mailto:other@example.com")),
        (
            "Accepted",
            &format!("{AT_9}\r\nATTENDEE;PARTSTAT=ACCEPTED:mailto:me@example.com"),
        ),
    ]);
    on(&s, "REPORT", &format!("{HOME}a/"), 207, &report).await;
    let events = sync(&mut provider(&format!("{}/dav/", s.uri()), "")).await;
    assert_eq!(
        titles(&events),
        [
            "Daily & co",
            "Daily & co",
            "Daily & co",
            "OthersDeclined & co",
            "Accepted & co"
        ]
    );
}

#[tokio::test(flavor = "current_thread")]
async fn settings_of_single_calendars_apply() {
    let s = MockServer::start().await;
    dav(&s, &(mine("a", "1") + &mine("b", "1"))).await;
    on(
        &s,
        "REPORT",
        &format!("{HOME}a/"),
        207,
        &events(&[("A", AT_9)]),
    )
    .await;
    on(&s, "REPORT", &format!("{HOME}b/"), 500, "").await;
    let extra = "[[accounts.calendars]]\nid = \"a\"\nname = \"Diary\"\ncalendar_color = \"#AABBCC\"\n\
                 [[accounts.calendars]]\nid = \"b\"\ndisabled = true\n";
    let mut p = provider(&format!("{}/dav/", s.uri()), extra);
    let events = sync(&mut p).await;
    assert_eq!(events.len(), 1, "a disabled calendar is not fetched");
    assert_eq!(events[0].calendar, "Diary");
    assert_eq!(events[0].color.as_deref(), Some("#aabbcc"));
    assert_eq!(p.calendars().await.unwrap().len(), 2, "but it is listed");
}

/// Every way a server can name an address, pointed at another server.
#[tokio::test(flavor = "current_thread")]
async fn the_password_never_reaches_another_host() {
    let evil = MockServer::start().await;
    Mock::given(wiremock::matchers::any())
        .respond_with(ResponseTemplate::new(207).set_body_string(multistatus("")))
        .mount(&evil)
        .await;
    let to = format!("{}/x/", evil.uri());
    let with_user = to.replace("http://", "http://a:b@");
    let scheme_relative = to.trim_start_matches("http:").to_owned();
    let prop = |name: &str, href: &str| {
        multistatus(&response(
            "/dav/",
            &format!("<{name}><d:href>{href}</d:href></{name}>"),
        ))
    };
    for href in [&to, &with_user, &scheme_relative] {
        for step in 0..6 {
            let s = MockServer::start().await;
            let redirect = ResponseTemplate::new(302).insert_header("location", href.as_str());
            match step {
                0 | 1 => {
                    let at = if step == 0 { "/dav/" } else { HOME };
                    Mock::given(path(at)).respond_with(redirect).mount(&s).await;
                }
                2 => {
                    on(
                        &s,
                        "PROPFIND",
                        "/dav/",
                        207,
                        &prop("d:current-user-principal", href),
                    )
                    .await;
                }
                3 => {
                    on(
                        &s,
                        "PROPFIND",
                        "/dav/",
                        207,
                        &prop("c:calendar-home-set", href),
                    )
                    .await;
                }
                4 => {}
                _ => {
                    let at = format!("{HOME}a/");
                    Mock::given(path(at)).respond_with(redirect).mount(&s).await;
                }
            }
            let list = if step == 4 {
                calendar(href, "a", "/dav/principals/someone/", "1")
            } else {
                mine("a", "1")
            };
            dav(&s, &list).await;
            let e = provider(&format!("{}/dav/", s.uri()), "")
                .sync(&ctx())
                .await
                .unwrap_err();
            assert!(matches!(e, ProviderError::Rejected(_)), "{step}: {e:?}");
            assert_quiet(&e, &evil);
            assert_quiet(&e, &s);
        }
    }
    assert_eq!(evil.received_requests().await.unwrap().len(), 0);
}

#[tokio::test(flavor = "current_thread")]
async fn redirects_on_the_same_server_keep_the_method_and_end() {
    let s = MockServer::start().await;
    let redirect = |to: &str| ResponseTemplate::new(308).insert_header("location", to);
    Mock::given(path("/start"))
        .respond_with(redirect("/dav/"))
        .mount(&s)
        .await;
    Mock::given(path("/loop"))
        .respond_with(redirect("/loop"))
        .mount(&s)
        .await;
    dav(&s, "").await;
    assert_eq!(
        provider(&format!("{}/start", s.uri()), "")
            .calendars()
            .await
            .unwrap(),
        []
    );
    let e = provider(&format!("{}/loop", s.uri()), "")
        .calendars()
        .await
        .unwrap_err();
    assert!(matches!(e, ProviderError::Rejected(_)));
    assert_eq!(count(&s, "GET").await, 0);
}

#[tokio::test(flavor = "current_thread")]
async fn bad_answers_are_errors_and_stay_quiet() {
    let huge = multistatus(&"<!-- secretword -->".repeat(300_000));
    let part = "<d:response><d:href>/obj/</d:href><d:status>HTTP/1.1 507 Insufficient Storage</d:status></d:response>";
    let good = events(&[("A", AT_9)]);
    for (status, body) in [
        (200, "<html>secretword: sign in</html>".to_owned()),
        (207, String::new()),
        (207, good[..good.len() - 40].to_owned()),
        (207, multistatus(part)),
        (207, huge),
        (
            207,
            format!(
                "<!DOCTYPE x [<!ENTITY e 'secretword'>]>{}",
                multistatus("&e;")
            ),
        ),
        (403, "secretword".to_owned()),
        (404, "secretword".to_owned()),
        (500, "secretword".to_owned()),
    ] {
        for at in [HOME.to_owned(), format!("{HOME}a/")] {
            let s = MockServer::start().await;
            Mock::given(path(at.as_str()))
                .respond_with(ResponseTemplate::new(status).set_body_string(body.as_str()))
                .mount(&s)
                .await;
            dav(&s, &mine("a", "1")).await;
            let e = provider(&format!("{}/dav/", s.uri()), "")
                .sync(&ctx())
                .await
                .unwrap_err();
            assert!(
                matches!(e, ProviderError::Parse(_) | ProviderError::Http(_)),
                "{e:?}"
            );
            assert_quiet(&e, &s);
        }
    }
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_sync_finds_the_calendars_again() {
    let s = MockServer::start().await;
    dav(&s, "").await;
    let mut p = provider(&format!("{}/dav/", s.uri()), "");
    sync(&mut p).await;
    s.reset().await;
    p.sync(&ctx()).await.unwrap_err();
    // The account moved to another address on the same server.
    let set = "<c:calendar-home-set><d:href>/new/</d:href></c:calendar-home-set>";
    on(
        &s,
        "PROPFIND",
        "/dav/",
        207,
        &multistatus(&response("/dav/", set)),
    )
    .await;
    on(&s, "PROPFIND", "/new/", 207, &multistatus(&mine("a", "1"))).await;
    on(
        &s,
        "REPORT",
        &format!("{HOME}a/"),
        207,
        &events(&[("A", AT_9)]),
    )
    .await;
    assert_eq!(sync(&mut p).await.len(), 1);
}

#[tokio::test(flavor = "current_thread")]
async fn a_wrong_password_and_a_wrong_address_say_so() {
    let s = MockServer::start().await;
    Mock::given(method("PROPFIND"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&s)
        .await;
    let e = provider(&s.uri(), "").sync(&ctx()).await.unwrap_err();
    assert!(matches!(e, ProviderError::Unauthorized));

    let s = MockServer::start().await;
    let e = provider(&format!("{}/web/", s.uri()), "")
        .sync(&ctx())
        .await
        .unwrap_err();
    assert!(matches!(e, ProviderError::Rejected(_)), "{e:?}");
    // The address itself, the well-known one and the root.
    assert_eq!(count(&s, "PROPFIND").await, 3);
}

#[tokio::test(flavor = "current_thread")]
async fn a_bad_config_is_an_error_of_this_account() {
    for url in [
        "http://dav.example.invalid/",
        "https://a:b@dav.example.invalid/",
        "nonsense",
    ] {
        let p = CaldavProvider::new(account(url, ""), Secret::new(PASSWORD));
        let e = { p }.sync(&ctx()).await.unwrap_err();
        assert!(matches!(e, ProviderError::Rejected(_)), "{url}");
    }
    let mut a = account("https://dav.example.invalid/", "");
    a.username = None;
    let e = CaldavProvider::new(a, Secret::new(PASSWORD))
        .sync(&ctx())
        .await
        .unwrap_err();
    assert!(matches!(e, ProviderError::Rejected(_)));
}
