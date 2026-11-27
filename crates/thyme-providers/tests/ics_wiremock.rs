//! ICS provider over HTTP: fetch, parse, and errors that never carry the URL.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::missing_panics_doc)]

use jiff::Timestamp;
use jiff::tz::TimeZone;
use thyme_auth::Secret;
use thyme_providers::ics::IcsProvider;
use thyme_providers::{ProviderError, SyncContext};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FEED: &str = include_str!("../fixtures/calendar.ics");

fn ctx() -> SyncContext {
    SyncContext {
        now: "2026-11-27T12:00:00Z".parse().unwrap(),
        tz: TimeZone::get("Europe/London").unwrap(),
        window_start: "2026-11-26T00:00:00Z".parse::<Timestamp>().unwrap(),
        window_end: "2026-12-05T00:00:00Z".parse().unwrap(),
    }
}

#[tokio::test(flavor = "current_thread")]
async fn fetches_and_parses_feed() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/private-secretpart/basic.ics"))
        .respond_with(ResponseTemplate::new(200).set_body_string(FEED))
        .mount(&server)
        .await;
    let url = Secret::new(format!("{}/private-secretpart/basic.ics", server.uri()));
    let mut p = IcsProvider::new("ics-test", "Test", None, url)
        .unwrap()
        .allow_http();
    let events = p.sync(&ctx()).await.unwrap().events.unwrap();
    assert!(events.iter().any(|e| e.title == "Planning call"));
}

#[tokio::test(flavor = "current_thread")]
async fn http_errors_do_not_contain_the_secret_url() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    let url = Secret::new(format!("{}/private-secretpart/basic.ics", server.uri()));
    let mut p = IcsProvider::new("ics-test", "Test", None, url)
        .unwrap()
        .allow_http();
    let err = p.sync(&ctx()).await.unwrap_err();
    assert!(matches!(err, ProviderError::Http(404)));
    assert!(!format!("{err} {err:?}").contains("secretpart"));
}

#[tokio::test(flavor = "current_thread")]
async fn network_errors_do_not_contain_the_secret_url() {
    // Nothing listens on this port.
    let url = Secret::new("http://127.0.0.1:9/private-secretpart/basic.ics");
    let mut p = IcsProvider::new("ics-test", "Test", None, url)
        .unwrap()
        .allow_http();
    let err = p.sync(&ctx()).await.unwrap_err();
    assert!(!format!("{err} {err:?}").contains("secretpart"), "{err:?}");
}

#[tokio::test(flavor = "current_thread")]
async fn plain_http_is_refused_by_default() {
    let url = Secret::new("http://calendar.example.invalid/feed.ics");
    let mut p = IcsProvider::new("ics-test", "Test", None, url).unwrap();
    assert!(matches!(
        p.sync(&ctx()).await.unwrap_err(),
        ProviderError::Rejected(_)
    ));
}
