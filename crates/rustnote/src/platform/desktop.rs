//! Services on desktop systems: development, previews and tests.
//!
//! Secrets stay in memory. The desktop build is a development tool, not a
//! supported product.

use std::sync::Arc;

use pronote_store::MemorySecretStore;

use super::{Notification, ServiceResult, Services};

pub struct DesktopServices {
    secrets: Arc<MemorySecretStore>,
    dark: bool,
}

impl DesktopServices {
    pub fn new() -> Self {
        Self {
            secrets: Arc::new(MemorySecretStore::default()),
            dark: std::env::var("RUSTNOTE_DARK").is_ok_and(|v| v != "0"),
        }
    }
}

impl Services for DesktopServices {
    fn secret_store(&self) -> Arc<dyn pronote_store::SecretStore> {
        self.secrets.clone()
    }

    fn notify(&self, notification: Notification) -> ServiceResult {
        log::info!(
            "notification [{}] {}: {}",
            notification.channel,
            notification.title,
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
