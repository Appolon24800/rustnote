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
        let shots = rustnote::app::preview_pages();
        return match rustnote::preview::screenshot_all(&dir, &shots, rustnote::app::prepare_preview) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("screenshot failed: {e:#}");
                ExitCode::FAILURE
            }
        };
    }

    match rustnote::launch() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rustnote: {e:#}");
            ExitCode::FAILURE
        }
    }
}
