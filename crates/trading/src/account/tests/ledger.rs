//! The ledger through the one entry of the account: what an execution and a fee book, once, and
//! what books nothing (09 §1 to §3).

use super::trade::{Cycle, fill, in_contract, unknown_contract};
use super::*;
use intellect_core::enums::Shield;
use intellect_core::event::{ExecutionCorrected, LedgerEntryPosted};
use intellect_core::num::Pct;
use intellect_core::signal_types::{Target, TargetSource};
use intellect_core::trading_types::{
    EntryKind, FeeReport, LedgerAccount, LedgerLine, Lot, Posting, ReportSource,
};
use proptest::prelude::*;
use std::collections::{BTreeMap, VecDeque};

pub(super) const SECOND: i64 = 1_000 * MS;

/// Opens a trade on `CONTRACT`. Its entry and its sell work for 1,000 contracts each, and are
/// number 1 and 2.
fn open(desk: &mut Desk, book: Book) -> TradeId {
    let (trade_id, _) = one_buy(desk, book);
    one_more_sell(desk, trade_id);
    trade_id
}

/// Two such trades, with their orders. Those of the second one are number 3 and 4. No entry goes
/// out beside a sell of what nobody holds, so both entries come before the sells.
fn open_two(desk: &mut Desk) -> [(TradeId, [OrderId; 2]); 2] {
    let entries = [0, 2].map(|before| {
        desk.identified = before;
        (one_buy(desk, Book::Paper), before + 1)
    });
    entries.map(|((trade_id, buys), before)| {
        desk.identified = before;
        (trade_id, [buys, one_more_sell(desk, trade_id)])
    })
}

/// A trade with its entry alone.
fn one_buy(desk: &mut Desk, book: Book) -> (TradeId, OrderId) {
    let step = desk.step(entry(Intent {
        book,
        expires_at: TsNs(START + desk.now + APPROVED_FOR),
        ..intent(1_000)
    }));
    let trade_id = step.records[0].correlation_id.unwrap();
    let trade_id = TradeId::from_bytes(*trade_id.as_bytes()).unwrap();
    let (buys, record) = created(&step);
    desk.step(What::Release(record));
    (trade_id, buys)
}

fn one_more_sell(desk: &mut Desk, trade_id: TradeId) -> OrderId {
    let exit = OrderPurpose::Exit(OrderMark::OwnerFlatten);
    let (sells, record) = created(&desk.sell_of(trade_id, exit, 1_000));
    desk.step(What::Release(record));
    sells
}

fn one_trade() -> (Desk, TradeId) {
    let mut desk = Desk::new();
    let trade_id = open(&mut desk, Book::Paper);
    (desk, trade_id)
}

pub(super) fn key(id: &str, seq: u32) -> ExecKey {
    ExecKey::new(ACCOUNT.parse().unwrap(), id, NonZeroU32::new(seq).unwrap()).unwrap()
}

/// An execution of an order by its number: an odd one buys, an even one sells. The venue saw it
/// `at` seconds after the start.
pub(super) fn of(number: u32, id: &str, qty: i64, cents: i64, at: i64) -> ExecutionReport {
    ExecutionReport {
        ids: numbered(&number.to_string()),
        side: if number % 2 == 1 {
            Side::Buy
        } else {
            Side::Sell
        },
        px: px(cents),
        venue_ts: Some(TsNs(START + at * SECOND)),
        ..execution(id, qty)
    }
}

pub(super) fn is_correction(seq: u32, report: ExecutionReport) -> ExecutionReport {
    ExecutionReport {
        key: key(report.key.native_exec_id(), seq),
        ..report
    }
}

pub(super) fn heard_of(report: ExecutionReport) -> What {
    heard(VenueReport::Execution(report))
}

pub(super) fn cents(amount: i128) -> Money {
    Money::from_micros(amount * 10_000, CurrencyCode::Usd)
}

pub(super) fn fees(id: &str, seq: u32, commission: i128, exchange: Option<i128>) -> FeeReport {
    FeeReport {
        key: key(id, seq),
        commission: cents(commission),
        exchange: exchange.map(cents),
    }
}

pub(super) fn charged(report: FeeReport) -> What {
    heard(VenueReport::Fees(report))
}

fn in_short(key: &ExecKey) -> String {
    format!("{}.{}", key.native_exec_id(), key.correction_seq())
}

/// Without the zeros at its end.
fn number(text: String) -> String {
    match text.split_once('.') {
        Some(_) => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        None => text,
    }
}

/// A line without its contract, which has to be this one: `Dr POS 240`.
fn line(line: &LedgerLine, of: &str) -> String {
    let account = match &line.account {
        LedgerAccount::Position(Holding::Contract(contract)) => {
            assert_eq!(contract.to_string(), of);
            "POS".to_owned()
        }
        account => account.to_string(),
    };
    match line.amount {
        Posting::Debit(amount) => format!("Dr {account} {}", number(amount.amount_text())),
        Posting::Credit(amount) => format!("Cr {account} {}", number(amount.amount_text())),
    }
}

fn posted(entry: &LedgerEntryPosted) -> String {
    posted_in(CONTRACT, entry)
}

pub(super) fn posted_in(contract: &str, entry: &LedgerEntryPosted) -> String {
    let key = match &entry.kind {
        EntryKind::Fill(key)
        | EntryKind::Reversal(key)
        | EntryKind::Fee(key)
        | EntryKind::FeeEstimate(key)
        | EntryKind::FeeCorrection(key)
        | EntryKind::Settlement { key, .. } => in_short(key),
        kind => panic!("{kind:?}"),
    };
    let lines = entry.lines.iter().map(|it| line(it, contract));
    let lines: Vec<_> = lines.collect();
    format!("{} {key}: {}", entry.kind, lines.join(", "))
}

/// The entries of a step in their order.
fn entries(step: &Step) -> Vec<String> {
    let entry = |record: &Record| match &record.event {
        Event::LedgerEntryPosted(entry) => Some(posted(entry)),
        _ => None,
    };
    step.records.iter().filter_map(entry).collect()
}

/// The allocations of a step: what is open at which mean cost, and the lots that changed.
fn allocations(step: &Step) -> Vec<String> {
    let allocation = |record: &Record| {
        let Event::AllocationChanged(changed) = &record.event else {
            return None;
        };
        let lots = changed.lots.iter().map(|lot| {
            let (left, all) = (lot.qty_remaining, lot.qty_open);
            let cost = lot.cost.map(|cost| number(cost.to_string()));
            let cost = cost.unwrap_or("nothing".to_owned());
            format!("{} {left}/{all} at {cost}", in_short(&lot.opened_by))
        });
        let lots: Vec<_> = lots.collect();
        let mean = changed.avg_cost.map(|cost| number(cost.to_string()));
        let mean = mean.map(|cost| format!(" at {cost}"));
        let (open, mean) = (changed.open_qty, mean.unwrap_or_default());
        Some(format!("{open}{mean} [{}]", lots.join(", ")))
    };
    step.records.iter().filter_map(allocation).collect()
}

fn kinds(step: &Step) -> Vec<&'static str> {
    let kind = |record: &Record| match &record.event {
        Event::ExecutionConfirmed(_) => "ExecutionConfirmed",
        Event::ExecutionCorrected(_) => "ExecutionCorrected",
        Event::CommissionReported(_) => "CommissionReported",
        Event::LedgerEntryPosted(_) => "LedgerEntryPosted",
        Event::AllocationChanged(_) => "AllocationChanged",
        Event::RiskReservationReleased(_) => "RiskReservationReleased",
        Event::TradeStateChanged(_) => "TradeStateChanged",
        // The test sells more than is held, and its record says how much that is.
        Event::ProtectionChanged(_) => "ProtectionChanged",
        event => panic!("{event:?}"),
    };
    step.records.iter().map(kind).collect()
}

/// Everything that the records say: the balance of each account and each lot as it is now.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Books {
    pub(super) balances: BTreeMap<String, i128>,
    lots: BTreeMap<String, Lot>,
    /// The open quantity and its mean cost.
    open: Option<(Qty, Option<Px>)>,
}

impl Books {
    pub(super) fn read(&mut self, step: &Step) {
        for record in &step.records {
            match &record.event {
                Event::LedgerEntryPosted(entry) => {
                    let mut sum = 0;
                    for line in &entry.lines {
                        let amount = match line.amount {
                            Posting::Debit(amount) => amount.micros(),
                            Posting::Credit(amount) => -amount.micros(),
                        };
                        sum += amount;
                        *self.balances.entry(line.account.to_string()).or_default() += amount;
                    }
                    assert_eq!(sum, 0, "{entry:?}");
                }
                Event::AllocationChanged(changed) => {
                    self.open = Some((changed.open_qty, changed.avg_cost));
                    for lot in &changed.lots {
                        let id = lot.opened_by.native_exec_id().to_owned();
                        self.lots.insert(id, lot.clone());
                    }
                }
                _ => {}
            }
        }
        self.balances.retain(|_, balance| *balance != 0);
        self.lots.retain(|_, lot| lot.qty_open.get() != 0);
    }

    fn balance(&self, account: &str) -> i128 {
        self.balances.get(account).copied().unwrap_or_default()
    }
}

/// The number of the order, the quantity and the price in cents.
type Fills = &'static [(u32, i64, i64)];

/// 09 §2, the rows of the fills, with the worked cases of 09 §2 and §7 and some more.
#[test]
fn t_acc_002_a_fill_books_the_entry_of_its_row() {
    let cases: [(Fills, &str, &str); 9] = [
        (
            &[(1, 200, 400)],
            "FILL E1.1: Cr CASH 80000, Dr POS 80000",
            "200 at 4 [E1.1 200/200 at 4]",
        ),
        (
            &[(1, 200, 400), (2, 200, 420)],
            "FILL E2.1: Dr CASH 84000, Cr POS 80000, Cr PNL:REALIZED 4000",
            "0 [E1.1 0/200 at 4]",
        ),
        (
            &[(1, 200, 400), (2, 150, 390)],
            "FILL E2.1: Dr CASH 58500, Cr POS 60000, Dr PNL:REALIZED 1500",
            "50 at 4 [E1.1 50/200 at 4]",
        ),
        // At its cost a lot leaves no result.
        (
            &[(1, 1, 400), (2, 1, 400)],
            "FILL E2.1: Dr CASH 400, Cr POS 400",
            "0 [E1.1 0/1 at 4]",
        ),
        (
            &[(2, 1, 120)],
            "FILL E1.1: Dr CASH 120, Cr POS 120",
            "-1 at 1.2 [E1.1 -1/-1 at 1.2]",
        ),
        (
            &[(2, 1, 120), (1, 1, 60)],
            "FILL E2.1: Cr CASH 60, Dr POS 120, Cr PNL:REALIZED 60",
            "0 [E1.1 0/-1 at 1.2]",
        ),
        (
            &[(2, 1, 120), (1, 1, 150)],
            "FILL E2.1: Cr CASH 150, Dr POS 120, Dr PNL:REALIZED 30",
            "0 [E1.1 0/-1 at 1.2]",
        ),
        // The oldest lot closes first, and one that is closed stays so.
        (
            &[(1, 2, 100), (1, 3, 200), (2, 2, 300), (2, 2, 300)],
            "FILL E4.1: Dr CASH 600, Cr POS 400, Cr PNL:REALIZED 200",
            "1 at 2 [E2.1 1/3 at 2]",
        ),
        // One execution closes all that is open and opens the other side with the rest.
        (
            &[(1, 2, 100), (1, 1, 200), (2, 5, 300)],
            "FILL E3.1: Dr CASH 1500, Cr POS 1000, Cr PNL:REALIZED 500",
            "-2 at 3 [E1.1 0/2 at 1, E2.1 0/1 at 2, E3.1 -2/-2 at 3]",
        ),
    ];
    for (fills, expected, open) in cases {
        let (mut desk, _) = one_trade();
        let mut step = Step::default();
        for (at, (number, qty, cents)) in (1..).zip(fills) {
            let report = of(*number, &format!("E{at}"), *qty, *cents, at);
            step = desk.step(heard_of(report));
        }
        assert_eq!(entries(&step), [expected], "{fills:?}");
        assert_eq!(allocations(&step), [open], "{fills:?}");
    }
}

/// 09 §2: the amount is quantity × price × multiplier, and the multiplier is that of the series.
#[test]
fn t_acc_002_every_amount_is_at_the_multiplier_of_the_series() {
    for (multiplier, bought, sold) in [
        (
            1,
            "FILL E1.1: Cr CASH 2, Dr POS 2",
            "FILL E2.1: Dr CASH 1.5, Cr POS 1, Cr PNL:REALIZED 0.5",
        ),
        (
            7,
            "FILL E1.1: Cr CASH 14, Dr POS 14",
            "FILL E2.1: Dr CASH 10.5, Cr POS 7, Cr PNL:REALIZED 3.5",
        ),
        (
            10,
            "FILL E1.1: Cr CASH 20, Dr POS 20",
            "FILL E2.1: Dr CASH 15, Cr POS 10, Cr PNL:REALIZED 5",
        ),
    ] {
        let mut desk = Desk {
            multiplier,
            ..Desk::new()
        };
        open(&mut desk, Book::Paper);
        let step = desk.step(heard_of(of(1, "E1", 2, 100, 1)));
        assert_eq!(entries(&step), [bought]);
        let step = desk.step(heard_of(of(2, "E2", 1, 150, 2)));
        assert_eq!(entries(&step), [sold]);
    }
}

/// The mean is that of the contracts, not that of the lots, which would be 1.50.
#[test]
fn the_mean_cost_counts_every_contract() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 100, 1)));
    let step = desk.step(heard_of(of(1, "E2", 3, 200, 2)));
    assert_eq!(allocations(&step), ["4 at 1.75 [E2.1 3/3 at 2]"]);
    let step = desk.step(heard_of(of(2, "E3", 2, 300, 3)));
    let open = "2 at 2 [E1.1 0/1 at 1, E2.1 2/3 at 2]";
    assert_eq!(allocations(&step), [open]);
}

/// The mean cost is rounded to the nearest micro-dollar, up from the middle. No amount is.
#[test]
fn only_the_mean_cost_is_rounded() {
    for number in [1, 2] {
        let (mut desk, _) = one_trade();
        let mut fill = |id: &str, qty, micros| {
            desk.step(heard_of(ExecutionReport {
                px: Px::from_micros(micros),
                ..of(number, id, qty, 0, 1)
            }))
        };
        fill("E1", 1, 100);
        let step = fill("E2", 1, 101);
        let cost = |step: &Step| {
            let mut books = Books::default();
            books.read(step);
            books.open.unwrap().1.unwrap().micros()
        };
        assert_eq!(cost(&step), 101);
        let step = fill("E3", 3, 100);
        assert_eq!(cost(&step), 100);
        let side = if number == 1 {
            ["Cr", "Dr"]
        } else {
            ["Dr", "Cr"]
        };
        let expected = format!("FILL E3.1: {} CASH 0.03, {} POS 0.03", side[0], side[1]);
        assert_eq!(entries(&step), [expected]);
    }
}

/// 07: the ledger, and what follows from it, come in the item of the execution and after it. Each
/// says which record it follows from.
#[test]
fn an_execution_goes_to_the_ledger_in_its_own_step() {
    let (mut desk, trade_id) = one_trade();
    desk.command = Some(of_the_owner());
    let early = desk.step(charged(fees("E1", 1, 65, Some(30))));
    assert_eq!(kinds(&early), ["CommissionReported"]);
    let step = desk.step(heard_of(of(1, "E1", 1_000, 120, 1)));
    let expected = [
        "ExecutionConfirmed",
        "LedgerEntryPosted",
        "AllocationChanged",
        "LedgerEntryPosted",
        "RiskReservationReleased",
        "TradeStateChanged",
    ];
    assert_eq!(kinds(&step), expected);
    let cause = Some(LinkedId::from(step.records[0].event_id));
    let command = Some(LinkedId::from(of_the_owner().id));
    let causes: Vec<_> = step.records.iter().map(|it| it.causation_id).collect();
    assert_eq!(causes, [command, cause, cause, cause, command, command]);
    for record in &step.records {
        assert_eq!(record.correlation_id, Some(trade_id.into()));
    }
    let Event::LedgerEntryPosted(entry) = &step.records[1].event else {
        panic!("{step:?}");
    };
    assert_eq!(entry.account, ACCOUNT.parse().unwrap());
    assert_eq!((entry.book, entry.trade_id), (Book::Paper, Some(trade_id)));
    let Event::AllocationChanged(changed) = &step.records[2].event else {
        panic!("{step:?}");
    };
    let holding = Holding::Contract(CONTRACT.parse().unwrap());
    assert_eq!(changed.allocation.exposure.holding, holding);
    assert_eq!(changed.allocation.trade_id, trade_id);
    assert_eq!(changed.execution, Some(key("E1", 1)));
    assert_eq!(changed.lots[0].opened_ts, TsNs(START + SECOND));

    // The time of a venue that names none is the one at which it was heard.
    let (mut desk, _) = one_trade();
    desk.now = 5 * SECOND;
    let step = desk.step(filled("E1", 1));
    let mut books = Books::default();
    books.read(&step);
    assert_eq!(books.lots["E1"].opened_ts, TsNs(START + 5 * SECOND));
}

#[test]
fn the_ledger_says_who_manages_a_position() {
    let ticket = |target| {
        let mut entry = intent(1).entry;
        let Entry::Manual { ticket, .. } = &mut entry else {
            panic!("{entry:?}");
        };
        ticket.target = target;
        entry
    };
    let policy = |entry| {
        let mut desk = Desk::new();
        let (_, record) = desk.enter(Intent { entry, ..intent(1) });
        desk.step(What::Release(record));
        let step = desk.step(filled("E1", 1));
        let Event::AllocationChanged(changed) = &step.records[2].event else {
            panic!("{step:?}");
        };
        changed.management
    };
    let none = Management::UserManaged { target_pct: None };
    assert_eq!(policy(ticket(None)), none);
    let pct = Pct::from_micros(30_000);
    let source = TargetSource::Ticket;
    let target_pct = Some(pct);
    let with_target = Management::UserManaged { target_pct };
    let entry = ticket(Some(Target { pct, source }));
    assert_eq!(policy(entry), with_target);
    for shield in [Shield::Rapid, Shield::Day] {
        let mut entry = create::of_a_strategy();
        if let Entry::Strategy { proposal, .. } = &mut entry {
            proposal.exit.shield = shield;
        }
        let of_the_engine = Management::SystemManaged {
            shield,
            target_pct: Some(Pct::from_micros(250_000)),
        };
        assert_eq!(policy(entry), of_the_engine);
    }
}

/// Every entry is in the book of its trade: of a fill, of what takes it back, and of a fee.
#[test]
fn t_acc_002_every_entry_names_its_account_its_book_and_its_trade() {
    for (own, book) in [
        (ACCOUNT, Book::Paper),
        ("ibkr:live:DU1234567", Book::Live),
        ("sim:paper:SIM1", Book::Dry),
    ] {
        let account: AccountRef = own.parse().unwrap();
        let mut desk = Desk::new();
        desk.account = Account::new(account.clone());
        let mut approved = Intent { book, ..intent(10) };
        if let (Entry::Manual { ticket, .. }, true) = (&mut approved.entry, book == Book::Live) {
            ticket.account = account.clone();
        }
        let (_, record) = desk.enter(approved);
        desk.step(What::Release(record));
        let key = |seq| ExecKey::new(account.clone(), "E1", NonZeroU32::new(seq).unwrap()).unwrap();
        let executed = |seq, cents| {
            heard_of(ExecutionReport {
                key: key(seq),
                ..of(1, "E1", 1, cents, 1)
            })
        };
        let paid = |seq, amount| {
            charged(FeeReport {
                key: key(seq),
                ..fees("E1", 1, amount, None)
            })
        };
        let inputs = [executed(1, 100), paid(1, 65), executed(2, 90), paid(2, 70)];
        let steps = inputs.map(|input| desk.step(input));
        let records = steps.iter().flat_map(|step| &step.records);
        let trade_id = steps[0].records[0].correlation_id;
        let trade_id = TradeId::from_bytes(*trade_id.unwrap().as_bytes()).unwrap();
        let mut count = 0;
        for record in records {
            assert_eq!(record.correlation_id, Some(trade_id.into()));
            if let Event::LedgerEntryPosted(entry) = &record.event {
                let names = (&entry.account, entry.book, entry.trade_id);
                assert_eq!(names, (&account, book, Some(trade_id)));
                count += 1;
            }
        }
        assert_eq!(count, 5);
    }
}

/// The venue's time of the first report stands. A correction changes what was traded, not when.
#[test]
fn a_correction_keeps_the_time_of_its_execution_and_names_itself() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 100, 1)));
    desk.step(heard_of(of(1, "E2", 1, 200, 2)));
    let later = desk.step(heard_of(is_correction(2, of(1, "E1", 1, 110, 9))));
    let Event::AllocationChanged(changed) = &later.records.last().unwrap().event else {
        panic!("{later:?}");
    };
    assert_eq!(changed.execution, Some(key("E1", 2)));
    assert_eq!(changed.lots[0].opened_ts, TsNs(START + SECOND));
    // So it is the first one that is sold.
    let step = desk.step(heard_of(of(2, "E3", 1, 300, 10)));
    let expected = "FILL E3.1: Dr CASH 300, Cr POS 110, Cr PNL:REALIZED 190";
    assert_eq!(entries(&step), [expected]);
}

/// Whatever the way it comes on, and also when it came before as one that no order took.
#[test]
fn t_acc_001_an_execution_counts_once() {
    let (mut desk, _) = one_trade();
    let of_nobody = ExecutionReport {
        ids: ReportedIds::default(),
        ..of(1, "E1", 4, 120, 1)
    };
    let own = || of(1, "E1", 4, 120, 1);
    let history = |execution| VenueReport::Executions {
        answer_to: NO,
        account: ACCOUNT.parse().unwrap(),
        since: TsNs(START),
        executions: vec![execution],
    };
    let step = desk.step(heard_of(of_nobody.clone()));
    assert_eq!(kinds(&step), ["ExecutionConfirmed"]);
    let step = desk.step(heard_of(own()));
    assert_eq!(entries(&step), ["FILL E1.1: Cr CASH 480, Dr POS 480"]);
    assert_eq!(allocations(&step), ["4 at 1.2 [E1.1 4/4 at 1.2]"]);
    for again in [
        heard_of(own()),
        heard_of(of_nobody.clone()),
        heard(history(own())),
        heard(history(of_nobody.clone())),
        // Another order names it too. It stays with the one that has it.
        heard_of(ExecutionReport {
            ids: numbered("2"),
            side: Side::Sell,
            ..own()
        }),
    ] {
        assert_eq!(desk.step(again), Step::default());
    }

    // The one that waited is done too: no id that the order learns later brings it again.
    let mut desk = Desk::new();
    open(&mut desk, Book::Paper);
    let by_host = ReportedIds {
        host_ids: vec![native("H1")],
        ..ReportedIds::default()
    };
    desk.step(heard_of(ExecutionReport {
        ids: by_host.clone(),
        ..own()
    }));
    desk.step(heard_of(is_correction(2, of(1, "E1", 3, 120, 1))));
    let step = desk.step(heard_of(ExecutionReport {
        ids: ReportedIds {
            host_ids: by_host.host_ids,
            ..numbered("1")
        },
        ..of(1, "E2", 1, 120, 2)
    }));
    assert_eq!(
        kinds(&step)[1..],
        ["LedgerEntryPosted", "AllocationChanged"]
    );
    assert_eq!(allocations(&step), ["4 at 1.2 [E2.1 1/1 at 1.2]"]);
}

/// The reconciliation takes the list over. A position behind one of these has no protection.
#[test]
fn an_execution_that_nobody_took_stays_in_the_list_until_an_order_takes_it() {
    let (mut desk, _) = one_trade();
    let of_nobody = |report| ExecutionReport {
        ids: ReportedIds::default(),
        ..report
    };
    let first = of(1, "E1", 4, 120, 1);
    let of_the_other_side = ExecutionReport {
        side: Side::Sell,
        ..of(1, "E2", 1, 120, 2)
    };
    let all = [
        of_nobody(first.clone()),
        of_nobody(is_correction(2, first.clone())),
        of_the_other_side,
        of_nobody(of(1, "E3", 1, -1, 3)),
    ];
    for report in &all {
        desk.step(heard_of(report.clone()));
    }
    assert_eq!(waiting(&desk), all);
    desk.step(heard_of(is_correction(2, first)));
    assert_eq!(waiting(&desk), all[2..]);
}

/// The executions that nobody has taken.
fn waiting(desk: &Desk) -> Vec<ExecutionReport> {
    desk.account.trades.ledger.unmatched().cloned().collect()
}

/// The next number of an execution, under ids that say something else.
fn under(ids: ReportedIds, seq: u32, report: ExecutionReport) -> ExecutionReport {
    let ids_of_it = ExecutionReport { ids, ..report };
    is_correction(seq, ids_of_it)
}

fn by_host(id: &str) -> ReportedIds {
    ReportedIds {
        host_ids: vec![native(id)],
        ..ReportedIds::default()
    }
}

/// Order 1 and 2 are of the first trade, 3 and 4 of the second one, and 5 is one more sell of the
/// first.
fn two_trades() -> (Desk, [OrderId; 5]) {
    let mut desk = Desk::new();
    let [(first, [one, two]), (_, [three, four])] = open_two(&mut desk);
    let five = one_more_sell(&mut desk, first);
    (desk, [one, two, three, four, five])
}

/// How much each order has filled.
fn filled_of(desk: &Desk, orders: [OrderId; 5]) -> [u32; 5] {
    orders.map(|id| desk.account.order(id).unwrap().filled_qty())
}

/// 05 §1a: the account and the id of the venue are the name of an execution. An order that a
/// correction names is not.
#[test]
fn t_acc_001_a_correction_goes_to_the_order_that_has_the_execution() {
    let bought = of(1, "E1", 2, 100, 1);
    let sold = of(2, "E2", 1, 130, 2);
    for ids in [
        numbered("3"),
        numbered("5"),
        numbered("9"),
        by_host("H9"),
        ReportedIds::default(),
    ] {
        let (mut desk, orders) = two_trades();
        let first = desk.step(heard_of(bought.clone()));
        let step = desk.step(heard_of(under(ids.clone(), 2, of(1, "E1", 3, 100, 1))));
        let trade_id = |step: &Step| step.records[0].correlation_id;
        assert_eq!(trade_id(&step), trade_id(&first));
        let expected = [
            "REVERSAL E1.1: Dr CASH 200, Cr POS 200",
            "FILL E1.2: Cr CASH 300, Dr POS 300",
        ];
        assert_eq!(entries(&step), expected, "{ids:?}");
        desk.step(heard_of(sold.clone()));
        desk.step(heard_of(under(ids, 2, of(2, "E2", 3, 130, 2))));
        assert_eq!(filled_of(&desk, orders), [3, 3, 0, 0, 0]);
        assert_eq!(waiting(&desk), []);
    }
}

/// It came first, and what it corrects later. The ids that it has are those of another order.
#[test]
fn t_acc_001_a_correction_that_waited_goes_to_the_order_that_has_the_execution() {
    let teaches = |desk: &mut Desk, number: &str| {
        desk.step(told_of(OrderReport {
            order_id: None,
            ids: ReportedIds {
                host_ids: by_host("H3").host_ids,
                ..numbered(number)
            },
            ..report(some_order(desk), ReportedStatus::Working, 0)
        }))
    };
    let corrected = |seq, qty| heard_of(under(by_host("H3"), seq, of(1, "E1", qty, 100, 1)));
    let (mut desk, orders) = two_trades();
    desk.step(corrected(3, 4));
    desk.step(corrected(2, 3));
    let step = desk.step(heard_of(of(1, "E1", 2, 100, 1)));
    let expected = [
        "FILL E1.1: Cr CASH 200, Dr POS 200",
        "REVERSAL E1.1: Dr CASH 200, Cr POS 200",
        "FILL E1.3: Cr CASH 400, Dr POS 400",
    ];
    assert_eq!(entries(&step), expected);
    // The other order learns those ids, and nothing comes of it.
    assert_eq!(entries(&teaches(&mut desk, "3")), [""; 0]);
    assert_eq!(filled_of(&desk, orders), [4, 0, 0, 0, 0]);

    // The ids of a correction are not those of the order that takes it: the next execution under
    // them is one of the other order.
    let (mut desk, orders) = two_trades();
    desk.step(heard_of(of(1, "E1", 2, 100, 1)));
    desk.step(corrected(2, 3));
    teaches(&mut desk, "3");
    let next = under(by_host("H3"), 1, of(3, "E2", 1, 100, 2));
    desk.step(heard_of(next));
    assert_eq!(filled_of(&desk, orders), [3, 0, 1, 0, 0]);

    // Ids that name the order itself are its ids.
    let (mut desk, orders) = two_trades();
    desk.step(heard_of(of(1, "E1", 2, 100, 1)));
    let ids = ReportedIds {
        host_ids: by_host("H1").host_ids,
        ..numbered("1")
    };
    desk.step(heard_of(under(ids, 2, of(1, "E1", 3, 100, 1))));
    desk.step(heard_of(under(by_host("H1"), 1, of(1, "E2", 1, 100, 2))));
    assert_eq!(filled_of(&desk, orders), [4, 0, 0, 0, 0]);
}

/// A correction that says the other side or another contract is none of that execution, whatever it
/// calls itself.
#[test]
fn t_acc_001_a_correction_that_contradicts_its_execution_moves_nothing() {
    let other = Holding::Contract("SPY:SPY:20261112:591:C".parse().unwrap());
    for wrong in [
        of(2, "E1", 3, 100, 1),
        ExecutionReport {
            contract: ReportedContract {
                native: "1".to_owned(),
                holding: Some(other),
            },
            ..of(1, "E1", 3, 100, 1)
        },
    ] {
        let wrong = is_correction(2, wrong);
        let is_kept = |step: &Step| {
            let fact = BrokerFact::Unmatched(wrong.clone());
            let trade_id = None;
            let kept = ExecutionConfirmed { fact, trade_id };
            only_records(step) == [Event::ExecutionConfirmed(kept)]
        };
        let (mut desk, orders) = two_trades();
        desk.step(heard_of(of(1, "E1", 2, 100, 1)));
        assert!(is_kept(&desk.step(heard_of(wrong.clone()))));
        assert_eq!(desk.step(heard_of(wrong.clone())), Step::default());
        assert_eq!(filled_of(&desk, orders), [2, 0, 0, 0, 0]);
        // The other way round.
        let (mut desk, orders) = two_trades();
        let of_nobody = under(ReportedIds::default(), 2, wrong.clone());
        desk.step(heard_of(of_nobody.clone()));
        desk.step(heard_of(of(1, "E1", 2, 100, 1)));
        assert_eq!(filled_of(&desk, orders), [2, 0, 0, 0, 0]);
        assert_eq!(waiting(&desk), [of_nobody]);
    }
}

/// An execution in a contract that the mapping does not know can be one of any order of the
/// account. So nobody proves that an order was never accepted, or that it has filled no more, until
/// the venue takes the execution back or names its contract.
#[test]
fn t_fsm_140_an_execution_in_an_unknown_contract_can_be_one_of_any_order() {
    let of_nobody = |contract| ExecutionReport {
        ids: numbered("77"),
        contract,
        ..execution("a", 4)
    };
    let another = in_contract("SPY:SPY:20261112:591:C");
    let taken_back = corrected(&of_nobody(unknown_contract()), 2, 0);
    let named = corrected(&of_nobody(another), 2, 4);
    for end_of_it in [taken_back, named] {
        let (mut desk, order_id) = Desk::with_order(OrderState::Submitting);
        desk.step(heard_of(of_nobody(unknown_contract())));
        almost_never_accepted(&mut desk, order_id);
        desk.broker_holds_nothing();
        assert!(matches!(desk.state(order_id), OrderState::Unknown(_)));
        desk.step(heard_of(end_of_it.clone()));
        assert_eq!(desk.state(order_id), OrderState::NotAccepted);

        let (mut desk, order_id) = Desk::with_order(OrderState::Acked);
        desk.step(heard_of(of_nobody(unknown_contract())));
        let ended = |desk: &mut Desk| {
            for _ in 0..2 {
                desk.step(told(OrderReport {
                    filled: None,
                    ..report(order_id, ReportedStatus::Cancelled, 0)
                }));
                desk.step(the_history(vec![]));
            }
            desk.state(order_id) == OrderState::Cancelled
        };
        assert!(!ended(&mut desk));
        desk.step(heard_of(end_of_it));
        assert!(ended(&mut desk));
    }
}

/// The venue named no time. It is the time at which the engine heard of it, not the one at which it
/// learned whose it is.
#[test]
fn an_execution_that_waited_has_the_time_at_which_it_was_heard() {
    let (mut desk, _) = one_trade();
    let timeless = |ids, report| {
        heard_of(ExecutionReport {
            venue_ts: None,
            ..under(ids, 1, report)
        })
    };
    let at = |second| second * SECOND;
    desk.now = at(1);
    desk.step(timeless(by_host("H1"), of(1, "E1", 1, 100, 1)));
    desk.now = at(2);
    desk.step(timeless(numbered("1"), of(1, "E2", 1, 200, 2)));
    desk.now = at(3);
    let ids = ReportedIds {
        host_ids: by_host("H1").host_ids,
        ..numbered("1")
    };
    let mut books = Books::default();
    books.read(&desk.step(timeless(ids, of(1, "E3", 1, 300, 3))));
    let times = ["E1", "E3"].map(|id| books.lots[id].opened_ts);
    assert_eq!(times, [at(1), at(3)].map(|at| TsNs(START + at)));
    let step = desk.step(heard_of(of(2, "S1", 1, 400, 4)));
    let expected = "FILL S1.1: Dr CASH 400, Cr POS 100, Cr PNL:REALIZED 300";
    assert_eq!(entries(&step), [expected]);
}

/// 09 §3, ADR-0052: a correction keeps the time of what it corrects, also when that still waits for
/// an order. So the lots close in the same order as when the first word had named it.
#[test]
fn a_correction_has_the_time_of_the_first_word_that_waited() {
    let of_nobody = |seq, at: Option<i64>, desk: &mut Desk| {
        let report = under(ReportedIds::default(), seq, of(1, "E1", 1, 100, 0));
        let venue_ts = at.map(|at| TsNs(START + at * SECOND));
        desk.step(heard_of(ExecutionReport { venue_ts, ..report }));
    };
    // The first word has a time of the venue's own, or the one at which it was heard.
    for (first, second) in [(Some(1), None), (None, None), (Some(1), Some(8))] {
        let (mut desk, _) = one_trade();
        desk.now = SECOND;
        of_nobody(1, first, &mut desk);
        desk.now = 9 * SECOND;
        if second.is_some() {
            of_nobody(2, second, &mut desk);
        }
        desk.step(heard_of(of(1, "E2", 1, 300, 2)));
        let step = desk.step(heard_of(is_correction(3, of(1, "E1", 1, 100, 7))));
        let lots = ["2 at 2 [E1.3 1/1 at 1]"];
        assert_eq!(allocations(&step), lots);
        assert_eq!(waiting(&desk), []);
        let step = desk.step(heard_of(of(2, "S1", 1, 400, 10)));
        let expected = "FILL S1.1: Dr CASH 400, Cr POS 100, Cr PNL:REALIZED 300";
        assert_eq!(entries(&step), [expected], "{first:?} {second:?}");
    }
}

/// Each fits, and all together do not. The money of the one that finds no room is missing, also
/// when it is the execution that brought the others and they have taken its room.
#[test]
fn the_money_of_what_waited_is_judged_when_its_turn_comes() {
    let half = |ids, number, id| {
        heard_of(ExecutionReport {
            px: Px::from_micros(i64::MAX / 200),
            ..under(ids, 1, of(number, id, 1, 0, 1))
        })
    };
    let ids = || ReportedIds {
        host_ids: by_host("H1").host_ids,
        ..numbered("1")
    };
    let (mut desk, _) = one_trade();
    for id in ["E1", "E2", "E3"] {
        desk.step(half(by_host("H1"), 1, id));
    }
    let learned = OrderReport {
        order_id: None,
        ids: ids(),
        ..report(some_order(&desk), ReportedStatus::Working, 0)
    };
    let is_third_without_money = |step: &Step, desk: &Desk| {
        assert_eq!(entries(step).len(), 2);
        assert_eq!(waiting(desk), []);
        let last = allocations(step).pop().unwrap();
        assert!(last.starts_with("3 at "), "{last}");
        assert!(last.ends_with("[E3.1 1/1 at nothing]"), "{last}");
    };
    let step = desk.step(told_of(learned));
    is_third_without_money(&step, &desk);

    let (mut desk, _) = one_trade();
    for id in ["E1", "E2"] {
        desk.step(half(by_host("H1"), 1, id));
    }
    let step = desk.step(half(ids(), 1, "E3"));
    is_third_without_money(&step, &desk);
}

/// REQ-ACC-002, 10 §4: the check of the ledger itself. No input makes such an entry, so the test
/// makes one.
#[test]
fn t_acc_002_an_entry_that_does_not_balance_is_named_and_not_recorded() {
    let (mut desk, trade_id) = one_trade();
    let booked = desk.step(heard_of(of(1, "E1", 1, 120, 1)));
    let [executed, entry, allocation] = &booked.records[..3] else {
        panic!("{booked:?}");
    };
    let Event::LedgerEntryPosted(right) = &entry.event else {
        panic!("{entry:?}");
    };
    for (first, is_right) in [(120, true), (121, false), (119, false)] {
        let mut posted = right.clone();
        posted.lines[0].amount = Posting::Credit(cents(first * 100));
        let step = desk.in_a_turn(|_, turn| {
            let trade_id = Some(trade_id);
            let cause = turn.record(trade_id, executed.event.clone())?;
            let follows = [Event::LedgerEntryPosted(posted), allocation.event.clone()];
            turn.record_after(cause, trade_id, follows)
        });
        let named = Refusal::Unbalanced(EntryKind::Fill(key("E1", 1)));
        assert_eq!(step.refused, (!is_right).then_some(named));
        let expected = [&executed.event, &entry.event, &allocation.event];
        let recorded: Vec<_> = step.records.iter().map(|it| &it.event).collect();
        if is_right {
            assert_eq!(recorded, expected);
        } else {
            assert_eq!(recorded, [expected[0], expected[2]]);
        }
    }
}

/// The paper account and the live one of the same venue have the same number here, and the venue
/// gives its ids again in each.
#[test]
fn r2_env_isolation_the_same_id_in_paper_and_live_is_two_executions() {
    let accounts = [ACCOUNT, "ibkr:live:DU1234567"];
    counts_for_its_own_account(accounts);
}

#[test]
fn r2_exec_id_scope_the_same_id_of_two_accounts_and_two_brokers_is_as_many_executions() {
    counts_for_its_own_account([ACCOUNT, "ibkr:paper:DU7654321"]);
    counts_for_its_own_account([ACCOUNT, "tastytrade:paper:5WT00001"]);
}

/// Two accounts hear the same id, and then a correction of the first one. Each hears of the other
/// too, as from a venue that mixes them up.
fn counts_for_its_own_account(accounts: [&'static str; 2]) {
    let mut desks = accounts.map(|account| {
        let mut desk = Desk {
            account: Account::new(account.parse().unwrap()),
            ..Desk::new()
        };
        let mut intent = Intent {
            book: if account.contains("live") {
                Book::Live
            } else {
                Book::Paper
            },
            ..intent(10)
        };
        if let Entry::Manual { ticket, .. } = &mut intent.entry {
            ticket.account = account.parse().unwrap();
        }
        let (_, record) = desk.enter(intent);
        desk.step(What::Release(record));
        desk
    });
    let of_account = |account: &str, seq: u32, qty| {
        let seq = NonZeroU32::new(seq).unwrap();
        heard_of(ExecutionReport {
            key: ExecKey::new(account.parse().unwrap(), "E1", seq).unwrap(),
            ..of(1, "E1", qty, 120, 1)
        })
    };
    for (desk, own) in desks.iter_mut().zip(accounts) {
        for account in accounts {
            let step = desk.step(of_account(account, 1, 4));
            if account != own {
                // It is a fact, and it moves nothing here.
                assert_eq!(kinds(&step), ["ExecutionConfirmed"]);
                continue;
            }
            assert_eq!(entries(&step), ["FILL E1.1: Cr CASH 480, Dr POS 480"]);
            let Event::LedgerEntryPosted(entry) = &step.records[1].event else {
                panic!("{step:?}");
            };
            assert_eq!(entry.account, own.parse().unwrap());
            let is_live = own.contains("live");
            assert_eq!(entry.book == Book::Live, is_live);
        }
    }
    let [first, second] = &mut desks;
    let step = first.step(of_account(accounts[0], 2, 3));
    let expected = [
        "REVERSAL E1.1: Dr CASH 480, Cr POS 480",
        "FILL E1.2: Cr CASH 360, Dr POS 360",
    ];
    assert_eq!(entries(&step), expected);
    let step = second.step(of_account(accounts[0], 2, 3));
    assert_eq!(kinds(&step), ["ExecutionConfirmed"]);
}

/// REQ-ACC-003: lots close inside their trade, never in another one with the same contract.
#[test]
fn t_acc_003_two_trades_of_one_contract_keep_their_own_lots() {
    let mut desk = Desk::new();
    let trades = open_two(&mut desk).map(|(trade_id, _)| trade_id);
    let mut step = |report| {
        let step = desk.step(heard_of(report));
        let trade_id = step.records[0].correlation_id;
        let entry = entries(&step).concat();
        (trade_id, entry, allocations(&step).concat())
    };
    let first = Some(LinkedId::from(trades[0]));
    let second = Some(LinkedId::from(trades[1]));
    let is = |trade, entry: &str, open: &str| (trade, entry.to_owned(), open.to_owned());
    assert_eq!(
        step(of(1, "E1", 1, 100, 1)),
        is(
            first,
            "FILL E1.1: Cr CASH 100, Dr POS 100",
            "1 at 1 [E1.1 1/1 at 1]"
        )
    );
    assert_eq!(
        step(of(3, "E2", 2, 200, 2)),
        is(
            second,
            "FILL E2.1: Cr CASH 400, Dr POS 400",
            "2 at 2 [E2.1 2/2 at 2]"
        )
    );
    assert_eq!(
        step(of(4, "E3", 1, 300, 3)),
        is(
            second,
            "FILL E3.1: Dr CASH 300, Cr POS 200, Cr PNL:REALIZED 100",
            "1 at 2 [E2.1 1/2 at 2]"
        )
    );
    // A correction in one trade leaves the other alone.
    assert_eq!(
        step(is_correction(2, of(1, "E1", 1, 90, 1))),
        is(
            first,
            "REVERSAL E1.1: Dr CASH 100, Cr POS 100FILL E1.2: Cr CASH 90, Dr POS 90",
            "1 at 0.9 [E1.1 1/1 at 0.9]"
        )
    );
}

/// REQ-SAF-005, for an entry and for a sell with a position behind it.
#[test]
fn t_saf_005_an_acknowledgement_moves_no_position_and_no_money() {
    for status in every_status() {
        for source in [ReportSource::Stream, ReportSource::Query] {
            let (mut desk, _) = one_trade();
            desk.step(heard_of(of(1, "E1", 4, 120, 1)));
            for number in ["1", "2"] {
                for filled in [0, 4, 1_000] {
                    let mut desk = desk.copy();
                    let told = OrderReport {
                        order_id: None,
                        ids: numbered(number),
                        answer_to: answer_to(source),
                        ..report(some_order(&desk), status.clone(), filled)
                    };
                    let step = desk.step(told_of(told));
                    let is_booked = |record: &Record| {
                        let is_protection = matches!(record.event, Event::ProtectionChanged(_));
                        is_of_the_trade(&record.event) && !is_protection
                    };
                    assert!(!step.records.iter().any(is_booked), "{status:?}");
                    // The next sell finds the position as it was.
                    let sell = desk.step(heard_of(of(2, "E2", 4, 130, 2)));
                    let expected = "FILL E2.1: Dr CASH 520, Cr POS 480, Cr PNL:REALIZED 40";
                    assert_eq!(entries(&sell), [expected], "{status:?}");
                    assert_eq!(allocations(&sell), ["0 [E1.1 0/4 at 1.2]"]);
                }
            }
        }
    }
}

/// `report` needs an id. The one that is asked for here is that of no order.
fn some_order(desk: &Desk) -> OrderId {
    OrderId::draw(&mut SeededIds::new(9), TsNs(START + desk.now)).unwrap()
}

pub(super) fn told_of(report: OrderReport) -> What {
    heard(VenueReport::Order(report))
}

/// The simulator sells at the market for 0.00 when the bid is one tick.
#[test]
fn a_fill_at_zero_is_booked() {
    let (mut desk, _) = one_trade();
    let step = desk.step(heard_of(of(1, "E1", 2, 0, 1)));
    assert_eq!(entries(&step), ["FILL E1.1: Dr CASH 0, Dr POS 0"]);
    assert_eq!(allocations(&step), ["2 at 0 [E1.1 2/2 at 0]"]);
    desk.step(heard_of(of(1, "E2", 1, 120, 2)));
    let step = desk.step(heard_of(of(2, "E3", 3, 0, 3)));
    let expected = "FILL E3.1: Dr CASH 0, Cr POS 120, Dr PNL:REALIZED 120";
    assert_eq!(entries(&step), [expected]);
    let step = desk.step(charged(fees("E3", 1, 195, Some(90))));
    let expected = "FEE E3.1: Dr FEES:COMMISSION 1.95, Dr FEES:EXCHANGE 0.9, Cr CASH 2.85";
    assert_eq!(entries(&step), [expected]);
}

/// What the order of an execution has filled by the record of it, and at which mean price.
fn order_after(step: &Step) -> (u32, Option<Px>) {
    let of_order = |record: &Record| match &record.event {
        Event::ExecutionConfirmed(now)
        | Event::ExecutionCorrected(ExecutionCorrected { now, .. }) => match &now.fact {
            BrokerFact::Fill { order, .. } => Some((order.filled_qty, order.avg_px)),
            _ => None,
        },
        _ => None,
    };
    step.records.iter().find_map(of_order).unwrap()
}

/// 09 §3, ADR-0052: the record of an execution without a price that can be booked is one of its
/// order, and its contracts count at once. Only the money is missing.
#[test]
fn an_execution_whose_money_cannot_be_booked_counts_with_its_quantity() {
    // The smallest price below zero, and the smallest amount above what the journal holds.
    let most = i64::MAX / 100;
    for (qty, micros, is_taken) in [
        (1, -1, false),
        (1, i64::MIN, false),
        (1, most, true),
        (1, most + 1, false),
        (2, most / 2, true),
        (2, most / 2 + 1, false),
        (1_000_000, i64::MAX, false),
    ] {
        for number in [1, 2] {
            let (mut desk, trade_id) = one_trade();
            let bad = ExecutionReport {
                px: Px::from_micros(micros),
                ..of(number, "E1", qty, 0, 1)
            };
            let step = desk.step(heard_of(bad.clone()));
            assert_eq!(!entries(&step).is_empty(), is_taken, "{qty} at {micros}");
            let filled = u32::try_from(qty).unwrap();
            let price = is_taken.then_some(bad.px);
            assert_eq!(order_after(&step), (filled, price));
            assert_eq!(waiting(&desk), []);
            if is_taken {
                continue;
            }
            let held = if number == 1 { qty } else { -qty };
            let nothing = format!("{held} [E1.1 {held}/{held} at nothing]");
            assert_eq!(allocations(&step), [nothing]);
            assert_eq!(step.records[0].correlation_id, Some(trade_id.into()));
            assert_eq!(desk.step(heard_of(bad)), Step::default());
            // The next one has a price, and it is that of the average.
            let step = desk.step(heard_of(of(number, "E2", 1, 120, 2)));
            assert_eq!(order_after(&step), (filled + 1, Some(px(120))));
            let one = held.signum();
            let open = format!("{} at 1.2 [E2.1 {one}/{one} at 1.2]", held + one);
            assert_eq!(allocations(&step), [open]);
        }
    }
    // It is the sum of a trade that has to fit, of what it sold too.
    for (first, second) in [(1, 2), (2, 1), (1, 1), (2, 2)] {
        let (mut desk, _) = one_trade();
        let half = |number, id, micros| {
            heard_of(ExecutionReport {
                px: Px::from_micros(micros),
                ..of(number, id, 1, 0, 1)
            })
        };
        desk.step(half(first, "E1", most / 2));
        let too_much = desk.step(half(second, "E2", most / 2 + 1));
        assert_eq!(entries(&too_much), [""; 0]);
        // It takes no room from the next one.
        let fits = desk.step(half(second, "E3", most / 2));
        assert_eq!(entries(&fits).len(), 1);
    }
}

/// No entry is made of the sells that close what has no cost. The correction that names a price
/// brings them all.
#[test]
fn a_sell_of_what_has_no_cost_books_nothing_until_a_price_comes() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 2, -1, 1)));
    desk.step(heard_of(of(1, "E2", 2, 120, 2)));
    // It closes the one without a cost, and then one of the other lot.
    let step = desk.step(heard_of(of(2, "S1", 3, 150, 3)));
    assert_eq!(entries(&step), [""; 0]);
    let open = "1 at 1.2 [E1.1 0/2 at nothing, E2.1 1/2 at 1.2]";
    assert_eq!(allocations(&step), [open]);
    assert!(!desk.account.is_booked());
    // The next one closes only what has a cost.
    let step = desk.step(heard_of(of(2, "S2", 1, 140, 4)));
    let expected = "FILL S2.1: Dr CASH 140, Cr POS 120, Cr PNL:REALIZED 20";
    assert_eq!(entries(&step), [expected]);

    let step = desk.step(heard_of(is_correction(2, of(1, "E1", 2, 100, 1))));
    let expected = [
        "FILL E1.2: Cr CASH 200, Dr POS 200",
        "FILL S1.1: Dr CASH 450, Cr POS 320, Cr PNL:REALIZED 130",
    ];
    assert_eq!(entries(&step), expected);
    assert_eq!(allocations(&step), ["0 [E1.1 0/2 at 1]"]);
    assert!(desk.account.is_booked());
}

/// A correction to a price that cannot be booked takes the entries back. The earlier price stays in
/// the average, for the target and the stops, until one comes that can be booked.
#[test]
fn the_last_price_that_could_be_booked_stays_in_the_average() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 100, 1)));
    desk.step(heard_of(of(1, "E2", 1, 200, 2)));
    let step = desk.step(heard_of(is_correction(2, of(1, "E1", 3, -1, 1))));
    let expected = ["REVERSAL E1.1: Dr CASH 100, Cr POS 100"];
    assert_eq!(entries(&step), expected);
    assert_eq!(allocations(&step), ["4 at 1.25 [E1.1 3/3 at nothing]"]);
    assert_eq!(order_after(&step), (4, Some(px(125))));
    // The next one says nothing new about the money.
    let step = desk.step(heard_of(is_correction(3, of(1, "E1", 1, -5, 1))));
    assert_eq!(entries(&step), [""; 0]);
    assert_eq!(allocations(&step), ["2 at 1.5 [E1.1 1/1 at nothing]"]);
    assert_eq!(order_after(&step), (2, Some(px(150))));
    let step = desk.step(heard_of(is_correction(4, of(1, "E1", 1, 400, 1))));
    let expected = ["FILL E1.4: Cr CASH 400, Dr POS 400"];
    assert_eq!(entries(&step), expected);
    assert_eq!(allocations(&step), ["2 at 3 [E1.1 1/1 at 4]"]);
    assert_eq!(order_after(&step), (2, Some(px(300))));
}

/// An earlier word can still wait for its order when a later one names it. Its price counts too,
/// and of several the last one that could be booked.
#[test]
fn a_price_that_waited_for_its_order_stays_in_the_average() {
    for (waited, counted) in [
        (&[400][..], Some(400)),
        (&[400, 410], Some(410)),
        (&[410, 400], Some(400)),
        (&[400, -1], Some(400)),
        (&[-1], None),
    ] {
        let (mut desk, _) = one_trade();
        for (seq, cents) in (1..).zip(waited) {
            let of_nobody = under(ReportedIds::default(), seq, of(1, "E1", 2, *cents, 1));
            let step = desk.step(heard_of(of_nobody));
            assert_eq!(kinds(&step).len(), 1, "{step:?}");
        }
        assert_eq!(waiting(&desk).len(), waited.len());
        let step = desk.step(heard_of(is_correction(9, of(1, "E1", 2, -1, 1))));
        assert_eq!(entries(&step), [""; 0]);
        assert_eq!(order_after(&step), (2, counted.map(px)));
        let average = counted.map(|cents| format!(" at {}", cents as f64 / 100.0));
        let average = average.unwrap_or_default();
        let expected = format!("2{average} [E1.9 2/2 at nothing]");
        assert_eq!(allocations(&step), [expected]);
    }
}

/// A word that contradicts its order names the price of something else. Of the contract alone it
/// can say nothing, and then it contradicts nobody.
#[test]
fn the_price_of_another_contract_or_side_does_not_count() {
    let another = || Some(Holding::Contract("SPY:SPY:20261112:595:C".parse().unwrap()));
    let said = |holding: Option<Holding>, side| {
        let native = "756733".to_owned();
        ExecutionReport {
            contract: ReportedContract { native, holding },
            side,
            ..of(1, "E1", 2, 900, 1)
        }
    };
    let own = of(1, "E1", 2, 900, 1).contract.holding;
    for (report, counted) in [
        (said(own.clone(), Side::Buy), Some(900)),
        (said(None, Side::Buy), Some(900)),
        (said(another(), Side::Buy), None),
        (said(own, Side::Sell), None),
    ] {
        for is_booked in [false, true] {
            let (mut desk, _) = one_trade();
            if is_booked {
                desk.step(heard_of(of(1, "E1", 2, 400, 1)));
            }
            desk.step(heard_of(under(ReportedIds::default(), 2, report.clone())));
            let step = desk.step(heard_of(is_correction(3, of(1, "E1", 2, -1, 1))));
            let expected = counted.or(is_booked.then_some(400));
            assert_eq!(order_after(&step), (2, expected.map(px)), "{report:?}");
        }
    }
}

/// One order that two trades share, because a part of it came after the first one had ended. Its
/// average price is over both, and the other order of the chain has its own. That a restart works
/// out the same is part of every step.
#[test]
fn the_average_price_of_an_order_is_over_the_whole_chain() {
    let mut cycle = Cycle::closed(10);
    let mut hears = |report: ExecutionReport| {
        let step = cycle.desk.step(heard_of(report));
        cycle.reads(&step);
        order_after(&step)
    };
    // Late fills of both orders go to a new trade.
    assert_eq!(hears(fill(1, "B2", 5, 430, 3)), (15, Some(px(410))));
    assert_eq!(hears(fill(2, "S2", -5, 450, 4)), (15, Some(px(430))));
    // One without a price that can be booked counts with its quantity alone.
    assert_eq!(hears(fill(1, "B3", 5, -1, 5)), (20, Some(px(410))));
    let priced = is_correction(2, fill(1, "B3", 5, 470, 5));
    assert_eq!(hears(priced), (20, Some(px(425))));
    // A part of the corrected execution stays in the first trade, and the new one has the rest.
    let more = is_correction(2, fill(1, "B1", 30, 410, 1));
    assert_eq!(hears(more), (40, Some(px(420))));
    let gone = is_correction(3, fill(1, "B1", 0, 410, 1));
    assert_eq!(hears(gone), (10, Some(px(450))));
    assert_eq!(cycle.trades.len(), 2);

    // Of an order that has filled at no known price there is no average, and it is not zero.
    let (mut desk, _) = one_trade();
    let step = desk.step(heard_of(of(1, "E1", 2, -1, 1)));
    assert_eq!(order_after(&step), (2, None));
    let step = desk.step(heard_of(of(1, "E2", 0, 120, 2)));
    assert_eq!(order_after(&step), (2, None));
}

/// 10 §4, ADR-0052: an entry that does not balance is not written. Its price is a valid one, so it
/// counts in the average.
#[test]
fn an_execution_whose_entry_does_not_balance_counts_with_its_quantity_and_its_price() {
    let (mut desk, trade_id) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 100, 1)));
    let allocation = desk.account.trades.ledger.get_mut(trade_id).unwrap();
    allocation.mistaken = Some(key("E2", 1));
    desk.reads_back = false;
    let step = desk.step(heard_of(of(1, "E2", 1, 200, 2)));
    let named = Refusal::Unbalanced(EntryKind::Fill(key("E2", 1)));
    assert_eq!(step.refused, Some(named));
    assert_eq!(entries(&step), [""; 0]);
    assert_eq!(allocations(&step), ["2 at 1.5 [E2.1 1/1 at nothing]"]);
    assert_eq!(order_after(&step), (2, Some(px(150))));
    // What it opened has no cost, so a sell of it has no entry either, and nobody is told again.
    let step = desk.step(heard_of(of(2, "S1", 2, 300, 3)));
    assert_eq!(step.refused, None);
    assert_eq!(entries(&step), [""; 0]);
    let closed = "0 [E1.1 0/1 at 1, E2.1 0/1 at nothing]";
    assert_eq!(allocations(&step), [closed]);
    // Only what stands in the books is taken back.
    let step = desk.step(heard_of(is_correction(2, of(1, "E2", 1, 210, 2))));
    assert_eq!(step.refused, None);
    let expected = [
        "FILL E2.2: Cr CASH 210, Dr POS 210",
        "FILL S1.1: Dr CASH 600, Cr POS 310, Cr PNL:REALIZED 290",
    ];
    assert_eq!(entries(&step), expected);
}

/// 09 §2, the rows of the fees. A fee is an entry of its own and names its execution.
#[test]
fn a_fee_books_its_own_entry_and_a_changed_one_the_difference() {
    let (mut desk, trade_id) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 120, 1)));
    let cases = [
        (
            fees("E1", 1, 65, Some(30)),
            "FEE E1.1: Dr FEES:COMMISSION 0.65, Dr FEES:EXCHANGE 0.3, Cr CASH 0.95",
        ),
        (
            fees("E1", 1, 65, Some(35)),
            "FEE_CORRECTION E1.1: Dr FEES:EXCHANGE 0.05, Cr CASH 0.05",
        ),
        (
            fees("E1", 1, 50, Some(35)),
            "FEE_CORRECTION E1.1: Cr FEES:COMMISSION 0.15, Dr CASH 0.15",
        ),
        // Of a corrected execution. What moves from one account to the other moves no cash.
        (
            fees("E1", 2, 85, None),
            "FEE_CORRECTION E1.2: Dr FEES:COMMISSION 0.35, Cr FEES:EXCHANGE 0.35",
        ),
    ];
    for (report, expected) in cases {
        let step = desk.step(charged(report.clone()));
        assert_eq!(kinds(&step), ["CommissionReported", "LedgerEntryPosted"]);
        assert_eq!(entries(&step), [expected]);
        let [reported, entry] = &step.records[..] else {
            panic!("{step:?}");
        };
        assert_eq!(reported.correlation_id, Some(trade_id.into()));
        assert_eq!(entry.causation_id, Some(reported.event_id.into()));
        // The same report again, and one of an earlier key.
        assert_eq!(desk.step(charged(report)), Step::default());
    }
    assert_eq!(
        desk.step(charged(fees("E1", 1, 65, Some(30)))),
        Step::default()
    );
}

#[test]
fn a_fee_of_zero_is_a_fact_that_moves_no_money() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 120, 1)));
    let none = || charged(fees("E1", 1, 0, Some(0)));
    assert_eq!(kinds(&desk.step(none())), ["CommissionReported"]);
    assert_eq!(desk.step(none()), Step::default());
    let step = desk.step(charged(fees("E1", 1, 65, Some(0))));
    let expected = "FEE_CORRECTION E1.1: Dr FEES:COMMISSION 0.65, Cr CASH 0.65";
    assert_eq!(entries(&step), [expected]);
}

/// A report can overtake its execution, and it can be of an execution that no order takes.
#[test]
fn a_fee_waits_for_its_execution() {
    let (mut desk, trade_id) = one_trade();
    let early = [
        fees("E1", 1, 65, Some(30)),
        fees("E1", 1, 60, Some(30)),
        fees("E2", 1, 10, None),
    ];
    for report in &early {
        let step = desk.step(charged(report.clone()));
        let reported = Event::CommissionReported(CommissionReported(report.clone()));
        assert_eq!(only_records(&step), [reported]);
        assert_eq!(step.records[0].correlation_id, None);
        assert_eq!(desk.step(charged(report.clone())), Step::default());
    }
    let step = desk.step(heard_of(of(1, "E1", 1, 120, 1)));
    let expected = [
        "FILL E1.1: Cr CASH 120, Dr POS 120",
        "FEE E1.1: Dr FEES:COMMISSION 0.6, Dr FEES:EXCHANGE 0.3, Cr CASH 0.9",
    ];
    assert_eq!(entries(&step), expected);
    for record in &step.records {
        assert_eq!(record.correlation_id, Some(trade_id.into()));
    }
    let step = desk.step(heard_of(of(1, "E2", 1, 120, 2)));
    let expected = "FEE E2.1: Dr FEES:COMMISSION 0.1, Cr CASH 0.1";
    assert_eq!(entries(&step)[1..], [expected]);
}

/// A fee has no number of its own, so of two under one key the last one counts, also when it is the
/// first one again. It is the same whether the execution is booked or not.
#[test]
fn the_last_word_on_a_fee_counts() {
    let first = || fees("E1", 1, 65, Some(30));
    let second = || fees("E1", 1, 60, None);
    let of_the_correction = || fees("E1", 2, 70, None);
    let bought = || heard_of(of(1, "E1", 1, 120, 1));
    for (said, all) in [
        (vec![first(), second(), first()], 95),
        (vec![first(), second()], 60),
        (vec![of_the_correction(), first(), second()], 70),
        (vec![first(), of_the_correction(), first()], 70),
    ] {
        for place in 0..=said.len() {
            let (mut desk, _) = one_trade();
            let mut books = Books::default();
            for (at, report) in said.iter().enumerate() {
                if at == place {
                    books.read(&desk.step(bought()));
                }
                books.read(&desk.step(charged(report.clone())));
                assert_eq!(desk.step(charged(report.clone())), Step::default());
            }
            books.read(&desk.step(bought()));
            let paid = -12_000 - all;
            assert_eq!(books.balance("CASH"), paid * 10_000, "{said:?} at {place}");
        }
    }
}

/// The venue mixes up the accounts here. The number of an execution is one of its account.
#[test]
fn a_fee_of_another_account_is_not_booked() {
    for other in ["ibkr:live:DU1234567", "ibkr:paper:DU7654321"] {
        for is_early in [false, true] {
            let (mut desk, _) = one_trade();
            let of_the_other = FeeReport {
                key: ExecKey::new(other.parse().unwrap(), "E1", NonZeroU32::MIN).unwrap(),
                ..fees("E1", 1, 65, Some(30))
            };
            let mut inputs = vec![heard_of(of(1, "E1", 1, 120, 1)), charged(of_the_other)];
            if is_early {
                inputs.reverse();
            }
            let mut books = Books::default();
            for input in inputs {
                books.read(&desk.step(input));
            }
            assert_eq!(books.balance("CASH"), -120_000_000);
        }
    }
}

/// 10 §3: an amount that the journal cannot hold is never cut to fit.
#[test]
fn a_fee_that_does_not_fit_is_kept_and_not_booked() {
    let huge = |commission, exchange| FeeReport {
        commission: Money::from_micros(commission, CurrencyCode::Usd),
        exchange: Some(Money::from_micros(exchange, CurrencyCode::Usd)),
        ..fees("E1", 1, 0, None)
    };
    // The execution has moved 1.20 × 100 already.
    let most = i128::from(i64::MAX) - 120_000_000;
    for (report, is_booked) in [
        (huge(most, 0), true),
        (huge(most + 1, 0), false),
        (huge(most, 1), false),
        (huge(1, -most), false),
        (huge(i128::MIN, i128::MAX), false),
    ] {
        for is_early in [false, true] {
            let (mut desk, _) = one_trade();
            let mut inputs = vec![heard_of(of(1, "E1", 1, 120, 1)), charged(report.clone())];
            if is_early {
                inputs.reverse();
            }
            let steps = inputs.into_iter().map(|input| desk.step(input));
            let count: usize = steps.map(|step| entries(&step).len()).sum();
            assert_eq!(count, 1 + usize::from(is_booked), "{report:?}");
            assert_eq!(desk.step(charged(report.clone())), Step::default());
            // A fee that is booked takes the room from what comes after it.
            let step = desk.step(heard_of(of(2, "E2", 1, 1, 2)));
            assert_eq!(entries(&step).is_empty(), is_booked, "{report:?}");
        }
    }
}

/// What it replaces is out of the books by then. So a price or a fee far out of range does not stay
/// for want of room.
#[test]
fn a_correction_has_the_room_of_what_it_corrects() {
    let (mut desk, _) = one_trade();
    let most = ExecutionReport {
        px: Px::from_micros(i64::MAX / 100),
        ..of(1, "E1", 1, 0, 1)
    };
    assert_eq!(entries(&desk.step(heard_of(most))).len(), 1);
    let step = desk.step(heard_of(is_correction(2, of(1, "E1", 1, 120, 1))));
    let posted = entries(&step);
    assert_eq!(posted[1..], ["FILL E1.2: Cr CASH 120, Dr POS 120"]);

    let most = i128::from(i64::MAX) - 120_000_000;
    let most = FeeReport {
        commission: Money::from_micros(most, CurrencyCode::Usd),
        ..fees("E1", 2, 0, None)
    };
    assert_eq!(entries(&desk.step(charged(most))).len(), 1);
    let step = desk.step(charged(fees("E1", 2, 100, None)));
    assert_eq!(entries(&step).len(), 1);
    // The room is there again for what comes next.
    let step = desk.step(heard_of(of(2, "S1", 1, 200, 2)));
    assert_eq!(entries(&step).len(), 1);

    // What is posted for a fee is the difference, and that has to fit too.
    let half = i128::from(i64::MAX) / 2 + 1;
    let of_half = |sign| FeeReport {
        commission: Money::from_micros(sign * half, CurrencyCode::Usd),
        ..fees("E1", 1, 0, None)
    };
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 1, 120, 1)));
    assert_eq!(entries(&desk.step(charged(of_half(1)))).len(), 1);
    assert_eq!(entries(&desk.step(charged(of_half(-1)))).len(), 0);
}

/// 09 §2: never an edit. The lots after it close as if it had been right from the start.
#[test]
fn a_correction_reverses_its_entry_and_every_one_that_it_changes() {
    let (mut desk, _) = one_trade();
    for report in [
        of(1, "E1", 2, 100, 1),
        of(1, "E2", 2, 200, 2),
        of(2, "E3", 1, 300, 3),
        of(2, "E4", 2, 300, 4),
        of(1, "E5", 1, 250, 5),
    ] {
        desk.step(heard_of(report));
    }
    desk.step(charged(fees("E1", 1, 130, None)));
    // One contract less: the second sell closes two of the second lot. The first sell and the last
    // buy stay as they are, and so does the fee.
    let now = is_correction(2, of(1, "E1", 1, 100, 1));
    let step = desk.step(heard_of(now));
    assert_eq!(kinds(&step)[0], "ExecutionCorrected");
    let expected = [
        "REVERSAL E1.1: Dr CASH 200, Cr POS 200",
        "FILL E1.2: Cr CASH 100, Dr POS 100",
        "REVERSAL E4.1: Cr CASH 600, Dr POS 300, Dr PNL:REALIZED 300",
        "FILL E4.1: Dr CASH 600, Cr POS 400, Cr PNL:REALIZED 200",
    ];
    assert_eq!(entries(&step), expected);
    let open = "1 at 2.5 [E1.1 0/1 at 1, E2.1 0/2 at 2]";
    assert_eq!(allocations(&step), [open]);
    let cause = Some(LinkedId::from(step.records[0].event_id));
    let of_the_ledger = |it: &&Record| !matches!(it.event, Event::ProtectionChanged(_));
    let mut rest = step.records[1..].iter().filter(of_the_ledger);
    assert!(rest.all(|it| it.causation_id == cause));

    // To nothing: the first sell has the second lot now. The second one sold a contract more than
    // there was, and the last buy brought it back.
    let step = desk.step(heard_of(is_correction(3, of(1, "E1", 0, 100, 1))));
    let expected = [
        "REVERSAL E1.2: Dr CASH 100, Cr POS 100",
        "REVERSAL E3.1: Cr CASH 300, Dr POS 100, Dr PNL:REALIZED 200",
        "FILL E3.1: Dr CASH 300, Cr POS 200, Cr PNL:REALIZED 100",
        "REVERSAL E4.1: Cr CASH 600, Dr POS 400, Dr PNL:REALIZED 200",
        "FILL E4.1: Dr CASH 600, Cr POS 500, Cr PNL:REALIZED 100",
        "REVERSAL E5.1: Dr CASH 250, Cr POS 250",
        "FILL E5.1: Cr CASH 250, Dr POS 300, Cr PNL:REALIZED 50",
    ];
    assert_eq!(entries(&step), expected);
    let open = "0 [E4.1 0/-1 at 3, E1.1 0/0 at 1, E5.1 0/0 at 2.5]";
    assert_eq!(allocations(&step), [open]);
    // And back again.
    let step = desk.step(heard_of(is_correction(4, of(1, "E1", 1, 100, 1))));
    assert_eq!(entries(&step)[0], "FILL E1.4: Cr CASH 100, Dr POS 100");
    let open = "1 at 2.5 [E1.1 0/1 at 1, E5.1 1/1 at 2.5, E4.1 0/0 at 3]";
    assert_eq!(allocations(&step), [open]);
}

/// A correction that says the same numbers has the name of the entry changed all the same.
#[test]
fn a_correction_without_other_numbers_posts_its_entry_anew() {
    let (mut desk, _) = one_trade();
    desk.step(heard_of(of(1, "E1", 2, 100, 1)));
    desk.step(heard_of(of(2, "E2", 1, 100, 2)));
    let step = desk.step(heard_of(is_correction(2, of(1, "E1", 2, 100, 1))));
    let expected = [
        "REVERSAL E1.1: Dr CASH 200, Cr POS 200",
        "FILL E1.2: Cr CASH 200, Dr POS 200",
    ];
    assert_eq!(entries(&step), expected);
    assert_eq!(allocations(&step), ["1 at 1 []"]);
}

/// The venue's time decides, and not when the engine heard of it.
#[test]
fn a_buy_that_is_reported_after_its_sell_is_the_one_that_was_sold() {
    let (mut desk, _) = one_trade();
    let step = desk.step(heard_of(of(2, "E2", 1, 300, 2)));
    assert_eq!(allocations(&step), ["-1 at 3 [E2.1 -1/-1 at 3]"]);
    let step = desk.step(heard_of(of(1, "E1", 1, 100, 1)));
    let expected = [
        "FILL E1.1: Cr CASH 100, Dr POS 100",
        "REVERSAL E2.1: Cr CASH 300, Dr POS 300",
        "FILL E2.1: Dr CASH 300, Cr POS 100, Cr PNL:REALIZED 200",
    ];
    assert_eq!(entries(&step), expected);
    assert_eq!(allocations(&step), ["0 [E1.1 0/1 at 1, E2.1 0/0 at 3]"]);
    // At the same time the one that was heard first is the first.
    let step = desk.step(heard_of(of(1, "E3", 1, 200, 3)));
    assert_eq!(entries(&step).len(), 1);
    desk.step(heard_of(of(1, "E4", 1, 250, 3)));
    let step = desk.step(heard_of(of(2, "E5", 1, 300, 3)));
    assert_eq!(allocations(&step), ["1 at 2.5 [E3.1 0/1 at 2]"]);
}

#[test]
fn a_contract_without_a_record_is_refused_by_name() {
    let mut desk = Desk::new();
    let mut unknown = intent(1);
    if let Entry::Manual { ticket, .. } = &mut unknown.entry {
        ticket.series_version = NonZeroU32::new(2).unwrap();
    }
    let step = desk.step(entry(unknown));
    assert_eq!(step, not_done(Refusal::Because(reason())));
}

/// An order that the venue corrects, repeats and mixes up. It is number 1 or 2.
#[derive(Clone, Debug)]
struct Facts {
    number: u32,
    /// The quantity and the price in cents, first as reported and then as corrected.
    versions: Vec<(i64, i64)>,
    /// What the corrections name instead of the order: nothing, one that nobody knows, or the order
    /// of the other side. `None` when they name it.
    stray: Option<u32>,
    /// The fees of each report.
    fees: Vec<(i128, Option<i128>)>,
}

fn facts() -> impl Strategy<Value = Vec<Facts>> {
    let version = (0..=4_i64, 0..=300_i64);
    let fee = (0..=65_i128, proptest::option::of(0..=30_i128));
    let versions = proptest::collection::vec(version, 1..=3);
    let fees = proptest::collection::vec(fee, 0..=2);
    let stray = proptest::option::of(0..=2_u32);
    let one = (1..=2_u32, versions, stray, fees);
    let one = one.prop_map(|(number, versions, stray, fees)| Facts {
        number,
        versions,
        stray,
        fees,
    });
    proptest::collection::vec(one, 1..=9)
}

#[derive(Clone, Debug)]
enum Report {
    Execution(ExecutionReport),
    Fees(FeeReport),
    /// It names an order and no execution, and says how much has filled.
    Ack(u32, i64),
}

impl Report {
    fn what(self) -> What {
        match self {
            Self::Execution(report) => heard_of(report),
            Self::Fees(report) => charged(report),
            Self::Ack(number, filled) => told_of(OrderReport {
                order_id: None,
                ids: numbered(&number.to_string()),
                ..report(some_order(&Desk::new()), ReportedStatus::Working, filled)
            }),
        }
    }
}

/// Of the execution at this place in the venue's order, all that the venue reports.
fn reports(at: usize, facts: &Facts) -> Vec<Report> {
    let id = format!("E{at}");
    let versions = (1..).zip(&facts.versions).map(|(seq, (qty, cents))| {
        let report = of(facts.number, &id, *qty, *cents, at as i64);
        let ids = match facts.stray {
            Some(0) if seq > 1 => ReportedIds::default(),
            Some(1) if seq > 1 => numbered("9"),
            Some(_) if seq > 1 => numbered(&(3 - facts.number).to_string()),
            _ => report.ids.clone(),
        };
        Report::Execution(under(ids, seq, report))
    });
    // The newest fee is that with the highest key.
    let fees = (1..)
        .zip(&facts.fees)
        .map(|(seq, (commission, exchange))| Report::Fees(fees(&id, seq, *commission, *exchange)));
    versions.chain(fees).collect()
}

/// What the venue reports, in any order, with acknowledgements in between and some of it twice.
fn mixed_up() -> impl Strategy<Value = (Vec<Facts>, Vec<Report>)> {
    let acks = proptest::collection::vec((1..=2_u32, 0..=9_i64), 0..=4);
    (facts(), acks, any::<bool>()).prop_flat_map(|(facts, acks, twice)| {
        let all = facts
            .iter()
            .enumerate()
            .flat_map(|(at, it)| reports(at, it));
        let mut all: Vec<_> = all.collect();
        if twice {
            all.extend(all.clone());
        }
        all.extend(
            acks.iter()
                .map(|(number, filled)| Report::Ack(*number, *filled)),
        );
        (Just(facts), Just(all).prop_shuffle())
    })
}

/// The books after these reports. The records tell the same account in the end.
fn books_of(reports: Vec<Report>) -> Books {
    let (mut desk, _) = one_trade();
    desk.reads_back = false;
    let mut books = Books::default();
    for report in reports {
        books.read(&desk.step(report.what()));
    }
    desk.read_back_alike();
    // The key of a lot is that of the first report that came.
    for lot in books.lots.values_mut() {
        lot.opened_by = key(lot.opened_by.native_exec_id(), 1);
    }
    books
}

/// What is right in the end, in the venue's order.
fn last_words(facts: &[Facts]) -> Vec<Report> {
    let last = |(at, it): (usize, &Facts)| {
        let named = Facts {
            stray: None,
            ..it.clone()
        };
        let mut own = reports(at, &named);
        let fees = own.split_off(it.versions.len());
        [own.pop(), fees.last().cloned()]
    };
    facts.iter().enumerate().flat_map(last).flatten().collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    /// `Books::read` adds up both sides of every entry, corrections and reversals included.
    #[test]
    fn t_acc_002_every_entry_balances((facts, reports) in mixed_up()) {
        let books = books_of(reports);
        prop_assert_eq!(books.balances.values().sum::<i128>(), 0);
        // The position stands at the cost of what is open.
        let of_one = |lot: &Lot| lot.qty_remaining.get() * lot.cost.unwrap().micros();
        let cost = |lot: &Lot| i128::from(of_one(lot)) * 100;
        let position = books.balance(&format!("POS:{CONTRACT}"));
        prop_assert_eq!(position, books.lots.values().map(cost).sum::<i128>());
        // The cash is what was paid and received.
        let paid = facts.iter().map(|it| {
            let (qty, cents) = it.versions.last().unwrap();
            let sign = if it.number == 1 { -1 } else { 1 };
            let fees = it.fees.last().map_or(0, |(one, other)| one + other.unwrap_or(0));
            i128::from(sign * qty * cents) * 1_000_000 - fees * 10_000
        });
        prop_assert_eq!(books.balance("CASH"), paid.sum::<i128>());
    }

    /// Whatever the order in which it was heard, and however often it was corrected: the books are
    /// those of a ledger that heard only the last word on each execution, in the venue's order.
    #[test]
    fn t_acc_001_the_books_do_not_depend_on_how_the_facts_came((facts, reports) in mixed_up()) {
        prop_assert_eq!(books_of(reports), books_of(last_words(&facts)));
    }

    /// Everything again, in another order, books nothing.
    #[test]
    fn t_acc_001_a_repeated_fact_changes_nothing((facts, reports) in mixed_up()) {
        let (mut desk, _) = one_trade();
        desk.reads_back = false;
        for report in reports.clone() {
            desk.step(report.what());
        }
        let again = facts.iter().enumerate().flat_map(|(at, it)| self::reports(at, it));
        for report in again.chain(reports) {
            let step = desk.step(report.what());
            let is_known = step.records.is_empty();
            prop_assert!(is_known, "{:?}", step);
        }
    }

    /// One contract at a time: each closes the oldest one of the other side, or waits for its turn.
    #[test]
    fn t_acc_003_the_oldest_contract_closes_first(facts in facts()) {
        let books = books_of(last_words(&facts));
        let mut waiting: VecDeque<(String, i64)> = VecDeque::new();
        let (mut open, mut realized) = (0_i64, 0);
        for (at, it) in facts.iter().enumerate() {
            let (qty, cents) = *it.versions.last().unwrap();
            let sign = if it.number == 1 { 1 } else { -1 };
            for _ in 0..qty {
                if open * sign < 0 {
                    let (_, cost) = waiting.pop_front().unwrap();
                    realized -= sign * (cents - cost);
                } else {
                    waiting.push_back((format!("E{at}"), cents));
                }
                open += sign;
            }
        }
        let mut lots: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        for (id, cents) in waiting {
            lots.entry(id).or_insert((0, cents)).0 += open.signum();
        }
        let is_open = |lot: &&Lot| lot.qty_remaining.get() != 0;
        let found = books.lots.values().filter(is_open).map(|lot| {
            let id = lot.opened_by.native_exec_id().to_owned();
            (id, (lot.qty_remaining.get(), lot.cost.unwrap().micros() / 10_000))
        });
        prop_assert_eq!(found.collect::<BTreeMap<_, _>>(), lots);
        // A gain is a credit: so many cents for each of 100 shares.
        let result = -i128::from(realized) * 1_000_000;
        prop_assert_eq!(books.balance("PNL:REALIZED"), result);
        prop_assert_eq!(books.open.map_or(0, |(open, _)| open.get()), open);
    }
}
