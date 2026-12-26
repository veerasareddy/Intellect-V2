//! What the account says to the RiskAuthority (30 §3 to §5). `Desk` compares it with that of an
//! account that was read back, after every step of every test, and `Cycle` with each final receipt.

use super::ledger::{SECOND, cents, charged, fees, heard_of};
use super::receipt::{fee_table, table_of};
use super::settlement::{SPY_CALL, end, intent_in};
use super::trade::{Cycle, ends, fill, holds, in_contract};
use super::*;
use intellect_core::event::ReceiptIssued;
use intellect_core::trading_types::{Delivery, ExpiryOutcome, ReceiptStatus};

/// What was paid for what is open and its fees, what the closings have brought, and what is
/// reserved, in cents. A part of a cent stands behind the point.
fn figures(desk: &Desk) -> (Vec<String>, Vec<String>, String) {
    let text = |money: Option<Money>| {
        let money = money.map(|it| Money::from_micros(it.micros() * 100, it.currency()));
        let text = money.map_or("—".to_owned(), Money::amount_text);
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let at_risk = desk.at_risk();
    let open = at_risk.open.iter();
    let open = open.map(|it| format!("{} at {} + {}", it.qty, text(it.paid), text(it.fees)));
    let realized = at_risk.realized.iter().map(|it| text(it.result));
    (open.collect(), realized.collect(), text(at_risk.reserved()))
}

fn open(desk: &Desk) -> Vec<String> {
    figures(desk).0
}

fn realized(desk: &Desk) -> Vec<String> {
    figures(desk).1
}

/// With an entry of 10 contracts at 1.20 that holds 240 dollars. It is order number 1.
fn working() -> Cycle {
    let mut cycle = Cycle::working(10);
    cycle.desk.fees = Some(fee_table());
    cycle
}

#[test]
fn t_rsk_005_what_fills_goes_from_the_reservation_to_the_open_lots() {
    let mut cycle = working();
    assert_eq!(figures(&cycle.desk), (vec![], vec![], "24000".to_owned()));
    cycle.fills(1, "B1", 4, 110, 1);
    // 4 at 1.10 for 100 shares each, with 0.95 a contract, and the other 6 as before.
    let open = vec!["4 at 44000 + 380".to_owned()];
    assert_eq!(figures(&cycle.desk), (open, vec![], "14400".to_owned()));
    cycle.has_ended(1, 4);
    assert_eq!(figures(&cycle.desk).2, "0");
    // An exit holds nothing of the capital.
    cycle.exits(4);
    assert_eq!(figures(&cycle.desk).2, "0");
}

/// 30 §4: with its own fees and its share of those of the entry.
#[test]
fn t_rsk_005_each_closing_says_what_it_has_brought_with_its_fees() {
    let mut cycle = working();
    cycle.fills(1, "B1", 2, 100, 1);
    cycle.fills(1, "B2", 3, 110, 2);
    cycle.exits(5);
    // First the two at 1.00: 2 × 20 - 1 × 10, less 6 × 0.95 dollars.
    cycle.fills(2, "S1", -3, 120, 3);
    assert_eq!(realized(&cycle.desk), ["4430"]);
    assert_eq!(open(&cycle.desk), ["2 at 22000 + 190"]);
    // A loss, and one of the fees alone.
    cycle.fills(2, "S2", -1, 90, 4);
    cycle.fills(2, "S3", -1, 110, 5);
    assert_eq!(realized(&cycle.desk), ["4430", "-2190", "-190"]);
    assert_eq!(open(&cycle.desk), [""; 0]);
    let at = |it: &Realized| (it.by.native_exec_id().to_owned(), it.ts.0 - START);
    let when: Vec<_> = cycle.desk.at_risk().realized.iter().map(at).collect();
    let expected = [("S1", 3), ("S2", 4), ("S3", 5)];
    assert_eq!(when, expected.map(|(id, at)| (id.to_owned(), at * SECOND)));

    // A report takes the place of the fee table. The entry of 3 has cost 4 cents, so each of its
    // contracts has a third of that, and no part is lost.
    cycle.does(charged(fees("B2", 1, 1, Some(3))));
    assert_eq!(realized(&cycle.desk)[2], "-96.3334");
    cycle.does(charged(fees("S3", 1, 2, None)));
    assert_eq!(realized(&cycle.desk)[2], "-3.3334");

    // The venue corrects one: it stands where it was, under its new key.
    cycle.corrects(2, fill(2, "S2", -1, 80, 4));
    let corrected = &cycle.desk.at_risk().realized[1];
    assert_eq!(corrected.by.correction_seq().get(), 2);
    assert_eq!(corrected.ts, TsNs(START + 4 * SECOND));
    assert_eq!(realized(&cycle.desk)[1], "-3096.3334");
}

/// The least that an order costs counts once for all that it fills.
#[test]
fn t_rsk_005_a_fee_that_nobody_has_named_is_that_of_the_fee_table() {
    let mut cycle = working();
    cycle.desk.fees = Some(FeeSchedule {
        least_per_order: Some(cents(100)),
        ..table_of(65, 0)
    });
    cycle.fills(1, "B1", 1, 100, 1);
    assert_eq!(open(&cycle.desk), ["1 at 10000 + 100"]);
    cycle.fills(1, "B2", 1, 100, 2);
    let open_now = ["1 at 10000 + 100", "1 at 10000 + 30"];
    assert_eq!(open(&cycle.desk), open_now);
    cycle.fills(1, "B3", 1, 100, 3);
    cycle.exits(3);
    cycle.fills(2, "S1", -3, 100, 4);
    assert_eq!(realized(&cycle.desk), ["-390"]);

    // Without a table nobody knows it, and nobody takes it for nothing.
    cycle.desk.fees = None;
    assert_eq!(realized(&cycle.desk), ["—"]);
    // The broker has the last word, for each execution.
    for id in ["B1", "B2", "B3"] {
        cycle.pays(id, 50);
        assert_eq!(realized(&cycle.desk), ["—"]);
    }
    cycle.pays("S1", 50);
    assert_eq!(realized(&cycle.desk), ["-200"]);
}

/// An order fills after the end of its trade, and the next trade gets that. Its order has paid the
/// least already.
#[test]
fn t_rsk_005_the_least_of_an_order_counts_once_for_a_trade_and_the_one_that_continues_it() {
    let mut cycle = Cycle::working(12);
    cycle.desk.fees = Some(FeeSchedule {
        least_per_order: Some(cents(100)),
        ..table_of(65, 0)
    });
    cycle.fills(1, "B1", 10, 400, 1);
    cycle.does(ends(1, 10));
    cycle.exits(10);
    cycle.fills(2, "S1", -10, 420, 2);
    cycle.pays("B1", 650);
    cycle.pays("S1", 650);
    assert_eq!(cycle.does(holds(0)).last().unwrap(), "T1 CLOSED_FINAL");

    let late = cycle.fills(1, "B2", 1, 400, 3);
    assert_eq!(late[..2], ["T2 PLANNED after T1", "B2.1 T2"]);
    assert_eq!(open(&cycle.desk), ["1 at 40000 + 65"]);
}

/// ADR-0052: the amount reserved for it is its cost, and once it is sold it is lost.
#[test]
fn t_rsk_005_money_that_cannot_be_booked_counts_as_all_that_was_reserved() {
    let mut cycle = working();
    cycle.fills(1, "B1", 4, -1, 1);
    assert_eq!(open(&cycle.desk)[0], "4 at 9600 + 380");
    cycle.exits(4);
    cycle.fills(2, "S1", -3, 500, 2);
    assert_eq!(realized(&cycle.desk), ["-7770"]);
    assert_eq!(open(&cycle.desk), ["1 at 2400 + 95"]);
    // A price that can be booked, and the sell counts too.
    cycle.corrects(2, fill(1, "B1", 4, 100, 1));
    assert_eq!(realized(&cycle.desk), ["119430"]);

    // The other way round nobody knows what a sell has brought. Then it was nothing.
    cycle.fills(2, "S2", -1, -1, 3);
    assert_eq!(realized(&cycle.desk), ["-30570", "-10190"]);

    // A seventh of 240 dollars is no whole number, and never a little less than that.
    let mut cycle = Cycle::working(7);
    cycle.fills(1, "B1", 1, -1, 1);
    let paid = cycle.desk.at_risk().open[0].paid;
    assert_eq!(paid.map(Money::micros), Some(34_285_800));

    // An amount that is no price for a share is none, before the sell and after it.
    let mut cycle = Cycle::new();
    cycle.desk.fees = Some(fee_table());
    cycle.enters_with(Intent {
        reservation: Money::from_micros(i128::MAX / 2, CurrencyCode::Usd),
        ..intent(1)
    });
    cycle.fills(1, "B1", 1, -1, 1);
    assert_eq!(open(&cycle.desk), ["1 at — + —"]);
    cycle.exits(1);
    cycle.fills(2, "S1", -1, 500, 2);
    // Neither do the fees alone say what it has brought.
    cycle.does(charged(fees("B1", 1, 1, Some(3))));
    cycle.does(charged(fees("S1", 1, 1, Some(3))));
    assert_eq!(realized(&cycle.desk), ["—"]);
}

/// 09 §5a: the end at an expiry is a closing, at the time of its event, and brings shares.
#[test]
fn t_rsk_005_an_end_at_the_expiry_is_a_closing_and_shares_are_open_at_their_price() {
    let mut cycle = Cycle::new();
    cycle.desk.contract = SPY_CALL;
    cycle.desk.fees = Some(FeeSchedule {
        exercise: usd(5),
        ..fee_table()
    });
    cycle.enters_with(intent_in(SPY_CALL, 2));
    cycle.does(heard_of(ExecutionReport {
        contract: in_contract(SPY_CALL),
        ..fill(1, "B1", 2, 200, 1)
    }));
    let lot = &cycle.desk.at_risk().open[0];
    assert_eq!(lot.worth(px(300)), Some(usd(600)));
    assert_eq!(lot.last_trade, Some(TsNs(START + CLOSE)));
    cycle.waits(CLOSE / SECOND);
    let delivery = Delivery {
        cash: usd(-100_000),
        settlement_px: Some(px(50_300)),
    };
    let outcome = ExpiryOutcome::Exercised(delivery);
    let step = cycle
        .desk
        .step(heard(VenueReport::Expiry(end(SPY_CALL, "X1", 2, outcome))));
    assert_eq!(step.refused, None);
    // Worth 3.00 for 2.00, less 5 dollars for the exercise and 1.90 for the entry.
    assert_eq!(realized(&cycle.desk), ["19310"]);
    let at_risk = cycle.desk.at_risk();
    assert_eq!(at_risk.realized[0].ts, TsNs(START + CLOSE + SECOND));
    let contract: ContractId = SPY_CALL.parse().unwrap();
    assert_eq!(at_risk.realized[0].expiry, Some(contract.expiry()));
    assert_eq!(open(&cycle.desk), ["200 at 10060000 + 0"]);
    let shares = &at_risk.open[0];
    let stock = Holding::DeliveredStock(UnderlyingId::Spy);
    assert_eq!((&shares.holding, shares.last_trade), (&stock, None));
    assert_eq!(shares.worth(px(50_300)), Some(usd(100_600)));
}

/// What a trade holds beside its entry that can still fill, and nothing of the other trades.
#[test]
fn t_rsk_005_an_entry_that_can_still_fill_names_its_trade() {
    let mut cycle = working();
    cycle.fills(1, "B1", 4, 110, 1);
    let first = cycle.desk.at_risk();
    cycle.enters(1);
    let both = cycle.desk.at_risk();
    let [one, other] = both.entries.as_slice() else {
        panic!("{both:?}");
    };
    assert_eq!(first.entries, std::slice::from_ref(one));
    assert_eq!((one.qty, one.reserved), (6, usd(144)));
    assert_eq!((other.qty, other.reserved), (1, usd(240)));
    assert_eq!(both.reserved(), Some(usd(384)));
    assert_eq!(one.trade_id, first.open[0].trade_id);
    assert_eq!(one.contract, CONTRACT.parse().unwrap());

    assert_eq!(both.without(Some(other.trade_id)), first);
    let others = both.without(Some(one.trade_id));
    assert_eq!((others.open, others.entries), (vec![], vec![other.clone()]));
    assert_eq!(both.without(None), both);
}

/// 30 §4 counts each order, from the moment of its record on.
#[test]
fn t_rsk_005_every_order_counts_at_its_time() {
    let mut cycle = working();
    cycle.waits(5);
    cycle.fills(1, "B1", 4, 110, 1);
    cycle.exits(4);
    let account = &cycle.desk.account;
    let since = |seconds, nanos| account.ordered_since(TsNs(START + seconds * SECOND + nanos));
    assert_eq!(
        (since(0, 0), since(0, 1), since(5, 0), since(5, 1)),
        (2, 1, 1, 0)
    );
}

#[test]
fn t_rsk_005_a_short_lot_has_brought_money_and_takes_some_to_buy_back() {
    let mut cycle = working();
    cycle.exits(1);
    cycle.fills(2, "S1", -1, 150, 1);
    assert_eq!(open(&cycle.desk), ["-1 at -15000 + 95"]);
    let lot = &cycle.desk.at_risk().open[0];
    assert_eq!(lot.worth(px(200)), Some(usd(-200)));
    // The buy that is reported after its sell takes its place before it.
    cycle.fills(1, "B1", 1, 100, 0);
    assert_eq!(realized(&cycle.desk), ["4810"]);
    // And one that the venue takes back leaves nothing.
    cycle.corrects(2, fill(1, "B1", 0, 100, 0));
    let sell = ExecutionReport {
        side: Side::Sell,
        ..fill(2, "S1", 0, 150, 1)
    };
    cycle.corrects(2, sell);
    let nothing = (vec![], vec![], "24000".to_owned());
    assert_eq!(figures(&cycle.desk), nothing);
}

/// All that a trade has closed is together what its last receipt says, but for the fees of what the
/// venue took back, which no closing has. Each share of a fee can be a millionth too high.
pub(super) fn agrees_with_the_receipt(desk: &Desk, receipt: &ReceiptIssued) {
    if matches!(
        receipt.status,
        ReceiptStatus::Provisional | ReceiptStatus::Void
    ) {
        return;
    }
    let realized = desk.at_risk().realized.into_iter();
    let own = realized.filter(|it| it.trade_id == receipt.trade_id);
    let results: Vec<_> = own.map(|it| it.result.unwrap().micros()).collect();
    let share = desk.account.trades.ledger.get(receipt.trade_id).unwrap();
    let together = results.iter().sum::<i128>() - share.fees_of_nothing();
    let too_low = receipt.figures.net.micros() - together;
    let lots = i128::try_from(receipt.figures.lots.len()).unwrap();
    let shares = lots * i128::try_from(results.len()).unwrap();
    assert!((0..=shares).contains(&too_low), "{too_low} {receipt:?}");
}
