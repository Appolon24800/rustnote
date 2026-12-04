use std::{path::Path, sync::Mutex, time::Duration};

use rusqlite::{params, Connection, OptionalExtension};

use crate::{lock_error, log_error, Cache, StoreError};

const SCHEMA_VERSION: i64 = 1;

/// SQLite cache using one connection and write-ahead logging for on-disk databases.
pub struct SqliteCache {
    connection: Mutex<Connection>,
}

impl SqliteCache {
    /// Opens or creates a cache, applying any pending schema migrations.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StoreError> {
        Self::configure(Connection::open(path)?)
    }

    /// Creates a cache with the same schema for the life of this process.
    pub fn in_memory() -> Result<Self, StoreError> {
        Self::configure(Connection::open_in_memory()?)
    }

    fn configure(mut connection: Connection) -> Result<Self, StoreError> {
        connection.busy_timeout(Duration::from_secs(5))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version =
            transaction.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
        match version {
            0 => {
                transaction.execute_batch(
                    "CREATE TABLE cache (
                        key TEXT PRIMARY KEY NOT NULL,
                        value TEXT NOT NULL,
                        written_at INTEGER NOT NULL
                    ) WITHOUT ROWID;",
                )?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            _ => {
                return Err(StoreError::Corrupted(format!(
                    "unsupported cache schema {version}"
                )))
            }
        }
        transaction.commit()?;
        Ok(Self {
            connection: Mutex::new(connection),
        })
    }

    fn execute(&self, sql: &str, params: impl rusqlite::Params) -> Result<(), StoreError> {
        self.connection
            .lock()
            .map_err(lock_error)?
            .execute(sql, params)?;
        Ok(())
    }
}

impl Cache for SqliteCache {
    fn get(&self, key: &str) -> Option<(String, i64)> {
        self.try_get(key).unwrap_or_else(|error| {
            log_error(error);
            None
        })
    }

    fn try_get(&self, key: &str) -> Result<Option<(String, i64)>, StoreError> {
        Ok(self
            .connection
            .lock()
            .map_err(lock_error)?
            .query_row(
                "SELECT value, written_at FROM cache WHERE key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    fn put(&self, key: &str, value: &str, written_at: i64) -> Result<(), StoreError> {
        self.execute(
            "INSERT INTO cache(key, value, written_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value, written_at = excluded.written_at",
            params![key, value, written_at],
        )
    }

    fn remove(&self, key: &str) {
        if let Err(error) = self.execute("DELETE FROM cache WHERE key = ?1", [key]) {
            log_error(error);
        }
    }

    fn remove_prefix(&self, prefix: &str) {
        if let Err(error) = self.try_remove_prefix(prefix) {
            log_error(error);
        }
    }

    fn try_remove_prefix(&self, prefix: &str) -> Result<(), StoreError> {
        self.execute(
            "DELETE FROM cache WHERE instr(key, ?1) = 1 OR ?1 = ''",
            [prefix],
        )
    }

    fn clear(&self) -> Result<(), StoreError> {
        self.execute("DELETE FROM cache", [])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, time::SystemTime};

    #[test]
    fn migrates_persists_and_removes_literal_prefixes() {
        let path = std::env::temp_dir().join(format!(
            "rustnote-sqlite-{}-{}.db",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let cache = SqliteCache::open(&path).unwrap();
        assert_eq!(
            cache
                .connection
                .lock()
                .unwrap()
                .pragma_query_value(None, "journal_mode", |row| row.get::<_, String>(0))
                .unwrap(),
            "wal"
        );
        cache.put("x%/a", "old", 20).unwrap();
        cache.put("x%/a", "new", 30).unwrap();
        cache.put("xx/a", "other", 40).unwrap();
        drop(cache);
        let cache = SqliteCache::open(&path).unwrap();
        assert_eq!(cache.get("x%/a"), Some(("new".into(), 30)));
        cache.try_remove_prefix("x%/").unwrap();
        assert_eq!(cache.get("x%/a"), None);
        assert!(cache.get("xx/a").is_some());
        cache.remove("xx/a");
        assert_eq!(cache.get("xx/a"), None);
        cache.clear().unwrap();
        drop(cache);
        fs::remove_file(path).unwrap();
    }
}
