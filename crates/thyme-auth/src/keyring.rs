use std::fmt;

use thyme_model::ids::SECRET_APP_ATTR;

use crate::{Secret, SecretError, SecretKey, SecretStore};

/// Secret Service backend (`KWallet` or GNOME Keyring) via `oo7`.
///
/// Items carry the attributes `application = <app id>` and
/// `account = <account id>`.
pub struct KeyringStore {
    keyring: oo7::Keyring,
}

impl fmt::Debug for KeyringStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KeyringStore")
    }
}

fn backend(e: &oo7::Error) -> SecretError {
    SecretError::Backend(e.to_string())
}

impl KeyringStore {
    /// Connect to the Secret Service on the session bus.
    ///
    /// # Errors
    /// [`SecretError::Unavailable`] with the backend's reason when no Secret
    /// Service answers (not running yet, or refused). The encrypted-file
    /// fallback is not implemented in v0.1, so there is nothing to fall
    /// back to; callers may retry later.
    pub async fn connect() -> Result<Self, SecretError> {
        match oo7::Keyring::new().await {
            Ok(keyring) => Ok(Self { keyring }),
            Err(e) => {
                tracing::warn!(error = %e, "secret service unavailable");
                Err(SecretError::Unavailable(e.to_string()))
            }
        }
    }

    async fn ensure_unlocked(&self) -> Result<(), SecretError> {
        if self.keyring.is_locked().await.map_err(|e| backend(&e))? {
            self.keyring
                .unlock()
                .await
                .map_err(|_| SecretError::Locked)?;
        }
        Ok(())
    }
}

fn attrs(key: &SecretKey) -> [(&'static str, &str); 2] {
    [("application", SECRET_APP_ATTR), ("account", key.account())]
}

impl SecretStore for KeyringStore {
    async fn get(&self, key: &SecretKey) -> Result<Option<Secret>, SecretError> {
        self.ensure_unlocked().await?;
        let items = self
            .keyring
            .search_items(&attrs(key))
            .await
            .map_err(|e| backend(&e))?;
        let Some(item) = items.first() else {
            return Ok(None);
        };
        if item.is_locked().await.map_err(|e| backend(&e))? {
            item.unlock().await.map_err(|_| SecretError::Locked)?;
        }
        let secret = item.secret().await.map_err(|e| backend(&e))?;
        let text = std::str::from_utf8(secret.as_bytes()).map_err(|_| SecretError::NotText)?;
        Ok(Some(Secret::new(text)))
    }

    async fn put(&self, key: &SecretKey, value: &Secret) -> Result<(), SecretError> {
        self.ensure_unlocked().await?;
        let label = format!("Thyme: {}", key.account());
        // `replace = true` swaps the value inside the service in one call.
        self.keyring
            .create_item(&label, &attrs(key), value.expose(), true)
            .await
            .map_err(|e| backend(&e))
    }

    async fn delete(&self, key: &SecretKey) -> Result<(), SecretError> {
        self.ensure_unlocked().await?;
        self.keyring
            .delete(&attrs(key))
            .await
            .map_err(|e| backend(&e))
    }

    async fn is_locked(&self) -> Result<bool, SecretError> {
        self.keyring.is_locked().await.map_err(|e| backend(&e))
    }
}
