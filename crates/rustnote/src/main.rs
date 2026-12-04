//! Desktop entry point.
//!
//! Without arguments the app opens a window. With `--screenshot <dir>` it
//! renders every page headlessly into PNG files and exits; see
//! [`rustnote::preview`].

#[cfg(not(target_os = "android"))]
fn main() -> std::process::ExitCode {
    rustnote::desktop::desktop_main()
}

// Android loads the library target through `android_main`. The binary target
// exists so that workspace-wide commands stay uniform.
#[cfg(target_os = "android")]
fn main() {}
