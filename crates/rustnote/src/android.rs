//! Entry point loaded by `android.app.NativeActivity`.
//!
//! Slint owns the activity's event loop. Everything else is shared with the
//! desktop build through [`crate::launch`].

#[unsafe(no_mangle)]
pub extern "C" fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).expect("Slint Android initialisation");
    if let Err(e) = crate::launch() {
        log::error!("rustnote stopped: {e:#}");
    }
}
