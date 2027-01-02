//! Days of a few minutes with a strategy of the owner. Its one scanner fires at the first bar that
//! closes, so each of these days shows one thing about an entry.

use super::*;
use crate::definitions::tests::applied;
use crate::engine::tests::{awaits_a_commit, fail_the_journal, modes_of};
use intellect_core::enums::WealthPlan;
use intellect_core::event::ModeChanged;
use intellect_core::id::{CommandId, IdempotencyKey};
use intellect_core::trading_types::{LedgerAccount, PlatformMode, Posting};

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const OWN: &str = "spx_oss_2m";

/// It fires at 09:32:00, its entry fills at 09:33:00 and its target at 09:35:00.
pub(super) const TRADE: [(i64, &str, &str); 4] = [
    (0, "3.00", "3.20"),
    (60, "3.50", "3.70"),
    (240, "3.30", "3.40"),
    (360, "4.40", "4.60"),
];
/// The seconds of a minute more, so that all of it is over.
pub(super) const END: i64 = 420_000;

/// The two days before fall slowly, so the first bar of this day crosses the averages upwards.
/// `quotes` are seconds after 09:29:00 with the bid and the ask of 6000C.
fn short_day(quotes: &[(i64, &str, &str)]) -> &'static str {
    day(&lines_from((9, 29), quotes))
}

/// The lines of such a day that begins at this hour and minute. Its chain has the one option with
/// its whole history, so the gate of the history lets its entries through (REQ-MD-022).
fn lines_from((hour, minute): (i64, i64), quotes: &[(i64, &str, &str)]) -> String {
    let begin = format!("{hour:02}:{minute:02}");
    let mut lines = format!(
        "@{begin}\n00 connected\n00 chain 6000C\n00 SPX 5990\n00 VIX 16\n\
         00 6000C greeks 0.3000 0.01000 -4.00 0.5000 0.1600"
    );
    for (time_frame, all) in [("2m", 195), ("5m", 78), ("15m", 26)] {
        let bars = |from: i64| {
            let bars = (from..from + all).map(|at| {
                let cents = 400 - at * 50 / all;
                [format!("{}.{:02}", cents / 100, cents % 100).as_str(); 4].join("/")
            });
            bars.collect::<Vec<_>>().join(" ")
        };
        lines += &format!(
            "\n00 bars 6000C {time_frame} MID -14/09:30 0/{begin}\n- -2/09:30 {}\n- -1/09:30 {}",
            bars(0),
            bars(all)
        );
    }
    for second in 0..quotes.last().unwrap().0 + 60 {
        if second > 0 && second % 60 == 0 {
            let at = hour * 60 + minute + second / 60;
            lines += &format!("\n@{:02}:{:02}", at / 60, at % 60);
        }
        // Each second says the quote again, so it never gets old.
        let quote = quotes.iter().rfind(|(at, ..)| *at <= second);
        let (_, bid, ask) = quote.unwrap();
        lines += &format!(
            "\n{0:02} 6000C {bid}x9 {ask}x9\n{0:02} SPX 5990",
            second % 60
        );
    }
    lines
}

/// An owner whose only ACTIVE strategy is this one after `change`, with these settings.
pub(super) fn owner(name: &str, settings: &Value, change: impl Fn(&mut Value)) -> Temp {
    let temp = Temp::new(&format!("short-{name}"));
    let engine = normal(&temp);
    let does = |n, operation, body| {
        let answer = send(&engine, &command(n, operation, body));
        assert_eq!(answer["reason_code"], Value::Null, "{answer}");
        answer
    };
    if *settings != json!({}) {
        let draft = does(1, "config.save_draft", json!({ "values": settings }));
        let apply = json!({"draft_hash": draft["draft_hash"]});
        does(2, "config.apply", apply);
    }
    for (n, id) in [(10, CALL), (20, PUT), (30, OWN)] {
        assert_eq!(
            does(n, "studio.create", json!({ "template": id }))["id"],
            id
        );
        if id == OWN {
            let asked = call("studio.definition", json!({ "id": id }));
            let mut body = send(&engine, &asked)["body"].take();
            body["scanner_ids"] = json!([CALL]);
            body["direction"] = json!("CALL");
            body["trade_windows"] = json!(["09:31-15:30"]);
            body["confirm"] = json!({"preset": "OFF", "condition": null});
            body["vog"]["bypass"] = json!(true);
            change(&mut body);
            let draft = json!({"id": id, "base_version": null, "body": body});
            does(n + 1, "studio.save_draft", draft);
        }
        applied(&engine, n + 2, id).unwrap();
    }
    engine.shutdown().unwrap();
    temp
}

pub(super) fn own_day(quotes: &[(i64, &str, &str)], until: i64) -> Day {
    Day {
        text: short_day(quotes),
        runs: PlayedWith::Own,
        until,
        ..SAMPLE
    }
}

/// A day on which the shipped scanner for calls fires, and whose trades end with their receipts.
pub(crate) fn a_day_with_a_trade() -> &'static str {
    short_day(&TRADE)
}

/// A second before the entry of that day fills.
const BEFORE_THE_FILL: i64 = 239_000;
/// What that day leaves, played with the ACTIVE strategies of this install. The commit of its fill
/// waits 1.5 s, longer than the shipped `journal.hang_limit_ms`, as a slow disk can make it wait.
pub(crate) fn with_a_trade(temp: &Temp) -> Vec<Record> {
    let (clock, day) = (clock(), own_day(&TRADE, END));
    let engine = loaded_with(temp, &day, &clock);
    goes_on(&engine, &clock, How::AtOnce, BEFORE_THE_FILL);
    let run = run_of(temp);
    let held = hold(&run).unwrap();
    thread::scope(|scope| {
        scope.spawn(|| goes_on(&engine, &clock, How::AtOnce, END - BEFORE_THE_FILL));
        until(|| awaits_a_commit(&engine));
        thread::sleep(Duration::from_millis(1_500));
        drop(held);
    });
    stop_journal(&engine);
    let records = RunResult::read(&run).unwrap().records.into_iter();
    let records = until_then(records, END);
    engine.shutdown().unwrap();
    records
}

pub(super) fn unchanged(_: &mut Value) {}

/// T-ALR-003 and AT-11, as far as no provider is needed: the alerts sleep from before the entry
/// until after the exit. The day trades as it always does, and the inbox of the run has all of it
/// later. The owner's own journal gets nothing of it.
#[test]
fn t_alr_003_at_11_alerts_that_sleep_delay_no_exit_and_lose_nothing() {
    let temp = owner("asleep", &json!({}), unchanged);
    let day = own_day(&TRADE, END);
    let once = played_on(&temp, &day);
    let owners = |temp: &Temp| {
        Reader::open(&temp.0)
            .unwrap()
            .records_after(0)
            .unwrap()
            .len()
    };
    let count = owners(&temp);

    let clock = clock();
    let engine = loaded_with(&temp, &day, &clock);
    let run = run_of(&temp);
    let asleep = hold_the_alerts(&engine);
    goes_on(&engine, &clock, How::AtOnce, END);
    until(|| up_to(&run, END) == once);
    drop(asleep);
    alerts_are_written(&engine);
    let inbox = send(&engine, &call("alerts.inbox", json!({"before": null})));
    let keys = |key: &str| {
        let alerts = inbox["alerts"].as_array().unwrap().iter();
        alerts.filter(|alert| alert["key"] == key).count()
    };
    for key in [
        "strategy.trade.plan_approved.v1",
        "order.entry.submitted.v1",
        "order.entry.filled.v1",
        "order.protection.accepted.v1",
        "order.exit.filled.v1",
        "trade.cycle.provisional_close.v1",
        "trade.cycle.finalized.v1",
    ] {
        assert_eq!(keys(key), 1, "{key}: {inbox:#}");
    }
    // None of them is a record of the day.
    let is_alert = |record: &Record| matches!(record.event, Event::AlertIntentCreated(_));
    assert!(!up_to(&run, END).iter().any(is_alert));
    assert_eq!(owners(&temp), count);
    engine.shutdown().unwrap();
}

/// 33 §5: the same journal however the day is gone through, however slow the commits are, and
/// whatever a run before it has left behind.
#[test]
fn a_day_gives_the_same_journal_played_and_stepped_with_slow_commits_and_after_another_run() {
    let temp = owner("same", &json!({}), unchanged);
    let day = own_day(&TRADE, END);
    let once = played_on(&temp, &day);
    assert_eq!(receipts(&once).len(), 2);
    let hows = [How::Stepped, How::InLaps(100), How::InLaps(730)];
    for (how, is_slow) in hows.into_iter().zip([true, true, false]) {
        let again = Day {
            how,
            is_slow,
            ..own_day(&TRADE, END)
        };
        assert!(played_on(&temp, &again) == once, "{is_slow}");
    }

    // The owner leaves while the position is open. A process that is killed there leaves its files.
    let half = 270_000;
    let clock = clock();
    let engine = loaded_with(&temp, &day, &clock);
    goes_on(&engine, &clock, How::AtOnce, half);
    let run = run_of(&temp);
    let has_a_sell = || {
        story(&up_to(&run, half))
            .last()
            .unwrap()
            .contains("COVERED")
    };
    until(has_a_sell);
    let left = content(run.path());
    // The core of the run says what is open, and it all ends with the run.
    let asked = control(&engine, 89, action("LEAVE"));
    let list = &asked["evidence"];
    assert_eq!(list["state_known"], true, "{asked}");
    for of in ["positions", "orders"] {
        assert_eq!(list[of].as_array().unwrap().len(), 1, "{asked}");
        assert_eq!(list[of][0]["simulated"], true, "{asked}");
    }
    leaves(&engine, 90, action("LEAVE"));
    assert_eq!(engine.shutdown_for_restart(), Restart::Normal);
    assert!(played_on(&temp, &day) == once, "after a LEAVE");
    fs::create_dir_all(run.path()).unwrap();
    for (file, bytes) in left {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, bytes).unwrap();
    }
    assert!(played_on(&temp, &day) == once, "after a killed process");
}

/// The last minutes of a day, whose strategy holds to the settlement. The entry fills at 15:47:00.
fn last_minutes(quotes: &[(i64, &str, &str)]) -> String {
    let mut lines = lines_from((15, 43), quotes);
    // The bars that had begun before the day does come from the provider when they end.
    for (time_frame, from, to) in [
        ("2m", "15:42", "15:44"),
        ("5m", "15:40", "15:45"),
        ("15m", "15:30", "15:45"),
    ] {
        let minute = format!("\n@{to}");
        let bars = format!(
            "{minute}\n00 bars 6000C {time_frame} MID 0/09:30 0/{to}\n- 0/{from} 3.00/3.00/3.00/3.00"
        );
        lines = lines.replacen(&minute, &bars, 1);
    }
    lines
}

/// After the close the index still moves: these are its values there, each with its second.
pub(super) fn held_day(after: &[(i64, &str)]) -> &'static str {
    let mut lines = last_minutes(&[TRADE[0], TRADE[1], TRADE[2], (960, "3.30", "3.40")]);
    lines += "\n@16:00";
    for (second, value) in after {
        lines += &format!("\n{second:02} SPX {value}");
    }
    day(&lines)
}

/// An owner whose strategy keeps what it buys on such a day until its settlement.
pub(super) fn holds_to_settlement(name: &str) -> Temp {
    owner(name, &json!({}), |body| {
        body["trade_windows"] = json!(["15:45-15:58"]);
        body["hold_to_cash_settlement"] = json!(true);
    })
}

/// The records of such a day up to 16:01:10, played from 15:43 on.
fn held(temp: &Temp, text: &'static str, how: How) -> Vec<Record> {
    let of_the_day = Day {
        text,
        runs: PlayedWith::Own,
        ..SAMPLE
    };
    let clock = clock();
    let engine = loaded_with(temp, &of_the_day, &clock);
    let run = run_of(temp);
    // A step knows the time of the day, and the clock of the computer only how much is gone.
    let (gone, since) = ((18 * 60 + 10) * 1_000, (6 * 60 + 14) * 60_000);
    let until = if how == How::Stepped { since } else { 0 } + gone;
    goes_on(&engine, &clock, how, until);
    stop_journal(&engine);
    let records = up_to(&run, since + gone);
    engine.shutdown().unwrap();
    records
}

/// Scenario 37 in a played day: a long that is held over the close has one FINAL receipt, by the
/// last value of the index and not by its first one there. Played and stepped give the same journal.
#[test]
fn a_long_held_over_the_close_of_a_played_day_ends_with_a_final_receipt() {
    let temp = holds_to_settlement("held");
    let end = |records: &[Record]| {
        let story = story(records);
        let mut states = story.iter().filter(|row| row.contains("TradeStateChanged"));
        let last = states.next_back().unwrap();
        last.rsplit_once(' ').unwrap().1.to_owned()
    };
    // Bought at 3.50: worth 7.25 a share, and nothing.
    for (values, gross) in [
        ([(0, "5995.00"), (30, "6007.25")], 375_000_000),
        ([(0, "6007.25"), (30, "5995.00")], -350_000_000),
    ] {
        let text = held_day(&values);
        let played = held(&temp, text, How::AtOnce);
        let [first, last] = receipts(&played)[..] else {
            panic!("not two: {:#?}", story(&played));
        };
        assert_eq!(first.status.to_string(), "PROVISIONAL");
        assert_eq!(last.status.to_string(), "FINAL");
        assert_eq!(last.figures.gross, usd(gross));
        assert_eq!(end(&played), "CLOSED_FINAL");
        // The session is over, so the next second keeps the bars of its study.
        let is_window = |it: &&Record| matches!(it.event, Event::TradeWindowCaptured(_));
        let windows = played.iter().filter(is_window);
        let times: Vec<_> = windows.map(|it| time(it.ts_ns)).collect();
        assert_eq!(times, ["16:00:31.000"]);
        assert!(held(&temp, text, How::Stepped) == played);
    }
    // The day is cut before the close is there: nothing is made up.
    let quotes = [TRADE[0], TRADE[1], TRADE[2], (900, "3.30", "3.40")];
    let cut = held(&temp, day(&last_minutes(&quotes)), How::AtOnce);
    assert!(receipts(&cut).is_empty());
    assert_eq!(end(&cut), "EXPIRY_PENDING_SETTLEMENT");
}

/// The owner buys by hand what the strategy holds, and one outcome of the close ends both trades.
/// Each has its own receipts and its own window, once, and the books hold what the receipts say. No
/// question is left for the owner, so a word on the outcome is refused (13 §1, ADR-0051 point 6).
#[test]
fn a_trade_of_the_owner_settles_beside_that_of_the_strategy_and_each_counts_once() {
    let temp = holds_to_settlement("held-both");
    let of_the_day = Day {
        text: held_day(&[(0, "5995.00"), (30, "6007.25")]),
        runs: PlayedWith::Own,
        capital: "200000",
        ..SAMPLE
    };
    let clock = clock();
    let engine = loaded_with(&temp, &of_the_day, &clock);
    let run = run_of(&temp);
    // 15:49:00: the strategy holds since two minutes, and the owner buys at the ask.
    let bought = (6 * 60 + 20) * 60_000;
    goes_on(&engine, &clock, How::Stepped, bought);
    let holds = |count: usize| {
        shown::at_last(&engine, "positions.list", move |it| {
            let held = it["positions"].as_array();
            held.is_some_and(|all| all.len() == count)
        })
    };
    let contract = holds(1)["positions"][0]["contract"]["contract_id"].clone();
    let order = json!({
        "account": "sim:paper:RUN1", "contract": contract, "side": "BUY", "qty": "1",
        "type": "LMT", "limit_px": "3.70", "target": {"enabled": false, "pct": "0"}, "quick": true,
    });
    let placed = send(&engine, &command(1, "orders.place", order));
    assert_eq!(placed["command_id"], accepted(1)["command_id"], "{placed}");
    goes_on(&engine, &clock, How::Stepped, bought + 5_000);
    holds(2);
    let gone = (6 * 60 + 14) * 60_000 + (18 * 60 + 10) * 1_000;
    goes_on(&engine, &clock, How::Stepped, gone);
    holds(0);

    let ended = |records: &[Record]| {
        let all = records.iter().filter_map(|it| match &it.event {
            Event::ExecutionConfirmed(it) => match &it.fact {
                BrokerFact::Expiry { report, .. } => Some(report.key.full_text()),
                _ => None,
            },
            _ => None,
        });
        all.collect::<Vec<_>>()
    };
    let known = up_to(&run, gone);
    let outcomes = ended(&known);
    assert_eq!(outcomes.len(), 1, "{:#?}", story(&known));
    let word = json!({"exec_key": outcomes[0], "trade_id": placed["trade_id"]});
    let refused = send(&engine, &command(2, "positions.assign_execution", word));
    assert_eq!(refused["reason_code"], "UNKNOWN_ID", "{refused}");
    goes_on(&engine, &clock, How::Stepped, gone + 5_000);
    stop_journal(&engine);

    let records = up_to(&run, gone + 5_000);
    let trades: Vec<_> = records
        .iter()
        .filter_map(|it| match &it.event {
            Event::TradePlanned(it) => Some(it.trade_id),
            _ => None,
        })
        .collect();
    assert_eq!(trades.len(), 2);
    for trade in trades {
        let of_it = |it: &&&ReceiptIssued| it.trade_id == trade;
        let all = receipts(&records);
        let own: Vec<_> = all.iter().filter(of_it).collect();
        let kinds: Vec<_> = own.iter().map(|it| it.status.to_string()).collect();
        assert_eq!(kinds, ["PROVISIONAL", "FINAL"]);
        let is_window = |it: &&Record| matches!(&it.event, Event::TradeWindowCaptured(it) if it.trade_id == trade);
        assert_eq!(records.iter().filter(is_window).count(), 1);
        // All that its entries have put into cash is what the receipt says that it has made.
        let cash = records.iter().filter_map(|it| match &it.event {
            Event::LedgerEntryPosted(entry) if entry.trade_id == Some(trade) => Some(&entry.lines),
            _ => None,
        });
        let cash = cash
            .flatten()
            .filter(|it| it.account == LedgerAccount::Cash);
        let cash: i128 = cash
            .map(|it| match it.amount {
                Posting::Debit(money) => money.micros(),
                Posting::Credit(money) => -money.micros(),
            })
            .sum();
        assert_eq!(cash, own[1].figures.net.micros());
    }
    engine.shutdown().unwrap();
}

/// The journal fails while the long is held, and the close comes before the owner's Resume. The trade
/// settles in memory, and the Resume brings its receipts and then its window, each once (10 §2,
/// 10 §3c).
#[test]
fn a_long_that_settles_without_a_journal_has_its_receipt_and_its_window_after_the_resume() {
    let temp = holds_to_settlement("held-failed");
    let of_the_day = Day {
        text: held_day(&[(0, "5995.00"), (30, "6007.25")]),
        runs: PlayedWith::Own,
        ..SAMPLE
    };
    let clock = clock();
    let engine = loaded_with(&temp, &of_the_day, &clock);
    let run = run_of(&temp);
    let stored = || {
        let records = Reader::open(&run).unwrap().records_after(0).unwrap();
        let records = records.into_iter().map(|(_, record)| record);
        records.collect::<Vec<_>>()
    };
    let count = |records: &[Record], is_it: fn(&Event) -> bool| {
        records.iter().filter(|it| is_it(&it.event)).count()
    };
    let is_window = |it: &Event| matches!(it, Event::TradeWindowCaptured(_));
    // 15:59:30.
    goes_on(&engine, &clock, How::AtOnce, (16 * 60 + 30) * 1_000);
    until(|| {
        story(&stored())
            .iter()
            .any(|row| row.contains("ExecutionConfirmed"))
    });
    fail_the_journal(&engine);
    let modes = modes_of(&engine);
    until(|| modes.platform_mode() == PlatformMode::Halted);
    let at_the_failure = stored();

    goes_on(&engine, &clock, How::AtOnce, 100_000);
    assert_eq!(stored(), at_the_failure);
    assert_eq!(receipts(&at_the_failure).len(), 0);

    // Any id does.
    let command = *at_the_failure[0].event_id.as_bytes();
    let command = CommandId::from_bytes(command).unwrap();
    let key = IdempotencyKey::from_bytes([80; 32]);
    modes.resume(command, key, Ok(()), modes.halts()).unwrap();
    until(|| receipts(&stored()).len() == 2);
    for _ in 0..3 {
        goes_on(&engine, &clock, How::AtOnce, 1_000);
    }
    until(|| count(&stored(), is_window) > 0);
    goes_on(&engine, &clock, How::AtOnce, 2_000);
    stop_journal(&engine);

    let records = stored();
    let place = |is_it: fn(&Event) -> bool| records.iter().position(|it| is_it(&it.event));
    let [first, last] = receipts(&records)[..] else {
        panic!("not two: {:#?}", story(&records));
    };
    assert_eq!(first.status.to_string(), "PROVISIONAL");
    assert_eq!(last.status.to_string(), "FINAL");
    assert_eq!(last.figures.gross, usd(375_000_000));
    assert_eq!(count(&records, is_window), 1);
    let receipt = place(|it| matches!(it, Event::ReceiptIssued(_)));
    let resume = place(|it| matches!(it, Event::ModeChanged(ModeChanged::Resume)));
    assert!(
        receipt < resume && resume < place(is_window),
        "{:#?}",
        story(&records)
    );
    let settled = records[receipt.unwrap()].ts_ns;
    assert!(*time(settled) < *"16:01:00", "{}", time(settled));
    engine.shutdown().unwrap();
}

/// 12 §9.7: an entry that has not filled is cancelled when its time is over, and nothing is held.
#[test]
fn an_entry_that_does_not_fill_in_its_time_is_cancelled() {
    let temp = owner("timeout", &json!({}), |body| {
        body["order_timeout_s"] = json!(90);
    });
    let quotes = [TRADE[0], TRADE[1], (300, "3.50", "3.70")];
    let story = story(&played_on(&temp, &own_day(&quotes, 330_000)));
    let expected = [
        "09:32:00.000 DecisionRecorded",
        "09:32:00.000 TradePlanned",
        "09:32:00.000 OrderCreated Buy 1 Limit(Px(3500000)), 350.000000 reserved",
        "09:32:00.000 OrderSubmitted",
        "09:32:00.000 TradeStateChanged ENTRY_WORKING",
        "09:32:00.250 OrderAcked",
        "09:33:30.000 OrderCancelRequested EntryTimeout",
        "09:33:30.250 OrderCancelled",
        "09:33:30.250 RiskReservationReleased",
        "09:33:30.250 TradeStateChanged ABANDONED",
    ];
    assert_eq!(story, expected);
}

/// T-SIG-018: a day without a setup ends with no trade, and the rules at its end are those of its
/// beginning.
#[test]
fn t_sig_018_a_day_without_a_setup_ends_with_no_trade_and_no_rule_has_changed() {
    let temp = owner("nothing", &json!({}), unchanged);
    // Below all that the averages know, so it crosses none of them upwards.
    let quotes = [(0, "2.00", "2.20"), (360, "2.00", "2.20")];
    let records = played_on(&temp, &own_day(&quotes, END));
    assert_eq!(story(&records), [""; 0]);
    let later = records.iter().filter(|it| it.ts_ns.0 > BEGIN);
    let of_the_rules = later.filter(|it| it.stream == Stream::Config).count();
    assert_eq!(of_the_rules, 0);
}

/// 18: each value of a strategy goes from its definition to the judgement and into the records.
#[test]
fn the_plan_the_share_and_the_number_of_trades_are_those_of_the_definition() {
    let temp = owner("values", &json!({}), |body| {
        body["wealth_plan"] = json!("WM232K");
        body["per_trade_risk_pct"] = json!("0.75");
        body["max_concurrent"] = json!(2);
    });
    let records = played_on(&temp, &own_day(&TRADE, 240_000));
    let [(_, decision)] = decisions(&records)[..] else {
        panic!("not one: {:?}", table(&records));
    };
    let share = value(decision, Gate::Sizing, "risk_fraction");
    assert_eq!(*share, EvidenceValue::Percent("0.0075".parse().unwrap()));
    let most = value(decision, Gate::RiskRails, "strategy_trades_limit");
    assert_eq!(*most, EvidenceValue::Integer(2));
    let orders = records.iter().filter_map(|record| match &record.event {
        Event::OrderCreated(order) => Some(order.wealth_plan),
        _ => None,
    });
    // The entry and the target.
    assert_eq!(orders.collect::<Vec<_>>(), [Some(WealthPlan::Wm232k); 2]);
}

/// 18, `sim.latency_ms` and `sim.slippage_ticks`: the settings in force when the run begins. The
/// price falls through the hard stop at 09:35:00, and the stop sells at the bid less the slippage.
#[test]
fn t_cfg_002_the_settings_of_the_simulator_move_the_moment_and_the_price_of_a_fill() {
    let falls = [TRADE[0], TRADE[1], TRADE[2], (360, "1.30", "1.40")];
    let sold = |name: &str, settings: Value| {
        let temp = owner(name, &settings, unchanged);
        let story = story(&played_on(&temp, &own_day(&falls, END)));
        let is_told = |row: &&String| row.contains("OrderAcked") || row.contains("Sell 1 at");
        let told = story.iter().filter(is_told).cloned();
        let told: Vec<_> = told.collect();
        [told[0].clone(), told.last().unwrap().clone()]
    };
    let shipped = sold("shipped", json!({}));
    assert_eq!(shipped[0], "09:32:00.250 OrderAcked");
    assert!(
        shipped[1].ends_with("ExecutionConfirmed Sell 1 at 1.25"),
        "{shipped:?}"
    );
    let other = sold(
        "slower",
        json!({"sim.latency_ms": 900, "sim.slippage_ticks": 0}),
    );
    assert_eq!(other[0], "09:32:00.900 OrderAcked");
    assert!(
        other[1].ends_with("ExecutionConfirmed Sell 1 at 1.30"),
        "{other:?}"
    );
    assert!(shipped[1] < other[1], "{shipped:?} {other:?}");
}

/// The kill switch while the day stands still counts at the next moment of the day.
#[test]
fn an_entry_that_works_is_cancelled_after_the_kill_switch() {
    let temp = owner("switch", &json!({}), unchanged);
    let (day, clock) = (own_day(&TRADE, END), clock());
    let engine = loaded_with(&temp, &day, &clock);
    goes_on(&engine, &clock, How::Stepped, 200_000);
    crate::trading_core::tests::bench::press(modes_of(&engine), true);
    goes_on(&engine, &clock, How::Stepped, END);
    let run = run_of(&temp);
    stop_journal(&engine);
    let story = story(&up_to(&run, END));
    let expected = [
        "OrderCancelRequested KillSwitch",
        "OrderCancelled",
        "RiskReservationReleased",
        "TradeStateChanged ABANDONED",
    ];
    // The press is no part of the day: the core can see the switch before or after its record.
    let end = story.iter().map(|row| row.split_once(' ').unwrap().1);
    let end: Vec<_> = end.filter(|row| *row != "ModeChanged").collect();
    assert_eq!(end[end.len() - 4..], expected);
}
