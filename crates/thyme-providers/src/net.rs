//! Shared HTTP client settings and error mapping.

use std::time::Duration;

use crate::ProviderError;

/// Build the HTTP client every provider uses. With `https_only`, any
/// request or redirect to a non-https URL fails, so a server cannot
/// downgrade a feed to plaintext.
pub(crate) fn client(https_only: bool) -> Result<reqwest::Client, ProviderError> {
    build(reqwest::Client::builder(), https_only)
}

/// The same, but a redirect is returned as the answer.
pub(crate) fn client_without_redirects(https_only: bool) -> Result<reqwest::Client, ProviderError> {
    let builder = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
    build(builder, https_only)
}

fn build(
    builder: reqwest::ClientBuilder,
    https_only: bool,
) -> Result<reqwest::Client, ProviderError> {
    builder
        .user_agent(concat!("thyme/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .https_only(https_only)
        .build()
        .map_err(|e| ProviderError::Network(e.without_url().to_string()))
}

/// Map a reqwest error without its URL (ICS URLs are secrets).
pub(crate) fn net_err(e: reqwest::Error) -> ProviderError {
    ProviderError::Network(e.without_url().to_string())
}

/// Map a non-success status.
pub(crate) fn status_err(status: reqwest::StatusCode) -> ProviderError {
    match status.as_u16() {
        401 | 403 => ProviderError::Unauthorized,
        429 => ProviderError::RateLimited,
        s => ProviderError::Http(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    #[tokio::test(flavor = "current_thread")]
    async fn https_only_client_refuses_plain_http_hops() {
        // L4: reqwest applies https_only to every hop, redirects included.
        let plain = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("BEGIN:VCALENDAR"))
            .mount(&plain)
            .await;
        let redirector = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", format!("{}/feed.ics", plain.uri()).as_str()),
            )
            .mount(&redirector)
            .await;
        let strict = client(true).unwrap();
        assert!(
            strict
                .get(format!("{}/feed.ics", plain.uri()))
                .send()
                .await
                .is_err()
        );
        // The permissive (test-only) client follows the same redirect.
        let lax = client(false).unwrap();
        let ok = lax
            .get(format!("{}/x", redirector.uri()))
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), 200);
    }
}
