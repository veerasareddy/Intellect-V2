#![forbid(unsafe_code)]

use std::error::Error;

/// Every command of the app: the operations of this build and the transport calls of 19 §5.
/// Declared here, each has a permission of its own, and the capability file decides which the
/// window may call.
const COMMANDS: &[&str] = &[
    "system_version",
    "system_status",
    "system_restart",
    "system_shutdown",
    "system_answer_stop",
    "owner_create",
    "owner_confirm_recovery_code",
    "owner_set_password",
    "owner_recover",
    "owner_new_recovery_code",
    "owner_finish_setup",
    "session_login",
    "session_logout",
    "config_schema",
    "config_section",
    "config_save_draft",
    "config_validate",
    "config_apply",
    "config_rollback",
    "config_versions",
    "config_export",
    "config_import",
    "mode_get",
    "mode_set_dry_run",
    "mode_set_kill_switch",
    "safety_state",
    "safety_resume",
    "market_quotes",
    "market_expiries",
    "market_chain",
    "market_bars",
    "market_feed_health",
    "market_history_readiness",
    "market_intelligence",
    "market_strikes",
    "market_context",
    "tracking_market_context",
    "studio_catalogue",
    "studio_definitions",
    "studio_templates",
    "studio_definition",
    "studio_create",
    "studio_duplicate",
    "studio_save_draft",
    "studio_rename",
    "studio_discard_draft",
    "studio_validate",
    "studio_pause",
    "studio_resume",
    "studio_archive_impact",
    "studio_archive",
    "studio_restore",
    "player_sessions",
    "player_control",
    "subscribe",
    "unsubscribe",
    "resync",
    "heartbeat",
];

fn main() -> Result<(), Box<dyn Error>> {
    let commands = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(commands))?;
    Ok(())
}
