use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufReader, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
};

use crate::{lock_error, log_error, SecretStore, StoreError};

/// Desktop development secret store backed by a mode 0600 JSON file.
pub struct FileSecretStore {
    path: PathBuf,
    lock: Mutex<()>,
}

impl FileSecretStore {
    /// Opens an existing private file or reserves its path for the first write.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let store = Self {
            path: path.into(),
            lock: Mutex::new(()),
        };
        store.read()?;
        Ok(store)
    }

    fn read(&self) -> Result<BTreeMap<String, String>, StoreError> {
        let metadata = match fs::symlink_metadata(&self.path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(BTreeMap::new())
            }
            Err(error) => return Err(error.into()),
        };
        if !metadata.is_file() || metadata.permissions().mode() & 0o777 != 0o600 {
            return Err(StoreError::Unavailable(
                "secret file must be a regular file with mode 0600".into(),
            ));
        }
        serde_json::from_reader(BufReader::new(File::open(&self.path)?))
            .map_err(|_| StoreError::Corrupted("invalid secret file".into()))
    }

    fn update(&self, edit: impl FnOnce(&mut BTreeMap<String, String>)) -> Result<(), StoreError> {
        let _guard = self.lock.lock().map_err(lock_error)?;
        let mut entries = self.read()?;
        edit(&mut entries);
        let parent = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let temporary = parent.join(format!(".rustnote-secrets-{}", uuid::Uuid::new_v4()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        let result = (|| {
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            serde_json::to_writer(&mut file, &entries)
                .map_err(|error| StoreError::Unavailable(error.to_string()))?;
            file.flush()?;
            file.sync_all()?;
            fs::rename(&temporary, &self.path)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temporary);
        }
        result
    }
}

impl SecretStore for FileSecretStore {
    fn get(&self, key: &str) -> Option<String> {
        self.try_get(key).unwrap_or_else(|error| {
            log_error(error);
            None
        })
    }

    fn try_get(&self, key: &str) -> Result<Option<String>, StoreError> {
        let _guard = self.lock.lock().map_err(lock_error)?;
        Ok(self.read()?.remove(key))
    }

    fn set(&self, key: &str, value: &str) -> Result<(), StoreError> {
        self.update(|entries| {
            entries.insert(key.into(), value.into());
        })
    }

    fn delete(&self, key: &str) {
        if let Err(error) = self.try_delete(key) {
            log_error(error);
        }
    }

    fn try_delete(&self, key: &str) -> Result<(), StoreError> {
        self.update(|entries| {
            entries.remove(key);
        })
    }

    fn clear(&self) {
        if let Err(error) = self.update(BTreeMap::clear) {
            log_error(error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_credentials_in_a_private_file() {
        let path = std::env::temp_dir().join(format!("rustnote-secrets-{}", uuid::Uuid::new_v4()));
        let store = FileSecretStore::open(&path).unwrap();
        store.set("account", "token").unwrap();
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let reopened = FileSecretStore::open(&path).unwrap();
        assert_eq!(reopened.get("account").as_deref(), Some("token"));
        reopened.try_delete("account").unwrap();
        assert_eq!(reopened.get("account"), None);
        fs::remove_file(path).unwrap();
    }
}
