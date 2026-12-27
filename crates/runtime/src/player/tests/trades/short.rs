//! Days of a few minutes with a strategy of the owner. Its one scanner fires at the first bar that
//! closes, so each of these days shows one thing about an entry.

use super::*;
use crate::definitions::tests::applied;
use intellect_core::enums::WealthPlan;

const CALL: &str = "spx_oss_call_2m";
const PUT: &str = "spx_oss_put_2m";
const OWN: &str = "spx_oss_2m";

/// It fires at 09:32:00, its entry fills at 09:33:00 and its target at 09:35:00.
const TRADE: [(i64, &str, &str); 4] = [
    (0, "3.00", "3.20"),
    (60, "3.50", "3.70"),
    (240, "3.30", "3.40"),
    (360, "4.40", "4.60"),
];
/// The seconds of a minute more, so that all of it is over.
const END: i64 = 420_000;

/// The two days before fall slowly, so the first bar of this day crosses the averages upwards.
/// `quotes` are seconds after 09:29:00 with the bid and the ask of 6000C.
fn short_day(quotes: &[(i64, &str, &str)]) -> &'static str {
    let mut lines = "@09:29\n00 connected\n00 chain 6000C 6000P\n00 SPX 5990\n00 VIX 16\n\
                     00 6000C greeks 0.3000 0.01000 -4.00 0.5000 0.1600"
        .to_owned();
    for (time_frame, all) in [("2m", 195), ("5m", 78), ("15m", 26)] {
        let bars = |from: i64| {
            let bars = (from..from + all).map(|at| {
                let cents = 400 - at * 50 / all;
                [format!("{}.{:02}", cents / 100, cents % 100).as_str(); 4].join("/")
            });
            bars.collect::<Vec<_>>().join(" ")
        };
        lines += &format!(
            "\n00 bars 6000C {time_frame} MID -14/09:30 0/09:29\n- -2/09:30 {}\n- -1/09:30 {}",
            bars(0),
            bars(all)
        );
    }
    for second in 0..quotes.last().unwrap().0 + 60 {
        if second > 0 && second % 60 == 0 {
            lines += &format!("\n@09:{:02}", 29 + second / 60);
        }
        // Each second says the quote again, so it never gets old.
        let quote = quotes.iter().rfind(|(at, ..)| *at <= second);
        let (_, bid, ask) = quote.unwrap();
        lines += &format!(
            "\n{0:02} 6000C {bid}x9 {ask}x9\n{0:02} SPX 5990",
            second % 60
        );
    }
    day(&lines)
}

/// An owner whose only ACTIVE strategy is this one after `change`, with these settings.
fn owner(name: &str, settings: &Value, change: impl Fn(&mut Value)) -> Temp {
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

fn own_day(quotes: &[(i64, &str, &str)], until: i64) -> Day {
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

/// What that day leaves, played with the ACTIVE strategies of this install.
pub(crate) fn with_a_trade(temp: &Temp) -> Vec<Record> {
    played_on(temp, &own_day(&TRADE, END))
}

fn unchanged(_: &mut Value) {}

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
