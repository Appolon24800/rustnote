//! Storage interfaces and implementations for cached data and credentials.

#[cfg(all(unix, not(target_os = "android")))]
mod file;
mod sqlite;

#[cfg(all(unix, not(target_os = "android")))]
pub use file::FileSecretStore;
pub use sqlite::SqliteCache;

use std::collections::HashMap;
use std::sync::Mutex;

/// Stores credentials and tokens. The platform supplies encrypted storage on mobile.
pub trait SecretStore: Send + Sync {
    /// Reads the value for a key.
    fn get(&self, key: &str) -> Option<String>;
    /// Stores a value under a key.
    fn set(&self, key: &str, value: &str) -> Result<(), StoreError>;
    /// Removes the value for a key.
    fn delete(&self, key: &str);
    /// Removes every value.
    fn clear(&self);
    /// Reads a value and reports storage errors when the implementation can distinguish them.
    fn try_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self.get(key))
    }
    /// Removes a value and reports storage errors when available.
    fn try_delete(&self, key: &str) -> Result<(), StoreError> {
        self.delete(key);
        Ok(())
    }
}

/// Errors from persistent storage.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The backing store could not complete the operation.
    #[error("storage unavailable: {0}")]
    Unavailable(String),
    /// The stored data or its schema could not be read.
    #[error("storage corrupted: {0}")]
    Corrupted(String),
    /// An SQLite operation failed.
    #[error("SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// A filesystem operation failed.
    #[error("file storage: {0}")]
    Io(#[from] std::io::Error),
}

/// Key-value cache whose timestamps are Unix seconds.
pub trait Cache: Send + Sync {
    /// Returns the stored value and its write time.
    fn get(&self, key: &str) -> Option<(String, i64)>;
    /// Replaces a single entry.
    fn put(&self, key: &str, value: &str, written_at: i64) -> Result<(), StoreError>;
    /// Removes a single entry.
    fn remove(&self, key: &str);
    /// Removes entries whose keys start with the literal prefix.
    fn remove_prefix(&self, prefix: &str);
    /// Removes every entry.
    fn clear(&self) -> Result<(), StoreError>;
    /// Runs a short transaction with exclusive write access across connections.
    /// Returning false rolls back; the callback must not re-enter the cache.
    fn transaction(
        &self,
        edit: &mut dyn FnMut(&dyn CacheTransaction) -> Result<bool, StoreError>,
    ) -> Result<(), StoreError>;
    /// Reads an entry and reports storage errors when the implementation can distinguish them.
    fn try_get(&self, key: &str) -> Result<Option<(String, i64)>, StoreError> {
        Ok(self.get(key))
    }
    /// Removes entries with this prefix and reports storage errors when available.
    fn try_remove_prefix(&self, prefix: &str) -> Result<(), StoreError> {
        self.remove_prefix(prefix);
        Ok(())
    }
}

/// Operations available inside a cache transaction.
pub trait CacheTransaction {
    /// Reads the current value and write time.
    fn get(&self, key: &str) -> Result<Option<(String, i64)>, StoreError>;
    /// Replaces a single entry.
    fn put(&self, key: &str, value: &str, written_at: i64) -> Result<(), StoreError>;
    /// Removes entries matching a literal key prefix.
    fn remove_prefix(&self, prefix: &str) -> Result<(), StoreError>;
    /// Keeps at most `limit` recent entries newer than `oldest` in this partition.
    fn retain_recent(&self, prefix: &str, oldest: i64, limit: u32) -> Result<(), StoreError>;
}

/// In-memory secret store for tests and previews.
#[derive(Default)]
pub struct MemorySecretStore {
    entries: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, key: &str) -> Option<String> {
        self.entries.lock().ok()?.get(key).cloned()
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.entries
            .lock()
            .map_err(lock_error)?
            .insert(key.into(), value.into());
        Ok(())
    }

    fn delete(&self, key: &str) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.remove(key);
        }
    }

    fn clear(&self) {
        if let Ok(mut entries) = self.entries.lock() {
            entries.clear();
        }
    }
}

fn lock_error<T>(_: std::sync::PoisonError<T>) -> StoreError {
    StoreError::Unavailable("storage lock poisoned".into())
}

fn log_error(error: StoreError) {
    log::warn!("{error}");
}
