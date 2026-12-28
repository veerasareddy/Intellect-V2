// Which saved settings the SIMULATED engine does not read yet. The page must not say a setting is in force when nothing reads it, so a change to
// one of these is reported as saved only. The real engine reads all of them (spec 18). A test keeps this list true: every other setting
// has a reader in the engine or the projector, and none of these has.
export const NOT_READ_YET: ReadonlySet<string> = new Set([
  'venue.ibkr.client_id_base', 'venue.{venue}.ack_timeout_ms', 'protection.replace_gap_max_ms', 'order.unknown_escalate_s', 'order.unknown_min_settle_s', 'venue.reconcile_interval_s',
  'instrument.{instrument}.strike_window', 'instrument.{instrument}.default_target_pct', 'md.history.max_parallel', 'md.history.max_attempts', 'md.history.switch_alert_s', 'md.history.topup_interval_min', 'md.history.entry_gate_coverage_pct',
  'market.option_bar_sessions', 'market.boot_fresh_underlying_s', 'spread.fill_timeout_s', 'spread.reprice_attempts', 'expiry.liquidation_offset_min', 'expiry.pin_warning_points', 'expiry.settlement_report_timeout_h',
  'spread.leg_exposure_owner_window_s', 'spread.gamma_shield_minutes', 'spread.breach_warn_strikes', 'spread.breach_auto_close', 'spread.close_price_tolerance_ticks', 'wealth.seed_floor_enabled', 'wealth.weekly_roll_day',
  'risk.budget_summary_max_age_s', 'risk.budget_lease_ttl_s', 'trade.cancel_entry_remainder_on_flat', 'alerts.templates.locale', 'alerts.rate.normal_per_minute', 'alerts.rate.critical_per_minute',
  'alerts.dedup.normal_window_seconds', 'alerts.critical.escalation_delay_seconds', 'alerts.provider.timeout_ms', 'alerts.in_app.retention_days', 'alerts.critical.ack_required', 'alerts.in_app.show_risk_feed',
  'alerts.email.smtp_host', 'alerts.email.smtp_port', 'entry.marketable_unfilled_alert_ms', 'mode.auto_dry_run_after_live_trade', 'mode.manual_route.paper', 'mode.operating_mode',
  'updates.channel', 'updates.auto_apply', 'backups.daily_time_et', 'backups.keep', 'telemetry.crash_reports', 'owner.display_name', 'owner.session_hours', 'owner.timezone',
])
