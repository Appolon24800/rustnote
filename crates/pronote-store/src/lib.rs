//! Persistence traits.
//!
//! The Android app implements [`SecretStore`] with the Android Keystore and
//! [`Cache`] over SQLite. Both traits are object-safe so the data layer can be
//! tested in memory.

use std::collections::HashMap;
use std::sync::Mutex;

/// Key-value storage for credentials and tokens. Implementations must encrypt
/// at rest on mobile.
pub trait SecretStore: Send + Sync {
    fn get(&self, key: &str) -> Option<String>;
    /// Stores `value` under `key`, replacing any previous value.
    fn set(&self, key: &str, value: &str) -> Result<(), StoreError>;
    fn delete(&self, key: &str);
    fn clear(&self);
}

/// Errors from persistent storage.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("storage unavailable: {0}")]
    Unavailable(String),
    #[error("storage corrupted: {0}")]
    Corrupted(String),
}

/// Key-value cache with a timestamp per entry, used for server responses.
pub trait Cache: Send + Sync {
    /// Returns the stored value and the time it was written (unix seconds).
    fn get(&self, key: &str) -> Option<(String, i64)>;
    fn put(&self, key: &str, value: &str, written_at: i64) -> Result<(), StoreError>;
    fn remove(&self, key: &str);
    /// Removes entries whose key starts with `prefix`.
    fn remove_prefix(&self, prefix: &str);
    fn clear(&self) -> Result<(), StoreError>;
}

/// In-memory [`SecretStore`] for tests and previews.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Option<String> {
        self.entries.lock().unwrap().get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.entries
            .lock()
            .unwrap()
            .insert(key.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, key: &str) {
        self.entries.lock().unwrap().remove(key);
    }

    fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }
}
