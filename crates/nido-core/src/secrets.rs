//! Secret storage for the Hugging Face token (SPEC §10).
//!
//! The token lives only in the macOS Keychain (through the `keyring` crate). It is never
//! written to the database, to `settings.json` or to the logs, and it is redacted from `Debug`.

use std::sync::Mutex;

use crate::error::{AppError, ErrorCode};

/// Keychain service name used for Nido's secrets.
pub const KEYCHAIN_SERVICE: &str = "io.github.nido";
/// Keychain account holding the Hugging Face token.
pub const HF_TOKEN_ACCOUNT: &str = "huggingface-token";

/// Errors raised by a [`SecretStore`].
#[derive(Debug, thiserror::Error)]
pub enum SecretError {
    /// The platform store refused or failed the operation.
    #[error("secret store error: {0}")]
    Store(String),
}

impl From<SecretError> for AppError {
    fn from(err: SecretError) -> Self {
        AppError::new(ErrorCode::Unknown, "Secure storage failed").with_details(err.to_string())
    }
}

/// A place where one secret string can be kept.
pub trait SecretStore: Send + Sync {
    /// Reads the secret, `None` when none is stored.
    fn get(&self) -> Result<Option<String>, SecretError>;
    /// Stores (replacing) the secret.
    fn set(&self, secret: &str) -> Result<(), SecretError>;
    /// Removes the secret; removing a missing secret is not an error.
    fn delete(&self) -> Result<(), SecretError>;
}

/// The macOS Keychain.
pub struct KeychainStore {
    service: String,
    account: String,
}

impl KeychainStore {
    /// The store holding the Hugging Face token.
    pub fn hf_token() -> Self {
        Self::new(KEYCHAIN_SERVICE, HF_TOKEN_ACCOUNT)
    }

    /// A store for an arbitrary service/account pair (tests use unique names).
    pub fn new(service: &str, account: &str) -> Self {
        Self {
            service: service.to_string(),
            account: account.to_string(),
        }
    }

    fn entry(&self) -> Result<keyring::Entry, SecretError> {
        keyring::Entry::new(&self.service, &self.account)
            .map_err(|e| SecretError::Store(e.to_string()))
    }
}

impl SecretStore for KeychainStore {
    fn get(&self) -> Result<Option<String>, SecretError> {
        match self.entry()?.get_password() {
            Ok(s) => Ok(Some(s)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(SecretError::Store(e.to_string())),
        }
    }

    fn set(&self, secret: &str) -> Result<(), SecretError> {
        self.entry()?
            .set_password(secret)
            .map_err(|e| SecretError::Store(e.to_string()))
    }

    fn delete(&self) -> Result<(), SecretError> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(SecretError::Store(e.to_string())),
        }
    }
}

/// In-memory store for tests and for the browser mock.
#[derive(Default)]
pub struct MemoryStore {
    value: Mutex<Option<String>>,
}

impl SecretStore for MemoryStore {
    fn get(&self) -> Result<Option<String>, SecretError> {
        Ok(self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone())
    }

    fn set(&self, secret: &str) -> Result<(), SecretError> {
        *self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(secret.to_string());
        Ok(())
    }

    fn delete(&self) -> Result<(), SecretError> {
        *self
            .value
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        Ok(())
    }
}

/// Normalizes user input: trims whitespace; an empty token means "remove".
pub fn normalize_token(input: Option<&str>) -> Option<String> {
    input
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_roundtrip() {
        let s = MemoryStore::default();
        assert_eq!(s.get().unwrap(), None);
        s.set("hf_x").unwrap();
        assert_eq!(s.get().unwrap().as_deref(), Some("hf_x"));
        s.delete().unwrap();
        s.delete().unwrap();
        assert_eq!(s.get().unwrap(), None);
    }

    #[test]
    fn normalizes_tokens() {
        assert_eq!(normalize_token(None), None);
        assert_eq!(normalize_token(Some("  ")), None);
        assert_eq!(normalize_token(Some(" hf_a \n")).as_deref(), Some("hf_a"));
    }

    /// Touches the real Keychain with a unique entry that is removed afterwards.
    /// Run manually: `cargo test -p nido-core keychain -- --ignored`.
    #[test]
    #[ignore = "uses the macOS Keychain"]
    fn keychain_roundtrip() {
        let account = format!("test-{}", std::process::id());
        let s = KeychainStore::new("io.github.nido.tests", &account);
        assert_eq!(s.get().unwrap(), None);
        s.set("hf_test_value").unwrap();
        assert_eq!(s.get().unwrap().as_deref(), Some("hf_test_value"));
        s.delete().unwrap();
        assert_eq!(s.get().unwrap(), None);
    }
}
