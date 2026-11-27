//! Shared HTTP client settings and error mapping.

use std::time::Duration;

use crate::ProviderError;

/// Build the HTTP client every provider uses.
pub(crate) fn client() -> Result<reqwest::Client, ProviderError> {
    reqwest::Client::builder()
        .user_agent(concat!("thyme/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .https_only(false)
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
