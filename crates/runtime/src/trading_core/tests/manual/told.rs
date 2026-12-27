//! What the owner is told of a trade of the owner's own (17 §3): the core, the journal and Notify are
//! the real ones.

use super::super::alerts::Told;
use super::*;
use adapters::sim::Withheld;
use serde_json::Value;

const GAP: &str = "risk.protection.coverage_gap.v1";
const AFTER_TERMINAL: &str = "trade.cycle.fill_after_terminal.v1";
const AFTER_FINAL: &str = "trade.cycle.fill_after_final.v1";
const LATE_FILL: &str = "order.late_fill_after_resolution.v1";

fn text(alert: &Value) -> &str {
    alert["text"].as_str().unwrap()
}

fn takes_the_ask(contract: &str, target: Option<&str>) -> Ticket {
    Ticket {
        contract: contract.parse().unwrap(),
        target: target.map(|pct| pct.parse().unwrap()),
        ..ticket()
    }
}

fn trades(bench: &Bench) -> Vec<TradeId> {
    bench.core.seats[0].account().holding().collect()
}

/// The venue fills so much of the order, whatever became of it.
fn fills(bench: &mut Bench, order: OrderId, qty: i64) {
    let px = px("3.70");
    let qty = Qty::new(qty);
    let fill = Fill { qty, px };
    bench.at_the_venue(Act::OrderFilled { order, fill });
    bench.goes_on(20);
}

/// 13 §5c, point 7: each position that loses its target is named once. An entry of which nothing is
/// held leaves no gap, and of a position without a target the ticket has told it (13 §6).
#[test]
fn t_api_033_every_position_that_cancel_all_leaves_bare_is_named() {
    for is_halted in [false, true] {
        let mut bench = Bench::new();
        let told = Told::start(&bench);
        for (n, contract) in [(1, CALL), (2, OTHER)] {
            let order = takes_the_ask(contract, Some("0.25"));
            place(&mut bench, n, &order, Consent::Quick).unwrap();
            bench.goes_on(5);
        }
        let bare = takes_the_ask(CALL, None);
        let bare = place(&mut bench, 3, &bare, Consent::Quick).unwrap();
        bench.goes_on(5);
        let entry = works(&mut bench, 4);
        assert_eq!(trades(&bench).len(), 3);
        assert_eq!(told.of(GAP), [] as [Value; 0]);
        if is_halted {
            bench.modes.halt(HaltCause::EngineHeartbeatAge);
        }
        cancels_all(&mut bench, 5);
        bench.goes_on(30);
        let state = bench.state(entry.order_id);
        assert_eq!(state, Some(OrderState::Cancelled));
        assert_eq!(trades(&bench).len(), 3);

        let gaps = told.of(GAP);
        assert_eq!(gaps.len(), 2, "{gaps:?}");
        for strike in ["5900 C", "5910 C"] {
            let names = |it: &&Value| text(it).contains(strike);
            let gap = gaps.iter().find(names).unwrap();
            assert!(text(gap).contains("no stop and no target protects the 2"));
            assert_eq!(gap["waits_for_owner"], true);
            assert_eq!((&gap["times"], &gap["closed"]), (&json!(1), &json!(null)));
        }
        assert!(trades(&bench).contains(&bare.trade_id));
        cancels_all(&mut bench, 6);
        bench.goes_on(30);
        let again = told.of(GAP);
        assert!(again.iter().all(|it| it["times"] == 1), "{again:?}");
        assert_eq!(again.len(), 2);
        told.end();
    }
}

/// 08 T-FSM-138 and 139: the entry of the owner had ended with one of two, and the other one fills
/// after the position was sold. The alert says whether the result shown was the last one.
#[test]
fn t_fsm_138_t_fsm_139_a_late_fill_of_a_closed_trade_of_the_owner_is_told() {
    for is_final in [false, true] {
        let mut bench = Bench::new();
        let told = Told::start(&bench);
        if !is_final {
            bench.at_the_venue(Act::Withhold(Withheld::Fees));
        }
        let entry = works(&mut bench, 1);
        fills(&mut bench, entry.order_id, 1);
        bench.cancel(2, entry.order_id).unwrap();
        bench.goes_on(10);
        let state = bench.state(entry.order_id);
        assert_eq!(state, Some(OrderState::Cancelled));
        let target = open(&bench)[0];
        fills(&mut bench, target, 1);
        assert_eq!(trades(&bench), []);
        assert_eq!(told.of(AFTER_TERMINAL), [] as [Value; 0]);
        assert_eq!(told.of(AFTER_FINAL), [] as [Value; 0]);

        fills(&mut bench, entry.order_id, 1);
        let [holds] = trades(&bench)[..] else {
            panic!("one position is open");
        };
        assert_eq!(holds == entry.trade_id, !is_final);
        let (one, other) = (told.of(AFTER_TERMINAL), told.of(AFTER_FINAL));
        assert_eq!(
            (one.len(), other.len()),
            if is_final { (0, 1) } else { (1, 0) }
        );
        // What came late has the target of the ticket, so nothing is bare.
        assert_eq!(open(&bench).len(), 1);
        assert_eq!(told.of(GAP), [] as [Value; 0]);
        told.end();
    }
}

fn open(bench: &Bench) -> Vec<OrderId> {
    bench.core.seats[0].account().can_be_cancelled().collect()
}

/// REQ-A-022: the watch counts from the word of the owner on. The order works at the venue after all,
/// and that is told (08 T-FSM-255).
#[test]
fn req_a_022_an_order_of_the_owner_is_watched_after_its_settlement() {
    let mut bench = Bench::new();
    let told = Told::start(&bench);
    let watched = |bench: &Bench| bench.to_core.observed().unwrap().unwrap().late_fills;
    let broken = Broken::Unanswered;
    bench.venue.lock().broker.fault(Call::Place, broken);
    let order = Ticket {
        price: OrderPrice::Limit(px("3.70")),
        ..ticket()
    };
    let entry = place(&mut bench, 1, &order, Consent::Quick).unwrap();
    bench.goes_on(3);
    bench.loses_the_venue();
    for _ in 0..2_000 {
        if matches!(bench.state(entry.order_id), Some(OrderState::Unknown(_))) {
            break;
        }
        bench.goes_on(1);
    }
    assert_eq!(watched(&bench), 0);
    let word = Word::Settle {
        order_id: entry.order_id,
        shown: bench.order(entry.order_id).unwrap().reservation(),
        how: Settlement::OffPlatform {
            broker_reference: "T-1".into(),
            note: String::new(),
        },
    };
    let command = bench::owner_command(2);
    let settled = bench.answer(|core| core.owner_says(command, word));
    settled.unwrap().unwrap();
    // The core counts them once a second.
    bench.goes_on(12);
    assert_eq!(watched(&bench), 1);
    assert_eq!(told.of(LATE_FILL), [] as [Value; 0]);

    bench.finds_the_venue();
    fills(&mut bench, entry.order_id, 2);
    assert_eq!(trades(&bench), [entry.trade_id]);
    let late = told.of(LATE_FILL);
    assert_eq!(late.len(), 1, "{late:?}");
    assert!(text(&late[0]).contains("works there after all"));
    // The watch stands beside the order until its own end (T-FSM-255).
    assert_eq!(watched(&bench), 1);
    assert_eq!(bench.sent(), ["place", "place"], "it has its target");
    told.end();
}
