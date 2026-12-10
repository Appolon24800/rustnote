//! Desktop entry: opens a window, or renders screenshots with
//! `--screenshot <dir>`.

use std::path::PathBuf;
use std::process::ExitCode;

pub fn desktop_main() -> ExitCode {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().collect();
    if let Some(dir) = args
        .iter()
        .position(|a| a == "--screenshot")
        .and_then(|p| args.get(p + 1).cloned())
    {
        let dir = PathBuf::from(dir);
        let result = if std::env::var("RUSTNOTE_DEMO").as_deref() == Ok("1") {
            crate::preview::screenshot_live(&dir)
        } else {
            crate::preview::screenshot_all(
                &dir,
                &crate::app::preview_pages(),
                crate::app::prepare_preview,
            )
        };
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("screenshot failed: {e:#}");
                ExitCode::FAILURE
            }
        };
    }

    if let Some(dir) = args
        .iter()
        .position(|a| a == "--record")
        .and_then(|p| args.get(p + 1).cloned())
    {
        return match crate::preview::record_clips(&PathBuf::from(dir)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("record failed: {e:#}");
                ExitCode::FAILURE
            }
        };
    }

    match crate::launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rustnote: {e:#}");
            ExitCode::FAILURE
        }
    }
}
