use std::fmt;

use zeroize::Zeroizing;

/// A secret string (token or ICS URL).
///
/// `Debug` prints `Secret(***)`. There is deliberately no `Display`,
/// `Serialize` or `Deref`; call [`Secret::expose`] at the single point of use.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    /// Wrap a value; surrounding whitespace is trimmed.
    pub fn new(value: impl Into<String>) -> Self {
        let raw = Zeroizing::new(value.into());
        if raw.trim().len() == raw.len() {
            return Self(raw);
        }
        Self(Zeroizing::new(raw.trim().to_owned()))
    }

    /// The raw value. Never log it.
    pub fn expose(&self) -> &str {
        self.0.as_str()
    }

    /// Empty after trimming.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(***)")
    }
}

/// Identifies a secret: one per account id.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SecretKey {
    account: String,
}

impl SecretKey {
    /// Key for an account id from the config.
    pub fn new(account: impl Into<String>) -> Self {
        Self {
            account: account.into(),
        }
    }

    /// The account id.
    pub fn account(&self) -> &str {
        &self.account
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_is_redacted() {
        let s = Secret::new("https://calendar.example.invalid/private-abc/basic.ics");
        assert_eq!(format!("{s:?}"), "Secret(***)");
        assert!(!format!("{:?}", Some(s)).contains("private"));
    }

    #[test]
    fn new_trims_whitespace() {
        assert_eq!(Secret::new("  abc\n").expose(), "abc");
    }
}
