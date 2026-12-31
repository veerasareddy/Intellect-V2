//! Every setting of the manifest changes what the engine does. The owner changes it while the engine
//! runs, and then an answer of the engine is another one.
//!
//! Until a broker is connected the owner's own engine has no market data, and a day is played with
//! the shipped settings (33 §5). So here the market of a played day gets the settings of the
//! owner's engine.

use super::*;
use crate::config_authority::tests::{body_with, foreign};
use crate::engine::tests::{clock, command, in_force_of};
use intellect_core::config::{Activation, MANIFEST, Shipped, ValueType};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use storage::journal::{CHECKPOINT_THRESHOLD, JournalWriter};
use storage::read::Reader;

/// M0 brought the first one for its page, and M2 deletes the backups that are too many. The
/// RiskAuthority reads the others, and `trading::risk` shows the effect of each.
const NOT_YET: [&str; 13] = [
    "backups.keep",
    "risk.per_trade_risk_pct",
    "risk.capital_cap",
    "risk.size_on_full_premium",
    "risk.max_position_cost_pct",
    "risk.intent_ttl_ms",
    "risk.max_daily_loss_owner",
    "risk.max_daily_loss_account",
    "risk.max_open_positions",
    "risk.max_qty_per_contract",
    "risk.max_orders_per_second",
    "risk.fat_finger_pct",
    "venue.{venue}.account_summary_max_age_s",
];

/// It is a value of a strategy and never one of a version of the settings. Until there are
/// strategies the shipped one counts for all of them.
const OF_A_STRATEGY: &str = "lane.{lane}.vog.min_bars";

/// The simulated broker of a played day has them from the settings in force. What they do shows
/// `t_cfg_002_the_settings_of_the_simulator_move_the_moment_and_the_price_of_a_fill`.
const OF_THE_SIMULATOR: [&str; 2] = ["sim.latency_ms", "sim.slippage_ticks"];

/// The stop ladder, the shields and the window before the close read them (M1-31, M1-32, M1-34). The
/// tests in `trading` show what each of them does. How long the check of an order is good for shows
/// `t_api_029_a_check_shows_every_figure_and_changes_nothing`, when a write counts as failed
/// `t_cfg_002_the_limit_of_a_hung_write_is_the_one_that_is_in_force`, and what becomes of the rest
/// of an entry once its trade is flat the scenario test
/// `t_fsm_137_once_the_trade_is_flat_the_rest_of_its_entry_is_cancelled`.
const OF_A_TRADE: [&str; 23] = [
    "journal.hang_limit_ms",
    "manual.preflight_token_ttl_s",
    "trade.cancel_entry_remainder_on_flat",
    "expiry.liquidation_offset_min",
    "shield.{shield}.hard_stop_pct",
    "shield.{shield}.time_stop_minutes",
    "shield.{shield}.time_stop_trail_pct",
    "shield.{shield}.time_stop_negative_trail_pct",
    "shield.{shield}.time_stop_extension_minutes",
    "shield.{shield}.extension_loss_enabled",
    "shield.{shield}.extension_loss_pct",
    "shield.{shield}.soft_stop_enabled",
    "shield.{shield}.soft_stop_pct",
    "shield.{shield}.soft_stop_modify_pct",
    "shield.{shield}.max_hold_minutes",
    "shield.{shield}.max_hold_action",
    "shield.{shield}.max_hold_custom_pct",
    "shield.{shield}.stale_sell_enabled",
    "shield.{shield}.stale_sell_gap_pct",
    "shield.fresh_bid_max_age_s",
    "ladder.ticks_below_bid",
    "ladder.rung_interval_ms",
    "ladder.reprices",
];

/// The settings of a scanner and of a strategy stand in its versions, and no version of the
/// settings holds one. Each has the test that shows what it does to a signal, a size or an order.
/// Whether that test begins at the setting is for the reader of a change: nothing here can tell.
const OF_A_DEFINITION: [(&str, &str); 35] = [
    ("lane.{lane}.max_concurrent", OF_AN_ENTRY),
    ("lane.{lane}.wealth_plan", OF_AN_ENTRY),
    ("lane.{lane}.per_trade_risk_pct", OF_AN_ENTRY),
    (
        "scanner.{scanner}.enabled",
        "t_fsm_196_t_fsm_197_a_pause_ends_the_evaluation_and_a_resume_begins_it_again",
    ),
    (
        "scanner.{scanner}.instrument",
        "a_scanner_of_another_instrument_reads_and_names_that_one",
    ),
    (
        "scanner.{scanner}.direction",
        "t_sig_003_a_scanner_fires_on_its_own_side_only",
    ),
    (
        "scanner.{scanner}.cooldown_seconds",
        "t_sig_003_the_cooldown_is_kept_for_each_contract_and_is_read",
    ),
    (
        "scanner.{scanner}.conditions",
        "t_sig_010_a_scanner_says_what_it_judged_and_what_did_not_hold",
    ),
    ("oss.{scanner}.price_min", OF_A_BAND),
    ("oss.{scanner}.price_max", OF_A_BAND),
    ("oss.{scanner}.delta_min", OF_A_BAND),
    ("oss.{scanner}.delta_max", OF_A_BAND),
    (
        "lane.{lane}.enabled",
        "t_stu_015_a_proposal_that_waited_is_refused_after_an_archive_a_pause_or_an_edit",
    ),
    (
        "lane.{lane}.scanner_ids",
        "t_fsm_002_each_strategy_that_lists_the_scanner_hears_the_signal",
    ),
    (
        "lane.{lane}.direction",
        "t_fsm_002_each_strategy_that_lists_the_scanner_hears_the_signal",
    ),
    (
        "lane.{lane}.only_if.{side}",
        "t_sig_014_a_signal_is_judged_by_the_rules_of_its_own_side",
    ),
    (
        "lane.{lane}.confirm",
        "t_sig_009_a_refused_strike_names_every_condition_with_what_it_gave",
    ),
    (
        "lane.{lane}.vog.bypass",
        "t_sig_008_a_bypass_lets_missing_data_go_on_and_never_a_condition_that_fails",
    ),
    ("lane.{lane}.vog.min_bars", OF_THE_DATA_RULES),
    ("lane.{lane}.vog.max_last_bar_age_min", OF_THE_DATA_RULES),
    ("lane.{lane}.vog.fresh_bars", OF_THE_DATA_RULES),
    (
        "lane.{lane}.vog.no_go_cooldown_s",
        "t_sig_009_after_a_no_go_the_strike_waits_for_the_pause",
    ),
    (
        "lane.{lane}.target_delta",
        "t_sig_005_the_strike_of_the_side_with_the_nearest_delta_is_taken",
    ),
    (
        "lane.{lane}.strike_from_signal",
        "t_sig_005_the_strike_of_the_signal_is_taken_as_it_is",
    ),
    ("lane.{lane}.entry_price_basis", OF_THE_PRICE),
    ("lane.{lane}.entry_discount_pct", OF_THE_PRICE),
    (
        "lane.{lane}.order_timeout_s",
        "t_fsm_371_an_entry_of_a_strategy_is_cancelled_when_its_time_is_over",
    ),
    ("lane.{lane}.target_pct", OF_THE_TARGET),
    (
        "lane.{lane}.target_pct_by_instrument.{instrument}",
        OF_THE_TARGET,
    ),
    ("lane.{lane}.target_pct_by_vix.{bucket}", OF_THE_TARGET),
    (
        "lane.{lane}.shield",
        "t_fsm_058_a_trade_has_the_shield_that_its_strategy_names",
    ),
    ("lane.{lane}.trade_windows", OF_THE_WINDOWS),
    ("lane.{lane}.time_zone", OF_THE_WINDOWS),
    (
        "lane.{lane}.cooldown_minutes",
        "t_sig_013_a_strategy_cools_for_its_minutes_after_a_trade",
    ),
    (
        "lane.{lane}.hold_to_cash_settlement",
        "the_window_leaves_what_a_strategy_holds_to_settlement",
    ),
];
const OF_A_BAND: &str = "t_sig_003_both_ends_of_the_premium_band_and_of_the_delta_range_are_inside";
const OF_THE_DATA_RULES: &str = "t_sig_007_each_data_rule_has_the_number_of_the_strategy";
const OF_THE_PRICE: &str =
    "the_entry_is_priced_from_the_quote_that_the_strategy_names_and_put_on_the_step_below";
const OF_THE_TARGET: &str = "t_sig_017_the_first_place_with_a_value_gives_the_target";
const OF_AN_ENTRY: &str = "the_plan_the_share_and_the_number_of_trades_are_those_of_the_definition";
const OF_THE_WINDOWS: &str =
    "t_areq_032_a_window_includes_its_start_and_excludes_its_end_in_its_own_zone";

/// Those that have nothing to do with the market.
const NOT_OF_THE_MARKET: [&str; 4] = [
    "manual.preflight_token_ttl_s",
    "owner.session_hours",
    "studio.max_conditions_per_scanner",
    "studio.max_group_depth",
];

const HOUR: i64 = 3_600;

/// The engine of the owner, and a day that is played with the settings that it has in force.
struct Both {
    owner: Engine,
    day: Engine,
    clock: Arc<VirtualClock>,
    /// The data directories, which go after the engines.
    _temps: [Temp; 2],
}

impl Both {
    /// `earlier` is what the owner changed before the last start.
    fn new(test: &str, day: &'static str, earlier: Option<&Value>) -> Self {
        let temp = Temp::new(test);
        if let Some(values) = earlier {
            change(&normal(&temp, 7, clock()).unwrap(), values);
        }
        Self::on(temp, test, day)
    }

    /// The same on the data directory of an owner.
    fn on(temp: Temp, test: &str, day: &'static str) -> Self {
        let clock = clock();
        let owner = normal(&temp, 7, clock.clone()).unwrap();
        // A run takes some of the settings when it begins, so it begins once more with these.
        let (run, _, journal) = prepared(test, day);
        let of_day = Temp::new(&format!("{test}-day"));
        let played = loaded(day, &of_day, clock.clone());
        let in_force = in_force_of(&owner);
        in_the_market(&played, move |market| {
            market.in_force = in_force;
            market.load(run, Store::new().0, journal);
            market.drive(Drive::Play);
        });
        Self {
            owner,
            day: played,
            clock,
            _temps: [temp, of_day],
        }
    }

    /// The day is played up to so many seconds after its first moment.
    fn play_to(&self, second: i64) {
        let gone = second * SECOND;
        self.clock.set(TsNs(NOW + gone), MonoNs(5 + gone));
    }
}

/// What one place that reads a setting makes of it.
struct Effect {
    id: &'static str,
    /// The value that the owner sets.
    value: Value,
    /// When it is looked at, in seconds after the first moment of the day.
    second: i64,
    seen: fn(&Engine) -> Value,
    /// With the shipped value, and with that of the owner.
    is: Value,
}

/// Each place that reads a setting has a line here.
fn effects() -> Vec<Effect> {
    let mut effects = Vec::new();
    let mut effect = |id, value: Value, second, seen, is| {
        effects.push(Effect {
            id,
            value,
            second,
            seen,
            is,
        });
    };
    // The options are quiet for four seconds, and the instrument for twelve.
    let (id, age) = ("md.exec_quote_max_age_ms", json!(15_000));
    effect(id, age, 12, implied, json!([null, "5991.00"]));
    // Ten of eleven histories are complete.
    let (id, share) = ("md.history.entry_gate_coverage_pct", json!("90.00"));
    effect(id, share.clone(), 12, entries_open, json!([false, true]));
    effect(id, share, 12, gate_shown, json!(["1.00", "0.90"]));
    let (id, late) = ("market.feed_stale_s", json!(60));
    effect(id, late.clone(), 30, quality, json!(["STALE", "LIVE"]));
    effect(id, late, 30, history, json!(["GAPPED", "LISTED_LATE"]));
    let (id, lost) = ("market.feed_down_s", json!(300));
    effect(id, lost, 80, quality, json!(["DOWN", "STALE"]));
    let (id, sessions) = ("market.option_bar_sessions", json!(1));
    effect(id, sessions.clone(), 12, bars_kept, json!([2, 1]));
    effect(id, sessions, 12, sessions_shown, json!([10, 1]));
    let (id, hours) = ("owner.session_hours", json!(24));
    let is = json!(["NOT_LOGGED_IN", null]);
    effect(id, hours, 13 * HOUR, refused, is);
    // The draft holds two conditions, and one of them stands in a group of its own.
    let (id, most) = ("studio.max_conditions_per_scanner", json!(1));
    effect(id, most, 0, checked, json!(["VALIDATED", "REJECTED"]));
    let (id, levels) = ("studio.max_group_depth", json!(1));
    effect(id, levels, 0, checked, json!(["VALIDATED", "REJECTED"]));
    effects
}

/// The last message comes in the eighth second. Ten calls have the bars of the two days before
/// without a hole, 5990C has a bar at the beginning of ten sessions and one in the last of them,
/// and 5990P has none.
fn a_day() -> &'static str {
    let whole: Vec<_> = (0..10)
        .map(|step| format!("{}C", 6_000 + 5 * step))
        .collect();
    let mut lines = format!(
        "@09:29\n00 connected\n00 chain 5990C 5990P {}\n00 SPX 5990\n00 VIX 16",
        whole.join(" ")
    );
    let options = whole.iter().map(|option| (option.as_str(), 2, None));
    for (option, before, one) in options.chain([("5990C", 14, Some(1))]) {
        for (time_frame, all) in [("2m", 195), ("5m", 78), ("15m", 26)] {
            let bars = vec!["5.00/5.00/5.00/5.00"; one.unwrap_or(all)].join(" ");
            lines += &format!("\n00 bars {option} {time_frame} MID -14/09:30 0/09:29");
            lines += &format!("\n- -{before}/09:30 {bars}\n- -1/09:30 {bars}");
        }
    }
    lines += "\n08 5990C 4.00x1 4.20x1\n08 5990P 3.00x1 3.20x1";
    for option in &whole {
        lines += &format!("\n08 {option} 1.00x1 1.10x1");
    }
    day(&lines)
}

fn asked(engine: &Engine, op: &str, request: Value) -> Value {
    send(engine, &call(op, request))
}

fn of_spx(engine: &Engine, op: &str) -> Value {
    asked(engine, op, json!({"symbol": "SPX"}))
}

fn readiness(engine: &Engine) -> Value {
    asked(engine, "market.history_readiness", json!({}))["instruments"][0].take()
}

fn implied(engine: &Engine) -> Value {
    let request = json!({"symbols": ["SPX"]});
    asked(engine, "market.quotes", request)["quotes"][0]["implied"].take()
}

fn entries_open(engine: &Engine) -> Value {
    readiness(engine)["entries_open"].take()
}

fn gate_shown(engine: &Engine) -> Value {
    readiness(engine)["gate_pct"].take()
}

fn sessions_shown(engine: &Engine) -> Value {
    readiness(engine)["window_sessions"].take()
}

fn quality(engine: &Engine) -> Value {
    asked(engine, "market.feed_health", json!({}))["instruments"][0]["quality"].take()
}

/// The state of 5990C. It has too few bars, and with a hole they would be GAPPED.
fn history(engine: &Engine) -> Value {
    let strikes = of_spx(engine, "market.strikes");
    let mut strikes = strikes["strikes"].as_array().unwrap().iter();
    let call = strikes.find(|it| it["contract_id"] == "SPXW:SPX:20270310:5990:C");
    call.unwrap()["state"].clone()
}

fn bars_kept(engine: &Engine) -> Value {
    let request = json!({"contract_id": "SPXW:SPX:20270310:5990:C", "tf": "2m", "sessions": 20});
    let bars = asked(engine, "market.bars", request);
    json!(bars["bars"].as_array().unwrap().len())
}

fn refused(engine: &Engine) -> Value {
    asked(engine, "config.schema", json!({}))["reason_code"].take()
}

/// What the check of a scanner with two levels of groups finds.
fn checked(engine: &Engine) -> Value {
    let create = json!({"template": "spy_move_put_5m"});
    let id = send(engine, &command(10, "studio.create", create))["id"].take();
    let mut body = asked(engine, "studio.definition", json!({"id": id}))["body"].take();
    let members = body["condition"]["members"].as_array_mut().unwrap();
    let inner = json!({"group": "ANY", "members": [members[0]]});
    members.push(inner);
    let draft = json!({"id": id, "base_version": null, "body": body});
    let saved = send(engine, &command(11, "studio.save_draft", draft));
    assert_eq!(saved["reason_code"], Value::Null, "{saved}");
    let topic = engine.subscribe(Topic::Studio).unwrap();
    let check = json!({"id": id, "draft_version": 2});
    send(engine, &command(12, "studio.validate", check));
    let last = topic.messages.try_iter().last().unwrap();
    serde_json::from_str::<Value>(&last).unwrap()["data"]["state"].take()
}

/// As the owner does it: a draft, and then its use.
fn change(engine: &Engine, values: &Value) {
    let draft = json!({"values": values});
    let saved = send(engine, &command(1, "config.save_draft", draft));
    let apply = json!({"draft_hash": saved["draft_hash"]});
    let applied = send(engine, &command(2, "config.apply", apply));
    assert_eq!(applied["reason_code"], Value::Null, "{values}: {applied}");
}

#[test]
fn t_cfg_002_every_setting_of_the_manifest_has_an_effect_in_the_running_engine() {
    let day = a_day();
    let effects = effects();
    let shown = effects.iter().map(|effect| effect.id);
    let elsewhere = NOT_YET
        .into_iter()
        .chain(OF_THE_SIMULATOR)
        .chain(OF_A_TRADE);
    let known: BTreeSet<_> = shown.chain(elsewhere).collect();
    // Those of a scanner and of a strategy have the next test.
    let of_the_settings = MANIFEST
        .iter()
        .filter(|it| it.of_all_definitions().is_none());
    let ids: BTreeSet<_> = of_the_settings.map(|entry| entry.id).collect();
    let why = "a setting enters with the task that reads it, and that task shows its effect here";
    assert_eq!(known, ids, "{why}");
    for (number, effect) in effects.into_iter().enumerate() {
        let id = effect.id;
        let entry = MANIFEST.iter().find(|entry| entry.id == id);
        let waits = entry.unwrap().activation == Activation::Restart;
        let values = json!({id: effect.value});
        // What is seen without a change, after it, and after the start that follows it.
        let seen = |is_changed: bool, is_started_again: bool| {
            let earlier = is_started_again.then_some(&values);
            let both = Both::new(&format!("effect-{number}"), day, earlier);
            if is_changed && !is_started_again {
                change(&both.owner, &values);
            }
            both.play_to(effect.second);
            let engine = if NOT_OF_THE_MARKET.contains(&id) {
                &both.owner
            } else {
                &both.day
            };
            (effect.seen)(engine)
        };
        let [shipped, changed] = [&effect.is[0], &effect.is[1]];
        assert_eq!(seen(false, false), *shipped, "{id}");
        assert_eq!(seen(true, true), *changed, "{id} after a start");
        let at_once = if waits { shipped } else { changed };
        assert_eq!(seen(true, false), *at_once, "{id}");
    }
}

/// The tables of 18 name them all. The manifest has only those with a number of their own.
#[test]
fn t_cfg_002_every_setting_of_a_definition_has_a_test_of_its_effect_or_a_task_that_reads_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tables = root.join("docs/spec/interface/18-config-manifest.md");
    let tables = fs::read_to_string(tables).unwrap();
    let rows = tables.lines().filter_map(|line| line.strip_prefix("| `"));
    let ids = rows.filter_map(|row| Some(row.split_once('`')?.0));
    let of_one = |id: &&str| {
        let kinds = ["scanner.{", "oss.{", "lane.{"];
        kinds.iter().any(|kind| id.starts_with(kind))
    };
    let mut asked: Vec<_> = ids.filter(of_one).collect();
    asked.sort_unstable();
    let mut known = OF_A_DEFINITION.map(|(id, _)| id).to_vec();
    known.sort_unstable();
    let why = "a setting of a scanner or a strategy enters with the task that reads it";
    assert_eq!(known, asked, "{why}");
    let of_the_manifest = MANIFEST
        .iter()
        .filter(|it| it.of_all_definitions().is_some());
    for entry in of_the_manifest {
        assert!(asked.contains(&entry.id), "{} is not in 18", entry.id);
    }

    let mut sources = String::new();
    for krate in ["trading", "runtime"] {
        read_all(&root.join("crates").join(krate).join("src"), &mut sources);
    }
    for (id, test) in OF_A_DEFINITION {
        let found = sources.split_once(&format!("#[test]\nfn {test}() {{"));
        let body = found.and_then(|(_, rest)| rest.split_once("\n}\n"));
        let asserts = body.is_some_and(|(body, _)| body.contains("assert"));
        assert!(asserts, "{id}: no test {test} asserts anything");
    }
}

/// Every source file under this folder, one after the other.
fn read_all(folder: &Path, into: &mut String) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_all(&path, into);
        } else if path.extension().is_some_and(|it| it == "rs") {
            *into += &fs::read_to_string(&path).unwrap();
        }
    }
}

/// No page asks for another number of bars than the manifest says.
#[test]
fn the_value_of_a_strategy_is_the_shipped_one_of_the_manifest() {
    let temp = Temp::new("of-a-strategy");
    let engine = opened(a_day(), &temp, clock());
    let entry = MANIFEST.iter().find(|entry| entry.id == OF_A_STRATEGY);
    let ValueType::Int(bars) = &entry.unwrap().value_type else {
        panic!("a number of bars is a count");
    };
    let Shipped::One(bars) = bars.default else {
        panic!("every strategy begins with the same one");
    };
    let strikes = of_spx(&engine, "market.strikes");
    assert_eq!(strikes["min_bars"], json!(bars));
    let ready = readiness(&engine);
    assert_eq!(ready["vog_min_bars"], json!(bars));
}

/// No change makes a feed lost before it is late, and a version of an earlier build that says so
/// stays as it is. The feed then counts as lost at the later of the two times (18).
#[test]
fn a_feed_is_not_lost_before_it_is_late() {
    let temp = Temp::new("late-and-lost");
    let mut stored: Value = serde_json::from_str(&body_with(14)).unwrap();
    stored["market.feed_stale_s"] = json!(60);
    stored["market.feed_down_s"] = json!(15);
    let stored = stored.to_string();
    let journal = JournalWriter::start(&temp.0, CHECKPOINT_THRESHOLD).unwrap();
    let seq = journal.append(foreign(1, &stored, Vec::new())).unwrap();
    journal.wait_durable(seq).unwrap();
    journal.shutdown().unwrap();
    drop(journal);
    let of_owner = DataDir::open(Some(temp.0.path())).unwrap();
    let both = Both::on(temp, "late-and-lost", day(FIRST));
    let read = Reader::open(&of_owner).unwrap().configuration().unwrap();
    let read = read.map(|read| (read.version, read.body));
    assert_eq!(read, Some((1, stored)));
    for (second, expected) in [(16, "LIVE"), (60, "LIVE"), (61, "DOWN")] {
        both.play_to(second);
        assert_eq!(quality(&both.day), expected, "{second}");
    }
}
