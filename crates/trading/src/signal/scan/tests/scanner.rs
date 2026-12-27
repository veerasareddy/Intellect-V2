//! When a scanner fires, and on what (12 §1, §2).

use super::*;

/// Judges the scanner of calls on these strikes at 10:00, with nothing remembered.
fn call_on(strikes: Vec<OptionState>) -> Option<Signal> {
    signal(judged(&on_strikes(Right::Call), &spx(strikes)))
}

/// The same with another scanner and state.
fn judged(scanner: &Scanner, state: &InstrumentState) -> Scanned {
    judge(scanner, "10:00", state, &mut nothing())
}

fn why(scanned: Scanned) -> NotJudged {
    let Scanned::NotJudged(why) = scanned else {
        panic!("{scanned:?}");
    };
    why
}

#[test]
fn t_sig_003_of_several_strikes_the_one_nearest_the_middle_of_the_band_fires_alone() {
    // The middle of the band is 3.75.
    for (prices, expected) in [
        (
            [["5890", "4.40"], ["5900", "3.60"], ["5910", "3.00"]],
            "5900:C",
        ),
        (
            [["5890", "3.70"], ["5900", "3.60"], ["5910", "3.00"]],
            "5890:C",
        ),
        (
            [["5890", "4.60"], ["5900", "2.60"], ["5910", "3.95"]],
            "5910:C",
        ),
        // Equally near, on both sides of the middle and at one price: the lower strike.
        (
            [["5890", "4.00"], ["5900", "3.50"], ["5910", "2.60"]],
            "5890:C",
        ),
        (
            [["5890", "2.60"], ["5900", "3.50"], ["5910", "4.00"]],
            "5900:C",
        ),
        (
            [["5890", "2.60"], ["5900", "3.90"], ["5910", "3.90"]],
            "5900:C",
        ),
    ] {
        let strikes = prices.map(|[name, price]| strike(&format!("{name}:C"), price));
        let mut turned = strikes.clone();
        turned.reverse();
        // The order of the chain changes nothing.
        for strikes in [strikes, turned] {
            let signal = call_on(strikes.into());
            assert_eq!(
                fired(signal.as_ref()).as_deref(),
                Some(expected),
                "{prices:?}"
            );
        }
    }
}

#[test]
fn t_sig_010_a_signal_says_what_fired_and_at_which_bar() {
    let mut chosen = strike("5900:C", "3.60");
    chosen.quote = quote("3.55", "3.70");
    let signal = call_on(vec![chosen.clone()]).unwrap();
    let conditions = all_of(&[above("OPTION_STRIKE", "2m", "9")]);
    let (_, nodes) = evaluate(&conditions, &market(spx(vec![])), Some(&chosen));
    let expected = Signal {
        scanner: scanner_ref("own_strikes"),
        on: SignalOn::Contract(chosen.contract),
        price: Some(px("3.625")),
        time_frame: TimeFrame::Min2,
        bar_ts: at("2027-03-10T09:58"),
        bar_close: at("2027-03-10T10:00"),
        bar_count: 1_000,
        conditions: nodes,
        skipped: vec![],
    };
    assert_eq!(signal, expected);
    assert_eq!(signal.conditions.len(), 2);
}

#[test]
fn t_sig_002_each_strike_is_judged_on_its_own_bars() {
    let strikes = |closes: [&str; 3]| {
        let names = [["5890:C", "3.75"], ["5900:C", "4.00"], ["5910:C", "4.10"]];
        let strikes = names.into_iter().zip(closes);
        let strikes = strikes.map(|([name, price], close)| closing_at(strike(name, price), close));
        strikes.collect::<Vec<_>>()
    };
    // The condition asks for a close above 9.
    for (closes, expected) in [
        (["10", "10", "10"], Some("5890:C")),
        (["9", "10", "10"], Some("5900:C")),
        (["9", "8", "10"], Some("5910:C")),
        (["9", "8", "9"], None),
    ] {
        let signal = call_on(strikes(closes));
        assert_eq!(fired(signal.as_ref()).as_deref(), expected, "{closes:?}");
    }
    // A chart that is not current is a SKIP, and that is no signal.
    let mut old = strike("5890:C", "3.75");
    let mut own = (*old.charts[0]).clone();
    own.current = false;
    old.charts = vec![Arc::new(own)];
    let signal = call_on(vec![old, strike("5910:C", "4.10")]);
    assert_eq!(fired(signal.as_ref()).as_deref(), Some("5910:C"));
}

#[test]
fn t_sig_002_the_other_conditions_read_the_instrument() {
    for (level, expected) in [("5899", Some("5900:C")), ("5900", None)] {
        let conditions = all_of(&[above("OPTION_STRIKE", "2m", "9"), above("SPX", "5m", level)]);
        let about = (UnderlyingId::Spx, Right::Call);
        let cooldown = NonZeroU32::MIN;
        let both = scanner_ref("both");
        let scanner = Scanner::new(both, about, cooldown, conditions, Some(filter())).unwrap();
        let signal = signal(judged(&scanner, &spx(vec![strike("5900:C", "3.75")])));
        assert_eq!(fired(signal.as_ref()).as_deref(), expected);
    }
}

#[test]
fn t_sig_003_a_scanner_fires_on_its_own_side_only() {
    let both = spx(vec![strike("5900:C", "3.75"), strike("5900:P", "4.00")]);
    for (direction, expected) in [(Right::Call, "5900:C"), (Right::Put, "5900:P")] {
        let signal = signal(judged(&on_strikes(direction), &both));
        assert_eq!(fired(signal.as_ref()).as_deref(), Some(expected));
    }
    let puts = spx(vec![strike("5900:P", "3.75")]);
    let scanned = judged(&on_strikes(Right::Call), &puts);
    assert_eq!(why(scanned), NotJudged::NoStrike(vec![]));
}

/// The filter is that of the scanner, and not the one of 18.
#[test]
fn t_sig_003_each_scanner_has_a_band_and_a_delta_range_of_its_own() {
    let own = |price: [&str; 2], delta: [&str; 2]| {
        let delta = delta.map(|delta| delta.parse().unwrap());
        Scanner {
            strikes: Some(StrikeFilter::new(price.map(px), delta).unwrap()),
            ..on_strikes(Right::Call)
        }
    };
    let at = |name: &str, price: &str, delta: &str| OptionState {
        greeks: greeks(Some(delta)),
        ..strike(name, price)
    };
    let state = spx(vec![
        at("5890:C", "20.00", "0.80"),
        at("5900:C", "3.75", "0.30"),
        at("5910:C", "0.85", "0.08"),
        at("5920:C", "0.60", "0.05"),
        at("5930:C", "3.80", "0.09"),
        at("5940:C", "0.80", "0.30"),
    ]);
    for (price, delta, expected) in [
        (["0.50", "1.00"], ["0.04", "0.09"], "5910:C"),
        (["0.50", "1.00"], ["0.04", "0.07"], "5920:C"),
        (["15.00", "30.00"], ["0.75", "0.95"], "5890:C"),
        (["2.50", "5.00"], ["0.04", "0.09"], "5930:C"),
        (["0.50", "1.00"], ["0.10", "0.70"], "5940:C"),
    ] {
        let signal = signal(judged(&own(price, delta), &state));
        assert_eq!(fired(signal.as_ref()).as_deref(), Some(expected));
    }
}

#[test]
fn a_scanner_of_another_instrument_reads_and_names_that_one() {
    let about = (UnderlyingId::Spy, Right::Call);
    let new = |look_at: &str, level: &str, filter| {
        let conditions = all_of(&[above(look_at, "2m", level)]);
        let own = scanner_ref("own_spy");
        Scanner::new(own, about, NonZeroU32::MIN, conditions, filter).unwrap()
    };
    let nearest = "SPY:SPY:20270310:590:C";
    let of_spx = spx(vec![strike("5900:C", "3.75")]);
    let of_spy = spy(vec![contract(nearest, "3.60")]);
    let close = two_minutes("10:00").close;
    let market = market_at(close, [of_spx.clone(), of_spy]);
    let judge = |scanner: &Scanner, of, market: &MarketSnapshot| {
        let bar = BarClosed {
            of,
            ..two_minutes("10:00")
        };
        scanner.judge(bar, market, &mut nothing())
    };
    let bar_of_spy = BarOf::Instrument(InstrumentId::Spy);
    let index = signal(judge(&new("SPY", "589", None), bar_of_spy, &market)).unwrap();
    let on = SignalOn::Instrument {
        underlying: UnderlyingId::Spy,
        right: Right::Call,
    };
    assert_eq!((index.on, index.price), (on, Some(px("590.12"))));
    let strikes = BarOf::StrikesOf(UnderlyingId::Spy);
    let of_strikes = new("OPTION_STRIKE", "9", Some(filter()));
    let own = signal(judge(&of_strikes, strikes, &market)).unwrap();
    let contract = SignalOn::Contract(nearest.parse().unwrap());
    assert_eq!((own.on, own.price), (contract, Some(px("3.60"))));
    // SPX alone is there.
    let without = market_at(close, [of_spx]);
    let scanned = judge(&of_strikes, strikes, &without);
    assert_eq!(why(scanned), NotJudged::NoInstrument);
}

#[test]
fn t_sig_003_both_ends_of_the_premium_band_and_of_the_delta_range_are_inside() {
    let with = |bid: &str, ask: &str, delta: &str| {
        let own = OptionState {
            quote: quote(bid, ask),
            greeks: greeks(Some(delta)),
            ..strike("5900:C", "1")
        };
        let signal = call_on(vec![own]);
        // What is outside is no fault, so nothing names it.
        signal.map(|signal| (signal.price.unwrap().to_string(), signal.skipped))
    };
    let fires = |price: &str| Some((price.to_owned(), vec![]));
    for (bid, ask, delta, expected) in [
        ("2.50", "2.50", "0.30", fires("2.50")),
        ("2.45", "2.55", "0.30", fires("2.50")),
        ("2.45", "2.54", "0.30", None),
        ("5.00", "5.00", "0.30", fires("5.00")),
        ("4.95", "5.06", "0.30", None),
        ("0", "0", "0.30", None),
        ("3.75", "3.75", "0.10", fires("3.75")),
        ("3.75", "3.75", "0.099999", None),
        ("3.75", "3.75", "0.70", fires("3.75")),
        ("3.75", "3.75", "0.700001", None),
        // Of a put, or of a provider that writes the other sign.
        ("3.75", "3.75", "-0.10", fires("3.75")),
        ("3.75", "3.75", "-0.099999", None),
        ("3.75", "3.75", "-0.70", fires("3.75")),
        ("3.75", "3.75", "-0.700001", None),
    ] {
        assert_eq!(with(bid, ask, delta), expected, "{bid} {ask} {delta}");
    }
}

#[test]
fn t_md_018_a_strike_that_cannot_be_judged_is_named_and_never_scanned() {
    let good = || strike("5900:C", "4.90");
    // Each of them would be nearer to the middle.
    let better = |change: &dyn Fn(&mut OptionState)| {
        let mut own = strike("5890:C", "3.75");
        change(&mut own);
        let signal = call_on(vec![own, good()]).unwrap();
        assert_eq!(fired(Some(&signal)).as_deref(), Some("5900:C"));
        let [skipped] = &signal.skipped[..] else {
            panic!("{:?}", signal.skipped);
        };
        assert_eq!(skipped.contract, strike("5890:C", "1").contract);
        skipped.fault
    };
    for history in [
        HistoryState::Unfilled,
        HistoryState::Filling,
        HistoryState::Gapped,
        HistoryState::ListedLate,
        HistoryState::VendorUnavailable,
    ] {
        let fault = better(&|own| own.history = history);
        assert_eq!(fault, StrikeFault::History(history));
    }
    for why in [
        Unqualified::Warming,
        Unqualified::SideMissing,
        Unqualified::Crossed,
        Unqualified::ZeroSize,
        Unqualified::BidStale,
        Unqualified::AskStale,
        Unqualified::EpochChanged,
        Unqualified::Unconfirmed,
    ] {
        let fault = better(&|own| own.qualified = Err(why));
        assert_eq!(fault, StrikeFault::Quote(why));
    }
    let missing = StrikeFault::Quote(Unqualified::SideMissing);
    assert_eq!(better(&|own| own.quote.bid = None), missing);
    assert_eq!(better(&|own| own.quote.ask = None), missing);
    // A delta that is not there is unknown, and never zero.
    assert_eq!(better(&|own| own.greeks = None), StrikeFault::GreeksStale);
    let without = better(&|own| own.greeks = greeks(None));
    assert_eq!(without, StrikeFault::GreeksStale);
    // The history is judged first, then the quote, then the filter.
    let fault = better(&|own| {
        own.history = HistoryState::Gapped;
        own.qualified = Err(Unqualified::Crossed);
        own.greeks = None;
    });
    assert_eq!(fault, StrikeFault::History(HistoryState::Gapped));
    let fault = better(&|own| {
        own.qualified = Err(Unqualified::Crossed);
        own.greeks = None;
    });
    assert_eq!(fault, StrikeFault::Quote(Unqualified::Crossed));
}

#[test]
fn t_md_018_the_signal_names_every_strike_of_its_side_that_was_left_out() {
    let faulty = |name: &str| OptionState {
        history: HistoryState::Filling,
        ..strike(name, "3.75")
    };
    let no_delta = OptionState {
        greeks: None,
        ..strike("5910:C", "3.75")
    };
    // Outside the band nobody asks for its delta.
    let far = OptionState {
        greeks: None,
        ..strike("5920:C", "0.40")
    };
    let strikes = vec![
        faulty("5870:C"),
        faulty("5880:C"),
        faulty("5890:C"),
        faulty("5890:P"),
        no_delta,
        far,
        faulty("5930:C"),
        strike("5940:C", "3.75"),
    ];
    let signal = call_on(strikes.clone()).unwrap();
    // A chain is as long as it is: the last one fires.
    assert_eq!(fired(Some(&signal)).as_deref(), Some("5940:C"));
    let left_out = |place: usize, fault| SkippedStrike {
        contract: strikes[place].contract.clone(),
        fault,
    };
    let history = StrikeFault::History(HistoryState::Filling);
    let expected = [
        left_out(0, history),
        left_out(1, history),
        left_out(2, history),
        left_out(4, StrikeFault::GreeksStale),
        left_out(6, history),
    ];
    assert_eq!(signal.skipped, expected);
    // The same when nothing fires, and when nothing is left that can be judged.
    let mut low = strikes.clone();
    low[7] = closing_at(strike("5940:C", "3.75"), "8");
    let Scanned::NoneHolds(judgement) = judged(&on_strikes(Right::Call), &spx(low.clone())) else {
        panic!("it fired");
    };
    assert_eq!(judgement.skipped, expected);
    low.pop();
    let scanned = judged(&on_strikes(Right::Call), &spx(low));
    assert_eq!(why(scanned), NotJudged::NoStrike(expected.into()));
}

#[test]
fn t_sig_003_the_cooldown_is_kept_for_each_contract_and_is_read() {
    let scanner = on_strikes(Right::Call);
    let near = || strike("5900:C", "3.75");
    let both = spx(vec![near(), strike("5910:C", "4.50")]);
    let alone = spx(vec![near()]);
    let (first, second) = (Some("5900:C".to_owned()), Some("5910:C".to_owned()));
    let mut memory = nothing();
    // 300 seconds, and the other strike has its own: at 10:04 none is over, and at 10:06 the first.
    // It counts from the last signal.
    for (time, state, expected) in [
        ("10:00", &both, &first),
        ("10:02", &both, &second),
        ("10:04", &both, &None),
        ("10:06", &both, &first),
        ("10:08", &alone, &None),
        ("10:10", &alone, &None),
        ("10:12", &alone, &first),
    ] {
        let scanned = judge(&scanner, time, state, &mut memory);
        let cooled = matches!(scanned, Scanned::Cooled(_));
        assert_eq!(cooled, expected.is_none(), "{time}");
        assert_eq!(&fired(signal(scanned).as_ref()), expected, "{time}");
    }
    // Each scanner has the seconds of its own definition, and at exactly that time they are over.
    for (seconds, time, fires) in [
        (120, "10:02", true),
        (121, "10:02", false),
        (300, "10:04", false),
        (301, "10:06", true),
        (3600, "10:58", false),
        (3600, "11:00", true),
    ] {
        let scanner = Scanner {
            cooldown_s: NonZeroU32::new(seconds).unwrap(),
            ..on_strikes(Right::Call)
        };
        let mut memory = nothing();
        let judged = ["10:00", time].map(|time| {
            let scanned = judge(&scanner, time, &alone, &mut memory);
            signal(scanned).is_some()
        });
        assert_eq!(judged, [true, fires], "{seconds} {time}");
    }
    // To the nanosecond.
    let mut early = two_minutes("10:02");
    early.close.0 -= 1;
    let scanner = Scanner {
        cooldown_s: NonZeroU32::new(120).unwrap(),
        ..scanner
    };
    let mut memory = nothing();
    judge(&scanner, "10:00", &alone, &mut memory);
    let market = market_at(two_minutes("10:02").close, [alone]);
    let scanned = scanner.judge(of_the_strikes(early), &market, &mut memory);
    assert!(matches!(scanned, Scanned::Cooled(_)));
}

/// 12 §2: a scanner is evaluated once at every close.
#[test]
fn t_sig_010_a_scanner_is_judged_once_for_each_bar() {
    let scanner = on_strikes(Right::Call);
    // Two strikes: the second one could fire while the first one cools.
    let state = spx(vec![strike("5900:C", "3.75"), strike("5910:C", "4.50")]);
    let mut memory = nothing();
    let mut signals = Vec::new();
    for time in ["10:00", "10:00", "09:58"] {
        signals.push(signal(judge(&scanner, time, &state, &mut memory)));
    }
    let signal = signals.remove(0).unwrap();
    assert_eq!(signals, [None, None]);
    for time in ["10:00", "09:58"] {
        let again = judge(&scanner, time, &state, &mut memory);
        assert_eq!(why(again), NotJudged::JudgedBefore);
    }
    // After a restart the memory comes back from what was recorded.
    let decision = decided("own", signal, Outcome::Suppressed(no_trade()));
    let mut memory = remembered(&[decision]);
    let again = judge(&scanner, "10:00", &state, &mut memory);
    assert_eq!(why(again), NotJudged::JudgedBefore);
    let next = judge(&scanner, "10:02", &state, &mut memory);
    assert!(matches!(next, Scanned::Fired(..)));
}

/// A bar is the same one when it comes again with a later close.
#[test]
fn t_sig_010_a_bar_that_comes_with_another_close_is_judged_once() {
    let scanner = Scanner {
        cooldown_s: NonZeroU32::MIN,
        ..on_strikes(Right::Call)
    };
    let state = spx(vec![strike("5900:C", "3.75")]);
    let market = market(state.clone());
    let bar = of_the_strikes(two_minutes("10:00"));
    let later = |ts: i64, close: i64| BarClosed {
        ts: TsNs(bar.ts.0 + ts * SECOND),
        close: TsNs(bar.close.0 + close * SECOND),
        ..bar
    };
    let mut memory = nothing();
    let signal = signal(scanner.judge(bar, &market, &mut memory)).unwrap();
    let decision = decided("own", signal, Outcome::Suppressed(no_trade()));
    for mut memory in [memory, remembered(&[decision])] {
        for (ts, close) in [(0, 0), (0, 1), (0, 60), (0, 120), (-120, 240), (120, 0)] {
            let again = scanner.judge(later(ts, close), &market, &mut memory);
            assert_eq!(why(again), NotJudged::JudgedBefore, "{ts} {close}");
        }
        let next = judge(&scanner, "10:02", &state, &mut memory);
        assert!(matches!(next, Scanned::Fired(..)));
    }
}

/// A bar of another time frame is another bar, also when it opened before the last one.
#[test]
fn a_new_version_with_a_larger_time_frame_is_judged_at_its_own_bars() {
    let fast = on_spx(Right::Call, "5899");
    let about = (UnderlyingId::Spx, Right::Call);
    let slower = all_of(&[above("SPX", "5m", "5899")]);
    let slow = fast.scanner.clone();
    let slow = Scanner::new(slow, about, NonZeroU32::MIN, slower, None).unwrap();
    let state = spx(vec![]);
    let close = two_minutes("10:05").close;
    let bar = BarClosed {
        time_frame: TimeFrame::Min5,
        ts: at("2027-03-10T10:00"),
        close,
        ..two_minutes("10:04")
    };
    let market = market_at(close, [state.clone()]);
    // The bar of 2 minutes that was judged closed before it, with it, or after it.
    for (last, seconds, fires) in [
        ("10:04", 0, true),
        ("10:04", 60, false),
        ("10:06", 0, false),
    ] {
        let mut memory = nothing();
        let mut first = two_minutes(last);
        let now = market_at(first.close, [state.clone()]);
        first.close.0 += seconds * SECOND;
        let first = fast.judge(first, &now, &mut memory);
        assert!(matches!(first, Scanned::Fired(..)));
        let second = slow.judge(bar, &market, &mut memory);
        if fires {
            assert!(matches!(second, Scanned::Fired(..)), "{second:?}");
        } else {
            assert_eq!(why(second), NotJudged::JudgedBefore, "{last}");
        }
    }
}

/// A bar at which nothing fired is judged all the same, and nothing else keeps it.
#[test]
fn a_bar_at_which_nothing_fired_is_not_judged_again() {
    let scanner = on_strikes(Right::Call);
    let low = spx(vec![closing_at(strike("5900:C", "3.75"), "8")]);
    let good = spx(vec![strike("5900:C", "3.75")]);
    let mut memory = nothing();
    let scanned = judge(&scanner, "10:00", &low, &mut memory);
    assert!(matches!(scanned, Scanned::NoneHolds(_)));
    assert!(memory.fired.is_empty());
    let again = judge(&scanner, "10:00", &good, &mut memory);
    assert_eq!(why(again), NotJudged::JudgedBefore);
    let next = judge(&scanner, "10:02", &good, &mut memory);
    assert!(matches!(next, Scanned::Fired(..)));
    // Nor is a bar at which the only strike cooled, when there is another one then.
    let cooled = judge(&scanner, "10:04", &good, &mut memory);
    assert!(matches!(cooled, Scanned::Cooled(_)));
    let two = spx(vec![strike("5900:C", "3.75"), strike("5910:C", "4.50")]);
    let again = judge(&scanner, "10:04", &two, &mut memory);
    assert_eq!(why(again), NotJudged::JudgedBefore);
}

/// A condition that could not be judged is an answer too, and the answer names it. The bar is not
/// judged again when what was missing is there.
#[test]
fn a_bar_at_which_a_condition_is_a_skip_is_judged() {
    let slower = above("SPX", "5m", "5899");
    let of_the_index = all_of(&[above("SPX", "2m", "5899"), slower.clone()]);
    let of_the_strike = all_of(&[above("OPTION_STRIKE", "2m", "9"), slower]);
    let good = spx(vec![strike("5900:C", "3.75")]);
    let mut late = good.clone();
    let mut charts = late.charts.iter_mut();
    let slower = charts.find(|chart| chart.series.time_frame == TimeFrame::Min5);
    Arc::make_mut(slower.unwrap()).current = false;
    for (scanner, conditions) in [
        (on_spx(Right::Call, "1"), of_the_index),
        (on_strikes(Right::Call), of_the_strike),
    ] {
        let scanner = Scanner {
            conditions,
            ..scanner
        };
        let mut memory = nothing();
        let scanned = judge(&scanner, "10:00", &late, &mut memory);
        let Scanned::NoneHolds(judgement) = scanned else {
            panic!("{scanned:?}");
        };
        let [answer] = &judgement.answers[..] else {
            panic!("{judgement:?}");
        };
        let skip = Verdict::Skip(SkipReason::Stale);
        assert_eq!(answer.verdict, skip);
        assert_eq!(answer.conditions.last().unwrap().verdict, Some(skip));
        let again = judge(&scanner, "10:00", &good, &mut memory);
        assert_eq!(why(again), NotJudged::JudgedBefore);
        let next = judge(&scanner, "10:02", &good, &mut memory);
        assert!(matches!(next, Scanned::Fired(..)));
    }
}

/// Without a strike that can be judged the bar has had its answer. Only a strike that waits for
/// this very bar keeps it open.
#[test]
fn a_bar_without_a_strike_is_used_up_unless_a_strike_waits_for_it() {
    let scanner = on_strikes(Right::Call);
    let bar = of_the_strikes(two_minutes("10:00"));
    let filling = OptionState {
        history: HistoryState::Filling,
        ..strike("5890:C", "3.75")
    };
    let outside = strike("5930:C", "0.40");
    let waits = strike("5910:C", "4.40");
    let good = spx(vec![strike("5900:C", "3.75")]);
    for (strikes, is_used_up) in [
        (vec![], true),
        (vec![outside.clone()], true),
        (vec![filling.clone(), outside.clone()], true),
        (vec![waits.clone()], false),
        (vec![filling, outside, waits.clone()], false),
    ] {
        let mut market = market(spx(strikes));
        let own = Arc::make_mut(&mut market.instruments[0]);
        for strike in &mut own.chain.as_mut().unwrap().contracts {
            if strike.contract == waits.contract {
                let chart = &mut Arc::make_mut(strike).charts[0];
                Arc::make_mut(chart).bars[0].ts.0 -= 120 * SECOND;
            }
        }
        let mut memory = nothing();
        let scanned = scanner.judge(bar, &market, &mut memory);
        assert!(matches!(why(scanned), NotJudged::NoStrike(_)));
        assert!(memory.fired.is_empty());
        let again = judge(&scanner, "10:00", &good, &mut memory);
        if is_used_up {
            assert_eq!(why(again), NotJudged::JudgedBefore);
        } else {
            assert!(matches!(again, Scanned::Fired(..)));
        }
        let next = judge(&scanner, "10:06", &good, &mut memory);
        assert!(matches!(next, Scanned::Fired(..)));
    }
}

/// A start needs its moment, or every bar would be judged again, and the Decisions of the day, or a
/// scanner would fire inside its pause.
#[test]
fn a_start_has_a_moment_and_the_decisions_of_the_day() {
    for start in [i64::MIN, -1, 0] {
        assert_eq!(Memory::since(TsNs(start), &[]), None);
    }
    assert!(Memory::since(TsNs(1), &[]).is_some());
    let scanner = on_spx(Right::Call, "5899");
    let state = spx(vec![]);
    let signal = signal(judge(&scanner, "10:06", &state, &mut nothing())).unwrap();
    let decision = decided("own", signal, Outcome::Approved);
    let start = two_minutes("10:07").close;
    let mut memory = Memory::since(start, &[decision]).unwrap();
    let before = judge(&scanner, "10:06", &state, &mut memory);
    assert_eq!(why(before), NotJudged::BeforeTheStart);
    // 300 seconds from 10:06 on.
    let cooled = judge(&scanner, "10:10", &state, &mut memory);
    assert!(matches!(cooled, Scanned::Cooled(_)));
    let next = judge(&scanner, "10:12", &state, &mut memory);
    assert!(matches!(next, Scanned::Fired(..)));
}

/// The clock of the computer can have gone back, so a Decision can be of a bar that closes after the
/// start. That bar is not judged again, in whatever order the Decisions come.
#[test]
fn a_start_knows_the_last_bar_of_the_decisions_in_any_order() {
    let scanner = on_spx(Right::Call, "5899");
    let of_the_scanner = SignalOn::Instrument {
        underlying: UnderlyingId::Spx,
        right: Right::Call,
    };
    let at_time = |time| {
        let signal = signal_at(time, of_the_scanner.clone());
        decided("own", signal, Outcome::Approved)
    };
    let (first, last) = (at_time("10:00"), at_time("10:06"));
    for decisions in [[first.clone(), last.clone()], [last, first]] {
        let start = two_minutes("09:58").close;
        let mut memory = Memory::since(start, &decisions).unwrap();
        for time in ["10:02", "10:06"] {
            let again = judge(&scanner, time, &spx(vec![]), &mut memory);
            assert_eq!(why(again), NotJudged::JudgedBefore, "{time}");
        }
        let next = judge(&scanner, "10:12", &spx(vec![]), &mut memory);
        assert!(matches!(next, Scanned::Fired(..)));
    }
}

/// Also when a version of another time frame was judged on a bar that closed at the same moment.
#[test]
fn a_decision_that_is_taken_in_again_changes_nothing() {
    let of_the_scanner = SignalOn::Instrument {
        underlying: UnderlyingId::Spx,
        right: Right::Call,
    };
    let fast = signal_at("10:10", of_the_scanner);
    let slow = Signal {
        time_frame: TimeFrame::Min5,
        bar_ts: TsNs(fast.bar_close.0 - 300 * SECOND),
        ..fast.clone()
    };
    let decisions = [fast, slow].map(|signal| decided("own", signal, Outcome::Approved));
    let start = two_minutes("10:00").close;
    let mut memory = Memory::since(start, &decisions).unwrap();
    let once = memory.clone();
    memory.learn(&decisions[0]);
    assert_eq!(memory, once);
}

#[test]
fn a_scanner_judges_only_bars_that_close_after_the_start() {
    let scanner = on_spx(Right::Call, "5899");
    let bar = two_minutes("10:00");
    for (start, judged) in [(-120, true), (-1, true), (0, false), (1, false)] {
        let mut memory = Memory::since(TsNs(bar.close.0 + start), &[]).unwrap();
        let scanned = judge(&scanner, "10:00", &spx(vec![]), &mut memory);
        if judged {
            assert!(matches!(scanned, Scanned::Fired(..)), "{start}");
        } else {
            assert_eq!(why(scanned), NotJudged::BeforeTheStart, "{start}");
        }
    }
}

#[test]
fn a_scanner_cools_apart_from_another_one() {
    let state = spx(vec![]);
    let mut memory = nothing();
    let call = on_spx(Right::Call, "5899");
    let other = Scanner {
        scanner: scanner_ref("another"),
        ..call.clone()
    };
    let later = Scanner {
        scanner: ScannerRef {
            version: DefinitionVersion::new(2).unwrap(),
            ..call.scanner.clone()
        },
        ..call.clone()
    };
    for own in [&call, &other] {
        let signal = signal(judge(own, "10:00", &state, &mut memory)).unwrap();
        assert_eq!(signal.scanner, own.scanner);
    }
    // A new version of it is the same scanner.
    let again = judge(&later, "10:00", &state, &mut memory);
    assert_eq!(why(again), NotJudged::JudgedBefore);
    let cooled = judge(&later, "10:02", &state, &mut memory);
    assert!(matches!(cooled, Scanned::Cooled(_)));
    let signal = signal(judge(&later, "10:06", &state, &mut memory)).unwrap();
    assert_eq!(signal.scanner, later.scanner);
}

#[test]
fn t_sig_010_a_scanner_of_the_instrument_names_no_contract() {
    let on = |right| SignalOn::Instrument {
        underlying: UnderlyingId::Spx,
        right,
    };
    let state = spx(vec![strike("5900:C", "3.75")]);
    for right in [Right::Call, Right::Put] {
        let signal = signal(judged(&on_spx(right, "5899"), &state)).unwrap();
        assert_eq!(signal.on, on(right));
        assert_eq!(signal.price, Some(px("5901.25")));
        assert_eq!((signal.bar_count, signal.skipped), (1_000, vec![]));
        let scanned = judged(&on_spx(right, "5900"), &state);
        assert!(matches!(scanned, Scanned::NoneHolds(_)));
    }
    // It asks for no chain and no price, and says so when there is none.
    let bare = InstrumentState {
        chain: Err(NoChain::CalendarUnknown {
            from: "20260101".parse().unwrap(),
            to: "20271231".parse().unwrap(),
        }),
        last: None,
        ..state
    };
    let signal = signal(judged(&on_spx(Right::Call, "5899"), &bare));
    assert_eq!(signal.unwrap().price, None);
}

/// Nothing is silent: each result says what was judged and what it gave, or why nothing was.
#[test]
fn t_sig_010_a_scanner_says_what_it_judged_and_what_did_not_hold() {
    let conditions = all_of(&[
        above("OPTION_STRIKE", "2m", "9"),
        above("SPX", "5m", "5899"),
    ]);
    let scanner = Scanner {
        conditions: conditions.clone(),
        ..on_strikes(Right::Call)
    };
    let mut low = closing_at(strike("5890:C", "3.70"), "8");
    let own = Arc::make_mut(&mut low.charts[0]);
    own.stored_bars = 30;
    let faulty = OptionState {
        history: HistoryState::Gapped,
        ..strike("5910:C", "3.75")
    };
    let good = strike("5920:C", "4.40");
    let state = spx(vec![good.clone(), faulty.clone(), low.clone()]);
    let market = market(state.clone());
    let answer = |strike: &OptionState, price: &str, bar_count| {
        let (verdict, conditions) = evaluate(&conditions, &market, Some(strike));
        Answer {
            on: SignalOn::Contract(strike.contract.clone()),
            price: Some(px(price)),
            bar_count,
            verdict,
            conditions,
        }
    };
    let answers = vec![answer(&low, "3.70", 30), answer(&good, "4.40", 1_000)];
    let verdicts: Vec<_> = answers.iter().map(|answer| answer.verdict).collect();
    assert_eq!(verdicts, [Verdict::Fail, Verdict::Pass]);
    let skipped = vec![SkippedStrike {
        contract: faulty.contract.clone(),
        fault: StrikeFault::History(HistoryState::Gapped),
    }];
    let whole = Judgement { answers, skipped };
    let mut memory = nothing();
    let Scanned::Fired(signal, judgement) = judge(&scanner, "10:00", &state, &mut memory) else {
        panic!("it did not fire");
    };
    assert_eq!(fired(Some(&signal)).as_deref(), Some("5920:C"));
    // The signal has the values of the strike that fired, and not those of the nearest one.
    let own = &whole.answers[1];
    assert_eq!(signal.price, own.price);
    assert_eq!(signal.bar_count, own.bar_count);
    assert_eq!(signal.conditions, own.conditions);
    assert_eq!(judgement, whole);
    let cooled = judge(&scanner, "10:02", &state, &mut memory);
    assert_eq!(cooled, Scanned::Cooled(whole.clone()));
    // Without the strike that holds.
    let state = spx(vec![faulty, low]);
    let [first, _] = <[Answer; 2]>::try_from(whole.answers).unwrap();
    let expected = Judgement {
        answers: vec![first],
        ..whole
    };
    let scanned = judge(&scanner, "10:04", &state, &mut memory);
    assert_eq!(scanned, Scanned::NoneHolds(expected));
}

#[test]
fn a_scanner_without_its_instrument_or_its_chain_says_so() {
    let state = spx(vec![strike("5900:C", "3.75")]);
    for no_chain in [
        NoChain::NoSeriesToday("SPXW".parse().unwrap()),
        NoChain::CalendarUnknown {
            from: "20260101".parse().unwrap(),
            to: "20271231".parse().unwrap(),
        },
    ] {
        let without = InstrumentState {
            chain: Err(no_chain.clone()),
            ..state.clone()
        };
        let mut memory = nothing();
        let scanned = judge(&on_strikes(Right::Call), "10:00", &without, &mut memory);
        assert_eq!(why(scanned), NotJudged::NoChain(no_chain));
        assert_eq!(memory, nothing());
    }
    let other = spy(vec![]);
    for scanner in [on_strikes(Right::Call), on_spx(Right::Call, "1")] {
        assert_eq!(why(judged(&scanner, &other)), NotJudged::NoInstrument);
    }
}

/// The bar that has closed is the newest one of the chart. An older one is never judged as if it
/// were this one, and a later one is not this one either.
#[test]
fn t_md_006_a_scanner_judges_the_bar_that_closed_and_no_other() {
    let scanner = on_spx(Right::Call, "5899");
    let state = spx(vec![]);
    let yesterday = at("2027-03-09T15:58");
    let mut old = market(state.clone());
    let own = Arc::make_mut(&mut old.instruments[0]);
    Arc::make_mut(&mut own.charts[0]).bars[0].ts = yesterday;
    let mut empty = old.clone();
    let own = Arc::make_mut(&mut empty.instruments[0]);
    Arc::make_mut(&mut own.charts[0]).bars.clear();
    let mut bare = old.clone();
    Arc::make_mut(&mut bare.instruments[0]).charts.remove(0);
    let ahead = market_at(two_minutes("10:02").close, [state.clone()]);
    let bar = two_minutes("10:00");
    let mut memory = nothing();
    for (market, newest) in [
        (old, Some(yesterday)),
        (ahead, Some(bar.close)),
        (empty, None),
        (bare, None),
    ] {
        let scanned = scanner.judge(bar, &market, &mut memory);
        assert_eq!(why(scanned), NotJudged::OtherBar(newest));
    }
    // The bar is still to be judged.
    assert_eq!(memory, nothing());
    let scanned = judge(&scanner, "10:00", &state, &mut memory);
    assert!(matches!(scanned, Scanned::Fired(..)));
}

#[test]
fn t_md_006_a_strike_is_judged_at_the_bar_that_closed_and_no_other() {
    let scanner = on_strikes(Right::Call);
    let bar = of_the_strikes(two_minutes("10:00"));
    // 5900 is the nearest to the middle, and 5930 is outside the band.
    let names = [["5900:C", "3.75"], ["5910:C", "4.40"], ["5930:C", "0.40"]];
    let state = spx(names.map(|[name, price]| strike(name, price)).into());
    let with_an_old_bar = |places: &[usize]| {
        let mut market = market(state.clone());
        let own = Arc::make_mut(&mut market.instruments[0]);
        for place in places {
            let strikes = &mut own.chain.as_mut().unwrap().contracts;
            let chart = &mut Arc::make_mut(&mut strikes[*place]).charts[0];
            Arc::make_mut(chart).bars[0].ts.0 -= 120 * SECOND;
        }
        market
    };
    let other = |name: &str| SkippedStrike {
        contract: strike(name, "1").contract,
        fault: StrikeFault::OtherBar,
    };
    let mut memory = nothing();
    let none = scanner.judge(bar, &with_an_old_bar(&[0, 1, 2]), &mut memory);
    let both = vec![other("5900:C"), other("5910:C")];
    assert_eq!(why(none), NotJudged::NoStrike(both));
    assert_eq!(memory, nothing());
    let signal = signal(scanner.judge(bar, &with_an_old_bar(&[0, 2]), &mut memory)).unwrap();
    assert_eq!(fired(Some(&signal)).as_deref(), Some("5910:C"));
    assert_eq!(signal.skipped, [other("5900:C")]);
}

#[test]
fn t_sig_010_a_scanner_is_judged_at_the_close_of_its_smallest_time_frame() {
    let state = |time_frame| {
        let look_at = LookAt::Instrument(InstrumentId::Spx);
        let own = |time_frame, stored_bars| {
            let own = chart(look_at, time_frame, bars(&[["2", "2"]]), vec![]);
            Arc::new(Chart { stored_bars, ..own })
        };
        let mut state = spx(vec![]);
        state.charts = vec![own(TimeFrame::Hour1, 50), own(time_frame, 20)];
        state
    };
    let frames = [
        ("1m", TimeFrame::Min1),
        ("2m", TimeFrame::Min2),
        ("5m", TimeFrame::Min5),
        ("10m", TimeFrame::Min10),
        ("15m", TimeFrame::Min15),
        ("30m", TimeFrame::Min30),
    ];
    let close = two_minutes("10:00").close;
    for (name, own) in frames {
        let members = [
            above("SPX", "1h", "1"),
            json!({ "group": "ANY", "members": [
                above("SPX", name, "1"), above("VIX", name, "1"), above("SPX", "1d", "1"),
            ]}),
        ];
        let conditions = all_of(&members);
        let about = (UnderlyingId::Spx, Right::Call);
        let mixed = scanner_ref("mixed");
        let scanner = Scanner::new(mixed, about, NonZeroU32::MIN, conditions, None).unwrap();
        let market = market_at(close, [state(own)]);
        let larger = [("1h", TimeFrame::Hour1), ("1d", TimeFrame::Day1)];
        for (_, time_frame) in frames.into_iter().chain(larger) {
            let bar = BarClosed {
                time_frame,
                ts: TsNs(close.0 - time_frame.seconds() * SECOND),
                ..two_minutes("10:00")
            };
            let scanned = scanner.judge(bar, &market, &mut nothing());
            if time_frame == own {
                let signal = signal(scanned).unwrap();
                assert_eq!((signal.time_frame, signal.bar_count), (own, 20));
                assert_eq!((signal.bar_ts, signal.bar_close), (bar.ts, close));
            } else {
                assert_eq!(why(scanned), NotJudged::NotItsClock, "{name}");
            }
        }
    }
}

/// Of several charts with the smallest time frame it is the one whose condition is written first.
#[test]
fn a_scanner_is_judged_at_the_bars_of_one_chart() {
    let (spx_bar, vix_bar, spy_bar) = (
        BarOf::Instrument(InstrumentId::Spx),
        BarOf::Instrument(InstrumentId::Vix),
        BarOf::Instrument(InstrumentId::Spy),
    );
    let of_spx = BarOf::StrikesOf(UnderlyingId::Spx);
    let of_spy = BarOf::StrikesOf(UnderlyingId::Spy);
    let index = above("SPX", "2m", "1");
    let vix = above("VIX", "2m", "1");
    let strikes = above("OPTION_STRIKE", "2m", "9");
    let slower = above("OPTION_STRIKE", "5m", "9");
    for (members, own) in [
        (vec![index.clone(), vix.clone()], spx_bar),
        (vec![vix, index.clone()], vix_bar),
        (vec![index.clone(), strikes.clone()], spx_bar),
        (vec![strikes, index.clone()], of_spx),
        (vec![slower, index], spx_bar),
    ] {
        let any = json!({ "group": "ANY", "members": members });
        let conditions = SHIPPED.compile(&group(any));
        let filter = conditions.look_at_the_strike().then(filter);
        let about = (UnderlyingId::Spx, Right::Call);
        let one = scanner_ref("one");
        let scanner = Scanner::new(one, about, NonZeroU32::MIN, conditions, filter).unwrap();
        let mut vix = spx(vec![]);
        vix.instrument = InstrumentId::Vix;
        let state = spx(vec![strike("5900:C", "3.75")]);
        let market = market_at(two_minutes("10:00").close, [state, vix]);
        for of in [spx_bar, vix_bar, spy_bar, of_spx, of_spy] {
            let bar = BarClosed {
                of,
                ..two_minutes("10:00")
            };
            let scanned = scanner.judge(bar, &market, &mut nothing());
            if of == own {
                assert!(matches!(scanned, Scanned::Fired(..)), "{own:?}");
            } else {
                assert_eq!(why(scanned), NotJudged::NotItsClock, "{own:?} {of:?}");
            }
        }
    }
}

#[test]
fn a_scanner_keeps_ready_what_its_conditions_need() {
    let conditions = all_of(&[above("OPTION_STRIKE", "2m", "9")]);
    assert_eq!(on_strikes(Right::Call).needs(), conditions.needs());
    assert_eq!(conditions.needs().len(), 1);
}

#[test]
fn t_sig_001_a_scanner_that_is_not_whole_is_refused() {
    let new = |conditions: Conditions, strikes| {
        let about = (UnderlyingId::Spx, Right::Call);
        let scanner = Scanner::new(
            scanner_ref("own"),
            about,
            NonZeroU32::MIN,
            conditions,
            strikes,
        );
        scanner.map(|_| ())
    };
    let strike = || {
        let inside = json!({ "group": "NOT", "members": [above("OPTION_STRIKE", "2m", "9")] });
        all_of(&[above("SPX", "2m", "9"), inside])
    };
    let index = || all_of(&[above("SPX", "2m", "9")]);
    assert_eq!(new(all_of(&[]), None), Err(ScannerError::NoCondition));
    assert_eq!(new(strike(), None), Err(ScannerError::NoStrikeFilter));
    assert_eq!(new(strike(), Some(filter())), Ok(()));
    let unused = Err(ScannerError::UnusedStrikeFilter);
    assert_eq!(new(index(), Some(filter())), unused);
    assert_eq!(new(index(), None), Ok(()));
    let day = above("SPX", "1d", "9");
    let deep = json!({ "group": "ANY", "members": [day, above("VIX", "1d", "9")] });
    let daily = [day.clone(), deep];
    assert_eq!(new(all_of(&daily), None), Err(ScannerError::OnlyDaily));
    // One shorter chart is enough, however deep it stands.
    let hour = json!({ "group": "NOT", "members": [above("SPX", "1h", "9")] });
    assert_eq!(new(all_of(&[day, hour]), None), Ok(()));
}

#[test]
fn a_strike_filter_goes_from_above_zero_to_more() {
    let new = |price: [&str; 2], delta: [&str; 2]| {
        let delta = delta.map(|delta| delta.parse().unwrap());
        StrikeFilter::new(price.map(px), delta).map(|_| ())
    };
    let (price, delta) = (["2.50", "5.00"], ["0.10", "0.70"]);
    assert_eq!(new(price, delta), Ok(()));
    assert_eq!(new(["0.000001", "0.000002"], delta), Ok(()));
    for wrong in [
        ["0", "5.00"],
        ["-1", "5.00"],
        ["5.00", "5.00"],
        ["5.00", "2.50"],
    ] {
        assert_eq!(
            new(wrong, delta),
            Err(vec![ScannerError::PremiumBand]),
            "{wrong:?}"
        );
    }
    for wrong in [
        ["0", "0.70"],
        ["-0.70", "0.10"],
        ["0.70", "0.70"],
        ["0.70", "0.10"],
    ] {
        assert_eq!(
            new(price, wrong),
            Err(vec![ScannerError::DeltaRange]),
            "{wrong:?}"
        );
    }
    let both = vec![ScannerError::PremiumBand, ScannerError::DeltaRange];
    assert_eq!(new(["5.00", "2.50"], ["0.70", "0.10"]), Err(both));
}

#[test]
fn t_a_018_a_refused_scanner_says_in_plain_words_what_is_wrong() {
    for (error, field, problem) in [
        (
            ScannerError::NoCondition,
            "condition",
            "A scanner needs at least one condition. Add one",
        ),
        (
            ScannerError::OnlyDaily,
            "condition",
            "Every condition reads the daily chart. Its bar is complete only when the session is \
             over, so no trade could follow. Add a condition with a shorter time frame",
        ),
        (
            ScannerError::PremiumBand,
            "price_min",
            "The lowest premium has to be above zero and below the highest",
        ),
        (
            ScannerError::DeltaRange,
            "delta_min",
            "The lowest delta has to be above zero and below the highest",
        ),
        (
            ScannerError::NoStrikeFilter,
            "price_min",
            "A condition looks at the option strike, so the premium and the delta of the strikes \
             are needed",
        ),
        (
            ScannerError::UnusedStrikeFilter,
            "price_min",
            "No condition looks at the option strike, so a premium and a delta have no effect. \
             Take them out",
        ),
    ] {
        let reason = error.reason("own_strikes");
        assert!(reason.fits_schema());
        assert_eq!(reason.code, ReasonCode::ConfigValidationFailed);
        let problems = [("field", text(field)), ("problem", text(problem))];
        let problems = EvidenceValue::Items(vec![evidence(problems)]);
        let expected = [("target", text("own_strikes")), ("problems", problems)];
        assert_eq!(reason.evidence, evidence(expected));
    }
}
