#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::float_arithmetic))]
// On Windows a release build opens no console window beside the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::process::ExitCode;

fn main() -> ExitCode {
    match desktop::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("intellect-v2: {error}");
            ExitCode::FAILURE
        }
    }
}
