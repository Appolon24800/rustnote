use std::{path::Path, sync::Mutex, time::Duration};

use rusqlite::{params, Connection, OptionalExtension};

use crate::{lock_error, log_error, Cache, CacheTransaction, StoreError};

const SCHEMA_VERSION: i64 = 2;
const UPSERT: &str = "INSERT INTO cache(key, value, written_at) VALUES (?1, ?2, ?3)
                      ON CONFLICT(key) DO UPDATE SET value = excluded.value, written_at = excluded.written_at";
const REMOVE_PREFIX: &str = "DELETE FROM cache WHERE instr(key, ?1) = 1 OR ?1 = ''";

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
        // Old cache entries could contain calendar credentials. Zero deleted cells.
        connection.pragma_update(None, "secure_delete", "ON")?;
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
            1 => {
                transaction.execute("DELETE FROM cache WHERE instr(key, 'account/') = 1", [])?;
                transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            }
            SCHEMA_VERSION => {}
            _ => {
                return Err(StoreError::Corrupted(format!(
                    "unsupported cache schema {version}"
                )))
            }
        }
        transaction.prepare("SELECT key, value, written_at FROM cache LIMIT 0")?;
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
        self.execute(UPSERT, params![key, value, written_at])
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
        self.execute(REMOVE_PREFIX, [prefix])
    }

    fn clear(&self) -> Result<(), StoreError> {
        self.execute("DELETE FROM cache", [])
    }

    fn transaction(
        &self,
        edit: &mut dyn FnMut(&dyn CacheTransaction) -> Result<bool, StoreError>,
    ) -> Result<(), StoreError> {
        let mut connection = self.connection.lock().map_err(lock_error)?;
        let transaction =
            connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        if edit(&transaction)? {
            transaction.commit()?;
        }
        Ok(())
    }
}

impl CacheTransaction for rusqlite::Transaction<'_> {
    fn get(&self, key: &str) -> Result<Option<(String, i64)>, StoreError> {
        Ok(self
            .query_row(
                "SELECT value, written_at FROM cache WHERE key = ?1",
                [key],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?)
    }

    fn put(&self, key: &str, value: &str, written_at: i64) -> Result<(), StoreError> {
        self.execute(UPSERT, params![key, value, written_at])?;
        Ok(())
    }

    fn remove_prefix(&self, prefix: &str) -> Result<(), StoreError> {
        self.execute(REMOVE_PREFIX, [prefix])?;
        Ok(())
    }

    fn retain_recent(&self, prefix: &str, oldest: i64, limit: u32) -> Result<(), StoreError> {
        self.execute(
            "DELETE FROM cache WHERE key IN (
                 SELECT key FROM cache WHERE instr(key, ?1) = 1 AND written_at < ?2
                 UNION
                 SELECT key FROM (
                     SELECT key FROM cache WHERE instr(key, ?1) = 1
                     ORDER BY written_at DESC, key LIMIT -1 OFFSET ?3
                 )
             )",
            params![prefix, oldest, limit],
        )?;
        Ok(())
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

    #[test]
    fn discards_legacy_payloads_but_preserves_account_metadata() {
        let connection = Connection::open_in_memory().unwrap();
        connection.execute_batch(
            "CREATE TABLE cache(key TEXT PRIMARY KEY NOT NULL, value TEXT NOT NULL, written_at INTEGER NOT NULL);
             PRAGMA user_version=1;
             INSERT INTO cache VALUES
               ('accounts/v1', '{}', 0),
               ('account/old/child/0/home', 'sibling data', 0),
               ('account/old/child/0/sync/v1', 'legacy snapshot', 0),
               ('account/old/ical', 'old calendar bearer', 0);"
        ).unwrap();
        let cache = SqliteCache::configure(connection).unwrap();
        assert_eq!(cache.get("accounts/v1"), Some(("{}".into(), 0)));
        assert!(cache.get("account/old/child/0/home").is_none());
        assert!(cache.get("account/old/child/0/sync/v1").is_none());
        assert!(cache.get("account/old/ical").is_none());
    }

    #[test]
    fn prunes_history_and_rolls_back_related_invalidations_together() {
        let cache = SqliteCache::in_memory().unwrap();
        for (key, timestamp) in [
            ("metadata/keep", 0),
            ("data/expired", 0),
            ("data/trailing", 80),
            ("data/current", 90),
            ("data/new", 91),
        ] {
            cache.put(key, "value", timestamp).unwrap();
        }
        cache
            .transaction(&mut |tx| {
                tx.retain_recent("data/", 50, 2)?;
                Ok(true)
            })
            .unwrap();
        assert!(cache.get("data/expired").is_none());
        assert!(cache.get("data/trailing").is_none());
        assert!(cache.get("metadata/keep").is_some());
        cache
            .transaction(&mut |tx| {
                tx.remove_prefix("data/current")?;
                tx.remove_prefix("data/new")?;
                Ok(false)
            })
            .unwrap();
        assert!(cache.get("data/current").is_some());
        assert!(cache.get("data/new").is_some());
    }
}
