//! The strike, the price of the entry, the target, and the proposal (12 §4).

use super::*;
use crate::signal::eval::tests::px;
use crate::signal::scan::tests::{
    REGISTRY, at, evidence, greeks, market, on_index, quote, signal_at, spx, strategy, strike,
    text, timed, today,
};
use intellect_core::contract::ContractId;
use intellect_core::market_types::{LastPrice, OptionFigures, Quote, Timed};
use intellect_core::reason::Evidence;
use intellect_core::signal_types::Verdict;
use intellect_core::time::TsNs;
use std::num::NonZeroU32;
use std::sync::Arc;

const SIDES: [Right; 2] = [Right::Call, Right::Put];

fn pct(text: &str) -> Pct {
    text.parse().unwrap()
}

fn number(text: &str) -> EvidenceValue {
    EvidenceValue::Reading(text.parse().unwrap())
}

/// The contract of a strike in the names of these tests, of SPX and of today.
fn contract(name: &str) -> ContractId {
    strike(name, "1").contract
}

/// A strike of SPX with this delta, quoted at 3.75.
fn at_delta(name: &str, delta: Option<&str>) -> OptionState {
    OptionState {
        greeks: greeks(delta),
        ..strike(name, "3.75")
    }
}

fn near(target: &str) -> StrikeRules {
    StrikeRules {
        from_signal: true,
        target_delta: pct(target),
    }
}

/// With the timeout of 18.
fn at_the(basis: EntryBasis, discount: &str) -> EntryRules {
    EntryRules {
        basis,
        discount: pct(discount),
        timeout_s: 300,
    }
}

fn about(right: Right) -> Signal {
    signal_at("10:00", on_index(right))
}

/// The signal of a scanner that chose this strike.
fn from_scanner(name: &str) -> Signal {
    signal_at("10:00", SignalOn::Contract(contract(name)))
}

fn picks<'a>(signal: &Signal, market: &'a MarketSnapshot, target: &str) -> Selected<'a> {
    let entry = at_the(EntryBasis::Bid, "0");
    select(signal, market, &near(target), &entry)
}

fn picked(selected: &Selected<'_>) -> Option<ContractId> {
    let entry = selected.entry.as_ref().ok()?;
    assert_eq!(selected.strike, Some(entry.strike));
    assert_eq!(selected.record.verdict, Verdict::Pass);
    Some(entry.strike.contract.clone())
}

/// The reason with which the gate ended the Decision. No strike goes on then.
fn suppressed(selected: &Selected<'_>) -> Reason {
    assert_eq!(selected.record.verdict, Verdict::Fail);
    let Err(Outcome::Suppressed(reason)) = &selected.entry else {
        panic!("{:?}", selected.entry);
    };
    reason.clone()
}

#[test]
fn t_sig_005_the_strike_of_the_side_with_the_nearest_delta_is_taken() {
    let strikes = [
        ("5890:C", Some("0.36")),
        ("5890:P", Some("-0.24")),
        ("5900:C", None),
        ("5910:C", Some("0.31")),
        ("5910:P", Some("-0.27")),
        ("5920:C", Some("0.28")),
        ("5920:P", Some("-0.345")),
    ];
    let mut strikes = strikes.map(|(name, delta)| at_delta(name, delta));
    // The order of the chain decides nothing.
    for _ in 0..2 {
        let state = market(spx(strikes.to_vec()));
        for (right, target, expected) in [
            (Right::Call, "0.30", "5910:C"),
            (Right::Call, "0.29", "5920:C"),
            (Right::Call, "0.35", "5890:C"),
            (Right::Put, "0.30", "5910:P"),
            (Right::Put, "0.25", "5890:P"),
            (Right::Put, "0.34", "5920:P"),
        ] {
            let selected = picks(&about(right), &state, target);
            assert_eq!(picked(&selected), Some(contract(expected)), "{target}");
        }
        strikes.reverse();
    }
}

#[test]
fn of_two_strikes_that_are_equally_near_the_lower_one_is_taken() {
    let mut strikes = vec![
        at_delta("5890:C", Some("0.32")),
        at_delta("5910:C", Some("0.28")),
    ];
    for _ in 0..2 {
        let state = market(spx(strikes.clone()));
        let selected = picks(&about(Right::Call), &state, "0.30");
        assert_eq!(picked(&selected), Some(contract("5890:C")));
        strikes.reverse();
    }
}

/// A market with one call and one put of today's series, with this delta.
fn one_of_each(underlying: UnderlyingId, delta: Reading) -> MarketSnapshot {
    let class = match underlying {
        UnderlyingId::Spx => "SPXW",
        UnderlyingId::Spy => "SPY",
        UnderlyingId::Qqq => "QQQ",
    };
    let strikes = [("C", delta.to_string()), ("P", format!("-{delta}"))];
    let strikes = strikes.map(|(right, delta)| OptionState {
        contract: format!("{class}:{underlying}:20270310:590:{right}")
            .parse()
            .unwrap(),
        ..at_delta("5900:C", Some(&delta))
    });
    let mut state = spx(strikes.into());
    state.instrument = underlying.into();
    let series = REGISTRY.series(underlying, &class.parse().unwrap(), today().date);
    state.chain.as_mut().unwrap().series = Arc::new(series.unwrap());
    market(state)
}

/// The table of 12 §4, each case at both of its ends. Exactly the tolerance is inside.
#[test]
fn t_sig_005_the_tolerance_is_that_of_the_table_and_is_never_widened() {
    use UnderlyingId::{Qqq, Spx, Spy};
    let mut seen = 0;
    for (instruments, target, tolerance) in [
        (&[Spx, Spy, Qqq][..], "0.70", 20_000),
        (&[Spx, Spy, Qqq], "0.45", 20_000),
        (&[Spx, Spy, Qqq], "0.449999", 30_000),
        (&[Spx, Spy, Qqq], "0.340001", 30_000),
        (&[Spx], "0.34", 60_000),
        (&[Spx], "0.30", 60_000),
        (&[Spx], "0.299999", 60_000),
        (&[Spx], "0.10", 60_000),
        (&[Spy, Qqq], "0.34", 50_000),
        (&[Spy, Qqq], "0.10", 50_000),
    ] {
        for (instrument, right) in instruments
            .iter()
            .flat_map(|it| SIDES.map(|side| (it, side)))
        {
            let on = SignalOn::Instrument {
                underlying: *instrument,
                right,
            };
            let signal = signal_at("10:00", on);
            for (off, inside) in [
                (tolerance, true),
                (-tolerance, true),
                (tolerance + 1, false),
                (-tolerance - 1, false),
            ] {
                let delta = Reading::from_millionths(pct(target).micros() + off);
                let state = one_of_each(*instrument, delta);
                let selected = picks(&signal, &state, target);
                let what = format!("{instrument} {right} {target} {off}");
                assert_eq!(selected.entry.is_ok(), inside, "{what}");
                let own = EvidenceValue::Reading(Reading::from_millionths(tolerance));
                assert_eq!(selected.record.values["tolerance"], own, "{what}");
                if !inside {
                    let reason = suppressed(&selected);
                    assert_eq!(reason.code, ReasonCode::NoStrikeInTolerance);
                    assert_eq!(reason.evidence["tolerance"], own);
                }
                seen += 1;
            }
        }
    }
    assert_eq!(seen, 20 * 2 * 4);
}

#[test]
fn t_sig_005_without_a_strike_in_the_tolerance_the_nearest_one_is_named() {
    let state = market(spx(vec![
        at_delta("5890:C", Some("0.45")),
        at_delta("5890:P", Some("-0.30")),
        at_delta("5920:C", Some("0.23")),
        at_delta("5930:C", None),
    ]));
    let selected = picks(&about(Right::Call), &state, "0.30");
    let reason = |nearest, delta| {
        let evidence = [
            ("instrument", text("SPX")),
            ("direction", text("CALL")),
            ("target_delta", number("0.30")),
            ("tolerance", number("0.06")),
            ("nearest", nearest),
            ("delta", delta),
        ];
        let reason = Reason::new(ReasonCode::NoStrikeInTolerance, evidence);
        assert!(reason.fits_schema());
        reason
    };
    let expected = reason(text("SPXW:SPX:20270310:5920:C"), number("0.23"));
    assert_eq!(suppressed(&selected), expected);
    assert_eq!(selected.strike, None);
    // The record holds what was found before it stopped.
    let values = &selected.record.values;
    assert_eq!(values["session_date"], text("20270310"));
    assert_eq!(values["contract"], EvidenceValue::Absent);
    // No strike of the side has a delta, or there is no strike.
    for strikes in [vec![at_delta("5930:C", None)], vec![]] {
        let state = market(spx(strikes));
        let selected = picks(&about(Right::Call), &state, "0.30");
        let nothing = reason(EvidenceValue::Absent, EvidenceValue::Absent);
        assert_eq!(suppressed(&selected), nothing);
    }
}

/// 12 §4: "or the strike the scanner chose when the scanner looks at the option strike".
#[test]
fn t_sig_005_the_strike_of_the_signal_is_taken_as_it_is() {
    let state = market(spx(vec![
        at_delta("5890:C", Some("0.60")),
        at_delta("5910:C", Some("0.30")),
    ]));
    let signal = from_scanner("5890:C");
    let selected = picks(&signal, &state, "0.30");
    assert_eq!(picked(&selected), Some(contract("5890:C")));
    let values = &selected.record.values;
    assert_eq!(values["delta"], number("0.60"));
    // They decided nothing here.
    assert_eq!(values["target_delta"], EvidenceValue::Absent);
    assert_eq!(values["tolerance"], EvidenceValue::Absent);
    // A strategy that asks for a delta does not take it.
    let by_delta = StrikeRules {
        from_signal: false,
        ..near("0.30")
    };
    let entry = at_the(EntryBasis::Bid, "0");
    let selected = select(&signal, &state, &by_delta, &entry);
    assert_eq!(picked(&selected), Some(contract("5910:C")));
    // It is no longer in the chain. No other one is taken in its place.
    let selected = picks(&from_scanner("5900:C"), &state, "0.30");
    assert_eq!(suppressed(&selected).code, ReasonCode::NoStrikeInTolerance);
    // The same strike price of the other side is another contract, wherever it stands in the chain.
    let state = market(spx(vec![
        strike("5910:P", "3.75"),
        strike("5910:C", "3.75"),
    ]));
    for name in ["5910:P", "5910:C"] {
        let signal = from_scanner(name);
        let selected = picks(&signal, &state, "0.30");
        assert_eq!(picked(&selected), Some(contract(name)));
    }
}

/// 12 §4 lets no strike pass whose delta nobody knows, also not that of the signal, and no other one
/// is taken in its place.
#[test]
fn t_sig_005_the_strike_of_the_signal_is_not_taken_without_a_delta() {
    let no_greeks = OptionState {
        greeks: None,
        ..strike("5910:C", "3.75")
    };
    for own in [no_greeks, at_delta("5910:C", None)] {
        let state = market(spx(vec![at_delta("5905:C", Some("0.30")), own]));
        let selected = picks(&from_scanner("5910:C"), &state, "0.30");
        let reason = suppressed(&selected);
        assert_eq!(reason.code, ReasonCode::NoStrikeInTolerance);
        assert!(reason.fits_schema());
        assert_eq!(reason.evidence["nearest"], text("SPXW:SPX:20270310:5910:C"));
        assert_eq!(reason.evidence["delta"], EvidenceValue::Absent);
        assert_eq!(selected.strike, None);
    }
}

/// REQ-MD-002: an empty chain behind a feed that is down is no word about the market, and a full one
/// behind a feed that is not live is an old one.
#[test]
fn a_feed_that_is_not_live_is_named_and_not_the_strike() {
    use FeedQuality::{Down, Live, Recovering, Stale, Warming};
    let with = |feed, strikes: &[OptionState]| {
        market(InstrumentState {
            feed,
            ..spx(strikes.to_vec())
        })
    };
    let full = [at_delta("5910:C", Some("0.30"))];
    for feed in [Warming, Recovering, Stale, Down] {
        let evidence = [
            ("instrument", text("SPX")),
            ("feed", text(&feed.to_string())),
        ];
        let expected = Reason::new(ReasonCode::FeedStale, evidence);
        assert!(expected.fits_schema());
        for strikes in [&[][..], &full] {
            let state = with(feed, strikes);
            let selected = picks(&about(Right::Call), &state, "0.30");
            assert_eq!(suppressed(&selected), expected);
        }
    }
    let state = with(Live, &full);
    let selected = picks(&about(Right::Call), &state, "0.30");
    assert_eq!(picked(&selected), Some(contract("5910:C")));
}

/// Scenario 86, its first half.
#[test]
fn t_fsm_240_without_a_series_of_today_nothing_is_traded_and_no_later_expiry_is_taken() {
    let mut without = spx(vec![]);
    without.chain = Err(NoChain::NoSeriesToday("SPXW".parse().unwrap()));
    // A chain of tomorrow, in which a strike would fit.
    let mut tomorrow = spx(vec![OptionState {
        contract: "SPXW:SPX:20270311:5900:C".parse().unwrap(),
        ..at_delta("5900:C", Some("0.30"))
    }]);
    let class = "SPXW".parse().unwrap();
    let series = REGISTRY.series(UnderlyingId::Spx, &class, "20270311".parse().unwrap());
    tomorrow.chain.as_mut().unwrap().series = Arc::new(series.unwrap());
    for state in [without, tomorrow] {
        let state = market(state);
        let own = SignalOn::Contract("SPXW:SPX:20270311:5900:C".parse().unwrap());
        for signal in [about(Right::Call), signal_at("10:00", own)] {
            let selected = picks(&signal, &state, "0.30");
            let reason = Reason::new(
                ReasonCode::NoSeriesToday,
                [
                    ("instrument", text("SPX")),
                    ("trading_class", text("SPXW")),
                    ("session_date", text("20270310")),
                ],
            );
            assert!(reason.fits_schema());
            assert_eq!(selected.entry, Err(Outcome::NoTrade(reason)));
            assert_eq!(selected.record.verdict, Verdict::Fail);
            assert_eq!(selected.strike, None);
        }
    }
}

/// 12 §4: it is judged first, and it is not "no series today".
#[test]
fn a_day_that_the_calendar_does_not_know_is_not_traded() {
    let call = || vec![at_delta("5900:C", Some("0.30"))];
    let unknown = InstrumentState {
        chain: Err(NoChain::CalendarUnknown {
            from: "20260101".parse().unwrap(),
            to: "20271231".parse().unwrap(),
        }),
        ..spx(vec![])
    };
    let no_session = InstrumentState {
        session: None,
        ..spx(call())
    };
    let elsewhere = InstrumentState {
        instrument: InstrumentId::Spy,
        ..spx(call())
    };
    let calendar = [text("20260101"), text("20271231")];
    let nothing = ["a date that is not known yet"; 2].map(text);
    for (state, known) in [
        (unknown, calendar),
        (no_session, nothing.clone()),
        (elsewhere, nothing),
    ] {
        let state = market(state);
        let selected = picks(&about(Right::Call), &state, "0.30");
        let reason = suppressed(&selected);
        assert_eq!(reason.code, ReasonCode::CalendarUnknown);
        assert_eq!(reason.evidence["instrument"], text("SPX"));
        assert_eq!(
            [&reason.evidence["from"], &reason.evidence["to"]],
            known.each_ref()
        );
        assert_eq!(selected.strike, None);
    }
}

/// One call with this quote.
fn quoted(quote: Quote) -> MarketSnapshot {
    let call = at_delta("5900:C", Some("0.30"));
    market(spx(vec![OptionState { quote, ..call }]))
}

#[test]
fn the_entry_is_priced_from_the_quote_that_the_strategy_names_and_put_on_the_step_below() {
    use EntryBasis::{Ask, Bid, Mid};
    for (bid, ask, basis, discount, asked, limit) in [
        ("3.70", "3.90", Bid, "0", "3.70", "3.70"),
        ("3.70", "3.90", Mid, "0", "3.80", "3.80"),
        ("3.70", "3.90", Ask, "0", "3.90", "3.90"),
        // SPX has steps of 0.10 from 3.00 on, and of 0.05 below it.
        ("3.70", "3.80", Mid, "0", "3.75", "3.70"),
        ("3.70", "3.90", Bid, "0.05", "3.515", "3.50"),
        ("3.70", "3.90", Bid, "0.30", "2.59", "2.55"),
        ("2.90", "2.95", Mid, "0", "2.925", "2.90"),
        // What does not come out even is rounded down.
        ("0.05", "0.10", Ask, "0.000001", "0.099999", "0.05"),
    ] {
        let state = quoted(quote(bid, ask));
        let rules = at_the(basis, discount);
        let selected = select(&about(Right::Call), &state, &near("0.30"), &rules);
        let entry = selected.entry.unwrap();
        assert_eq!((entry.asked, entry.limit), (px(asked), px(limit)), "{bid}");
        let values = &selected.record.values;
        let prices = [asked, limit].map(|price| EvidenceValue::Price(px(price)));
        assert_eq!([&values["asked"], &values["limit"]], prices.each_ref());
    }
}

fn quote_reason(state: &str, cause: &str) -> Reason {
    let evidence = [
        ("contract", text("SPXW:SPX:20270310:5900:C")),
        ("state", text(state)),
        ("cause", text(cause)),
    ];
    let reason = Reason::new(ReasonCode::QuoteNotQualified, evidence);
    assert!(reason.fits_schema());
    reason
}

#[test]
fn t_md_015_a_strike_without_a_qualified_quote_is_not_bought_and_neither_is_its_neighbour() {
    for (fault, cause) in [
        (Unqualified::Warming, "it has only just begun to arrive"),
        (Unqualified::SideMissing, "its bid or its ask is missing"),
        (Unqualified::Crossed, "its bid is above its ask"),
        (
            Unqualified::ZeroSize,
            "its bid or its ask is for no contract",
        ),
        (Unqualified::BidStale, "its bid is too old"),
        (Unqualified::AskStale, "its ask is too old"),
        (
            Unqualified::EpochChanged,
            "it is from before the market data were connected again",
        ),
        (
            Unqualified::Unconfirmed,
            "nothing shows that it is still the current one",
        ),
    ] {
        let state = market(spx(vec![
            OptionState {
                qualified: Err(fault),
                ..at_delta("5900:C", Some("0.30"))
            },
            at_delta("5910:C", Some("0.29")),
        ]));
        let selected = picks(&about(Right::Call), &state, "0.30");
        let reason = quote_reason(&fault.to_string(), cause);
        assert_eq!(suppressed(&selected), reason);
        // The record says which strike it was.
        let found = selected.strike.map(|strike| strike.contract.clone());
        assert_eq!(found, Some(contract("5900:C")));
        let values = &selected.record.values;
        assert_eq!(values["contract"], text("SPXW:SPX:20270310:5900:C"));
        assert_eq!(values["limit"], EvidenceValue::Absent);
    }
}

/// The verdict on a quote and its sides come from one place. When they do not agree, no price is
/// made up.
#[test]
fn a_side_that_is_not_there_gives_no_price() {
    let whole = quote("3.70", "3.90");
    let no_bid = Quote { bid: None, ..whole };
    let no_ask = Quote { ask: None, ..whole };
    for (one_sided, basis) in [
        (no_bid, EntryBasis::Bid),
        (no_bid, EntryBasis::Mid),
        (no_ask, EntryBasis::Mid),
        (no_ask, EntryBasis::Ask),
    ] {
        let state = quoted(one_sided);
        let rules = at_the(basis, "0");
        let selected = select(&about(Right::Call), &state, &near("0.30"), &rules);
        let reason = quote_reason("SIDE_MISSING", "its bid or its ask is missing");
        assert_eq!(suppressed(&selected), reason);
    }
}

#[test]
fn a_price_below_the_smallest_step_is_no_price() {
    for (bid, discount) in [("0.05", "0.01"), ("0", "0"), ("3.70", "1"), ("3.70", "1.5")] {
        let state = quoted(quote(bid, "4"));
        let rules = at_the(EntryBasis::Bid, discount);
        let selected = select(&about(Right::Call), &state, &near("0.30"), &rules);
        let cause = "the price for the order is below the smallest price step";
        assert_eq!(
            suppressed(&selected),
            quote_reason("PRICE_BELOW_STEP", cause)
        );
    }
}

#[test]
fn t_sig_006_the_record_of_the_gate_holds_what_it_compared() {
    let mut call = at_delta("5900:C", Some("0.31"));
    let mut own = call.greeks.unwrap();
    own.recv_ts = TsNs(at("2027-03-10T10:00").0 - 1_500_000_000);
    call.greeks = Some(own);
    let values = |state: OptionState| -> Evidence {
        let state = market(spx(vec![state]));
        let selected = picks(&about(Right::Call), &state, "0.30");
        assert!(selected.entry.is_ok());
        selected.record.values
    };
    let expected = |age| {
        evidence([
            ("session_date", text("20270310")),
            ("expiry", text("20270310")),
            ("contract", text("SPXW:SPX:20270310:5900:C")),
            ("target_delta", number("0.30")),
            ("tolerance", number("0.06")),
            ("delta", number("0.31")),
            ("greeks_age_ms", EvidenceValue::Integer(age)),
            ("asked", EvidenceValue::Price(px("3.75"))),
            ("limit", EvidenceValue::Price(px("3.70"))),
        ])
    };
    assert_eq!(values(call.clone()), expected(1_500));
    // Their own time counts before the time at which they came in.
    own.source_ts = Some(TsNs(own.recv_ts.0 - 500_000_000));
    call.greeks = Some(own);
    assert_eq!(values(call), expected(2_000));
}

/// Every place with a value of its own. The last three are the instrument of the strategy, the
/// strategy, and the default of the instrument.
fn everywhere() -> ([Option<Pct>; 4], [Option<Pct>; 3]) {
    let by_vix = ["0.11", "0.12", "0.13", "0.14"].map(|it| Some(pct(it)));
    (by_vix, ["0.21", "0.31", "0.41"].map(|it| Some(pct(it))))
}

fn targets(by_vix: [Option<Pct>; 4], others: [Option<Pct>; 3]) -> Result<Targets, NoTarget> {
    let [by_instrument, lane, instrument] = others;
    Targets::new(by_vix, by_instrument, lane, instrument)
}

fn target(value: &str, source: TargetSource) -> Target {
    let pct = pct(value);
    Target { pct, source }
}

/// L-03: every trade has the target that its strategy names, with the place that gave it.
#[test]
fn t_sig_017_the_first_place_with_a_value_gives_the_target() {
    use TargetSource::{Instrument, Lane, LaneInstrument, LaneVixBucket};
    let (by_vix, others) = everywhere();
    let all = targets(by_vix, others).unwrap();
    // A value on a border belongs to the higher bucket.
    for (vix, value) in [
        ("0.01", "0.11"),
        ("14.999999", "0.11"),
        ("15", "0.12"),
        ("19.999999", "0.12"),
        ("20", "0.13"),
        ("24.999999", "0.13"),
        ("25", "0.14"),
        ("80", "0.14"),
    ] {
        let expected = target(value, LaneVixBucket);
        assert_eq!(all.at(Some(px(vix))), expected, "{vix}");
    }
    // Without the VIX no bucket is guessed.
    assert_eq!(all.at(None), target("0.21", LaneInstrument));
    // A bucket without a value gives way to the next place, and never to another bucket.
    let [_, _, _, from_25] = by_vix;
    let one = targets([None, None, None, from_25], others).unwrap();
    assert_eq!(one.at(Some(px("24"))), target("0.21", LaneInstrument));
    assert_eq!(one.at(Some(px("25"))), target("0.14", LaneVixBucket));
    let [by_instrument, lane, instrument] = others;
    for (others, expected) in [
        ([by_instrument, None, None], target("0.21", LaneInstrument)),
        ([None, lane, instrument], target("0.31", Lane)),
        ([None, None, instrument], target("0.41", Instrument)),
    ] {
        let targets = targets([None; 4], others).unwrap();
        assert_eq!(targets.at(Some(px("18"))), expected);
        assert_eq!(targets.at(None), expected);
    }
}

#[test]
fn t_sig_017_a_strategy_without_a_target_is_refused() {
    // The VIX can be unknown, so its buckets alone are not enough.
    let (by_vix, _) = everywhere();
    for by_vix in [[None; 4], by_vix] {
        assert_eq!(targets(by_vix, [None; 3]), Err(NoTarget));
    }
    let reason = NoTarget.reason("spx_oss_2m");
    assert!(reason.fits_schema());
    assert_eq!(reason.code, ReasonCode::ConfigValidationFailed);
    let words = "There is no profit target that holds at every value of the VIX. Set one";
    let problem = evidence([("field", text("target_pct")), ("problem", text(words))]);
    assert_eq!(reason.evidence["target"], text("spx_oss_2m"));
    let problems = EvidenceValue::Items(vec![problem]);
    assert_eq!(reason.evidence["problems"], problems);
}

fn last(price: &str) -> Option<Timed<LastPrice>> {
    Some(timed(LastPrice {
        price: px(price),
        size: None,
        day_volume: None,
    }))
}

/// The market with the VIX in it.
fn with_vix(mut state: MarketSnapshot, feed: FeedQuality, price: &str) -> MarketSnapshot {
    state.instruments.push(Arc::new(InstrumentState {
        instrument: InstrumentId::Vix,
        feed,
        last: last(price),
        chain: Err(NoChain::AnalyticsOnly),
        ..spx(vec![])
    }));
    state
}

fn decision_id() -> DecisionId {
    let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    DecisionId::from_bytes(bytes).unwrap()
}

fn proposed(state: &MarketSnapshot, signal: &Signal) -> TradeProposal {
    let entry = at_the(EntryBasis::Mid, "0");
    let selected = select(signal, state, &near("0.30"), &entry);
    let (by_vix, others) = everywhere();
    let exit = ExitRules {
        shield: Shield::Rapid,
        targets: targets(by_vix, others).unwrap(),
    };
    let by = Proposer {
        decision_id: decision_id(),
        strategy: strategy("spx_oss_2m"),
        config: ConfigVersion::of(42, b"abc"),
    };
    let chosen = selected.entry.unwrap();
    chosen.propose(by, signal, state, &entry, &exit)
}

#[test]
fn t_sig_006_a_proposal_holds_the_terms_and_the_market_and_no_size() {
    let mut own = spx(vec![
        at_delta("5890:C", Some("0.45")),
        at_delta("5900:C", Some("0.38")),
        OptionState {
            quote: quote("3.70", "3.80"),
            ..at_delta("5910:C", Some("0.30"))
        },
    ]);
    own.figures = OptionFigures {
        atm_iv: Some("0.18".parse().unwrap()),
        ..OptionFigures::default()
    };
    let figures = own.figures;
    // Two listed strikes are equally near, and the lower one is named.
    own.last = last("5895");
    let state = with_vix(market(own), FeedQuality::Live, "18.20");
    let signal = about(Right::Call);
    let expected = TradeProposal {
        decision_id: decision_id(),
        strategy: strategy("spx_oss_2m"),
        scanner: signal.scanner.clone(),
        config: ConfigVersion::of(42, b"abc"),
        contract: contract("5910:C"),
        series_version: NonZeroU32::new(1).unwrap(),
        entry: EntryTerms {
            basis: EntryBasis::Mid,
            limit: px("3.70"),
            timeout_s: 300,
        },
        exit: ExitTerms {
            shield: Shield::Rapid,
            target: target("0.12", TargetSource::LaneVixBucket),
        },
        market: EntryMarket {
            at: at("2027-03-10T10:00"),
            underlying: Some(px("5895")),
            atm_strike: Some(px("5890")),
            quote: quote("3.70", "3.80"),
            greeks: greeks(Some("0.30")),
            vix: Some(px("18.20")),
            figures,
        },
    };
    assert_eq!(proposed(&state, &signal), expected);
}

#[test]
fn t_sig_004_a_proposal_has_the_terms_of_its_own_strategy() {
    let state = market(spx(vec![OptionState {
        quote: quote("3.70", "3.90"),
        ..at_delta("5910:P", Some("-0.30"))
    }]));
    let signal = about(Right::Put);
    for (id, basis, limit, timeout_s, shield, pct_of_lane) in [
        (
            "spx_scalp",
            EntryBasis::Bid,
            "3.70",
            30,
            Shield::Rapid,
            "0.15",
        ),
        (
            "spx_day",
            EntryBasis::Ask,
            "3.90",
            1_800,
            Shield::Day,
            "0.60",
        ),
    ] {
        let entry = EntryRules {
            timeout_s,
            ..at_the(basis, "0")
        };
        let exit = ExitRules {
            shield,
            targets: targets([None; 4], [None, Some(pct(pct_of_lane)), None]).unwrap(),
        };
        let by = Proposer {
            decision_id: decision_id(),
            strategy: strategy(id),
            config: ConfigVersion::of(7, id.as_bytes()),
        };
        let selected = select(&signal, &state, &near("0.30"), &entry);
        let chosen = selected.entry.unwrap();
        let proposal = chosen.propose(by.clone(), &signal, &state, &entry, &exit);
        assert_eq!(
            (proposal.strategy, proposal.config),
            (by.strategy, by.config)
        );
        assert_eq!(proposal.contract, contract("5910:P"));
        let limit = px(limit);
        let terms = EntryTerms {
            basis,
            limit,
            timeout_s,
        };
        assert_eq!(proposal.entry, terms);
        let target = target(pct_of_lane, TargetSource::Lane);
        assert_eq!(proposal.exit, ExitTerms { shield, target });
    }
}

/// ADR-0040: the VIX of an entry is taken only while its feed is LIVE.
#[test]
fn t_md_002_a_vix_that_is_not_live_is_no_value() {
    let state = || market(spx(vec![at_delta("5910:C", Some("0.30"))]));
    let not_live = [
        FeedQuality::Warming,
        FeedQuality::Stale,
        FeedQuality::Down,
        FeedQuality::Recovering,
    ];
    let not_live = not_live.map(|feed| with_vix(state(), feed, "18.20"));
    let mut silent = with_vix(state(), FeedQuality::Live, "18.20");
    let vix = silent.instruments.last_mut().unwrap();
    Arc::make_mut(vix).last = None;
    for state in not_live.into_iter().chain([silent, state()]) {
        let proposal = proposed(&state, &about(Right::Call));
        assert_eq!(proposal.market.vix, None);
        let expected = target("0.21", TargetSource::LaneInstrument);
        assert_eq!(proposal.exit.target, expected);
    }
}

#[test]
fn an_underlying_without_a_last_price_has_no_strike_at_the_money() {
    let mut own = spx(vec![at_delta("5910:C", Some("0.30"))]);
    own.last = None;
    let market = proposed(&market(own), &about(Right::Call)).market;
    assert_eq!((market.underlying, market.atm_strike), (None, None));
}
