//! Secrets for Thyme.
//!
//! - [`Secret`]: a string whose `Debug` is redacted and which has no
//!   `Display` or `Serialize`, so it cannot leak into logs by accident.
//! - [`SecretStore`]: get, put and delete secrets by account id. The
//!   production backend is the Secret Service via `oo7` ([`KeyringStore`]);
//!   [`MemoryStore`] is for tests and demo mode.
//! - [`atomic_write`]: write, fsync and rename, for any state that must
//!   survive a crash intact. [`replace_if_unchanged`] does the same for a
//!   file that other programs edit.
#![deny(missing_docs)]

mod atomic;
mod keyring;
mod secret;

pub use atomic::{atomic_write, replace_if_unchanged};
pub use keyring::KeyringStore;
pub use secret::{Secret, SecretKey};

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// Errors from a secret store.
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    /// No Secret Service is running, or it refused the connection.
    #[error(
        "secret service unavailable ({0}); start a Secret Service provider \
         (KWallet or GNOME Keyring)"
    )]
    Unavailable(String),
    /// The collection is locked and could not be unlocked.
    #[error("keyring is locked")]
    Locked,
    /// The encrypted-file fallback is not implemented in v0.1.
    #[error(
        "no Secret Service found and the encrypted-file fallback is not available in v0.1; \
         start a Secret Service provider (KWallet or GNOME Keyring)"
    )]
    FallbackUnavailable,
    /// The stored value is not valid UTF-8.
    #[error("stored secret is not text")]
    NotText,
    /// Any other backend failure.
    #[error("secret store error: {0}")]
    Backend(String),
}

/// A store of secrets keyed by account.
#[allow(async_fn_in_trait)]
pub trait SecretStore {
    /// Read a secret.
    async fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError>;
    /// Store a secret, replacing any previous value atomically.
    async fn put(&self, key: &SecretKey, value: &Secret) -> Result<(), SecretError>;
    /// Delete a secret; deleting a missing one succeeds.
    async fn delete(&self, key: &SecretKey) -> Result<(), SecretError>;
    /// Whether the store is locked. Never prompts the user, unlike the other
    /// methods, so it is safe to poll.
    async fn is_locked(&self) -> Result<bool, SecretError>;
}

/// In-memory store for tests and demo mode. Never persists anything. Clones
/// share their contents.
#[derive(Debug, Clone, Default)]
pub struct MemoryStore {
    inner: Arc<Mutex<HashMap<String, Secret>>>,
    locked: Arc<AtomicBool>,
}

impl MemoryStore {
    /// Empty store.
    pub fn new() -> Self {
        Self::default()
    }

    /// Lock or unlock the store; reads fail while it is locked.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<String, Secret>> {
        // A poisoned lock only means another test panicked; the map is still usable.
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

// Nothing here waits, so each method does its work at once and returns a
// ready future.
impl SecretStore for MemoryStore {
    fn get(&self, key: &SecretKey) -> impl Future<Output = Result<Option<Secret>, SecretError>> {
        std::future::ready(if self.locked.load(Ordering::SeqCst) {
            Err(SecretError::Locked)
        } else {
            Ok(self.map().get(key.account()).cloned())
        })
    }

    fn put(
        &self,
        key: &SecretKey,
        value: &Secret,
    ) -> impl Future<Output = Result<(), SecretError>> {
        self.map().insert(key.account().to_owned(), value.clone());
        std::future::ready(Ok(()))
    }

    fn delete(&self, key: &SecretKey) -> impl Future<Output = Result<(), SecretError>> {
        self.map().remove(key.account());
        std::future::ready(Ok(()))
    }

    fn is_locked(&self) -> impl Future<Output = Result<bool, SecretError>> {
        std::future::ready(Ok(self.locked.load(Ordering::SeqCst)))
    }
}

/// Either backend, so callers need no generics or trait objects.
#[derive(Debug)]
pub enum AnyStore {
    /// Secret Service.
    Keyring(KeyringStore),
    /// In memory.
    Memory(MemoryStore),
}

impl SecretStore for AnyStore {
    async fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError> {
        match self {
            Self::Keyring(s) => s.get(key).await,
            Self::Memory(s) => s.get(key).await,
        }
    }

    async fn put(&self, key: &SecretKey, value: &Secret) -> Result<(), SecretError> {
        match self {
            Self::Keyring(s) => s.put(key, value).await,
            Self::Memory(s) => s.put(key, value).await,
        }
    }

    async fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        match self {
            Self::Keyring(s) => s.delete(key).await,
            Self::Memory(s) => s.delete(key).await,
        }
    }

    async fn is_locked(&self) -> Result<bool, SecretError> {
        match self {
            Self::Keyring(s) => s.is_locked().await,
            Self::Memory(s) => s.is_locked().await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn memory_store_round_trips_and_deletes() {
        let store = MemoryStore::new();
        let key = SecretKey::new("todoist");
        store
            .put(&key, &Secret::new("fake-token-for-tests"))
            .await
            .unwrap();
        assert_eq!(
            store.get(&key).await.unwrap().unwrap().expose(),
            "fake-token-for-tests"
        );
        store.delete(&key).await.unwrap();
        assert!(store.get(&key).await.unwrap().is_none());
    }
}
