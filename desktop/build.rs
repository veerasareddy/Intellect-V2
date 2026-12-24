#![forbid(unsafe_code)]

use std::error::Error;

/// Every command of the app: the four operations and the three transport calls of 19 §5. Declared
/// here, each has a permission of its own, and the capability file decides which the window may
/// call.
const COMMANDS: &[&str] = &[
    "system_version",
    "config_section",
    "config_save_draft",
    "config_apply",
    "subscribe",
    "unsubscribe",
    "resync",
];

fn main() -> Result<(), Box<dyn Error>> {
    let commands = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))?;
    Ok(())
}
