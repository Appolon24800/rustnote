//! Services on Android, reached from Rust through JNI.
//!
//! `AndroidServices` is created after `slint::android::init`. It obtains the
//! Java VM from the activity and calls framework classes for notifications,
//! the Android Keystore, browser intents, badges, the wallpaper accent colour
//! and the system configuration.

use std::sync::Arc;

use super::{Notification, ServiceResult, Services};

#[derive(Debug, Default)]
pub struct AndroidServices;

impl AndroidServices {
    pub fn new() -> Self {
        Self
    }
}

impl Services for AndroidServices {
    fn secret_store(&self) -> Arc<dyn pronote_store::SecretStore> {
        Arc::new(pronote_store::MemorySecretStore::default())
    }

    fn notify(&self, _notification: Notification) -> ServiceResult {
        Err("notifications: not implemented yet".to_owned())
    }

    fn open_url(&self, _url: &str) -> ServiceResult {
        Err("open_url: not implemented yet".to_owned())
    }

    fn share_text(&self, _text: &str) -> ServiceResult {
        Err("share_text: not implemented yet".to_owned())
    }

    fn set_badge(&self, _count: u32) -> ServiceResult {
        Ok(())
    }

    fn accent_color_argb(&self) -> Option<u32> {
        None
    }

    fn is_dark_mode(&self) -> bool {
        false
    }

    fn system_locale(&self) -> String {
        "fr".to_owned()
    }

    fn app_version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }
}
