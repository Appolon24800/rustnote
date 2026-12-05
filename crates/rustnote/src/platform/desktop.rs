//! Services on desktop systems: development, previews and tests.
//!
//! Accounts and their data stay in the state directory, as `pronote-cli`
//! keeps them, so a desktop build restarts with what it had and can exercise
//! the same stores as Android. `RUSTNOTE_STATE` names another directory.
//! The desktop build is a development tool, not a supported product.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use pronote_store::{
    Cache, FileSecretStore, MemorySecretStore, SecretStore, SqliteCache, StoreError,
};

use super::{Notification, ServiceResult, Services};

pub struct DesktopServices {
    state: Option<PathBuf>,
    secrets: OnceLock<Arc<dyn SecretStore>>,
    cache: OnceLock<Result<Arc<SqliteCache>, StoreError>>,
    dark: bool,
}

impl DesktopServices {
    pub fn new() -> Self {
        Self {
            state: std::env::var_os("RUSTNOTE_STATE")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
                .or_else(default_state_directory),
            secrets: OnceLock::new(),
            cache: OnceLock::new(),
            dark: std::env::var("RUSTNOTE_DARK").is_ok_and(|v| v != "0"),
        }
    }

    fn state(&self) -> Option<&std::path::Path> {
        let state = self.state.as_deref()?;
        std::fs::create_dir_all(state)
            .inspect_err(|error| log::warn!("state directory {}: {error}", state.display()))
            .ok()?;
        Some(state)
    }
}

impl Default for DesktopServices {
    fn default() -> Self {
        Self::new()
    }
}

impl Services for DesktopServices {
    fn secret_store(&self) -> Arc<dyn SecretStore> {
        self.secrets
            .get_or_init(|| {
                let file = self
                    .state()
                    .map(|state| FileSecretStore::open(state.join("credentials.json")))
                    .unwrap_or_else(|| {
                        Err(StoreError::Unavailable(
                            "no state directory for the credentials".to_owned(),
                        ))
                    });
                match file {
                    Ok(store) => Arc::new(store),
                    Err(error) => {
                        log::warn!("secrets stay in memory: {error}");
                        Arc::new(MemorySecretStore::default())
                    }
                }
            })
            .clone()
    }

    fn cache(&self) -> Result<Arc<dyn Cache>, StoreError> {
        let opened = self.cache.get_or_init(|| {
            let path = self
                .state()
                .map(|state| state.join("cache.sqlite3"))
                .ok_or_else(|| {
                    StoreError::Unavailable("no state directory for the cache".to_owned())
                })?;
            SqliteCache::open(path).map(Arc::new)
        });
        opened
            .as_ref()
            .map(|cache| Arc::clone(cache) as Arc<dyn Cache>)
            .map_err(|error| StoreError::Unavailable(error.to_string()))
    }

    fn notify(&self, notification: Notification) -> ServiceResult {
        log::info!(
            "notification [{}] {}{}: {}",
            notification.channel.id(),
            notification.title,
            notification
                .subtext
                .as_deref()
                .map_or_else(String::new, |subtext| format!(" ({subtext})")),
            notification.body
        );
        Ok(())
    }

    fn open_url(&self, url: &str) -> ServiceResult {
        std::process::Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn share_text(&self, text: &str) -> ServiceResult {
        log::info!("share: {text}");
        Ok(())
    }

    fn set_badge(&self, count: u32) -> ServiceResult {
        log::debug!("badge: {count}");
        Ok(())
    }

    fn accent_color_argb(&self) -> Option<u32> {
        std::env::var("RUSTNOTE_ACCENT")
            .ok()
            .and_then(|v| u32::from_str_radix(v.trim_start_matches('#'), 16).ok())
    }

    fn is_dark_mode(&self) -> bool {
        self.dark
    }

    fn system_locale(&self) -> String {
        std::env::var("LANG").unwrap_or_else(|_| "fr".to_owned())
    }

    fn app_version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}

/// `XDG_STATE_HOME/rustnote`, else `~/.local/state/rustnote`.
fn default_state_directory() -> Option<PathBuf> {
    if let Some(state) = std::env::var_os("XDG_STATE_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(state).join("rustnote"));
    }
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state/rustnote"))
}
