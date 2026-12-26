use super::aggregate::{MoxyPoint, lean};
use super::volatility::{expected, realised};
use super::*;
use crate::indicators::{Indicators, MoxyState};
use crate::quotes::{FeedLimits, QuoteBook};
use intellect_core::enums::BarOrigin;
use intellect_core::market_types::{
    FeedEpoch, FeedEvent, FeedMessage, Greeks, Indicator, LastPrice, Provider, Quote, QuoteSide,
    Timed,
};
use intellect_core::num::{Carried, Qty};
use intellect_core::rule::TimeFrame;
use serde_json::Value as Json;
use std::sync::LazyLock;
use std::time::Duration;

const VECTORS: &str = include_str!("../../../../testdata/golden/option_figures.json");
const MINUTE: i64 = 60_000_000_000;

/// Read once: the calendars take longer than all the rest.
fn registry() -> &'static Arc<Registry> {
    static SHIPPED: LazyLock<Arc<Registry>> =
        LazyLock::new(|| Arc::new(Registry::shipped().unwrap()));
    &SHIPPED
}

/// Minutes and seconds after the open of Wednesday, 2027-03-10: 09:30 in New York.
fn at(minutes: i64, seconds: i64) -> TsNs {
    let open: jiff::Timestamp = "2027-03-10T14:30:00Z".parse().unwrap();
    let open = i64::try_from(open.as_nanosecond()).unwrap();
    TsNs(open + minutes * MINUTE + seconds * MINUTE / 60)
}

fn px(text: &str) -> Px {
    text.parse().unwrap()
}

fn reading(text: &str) -> Reading {
    text.parse().unwrap()
}

/// The provider gives no time, and the message came at the open.
fn timed<T>(value: T) -> Timed<T> {
    Timed {
        value,
        source_ts: None,
        recv_ts: at(0, 0),
        epoch: FeedEpoch(1),
        seq: None,
    }
}

/// An option with all that a figure can ask for.
#[derive(Clone)]
struct Made {
    contract: ContractId,
    values: Values,
    history: HistoryState,
    bars: Vec<Bar>,
}

impl Made {
    /// `6000C`, its delta, gamma, IV and open interest.
    fn new(name: &str, delta: &str, gamma: &str, iv: &str, interest: i64) -> Self {
        let (strike, right) = name.split_at(4);
        let contract = format!("SPXW:SPX:20270310:{strike}:{right}");
        let mut values = Values::default();
        values.greeks = Some(timed(Greeks {
            delta: Some(reading(delta)),
            gamma: Some(reading(gamma)),
            theta: Some(reading("-5.1")),
            vega: Some(reading("0.6")),
            iv: Some(reading(iv)),
        }));
        values.open_interest = Some(timed(Qty::new(interest)));
        Self {
            contract: contract.parse().unwrap(),
            values,
            history: HistoryState::Complete,
            bars: Vec::new(),
        }
    }

    /// So many contracts were traded today, the last one at this price.
    fn traded(mut self, volume: i64, price: &str) -> Self {
        self.values.last = Some(timed(LastPrice {
            price: px(price),
            size: None,
            day_volume: Some(Qty::new(volume)),
        }));
        self
    }

    fn quoted(mut self, bid: &str, ask: &str) -> Self {
        let side = |price| {
            let price = px(price);
            Some(timed(QuoteSide { price, size: None }))
        };
        let (bid, ask) = (side(bid), side(ask));
        self.values.quote = Some(Quote { bid, ask });
        self
    }

    fn greeks(&mut self) -> &mut Greeks {
        &mut self.values.greeks.as_mut().unwrap().value
    }

    fn held(&mut self, interest: i64) {
        self.values.open_interest = Some(timed(Qty::new(interest)));
    }

    fn having(mut self, history: HistoryState, bars: Vec<Bar>) -> Self {
        (self.history, self.bars) = (history, bars);
        self
    }

    /// The same option of another class, underlying and date: `SPY:SPY:20270310`.
    fn listed(mut self, series: &str) -> Self {
        let contract = self.contract.to_string();
        let contract = contract.replace("SPXW:SPX:20270310", series);
        self.contract = contract.parse().unwrap();
        self
    }

    fn now(&self) -> OptionNow<'_> {
        OptionNow {
            contract: &self.contract,
            values: &self.values,
            history: self.history,
            bars: &self.bars,
        }
    }
}

/// Four strikes around 6000. The money lies between the deltas of 5995 and 6005.
fn chain() -> Vec<Made> {
    vec![
        Made::new("5985C", "0.80", "0.010", "0.17", 100).traded(5, "18.00"),
        Made::new("5995C", "0.56", "0.020", "0.15", 200).traded(10, "9.00"),
        Made::new("6005C", "0.42", "0.030", "0.13", 400).traded(20, "4.00"),
        Made::new("6015C", "0.10", "0.005", "0.12", 300).traded(50, "1.00"),
        Made::new("5985P", "-0.20", "0.010", "0.18", 500).traded(30, "2.00"),
        Made::new("5995P", "-0.44", "0.020", "0.16", 300).traded(20, "4.50"),
        Made::new("6005P", "-0.58", "0.030", "0.14", 100).traded(5, "8.00"),
        Made::new("6015P", "-0.90", "0.005", "0.13", 100).traded(9, "17.00"),
    ]
}

/// The daily bar of the session that lies so many sessions before 2027-03-10.
fn day(back: usize, close: &str) -> Bar {
    let sessions = registry().sessions(InstrumentId::Spx).rev();
    let mut before = sessions.skip_while(|session| session.regular.open.0 >= at(0, 0).0);
    flat(before.nth(back - 1).unwrap().regular.open, close)
}

fn flat(ts: TsNs, price: &str) -> Bar {
    bar(ts, [price; 4])
}

/// Open, high, low and close.
fn bar(ts: TsNs, prices: [&str; 4]) -> Bar {
    let [open, high, low, close] = prices.map(px);
    Bar {
        ts,
        open,
        high,
        low,
        close,
        volume: None,
        origin: BarOrigin::Live,
        partial: false,
    }
}

fn figures_at(now: TsNs, spot: Option<&str>, days: &[Bar], options: &[Made]) -> Figures {
    figures_of(UnderlyingId::Spx, now, spot, days, options)
}

fn figures_of(
    underlying: UnderlyingId,
    now: TsNs,
    spot: Option<&str>,
    days: &[Bar],
    options: &[Made],
) -> Figures {
    let options: Vec<_> = options.iter().map(Made::now).collect();
    let watched = Watched {
        registry: registry(),
        underlying,
        now,
        spot: spot.map(px),
        days,
        options: &options,
    };
    watched.figures()
}

/// An hour after the open, with SPX at 6000 and yesterday's close at 5990.
fn figures(options: &[Made]) -> Figures {
    figures_at(at(60, 0), Some("6000"), &[day(1, "5990")], options)
}

fn carried(text: &str) -> Carried {
    let (whole, places) = text.split_once('.').unwrap();
    let digits: i128 = format!("{whole}{places:0<12}").parse().unwrap();
    Carried::from_trillionths(digits)
}

/// Those vectors of the golden file that have this field.
fn vectors(field: &str) -> Vec<Json> {
    let file: Json = serde_json::from_str(VECTORS).unwrap();
    let all = file["vectors"].as_array().unwrap().iter();
    let of_kind: Vec<_> = all.filter(|it| !it[field].is_null()).cloned().collect();
    assert_eq!(of_kind.len(), 2, "{field}");
    of_kind
}

#[test]
fn t_intel_001_the_expected_move_is_the_formula_of_the_specification() {
    for vector in vectors("move") {
        let text = |field: &str| vector[field].as_str().unwrap();
        let iv = Carried::from(reading(text("iv")));
        let minutes = vector["minutes"].as_i64().unwrap();
        let of = expected(px(text("spot")), iv, minutes);
        assert_eq!(of, Ok(carried(text("move"))), "{}", vector["name"]);
    }
}

#[test]
fn t_intel_001_the_range_is_symmetric_and_atm_iv_is_the_mean_at_delta_50() {
    let figures = figures(&chain());
    let volatility = figures.volatility;
    assert_eq!(volatility.call_iv, Ok(reading("0.15")));
    assert_eq!(volatility.put_iv, Ok(reading("0.16")));
    assert_eq!(volatility.atm_iv, Ok(reading("0.155")));
    // The move of a year is 6000 × 0.155 = 930. Of the 390 minutes 330 are left:
    // 930² × 330 ÷ 525,600 = 543.0308219178…, whose root is 23.3030217…
    let card = figures.expected_move.unwrap();
    assert_eq!(card.amount, px("23.303022"));
    assert_eq!(
        (card.low, card.high),
        (px("5976.696978"), px("6023.303022"))
    );
    // 23.303022 ÷ 6000
    assert_eq!(card.share, "0.003884".parse().unwrap());
}

#[test]
fn a_started_minute_counts_and_before_the_open_all_of_them_do() {
    let amount = |now| {
        let figures = figures_at(now, Some("6000"), &[], &chain());
        figures.expected_move.map(|card| card.amount)
    };
    let of = |minutes| {
        let iv = Carried::from(reading("0.155"));
        let read = expected(px("6000"), iv, minutes).unwrap().read().unwrap();
        Ok(Px::from_micros(read.millionths()))
    };
    assert_eq!(amount(at(-30, 0)), of(390));
    assert_eq!(amount(at(0, 0)), of(390));
    assert_eq!(amount(at(0, 59)), of(390));
    assert_eq!(amount(at(1, 0)), of(389));
    assert_eq!(amount(at(389, 59)), of(1));
    // From the close on the session is the next one, and these options have expired.
    assert_eq!(amount(at(390, 0)), Err(Unknown::NoOptions));
}

#[test]
fn delta_50_lies_between_two_neighbours() {
    let ivs = |options: &[Made]| {
        let volatility = figures(options).volatility;
        (volatility.call_iv, volatility.put_iv, volatility.atm_iv)
    };
    let with_call = |iv: Known<Reading>| (iv, Ok(reading("0.16")), iv.map(|_| reading("0.155")));
    let usual = with_call(Ok(reading("0.15")));
    let not_there = with_call(Err(Unknown::NotAtTheMoney));
    let with_deltas = |first: &str, second: &str| {
        let mut options = chain();
        options[0].greeks().delta = Some(reading(first));
        options[1].greeks().delta = Some(reading(second));
        ivs(&options)
    };
    assert_eq!(with_deltas("0.80", "0.50"), usual);
    // As far from it as the next one with 0.42: the lower strike.
    assert_eq!(with_deltas("0.80", "0.58"), usual);
    // All calls on one side: the money is not among the watched strikes.
    assert_eq!(with_deltas("0.499999", "0.49"), not_there);
    // The options may come in any order.
    let mut options = chain();
    options.swap(1, 3);
    assert_eq!(ivs(&options), usual);
    // A far strike without its Greeks changes nothing. One beside the money may be the one.
    let mut options = chain();
    options[3].greeks().delta = None;
    assert_eq!(ivs(&options), usual);
    options[2].greeks().delta = None;
    let part = Part::Delta;
    let missing = Unknown::Missing {
        part,
        have: 2,
        of: 4,
    };
    assert_eq!(ivs(&options), with_call(Err(missing)));
    // Deltas that jump have 0.50 between three pairs, and the nearest of all of them counts.
    let mut options = chain();
    for (option, delta) in options.iter_mut().zip(["0.80", "0.30", "0.50", "0.42"]) {
        option.greeks().delta = Some(reading(delta));
    }
    let third = (Ok(reading("0.13")), Ok(reading("0.16")));
    assert_eq!(ivs(&options), (third.0, third.1, Ok(reading("0.145"))));
    // Two that are both at 0.50, and none on either side of them.
    let two = [("5995C", "0.5", "0.15"), ("6005C", "0.5", "0.13")];
    let two = two.map(|(name, delta, iv)| Made::new(name, delta, "0.02", iv, 1));
    let options = [&two[..], &chain()[4..]].concat();
    assert_eq!(ivs(&options), usual);
    // A provider that has no IV sends none, or a zero. A negative one is none either.
    for none in [None, Some(reading("0")), Some(reading("-0.15"))] {
        let mut options = chain();
        options[1].greeks().iv = none;
        let part = Part::Iv;
        let missing = Unknown::Missing {
            part,
            have: 0,
            of: 1,
        };
        assert_eq!(ivs(&options), with_call(Err(missing)));
    }
}

#[test]
fn the_realised_volatility_equals_its_worked_examples() {
    for vector in vectors("volatility") {
        let closes = vector["closes"].as_array().unwrap().iter().rev();
        let closes: Vec<_> = closes.map(|it| px(it.as_str().unwrap())).collect();
        let moves = u32::try_from(vector["moves"].as_u64().unwrap()).unwrap();
        let value = carried(vector["volatility"].as_str().unwrap());
        assert_eq!(realised(&closes), Ok((value, moves)), "{}", vector["name"]);
    }
}

/// The closes of so many sessions up to yesterday, 100 and 110 in turn, the oldest first.
fn days(count: usize) -> Vec<Bar> {
    let price = |back: usize| if back.is_multiple_of(2) { "110" } else { "100" };
    let bars = (1..=count).rev().map(|back| day(back, price(back)));
    bars.collect()
}

fn realised_on(days: &[Bar]) -> Known<Realised> {
    let figures = figures_at(at(60, 0), Some("6000"), days, &chain());
    figures.volatility.realised
}

#[test]
fn t_intel_006_a_short_history_says_how_many_sessions_it_used() {
    let sessions = |count| realised_on(&days(count)).map(|it| it.sessions);
    for have in 0..3 {
        assert_eq!(sessions(have), Err(Unknown::FewDays { have }));
    }
    assert_eq!(sessions(3), Ok(2));
    assert_eq!(sessions(20), Ok(19));
    assert_eq!(sessions(21), Ok(20));
    // HV20 reads no move before its twenty.
    assert_eq!(realised_on(&days(22)), realised_on(&days(21)));
}

#[test]
fn a_day_that_is_missing_ends_the_history() {
    let mut holed = days(10);
    // The one seven sessions back, so six closes stand after the hole.
    holed.remove(3);
    assert_eq!(realised_on(&holed), realised_on(&days(6)));
    // Without yesterday there is no prior close, and no older one takes its place.
    let until_yesterday = &days(10)[..9];
    let none = Err(Unknown::FewDays { have: 0 });
    assert_eq!(realised_on(until_yesterday), none);
    let figures = figures_at(at(60, 0), Some("6000"), until_yesterday, &chain());
    let card = figures.expected_move.unwrap();
    assert_eq!(card.prior_close, Err(Unknown::NoPriorClose));
    assert_eq!(card.lean, Err(Unknown::NoPriorClose));
}

#[test]
fn a_bar_of_today_is_no_completed_session() {
    let mut with_today = days(5);
    with_today.push(flat(at(0, 0), "6000"));
    assert_eq!(realised_on(&with_today), realised_on(&days(5)));
}

#[test]
fn the_close_of_a_day_is_that_of_its_bar() {
    let mut yesterday = day(1, "5990");
    [yesterday.open, yesterday.high, yesterday.low] = ["5980", "5995", "5975"].map(px);
    let card = figures_at(at(60, 0), Some("6000"), &[yesterday], &chain()).expected_move;
    assert_eq!(card.unwrap().prior_close, Ok(px("5990")));
}

/// SPY and QQQ trade from 04:00 on, and their options and daily bars begin at 09:30.
#[test]
fn the_hours_before_the_open_are_no_part_of_the_session() {
    for (underlying, series) in [
        (UnderlyingId::Spy, "SPY:SPY:20270310"),
        (UnderlyingId::Qqq, "QQQ:QQQ:20270310"),
    ] {
        let extended = registry().session(underlying.into(), at(60, 0));
        let extended = extended.unwrap().extended.unwrap();
        assert_eq!(extended.open, at(-330, 0));
        let options = chain().into_iter().map(|it| it.listed(series));
        let mut options: Vec<_> = options.collect();
        let days = [day(1, "5990")];
        let figures =
            |options: &[Made]| figures_of(underlying, at(60, 0), Some("6000"), &days, options);
        let known = figures(&options);
        let card = known.expected_move.unwrap();
        assert_eq!(
            (card.amount, card.prior_close),
            (px("23.303022"), Ok(px("5990")))
        );
        assert_eq!(known.put_call.unwrap().calls, reading("22000"));
        // Received at 08:00 in New York.
        options[1].values.last.as_mut().unwrap().recv_ts = at(-90, 0);
        let (part, have, of) = (Part::Volume, 2, 3);
        let missing = Unknown::Missing { part, have, of };
        assert_eq!(figures(&options).put_call, Err(missing));
        options[1].values.greeks.as_mut().unwrap().recv_ts = at(-90, 0);
        assert!(figures(&options).volatility.atm_iv.is_err());
        // Received at 17:00 of the day before. The session of that day closed at 16:00, so before
        // the open they count.
        options[1].values.greeks.as_mut().unwrap().recv_ts = at(450 - 1440, 0);
        let early = figures_of(underlying, at(-60, 0), Some("6000"), &days, &options);
        assert_eq!(early.volatility.atm_iv, Ok(reading("0.155")));
    }
}

/// Friday, 2026-11-27: the regular session ends at 13:00 in New York and has 210 minutes.
fn early(minutes: i64) -> TsNs {
    let open: jiff::Timestamp = "2026-11-27T14:30:00Z".parse().unwrap();
    TsNs(i64::try_from(open.as_nanosecond()).unwrap() + minutes * MINUTE)
}

#[test]
fn a_session_that_closes_early_has_fewer_minutes() {
    let session = registry().session(InstrumentId::Spx, early(0)).unwrap();
    let hours = (session.regular.open, session.regular.close);
    assert_eq!(hours, (early(0), early(210)));
    // The day before is a holiday, so the session before is that of Wednesday.
    let days = [flat(early(-2 * 1440), "5990")];
    let options = chain().into_iter().map(|it| it.listed("SPXW:SPX:20261127"));
    let options: Vec<_> = options.collect();
    let card = figures_at(early(150), Some("6000"), &days, &options).expected_move;
    let card = card.unwrap();
    // 930² × 60 ÷ 525,600 = 98.7328767…, whose root is 9.9364418…
    assert_eq!(card.amount, px("9.936442"));
    // The move of its 210 minutes is 18.589…, and 10 points are more than half of it. Of 390
    // minutes they would be less.
    assert_eq!(
        (card.prior_close, card.lean),
        (Ok(px("5990")), Ok(Lean::Bull))
    );
}

#[test]
fn t_intel_006_the_iv_rank_is_unknown_with_its_reason() {
    let volatility = figures(&chain()).volatility;
    assert_eq!(volatility.rank, Err(Unknown::NoIvHistory));
}

#[test]
fn the_iv_favours_buyers_or_sellers_only_outside_the_two_borders() {
    use Favours::{Buyers, Fair, Sellers};
    // Their realised volatility is 2.244994432064.
    let closes = [day(3, "100"), day(2, "110"), day(1, "99")];
    let favours = |iv: &str| {
        let mut options = chain();
        for at_the_money in [1, 5] {
            options[at_the_money].greeks().iv = Some(reading(iv));
        }
        let volatility = figures_at(at(60, 0), Some("100"), &closes, &options).volatility;
        (volatility.to_realised.unwrap(), volatility.favours.unwrap())
    };
    // 0.95 times it is 2.13274471…, and 1.05 times it 2.35724415…
    assert_eq!(favours("2.132743"), (reading("0.949999"), Buyers));
    assert_eq!(favours("2.132745"), (reading("0.95"), Fair));
    assert_eq!(favours("2.357244"), (reading("1.05"), Fair));
    assert_eq!(favours("2.357247"), (reading("1.050001"), Sellers));
}

#[test]
fn nothing_is_compared_with_a_volatility_of_zero() {
    let still: Vec<_> = (1..=5).rev().map(|back| day(back, "6000")).collect();
    let volatility = figures_at(at(60, 0), Some("6000"), &still, &chain()).volatility;
    let (value, sessions) = (reading("0"), 4);
    assert_eq!(volatility.realised, Ok(Realised { value, sessions }));
    assert_eq!(volatility.to_realised, Err(Unknown::NothingToCompare));
    assert_eq!(volatility.favours, Err(Unknown::NothingToCompare));
}

#[test]
fn a_figure_is_worked_out_from_values_that_were_not_rounded_to_be_read() {
    // The mean of the two IVs is 0.1550005 and reads 0.155001. With that one the move would be
    // 23.303172.
    let mut options = chain();
    options[5].greeks().iv = Some(reading("0.160001"));
    let figures = figures_at(at(60, 0), Some("6000"), &[], &options);
    assert_eq!(figures.volatility.atm_iv, Ok(reading("0.155001")));
    let amount = figures.expected_move.unwrap().amount;
    assert_eq!(amount, px("23.303097"));
    // The realised volatility is 0.00187020518… and reads 0.00187. With that one the ratio would
    // be 82.8877.
    let closes = [day(3, "6000"), day(2, "6001"), day(1, "6003")];
    let volatility = figures_at(at(60, 0), Some("6000"), &closes, &chain()).volatility;
    assert_eq!(volatility.realised.unwrap().value, reading("0.00187"));
    assert_eq!(volatility.to_realised, Ok(reading("82.878607")));
}

#[test]
fn the_figures_at_the_money_are_those_of_the_call_nearest_the_spot() {
    let volatility =
        |options: &[Made], spot| figures_at(at(60, 0), Some(spot), &[], options).volatility;
    let mut options = chain();
    options[2] = options[2].clone().quoted("4.00", "4.20");
    let near = volatility(&options, "6000.01");
    assert_eq!(near.spread, Ok(px("0.20")));
    assert_eq!(near.gamma, Ok(reading("0.03")));
    assert_eq!(near.theta, Ok(reading("-5.1")));
    assert_eq!(near.vega, Ok(reading("0.6")));
    // Of two that are as near the lower one, which has no quote here.
    let lower = volatility(&options, "6000");
    assert_eq!(lower.gamma, Ok(reading("0.02")));
    assert_eq!(lower.spread, Err(Unknown::NoQuote));
    // The put at 5995 is nearer than any call then, and is none.
    let mut without = options.clone();
    without.remove(1);
    let nearest_call = volatility(&without, "5996");
    assert_eq!(nearest_call.gamma, Ok(reading("0.03")));
    // Two sides that cross have no spread, and neither has one side alone.
    let spread = |call: Made| {
        let mut options = chain();
        options[1] = call;
        volatility(&options, "6000").spread
    };
    let call = &chain()[1];
    assert_eq!(
        spread(call.clone().quoted("9.20", "9.10")),
        Err(Unknown::NoQuote)
    );
    assert_eq!(spread(call.clone().quoted("9.10", "9.10")), Ok(px("0")));
    let mut one_side = call.clone().quoted("9.00", "9.10");
    one_side.values.quote.as_mut().unwrap().bid = None;
    assert_eq!(spread(one_side), Err(Unknown::NoQuote));
}

#[test]
fn t_intel_002_put_call_uses_delta_10_to_70_only() {
    // Calls: 10 × 9 + 20 × 4 + 50 × 1 = 220, times 100. The one at 0.80 is outside, and the one at
    // exactly 0.10 is inside.
    // Puts: 30 × 2 + 20 × 4.50 + 5 × 8 = 190, times 100. The one at −0.90 is outside.
    let mut options = chain();
    // How many the last trade had is not how many were traded.
    options[1].values.last.as_mut().unwrap().value.size = Some(Qty::new(1));
    let known = figures(&options).put_call.unwrap();
    assert_eq!(known.calls, reading("22000"));
    assert_eq!(known.puts, reading("19000"));
    // 19 ÷ 22 = 0.8636363…, and 22 ÷ 41 = 0.5365853…
    assert_eq!(known.ratio, reading("0.863636"));
    assert_eq!(known.call_share, "0.536585".parse().unwrap());
    assert_eq!(known.lean, Lean::Neutral);

    let mut options = chain();
    options.push(Made::new("6025C", "0.05", "0.001", "0.12", 900).traded(9000, "0.30"));
    options.push(Made::new("5975P", "-0.099999", "0.001", "0.19", 900).traded(9000, "0.30"));
    options.push(Made::new("5965C", "0.700001", "0.001", "0.19", 900).traded(9000, "35"));
    assert_eq!(figures(&options).put_call, Ok(known));
    options.push(Made::new("5955C", "0.70", "0.001", "0.19", 900).traded(1, "44"));
    let with_one_more = figures(&options).put_call.unwrap();
    assert_eq!(with_one_more.calls, reading("26400"));
}

/// Put/call of one call and one put in the band.
fn put_call(call: Made, put: Made) -> Known<PutCall> {
    let far = ["6005C", "5995P"].map(|name| Made::new(name, "0.05", "0.02", "0.15", 1));
    let [far_call, far_put] = far;
    figures(&[call, far_call, far_put, put]).put_call
}

fn in_the_band(name: &str) -> Made {
    Made::new(name, "0.56", "0.02", "0.15", 1)
}

#[test]
fn put_call_leans_only_outside_its_two_borders() {
    let lean = |calls: i64, puts: i64| {
        let call = in_the_band("5995C").traded(calls, "1");
        let put = in_the_band("6005P").traded(puts, "1");
        put_call(call, put).unwrap().lean
    };
    assert_eq!(lean(1000, 799), Lean::Bull);
    assert_eq!(lean(1000, 800), Lean::Neutral);
    assert_eq!(lean(1000, 1250), Lean::Neutral);
    assert_eq!(lean(1000, 1251), Lean::Bear);
}

#[test]
fn t_intel_006_only_trades_of_today_count_and_none_is_a_known_zero() {
    let call = in_the_band("5995C").traded(10, "2");
    let put = in_the_band("6005P").traded(0, "3");
    let known = put_call(call.clone(), put.clone()).unwrap();
    assert_eq!((known.puts, known.ratio), (reading("0"), reading("0")));
    // Without a call there is nothing to divide by.
    assert_eq!(
        put_call(call.clone().traded(0, "2"), put.clone()),
        Err(Unknown::NoCallsTraded)
    );
    // The count or the price of an earlier day, by the time of the provider or by the receipt.
    let part = Part::Volume;
    let missing = Err(Unknown::Missing {
        part,
        have: 0,
        of: 1,
    });
    let before_the_open = TsNs(at(0, 0).0 - 1);
    let mut old = call.clone();
    old.values.last.as_mut().unwrap().source_ts = Some(before_the_open);
    assert_eq!(put_call(old, put.clone()), missing);
    let mut old = call.clone();
    old.values.last.as_mut().unwrap().recv_ts = before_the_open;
    assert_eq!(put_call(old, put.clone()), missing);
    let mut at_the_open = call.clone();
    at_the_open.values.last.as_mut().unwrap().source_ts = Some(at(0, 0));
    assert!(put_call(at_the_open, put.clone()).is_ok());

    // A zero comes with the last trade, which is one of an earlier day. It is of today when it was
    // received since the session before closed, at 16:00 of the day before.
    let with_a_zero = |recv_ts| {
        let mut put = put.clone();
        let last = put.values.last.as_mut().unwrap();
        (last.source_ts, last.recv_ts) = (Some(at(-5 * 1440, 0)), recv_ts);
        put_call(call.clone(), put).map(|it| it.puts)
    };
    let closed = at(390 - 1440, 0);
    assert_eq!(with_a_zero(closed), Ok(reading("0")));
    assert_eq!(with_a_zero(TsNs(closed.0 - 1)), missing.map(|it| it.puts));
}

/// The premium is that of the day, and before the open there is none yet. The Greeks of the night
/// count then, so the option is in the band.
#[test]
fn t_intel_006_a_trade_of_the_night_is_no_trade_of_today() {
    let mut options = chain();
    // Asked at 08:30, with everything received at 08:00.
    let (now, night) = (at(-60, 0), at(-90, 0));
    for option in &mut options {
        option.values.greeks.as_mut().unwrap().recv_ts = night;
        option.values.last.as_mut().unwrap().recv_ts = night;
    }
    let figures = |options: &[Made]| figures_at(now, Some("6000"), &[day(1, "5990")], options);
    let (part, have, of) = (Part::Volume, 0, 3);
    let missing = Unknown::Missing { part, have, of };
    assert_eq!(figures(&options).put_call, Err(missing));
    // A zero is known: nobody has traded since the session before.
    options = options.into_iter().map(|it| it.traded(0, "1")).collect();
    for option in &mut options {
        option.values.last.as_mut().unwrap().recv_ts = night;
    }
    assert_eq!(figures(&options).put_call, Err(Unknown::NoCallsTraded));
}

/// No session is known before 2026-01-02, so nobody can say what came since it closed.
#[test]
fn t_intel_006_before_the_first_open_of_the_calendar_nothing_is_of_today() {
    let morning: jiff::Timestamp = "2026-01-02T13:30:00Z".parse().unwrap();
    let morning = i64::try_from(morning.as_nanosecond()).unwrap();
    let atm_iv = |now: i64, received: i64| {
        let options = chain().into_iter().map(|it| {
            let mut option = it.listed("SPXW:SPX:20260102");
            option.values.greeks.as_mut().unwrap().recv_ts = TsNs(received);
            option
        });
        let options: Vec<_> = options.collect();
        let figures = figures_at(TsNs(now), Some("6000"), &[], &options);
        figures.volatility.atm_iv
    };
    // 08:30 in New York, with Greeks of 08:00.
    let part = Part::Delta;
    let unknown = Unknown::Missing {
        part,
        have: 0,
        of: 4,
    };
    assert_eq!(atm_iv(morning, morning - 30 * MINUTE), Err(unknown));
    let open = morning + 60 * MINUTE;
    assert_eq!(atm_iv(open, open), Ok(reading("0.155")));
}

/// Whether the Greeks of one call count that came at a moment, or have this time of the provider.
fn greeks_count(now: TsNs, recv_ts: TsNs, source_ts: Option<TsNs>) -> bool {
    let mut options = chain();
    let greeks = options[1].values.greeks.as_mut().unwrap();
    (greeks.recv_ts, greeks.source_ts) = (recv_ts, source_ts);
    let figures = figures_at(now, Some("6000"), &[day(1, "5990")], &options);
    let missing = |part, have, of| Unknown::Missing { part, have, of };
    let counts = figures.volatility.atm_iv.is_ok();
    if !counts {
        // Without its delta nobody knows on which side of Δ50 it stands.
        let of_delta = missing(Part::Delta, 3, 4);
        assert_eq!(figures.volatility.atm_iv, Err(of_delta));
        assert_eq!(figures.expected_move, Err(of_delta));
        assert_eq!(figures.put_call, Err(of_delta));
        let warming = Unknown::Warming { ready: 2, of: 3 };
        assert_eq!(figures.moxy.calls, Err(warming));
        let of_itself = Err(missing(Part::Gamma, 0, 1));
        assert_eq!(figures.volatility.gamma, of_itself);
        assert_eq!(figures.zones.atm_gamma, of_itself);
        assert_eq!(figures.gamma, Err(missing(Part::Gamma, 3, 4)));
    }
    counts
}

#[test]
fn t_intel_006_greeks_of_an_earlier_session_give_no_figure() {
    let before = |ts: TsNs| TsNs(ts.0 - 1);
    let (open, closed) = (at(0, 0), at(390 - 1440, 0));
    for now in [open, at(60, 0)] {
        assert!(greeks_count(now, open, None));
        assert!(!greeks_count(now, before(open), None));
        // The time of the provider must be one of today too, and it makes nothing younger.
        assert!(greeks_count(now, at(1, 0), Some(open)));
        assert!(!greeks_count(now, at(1, 0), Some(before(open))));
        assert!(!greeks_count(now, before(open), Some(open)));
    }
    // Before the open those count that came since the session before closed.
    for now in [before(open), at(-60, 0)] {
        assert!(greeks_count(now, closed, None));
        assert!(!greeks_count(now, before(closed), None));
        assert!(!greeks_count(now, at(-61, 0), Some(before(closed))));
    }
}

/// Minutes before the close a delta falls from 0.95 to 0.05 between two strikes.
#[test]
fn t_intel_006_a_side_without_an_option_in_the_band_is_unknown() {
    let mut options = chain();
    for put in &mut options[4..] {
        put.greeks().delta = Some(reading("-0.05"));
    }
    let without_puts = figures(&options);
    assert_eq!(without_puts.put_call, Err(Unknown::NoneInTheBand));
    assert_eq!(without_puts.moxy.puts, Err(Unknown::NoneInTheBand));
}

#[test]
fn t_intel_006_a_figure_that_lacks_a_part_says_which() {
    let missing = |part, have, of| Unknown::Missing { part, have, of };
    // The band has three calls, and the provider gives no volume for one of them.
    let mut options = chain();
    options[2].values.last.as_mut().unwrap().value.day_volume = None;
    let of_volume = Err(missing(Part::Volume, 2, 3));
    assert_eq!(figures(&options).put_call, of_volume);
    // Without its delta nobody knows whether an option is in the band.
    let mut options = chain();
    options[4].greeks().delta = None;
    let of_delta = Err(missing(Part::Delta, 3, 4));
    assert_eq!(figures(&options).put_call, of_delta);

    let mut options = chain();
    options[7].values.open_interest = None;
    let unknown = figures(&options);
    let of_interest = missing(Part::OpenInterest, 3, 4);
    assert_eq!(unknown.gamma, Err(of_interest));
    assert_eq!(unknown.zones.max_pain, Err(of_interest));
    assert_eq!(unknown.zones.lean, Err(of_interest));

    let mut options = chain();
    options[0].greeks().gamma = None;
    let unknown = figures(&options);
    let of_gamma = missing(Part::Gamma, 3, 4);
    assert_eq!(unknown.gamma, Err(of_gamma));
    // Resistance is read from the calls and support from the puts.
    assert_eq!(unknown.zones.resistance, Err(of_gamma));
    assert!(unknown.zones.support.is_ok());
    assert!(unknown.zones.max_pain.is_ok());
    let mut options = chain();
    options[7].greeks().gamma = None;
    let unknown = figures(&options);
    assert_eq!(unknown.zones.support, Err(of_gamma));
    assert!(unknown.zones.resistance.is_ok());
}

#[test]
fn t_intel_006_without_a_price_or_a_chain_nothing_is_zero() {
    let without = figures_at(at(60, 0), None, &days(21), &chain());
    assert_eq!(without.expected_move, Err(Unknown::NoPrice));
    assert_eq!(without.gamma, Err(Unknown::NoPrice));
    assert_eq!(without.zones.lean, Err(Unknown::NoPrice));
    assert_eq!(without.zones.atm_gamma, Err(Unknown::NoPrice));
    assert_eq!(without.zones.resistance, Err(Unknown::NoPrice));
    assert_eq!(without.zones.support, Err(Unknown::NoPrice));
    let volatility = &without.volatility;
    assert_eq!(volatility.spread, Err(Unknown::NoPrice));
    for greek in [volatility.gamma, volatility.theta, volatility.vega] {
        assert_eq!(greek, Err(Unknown::NoPrice));
    }
    // Those that need no spot are there all the same.
    assert_eq!(volatility.atm_iv, Ok(reading("0.155")));
    assert!(volatility.realised.is_ok() && volatility.favours.is_ok());
    assert_eq!(without.put_call.unwrap().ratio, reading("0.863636"));
    assert_eq!(without.zones.max_pain, Ok(px("5995")));
    let moxy = figures_at(at(120, 0), None, &[], &with_bars(60)).moxy;
    assert!(moxy.lean.is_ok());

    // Calls alone are no chain, and options of another day are none of this session.
    let other_day = chain().into_iter();
    let other_day: Vec<_> = other_day.map(|it| it.listed("SPXW:SPX:20270311")).collect();
    for options in [&chain()[..4], &chain()[4..], &[], &other_day[..]] {
        let without = figures(options);
        assert_eq!(without.volatility.atm_iv, Err(Unknown::NoOptions));
        assert_eq!(without.expected_move, Err(Unknown::NoOptions));
        assert_eq!(without.put_call, Err(Unknown::NoOptions));
        assert_eq!(without.gamma, Err(Unknown::NoOptions));
        assert_eq!(without.zones.max_pain, Err(Unknown::NoOptions));
        assert_eq!(without.zones.resistance, Err(Unknown::NoOptions));
        assert_eq!(without.zones.support, Err(Unknown::NoOptions));
        assert_eq!(without.moxy.calls, Err(Unknown::NoOptions));
        assert_eq!((without.signal.voted, without.signal.enough), (0, false));
    }

    // The calendar knows no session so far away.
    let without = figures_at(TsNs(i64::MAX), Some("6000"), &[], &chain());
    assert_eq!(without.expected_move, Err(Unknown::NoSession));
}

#[test]
fn t_intel_003_the_walls_are_on_the_right_side_of_the_spot() {
    let gamma = figures(&chain()).gamma.unwrap();
    // Gamma × open interest × 100 × 6000² × 0.01 is their product times 36,000,000.
    // Calls: 1, 4, 12, 1.5. Puts: 5, 6, 3, 0.5. The net is 18.5 − 14.5 = 4.
    assert_eq!(gamma.net, reading("144000000"));
    assert_eq!(gamma.regime, Ok(GammaRegime::Long));
    assert_eq!(gamma.call_wall, Some(px("6005")));
    assert_eq!(gamma.put_wall, Some(px("5995")));
    let top = [
        ("6005", "432000000"),
        ("5995", "144000000"),
        ("6015", "54000000"),
        ("5985", "36000000"),
    ];
    let top = top.map(|(strike, amount)| (px(strike), reading(amount)));
    assert_eq!(gamma.top_calls, top);

    // The largest of all stand on the wrong side: a call below the spot and a put above it.
    let mut options = chain();
    options[0].held(90_000);
    options[7].held(900_000);
    let gamma = figures(&options).gamma.unwrap();
    assert_eq!(gamma.call_wall, Some(px("6005")));
    assert_eq!(gamma.put_wall, Some(px("5995")));
    assert_eq!(gamma.regime, Ok(GammaRegime::Short));
    assert_eq!(gamma.top_calls[0].0, px("5985"));

    // A strike at the spot is on both sides.
    let at_spot = |spot| {
        figures_at(at(60, 0), Some(spot), &[], &chain())
            .gamma
            .unwrap()
    };
    assert_eq!(at_spot("5995").put_wall, Some(px("5995")));
    assert_eq!(at_spot("6005").call_wall, Some(px("6005")));
}

#[test]
fn of_two_walls_as_large_the_nearer_one_counts_and_nothing_is_no_wall() {
    let mut options = chain();
    // Gamma times open interest is 12 on both calls above the spot, and 6 on both puts below it.
    options[3].held(2400);
    options[4].held(600);
    let gamma = figures(&options).gamma.unwrap();
    assert_eq!(gamma.call_wall, Some(px("6005")));
    assert_eq!(gamma.put_wall, Some(px("5995")));

    options[2].held(0);
    options[3].held(0);
    let gamma = figures(&options).gamma.unwrap();
    assert_eq!(gamma.call_wall, None);
    let strikes: Vec<_> = gamma.top_calls.iter().map(|(strike, _)| *strike).collect();
    assert_eq!(strikes, [px("5995"), px("5985")]);

    for option in &mut options {
        option.held(0);
    }
    let nothing = figures(&options);
    let gamma = nothing.gamma.unwrap();
    assert_eq!((gamma.net, gamma.top_calls), (reading("0"), vec![]));
    assert_eq!((gamma.call_wall, gamma.put_wall), (None, None));
    assert_eq!(gamma.regime, Err(Unknown::EvenGamma));
    assert_eq!(nothing.zones.max_pain, Err(Unknown::NoOpenInterest));
}

#[test]
fn calls_and_puts_with_the_same_gamma_leave_only_the_regime_open() {
    let mut options = chain();
    // Gamma times open interest: the calls 1, 4, 12, 1.5, and the puts now 5, 10, 3, 0.5.
    options[5].held(500);
    let gamma = figures(&options).gamma.unwrap();
    assert_eq!(gamma.net, reading("0"));
    assert_eq!(gamma.regime, Err(Unknown::EvenGamma));
    let walls = (gamma.call_wall, gamma.put_wall);
    assert_eq!(walls, (Some(px("6005")), Some(px("5995"))));
    assert_eq!(gamma.top_calls.len(), 4);
}

#[test]
fn an_exposure_is_worked_out_to_the_millionth_of_a_dollar() {
    let mut options = chain();
    for option in &mut options {
        option.held(0);
    }
    options[2].held(1);
    options[2].greeks().gamma = Some(reading("0.000001"));
    let gamma = figures_at(at(60, 0), Some("6000.50"), &[], &options).gamma;
    // 0.000001 × 1 × 100 × 36,006,000.25 × 0.01
    let gamma = gamma.unwrap();
    assert_eq!(gamma.net, reading("36.006"));
    assert_eq!(gamma.top_calls, [(px("6005"), reading("36.006"))]);
}

/// Eight strikes from 5965 to 6035 with this gamma, and twice as many calls as puts.
fn wide() -> Vec<Made> {
    let gammas = [
        "0.01", "0.02", "0.03", "0.04", "0.05", "0.04", "0.01", "0.02",
    ];
    let strikes = (5965..).step_by(10).zip(gammas);
    let options = strikes.flat_map(|(strike, gamma)| {
        [("C", 20), ("P", 10)].map(|(right, interest)| {
            Made::new(&format!("{strike}{right}"), "0.3", gamma, "0.1", interest)
        })
    });
    options.collect()
}

#[test]
fn only_so_many_strikes_are_named_as_the_page_shows() {
    let strikes =
        |list: &[(Px, Reading)]| -> Vec<Px> { list.iter().map(|(strike, _)| *strike).collect() };
    let named = |spot| {
        let figures = figures_at(at(60, 0), Some(spot), &[], &wide());
        let (gamma, zones) = (figures.gamma.unwrap(), figures.zones);
        let top = strikes(&gamma.top_calls);
        let (resistance, support) = (zones.resistance.unwrap(), zones.support.unwrap());
        (top, strikes(&resistance), strikes(&support))
    };
    // Those with the highest gamma, not the nearest ones. Of two alike the lower one comes first.
    let top = ["6005", "5995", "6015", "5985", "5975"].map(px).to_vec();
    let support = ["5995", "5985", "5975"].map(px).to_vec();
    let resistance = ["6005", "6015", "6035"].map(px).to_vec();
    assert_eq!(named("6000"), (top.clone(), resistance, support.clone()));
    // The one at the spot is neither above nor below it.
    let resistance = ["6015", "6035", "6025"].map(px).to_vec();
    assert_eq!(named("6005"), (top.clone(), resistance, support));
    let resistance = ["6005", "5995", "6015"].map(px).to_vec();
    assert_eq!(named("5970"), (top, resistance, vec![px("5965")]));
}

#[test]
fn resistance_is_read_from_the_calls_and_support_from_the_puts() {
    let mut options = chain();
    options[1].greeks().gamma = Some(reading("0.071"));
    options[3].greeks().gamma = Some(reading("0"));
    options[5].greeks().gamma = Some(reading("0.052"));
    options[6].greeks().gamma = Some(reading("0.063"));
    let zones = figures(&options).zones;
    let of = |zone: [(&str, &str); 2]| zone.map(|(strike, gamma)| (px(strike), reading(gamma)));
    // A gamma of zero is known, so its strike is named too.
    let resistance = of([("6005", "0.03"), ("6015", "0")]);
    assert_eq!(zones.resistance, Ok(resistance.to_vec()));
    let support = of([("5995", "0.052"), ("5985", "0.01")]);
    assert_eq!(zones.support, Ok(support.to_vec()));
    // No strike beyond the spot is an answer, and not a missing one.
    let zones = figures_at(at(60, 0), Some("6015"), &[], &options).zones;
    assert_eq!(zones.resistance, Ok(vec![]));
    let zones = figures_at(at(60, 0), Some("5985"), &[], &options).zones;
    assert_eq!(zones.support, Ok(vec![]));
}

#[test]
fn max_pain_is_the_strike_at_which_the_options_are_worth_least() {
    // What all of them are worth when SPX ends at a strike, in points times contracts:
    // 5985: puts 300 × 10 + 100 × 20 + 100 × 30 = 8000
    // 5995: calls 100 × 10, puts 100 × 10 + 100 × 20: 4000
    // 6005: calls 100 × 20 + 200 × 10, puts 100 × 10: 5000
    // 6015: calls 100 × 30 + 200 × 20 + 400 × 10 = 11000
    let zones = figures(&chain()).zones;
    assert_eq!(zones.max_pain, Ok(px("5995")));
    assert_eq!(zones.atm_gamma, Ok(reading("0.02")));
    // With 201 puts at 6015 it is 6020 at 5995 and 6010 at 6005. With 200 it is 6000 at both, and
    // the lower one counts.
    let with_puts = |count| {
        let mut options = chain();
        options[7].held(count);
        figures(&options).zones.max_pain
    };
    assert_eq!(with_puts(201), Ok(px("6005")));
    assert_eq!(with_puts(200), Ok(px("5995")));

    // One option that nobody holds is no reason to know nothing.
    let mut options = chain();
    options[3].held(0);
    assert_eq!(figures(&options).zones.max_pain, Ok(px("5995")));
    // A strike counts also when only one of its two options is watched. Without 5995C, and with 300
    // of 5985C: 5985: 8000, 5995: 3000 + 3000 = 6000, 6005: 6000 + 1000 = 7000, 6015: 13000.
    let mut options = chain();
    options[0].held(300);
    options.remove(1);
    assert_eq!(figures(&options).zones.max_pain, Ok(px("5995")));
    // Without 5995P: 5985: 5000, 5995: 1000 + 3000 = 4000, 6005: 4000 + 1000 = 5000, 6015: 11000.
    let mut options = chain();
    options.remove(5);
    assert_eq!(figures(&options).zones.max_pain, Ok(px("5995")));
    // Up to 6005 its calls alone are worth nothing, so the lowest strike of all counts.
    let mut options = chain();
    for option in &mut options {
        option.held(0);
    }
    options[2].held(10);
    assert_eq!(figures(&options).zones.max_pain, Ok(px("5985")));
}

#[test]
fn the_zones_lean_against_a_quarter_of_the_move_of_a_whole_day() {
    // That move is 25.333055… at 6000 and an IV of 0.155, and a quarter of it 6.333… Max pain is
    // 5995.
    let lean = |spot| {
        let figures = figures_at(at(300, 0), Some(spot), &[], &chain());
        figures.zones.lean.unwrap()
    };
    assert_eq!(lean("6001.33"), Lean::Neutral);
    assert_eq!(lean("6001.34"), Lean::Bear);
    assert_eq!(lean("5988.68"), Lean::Neutral);
    assert_eq!(lean("5988.67"), Lean::Bull);
}

#[test]
fn the_move_leans_by_half_of_the_move_of_a_whole_day() {
    // Half of 25.333055… is 12.666…
    let lean = |close| {
        let days = [day(2, "5000"), day(1, close)];
        let figures = figures_at(at(300, 0), Some("6000"), &days, &chain());
        let card = figures.expected_move.unwrap();
        assert_eq!(card.prior_close, Ok(px(close)));
        card.lean.unwrap()
    };
    assert_eq!(lean("5987.34"), Lean::Neutral);
    assert_eq!(lean("5987.33"), Lean::Bull);
    assert_eq!(lean("6012.66"), Lean::Neutral);
    assert_eq!(lean("6012.67"), Lean::Bear);
}

#[test]
fn t_intel_005_the_signal_is_the_stated_vote() {
    use Lean::{Bear, Bull, Neutral};
    let (up, down, even, none) = (Some(Bull), Some(Bear), Some(Neutral), None);
    // The leans, then the lean of the vote, whether enough voted, and the split.
    for (leans, lean, enough, split) in [
        ([up, up, up, up], Bull, true, (4, 0, 0)),
        ([up, up, even, even], Bull, true, (2, 2, 0)),
        ([up, up, up, down], Bull, true, (3, 0, 1)),
        ([up, up, down, even], Neutral, true, (2, 1, 1)),
        ([up, even, even, even], Neutral, true, (1, 3, 0)),
        ([up, up, down, down], Neutral, true, (2, 0, 2)),
        ([even, down, even, down], Bear, true, (0, 2, 2)),
        ([down, down, up, down], Bear, true, (1, 0, 3)),
        ([down, down, up, even], Neutral, true, (1, 1, 2)),
        ([up, up, up, none], Bull, true, (3, 0, 0)),
        ([up, up, none, even], Bull, true, (2, 1, 0)),
        ([none, down, down, down], Bear, true, (0, 0, 3)),
        ([up, up, none, none], Neutral, false, (2, 0, 0)),
        ([none, down, none, down], Neutral, false, (0, 0, 2)),
        ([none; 4], Neutral, false, (0, 0, 0)),
    ] {
        let vote = Vote::of(leans);
        assert_eq!((vote.lean, vote.enough), (lean, enough), "{leans:?}");
        assert_eq!((vote.up, vote.neither, vote.down), split, "{leans:?}");
        assert_eq!(vote.voted, split.0 + split.1 + split.2, "{leans:?}");
    }
}

#[test]
fn t_intel_005_the_four_cards_that_lean_vote_and_no_other() {
    let mut options = chain();
    options[2] = options[2].clone().traded(20_000, "4.00");
    // The spot is far above yesterday's close, and eight points above max pain.
    let figures = figures_at(at(60, 0), Some("6003"), &[day(1, "5900")], &options);
    assert_eq!(figures.expected_move.unwrap().lean, Ok(Lean::Bull));
    assert_eq!(figures.put_call.unwrap().lean, Lean::Bull);
    assert_eq!(figures.zones.lean, Ok(Lean::Bear));
    // Without bars the aggregate has no voice. Gamma has a value and does not vote.
    assert!(figures.moxy.lean.is_err());
    assert!(figures.gamma.is_ok());
    let expected = Vote {
        lean: Lean::Neutral,
        enough: true,
        voted: 3,
        up: 2,
        neither: 0,
        down: 1,
    };
    assert_eq!(figures.signal, expected);
}

/// Two-minute bars from the open of today on, with prices that wander.
fn wandering(count: i64, seed: i64) -> Vec<Bar> {
    let cents = |step: i64| 900 + (step * (seed + 7) * 37) % 101 + step * seed;
    let price = |cents: i64| Px::from_micros(cents * 10_000);
    let bar = |step: i64| {
        let (open, close) = (cents(step), cents(step + 1));
        Bar {
            open: price(open),
            high: price(open.max(close) + 3),
            low: price(open.min(close) - 2),
            close: price(close),
            ..flat(at(2 * step, 0), "1")
        }
    };
    (0..count).map(bar).collect()
}

/// Calls and puts in turn, four of each in the band with so many bars, and one call outside it.
fn with_bars(count: i64) -> Vec<Made> {
    let strikes = ["5975", "5985", "5995", "6005"];
    let deltas = ["0.10", "0.30", "0.56", "0.70"];
    let mut options = Vec::new();
    for (index, (strike, delta)) in (1..).zip(strikes.into_iter().zip(deltas)) {
        for (right, slope) in [("C", index), ("P", -index)] {
            let made = Made::new(&format!("{strike}{right}"), delta, "0.02", "0.15", 10);
            options.push(made.having(HistoryState::Complete, wandering(count, slope)));
        }
    }
    let outside = Made::new("5965C", "0.71", "0.02", "0.15", 10);
    options.push(outside.having(HistoryState::Complete, wandering(count, 50)));
    options
}

fn moxy_at(minutes: i64, options: &[Made]) -> Aggregate {
    figures_at(at(minutes, 0), Some("6000"), &[], options).moxy
}

/// What the library says of these bars, the oldest first.
fn from_the_library(bars: &[Bar]) -> Vec<MoxyPoint> {
    let wanted = [
        Indicator::MoxyMomentum,
        Indicator::MoxySignal,
        Indicator::MoxyHistogram,
    ];
    let (registry, frame) = (Arc::clone(registry()), TimeFrame::Min2);
    let library = Indicators::new(registry, InstrumentId::Spx, frame, &wanted, bars.len());
    let mut library = library.unwrap();
    library.follow(bars, bars);
    let lines = library.lines();
    let point = |(back, bar): (usize, &Bar)| {
        Some(MoxyPoint {
            start: bar.ts,
            momentum: lines[0].values[back]?,
            signal: lines[1].values[back]?,
            histogram: lines[2].values[back]?,
        })
    };
    let mut points: Vec<_> = bars.iter().rev().enumerate().filter_map(point).collect();
    points.reverse();
    points
}

fn sum(all: &[Made]) -> Vec<Bar> {
    let total = |index: usize, part: fn(&Bar) -> Px| {
        let micros = all.iter().map(|it| part(&it.bars[index]).micros());
        Px::from_micros(micros.sum())
    };
    let bars = all[0].bars.iter().enumerate().map(|(index, bar)| Bar {
        open: total(index, |it| it.open),
        high: total(index, |it| it.high),
        low: total(index, |it| it.low),
        close: total(index, |it| it.close),
        ..*bar
    });
    bars.collect()
}

/// Every second one from the first on: the calls of the band, or from the second on the puts.
fn side_of(options: &[Made], first: usize) -> Vec<Made> {
    options[first..8].iter().step_by(2).cloned().collect()
}

#[test]
fn t_intel_004_the_aggregate_is_moxy_of_the_summed_bars() {
    let options = with_bars(60);
    let moxy = moxy_at(120, &options);
    for (side, first) in [(moxy.calls, 0), (moxy.puts, 1)] {
        let side = side.unwrap();
        let points = from_the_library(&sum(&side_of(&options, first)));
        // The first signal comes with the 34th bar.
        assert_eq!(points[0].start, at(66, 0));
        assert_eq!(side.points, points);
        let [.., before, last] = &points[..] else {
            panic!("two points");
        };
        let histogram = last.histogram;
        let state = MoxyState::of(last.momentum, last.signal, histogram, before.histogram);
        assert_eq!(side.state, state);
        assert_eq!((side.strikes, side.left_out), (4, 0));
    }
}

#[test]
fn t_intel_004_a_strike_without_a_complete_history_is_left_out_and_counted() {
    use HistoryState::{Complete, Filling, Gapped, ListedLate, Unfilled, VendorUnavailable};
    let mut options = with_bars(40);
    let fifth = Made::new("6015C", "0.20", "0.02", "0.15", 10);
    let of_four = moxy_at(80, &options).calls.unwrap();
    for state in [Filling, Gapped, ListedLate, Unfilled, VendorUnavailable] {
        options.push(fifth.clone().having(state, wandering(40, 9)));
        let side = moxy_at(80, &options).calls.unwrap();
        assert_eq!(side.points, of_four.points, "{state}");
        assert_eq!((side.strikes, side.left_out), (4, 1), "{state}");
        options.pop();
    }
    options.push(fifth.clone().having(Complete, wandering(40, 9)));
    let of_five = moxy_at(80, &options).calls.unwrap();
    assert_ne!(of_five.points, of_four.points);
    assert_eq!((of_five.strikes, of_five.left_out), (5, 0));
    // One that is complete and has no bar of today is not left out in silence.
    options.pop();
    options.push(fifth.clone().having(Complete, Vec::new()));
    let none = Err(Unknown::FewBars { have: 0 });
    assert_eq!(moxy_at(80, &options).calls, none);
    // Without a delta nobody knows whether a strike is in the band. So it counts (ADR-0052).
    options.pop();
    options.push(fifth.having(Complete, wandering(40, 9)));
    options[9].greeks().delta = None;
    let side = moxy_at(80, &options).calls.unwrap();
    assert_eq!(side.points, of_four.points);
    assert_eq!((side.strikes, side.left_out), (4, 1));
    // One that has no complete history either is still one that is left out.
    options[9].history = HistoryState::Gapped;
    let side = moxy_at(80, &options).calls.unwrap();
    assert_eq!((side.strikes, side.left_out), (4, 1));
    for call in options.iter_mut().step_by(2) {
        call.values.greeks = None;
    }
    options[9].values.greeks = None;
    let none = Err(Unknown::Warming { ready: 0, of: 6 });
    assert_eq!(moxy_at(80, &options).calls, none);
}

#[test]
fn t_intel_004_fewer_than_four_strikes_give_no_aggregate() {
    let mut options = with_bars(40);
    options[0].history = HistoryState::Gapped;
    let moxy = moxy_at(80, &options);
    let warming = Unknown::Warming { ready: 3, of: 4 };
    assert_eq!(moxy.calls, Err(warming));
    assert!(moxy.puts.is_ok());
    assert_eq!(moxy.lean, Err(warming));
}

#[test]
fn t_intel_004_only_bars_of_today_are_read() {
    let few = Err(Unknown::FewBars { have: 34 });
    // The 34th bar has a signal, but its histogram none before it to be compared with.
    let mut options = with_bars(34);
    assert_eq!(moxy_at(68, &options).calls, few);
    // Bars of the day before do not make it any earlier.
    for option in &mut options {
        let yesterday = option.bars.iter().map(|bar| Bar {
            ts: TsNs(bar.ts.0 - 24 * 60 * MINUTE),
            ..*bar
        });
        option.bars = yesterday.chain(option.bars.iter().copied()).collect();
    }
    assert_eq!(moxy_at(68, &options).calls, few);
    let first = moxy_at(70, &with_bars(35)).calls.unwrap();
    assert_eq!(first.points.len(), 2);
}

/// The bars at these places are gone, because the mark did not change. What the sum reads instead
/// is the second list.
fn quiet_at(places: &[usize], bars: &[Bar]) -> [Vec<Bar>; 2] {
    let mut read = bars.to_vec();
    for &place in places {
        let before = read[place - 1].close;
        read[place] = Bar {
            ts: read[place].ts,
            ..flat(at(0, 0), &before.to_string())
        };
    }
    let is_there = |(place, bar): (usize, &Bar)| (!places.contains(&place)).then_some(*bar);
    let there = bars.iter().enumerate().filter_map(is_there);
    [there.collect(), read]
}

/// ADR-0052, point 6. Right after its first bar of today, in the middle for two buckets in a row,
/// and at the two that ended last, with which the state is worked out.
#[test]
fn t_intel_004_a_quiet_strike_goes_on_with_its_last_close_of_today() {
    let mut options = with_bars(60);
    let mut calls = side_of(&options, 0);
    let [there, read] = quiet_at(&[1, 20, 21, 58, 59], &options[2].bars);
    (options[2].bars, calls[1].bars) = (there, read);
    let side = moxy_at(120, &options).calls.unwrap();
    assert_eq!(side.points, from_the_library(&sum(&calls)));
    assert_eq!(side.points.last().unwrap().start, at(118, 0));
    assert_eq!((side.strikes, side.left_out), (4, 0));
    // All of them can be quiet.
    let mut options = with_bars(60);
    for option in &mut options {
        option.bars = quiet_at(&[30], &option.bars)[0].clone();
    }
    let mut calls = side_of(&with_bars(60), 0);
    for call in &mut calls {
        call.bars = quiet_at(&[30], &call.bars)[1].clone();
    }
    let side = moxy_at(120, &options).calls.unwrap();
    assert_eq!(side.points, from_the_library(&sum(&calls)));
}

/// It is a close of today. That of the day before is none, so until its first bar of today no sum
/// can have the strike.
#[test]
fn t_intel_004_a_strike_goes_on_with_no_close_of_the_day_before() {
    let mut options = with_bars(36);
    let first = &mut options[2].bars[0];
    first.ts = TsNs(first.ts.0 - 24 * 60 * MINUTE);
    let mut calls = side_of(&options, 0);
    for call in &mut calls {
        call.bars.remove(0);
    }
    let side = moxy_at(72, &options).calls.unwrap();
    assert_eq!(side.points, from_the_library(&sum(&calls)));
    options[2].bars.remove(1);
    let few = Err(Unknown::FewBars { have: 34 });
    assert_eq!(moxy_at(72, &options).calls, few);
}

#[test]
fn the_bucket_that_runs_is_no_part_of_the_aggregate() {
    let options = with_bars(60);
    let last = |minutes, seconds| {
        let figures = figures_at(at(minutes, seconds), Some("6000"), &[], &options);
        figures.moxy.calls.unwrap().points.last().unwrap().start
    };
    assert_eq!(last(121, 59), at(118, 0));
    assert_eq!(last(122, 0), at(120, 0));
}

#[test]
fn a_market_in_which_nothing_moves_has_no_aggregate() {
    let mut options = with_bars(40);
    for option in &mut options {
        option.bars = option.bars.iter().map(|bar| flat(bar.ts, "5")).collect();
    }
    assert_eq!(moxy_at(80, &options).calls, Err(Unknown::NothingToCompare));
}

#[test]
fn the_aggregate_leans_only_when_calls_and_puts_differ() {
    assert_eq!(lean(true, false), Lean::Bull);
    assert_eq!(lean(false, true), Lean::Bear);
    assert_eq!(lean(true, true), Lean::Neutral);
    assert_eq!(lean(false, false), Lean::Neutral);
    // The calls rise ever faster, and the puts fall ever faster. The four sums mirror each other.
    let mut options = with_bars(50);
    for (index, option) in options.iter_mut().enumerate() {
        let direction = if index.is_multiple_of(2) { 1 } else { -1 };
        for (step, bar) in (0..).zip(&mut option.bars) {
            let price = |step: i64| Px::from_micros(90_000_000 + direction * step.pow(3) * 200);
            let (open, close) = (price(step), price(step + 1));
            (bar.open, bar.close) = (open, close);
            (bar.high, bar.low) = (open.max(close), open.min(close));
        }
    }
    let Figures {
        moxy,
        zones,
        signal,
        ..
    } = figures_at(at(100, 0), Some("6000"), &[], &options);
    let (calls, puts) = (moxy.calls.unwrap().state, moxy.puts.unwrap().state);
    assert_eq!((calls.bull, calls.above_zero), (true, true));
    assert_eq!((puts.bull, puts.above_zero), (false, false));
    assert_eq!(moxy.lean, Ok(Lean::Bull));
    // No trade and no close of yesterday: two cards vote. Each strike has the same open interest,
    // so max pain is 5985, the lower one of the two in the middle, and far below the spot.
    assert_eq!(
        (zones.max_pain, zones.lean),
        (Ok(px("5985")), Ok(Lean::Bear))
    );
    assert_eq!((signal.voted, signal.up, signal.down), (2, 1, 1));
}

fn readiness(now: TsNs, gate: &str, options: &[Made]) -> Readiness {
    readiness_of(UnderlyingId::Spx, now, gate, options)
}

fn readiness_of(underlying: UnderlyingId, now: TsNs, gate: &str, options: &[Made]) -> Readiness {
    let options: Vec<_> = options.iter().map(Made::now).collect();
    let watched = Watched {
        registry: registry(),
        underlying,
        now,
        spot: None,
        days: &[],
        options: &options,
    };
    watched.readiness(gate.parse().unwrap())
}

#[test]
fn t_intel_009_readiness_is_complete_over_fillable() {
    use HistoryState::{Complete, Filling, Gapped, ListedLate, Unfilled, VendorUnavailable};
    let ready = |gate: &str, states: &[(HistoryState, usize)]| {
        let option = Made::new("6000C", "0.5", "0.02", "0.15", 10);
        let options = states.iter().flat_map(|(state, count)| {
            let option = option.clone().having(*state, Vec::new());
            std::iter::repeat_n(option, *count)
        });
        let options: Vec<_> = options.collect();
        let all = readiness(at(60, 0), gate, &options);
        (all.complete, all.fillable, all.share, all.entries_open)
    };
    let share = |text: &str| Some(text.parse::<Pct>().unwrap());
    // Those listed late or not at the vendor are no part of it.
    let without = [(Complete, 3), (ListedLate, 2), (VendorUnavailable, 4)];
    assert_eq!(ready("1", &without), (3, 3, share("1"), true));
    // Every other state counts against it.
    for state in [Filling, Gapped, Unfilled] {
        let one = [(Complete, 3), (state, 1)];
        assert_eq!(ready("1", &one), (3, 4, share("0.75"), false), "{state}");
        assert_eq!(ready("0.75", &one), (3, 4, share("0.75"), true), "{state}");
        assert!(!ready("0.750001", &one).3, "{state}");
    }
    // Two of three read 0.666667 and are less than that.
    let two_of_three = [(Complete, 2), (Gapped, 1)];
    assert_eq!(
        ready("0.666667", &two_of_three),
        (2, 3, share("0.666667"), false)
    );
    // Without one that can be filled nothing is known, and no entry is open.
    assert_eq!(ready("0.9", &[]), (0, 0, None, false));
    assert_eq!(ready("0.9", &[(ListedLate, 5)]), (0, 0, None, false));
}

#[test]
fn t_intel_009_only_contracts_of_the_session_count_for_the_entries() {
    use HistoryState::{Complete, Gapped};
    let of = |date: &str, state, count| {
        let option = Made::new("6000C", "0.5", "0.02", "0.15", 10).having(state, Vec::new());
        vec![option.listed(&format!("SPXW:SPX:{date}")); count]
    };
    let ready = |now, options: &[Made]| {
        let all = readiness(now, "0.9", options);
        let share = all.share.map(|share| share.to_string());
        (all.complete, all.fillable, share, all.entries_open)
    };
    let seven_of_eight = [of("20270310", Complete, 7), of("20270310", Gapped, 1)].concat();
    let not_ready = (7, 8, Some("0.875".to_owned()), false);
    assert_eq!(ready(at(60, 0), &seven_of_eight), not_ready);
    // Those of yesterday, and those of tomorrow, open nothing.
    for date in ["20270309", "20270311"] {
        let more = [of(date, Complete, 24), seven_of_eight.clone()].concat();
        assert_eq!(ready(at(60, 0), &more), not_ready, "{date}");
        let none_of_today = of(date, Complete, 24);
        assert_eq!(
            ready(at(60, 0), &none_of_today),
            (0, 0, None, false),
            "{date}"
        );
    }
    // From the close on the session is that of tomorrow.
    let tomorrow = of("20270311", Complete, 2);
    let evening = (2, 2, Some("1.00".to_owned()), true);
    assert_eq!(
        ready(at(390, 0), &[tomorrow, seven_of_eight].concat()),
        evening
    );
    // Without a session nobody can say which contracts count.
    let far = of("20270310", Complete, 8);
    assert_eq!(ready(TsNs(i64::MAX), &far), (0, 0, None, false));
}

/// The quiet stretches of one option, in minutes after the open of today.
fn quiet(now: TsNs, state: HistoryState, bars: Vec<Bar>) -> Vec<(i64, i64)> {
    quiet_of(UnderlyingId::Spx, now, state, bars)
}

fn quiet_of(
    underlying: UnderlyingId,
    now: TsNs,
    state: HistoryState,
    bars: Vec<Bar>,
) -> Vec<(i64, i64)> {
    let option = Made::new("6000C", "0.5", "0.02", "0.15", 10).having(state, bars);
    let contract = option.contract.clone();
    let found = readiness_of(underlying, now, "1", &[option]).quiet;
    let minutes = |moment: TsNs| (moment.0 - at(0, 0).0) / MINUTE;
    let stretch = |it: Quiet| {
        assert_eq!(it.contract, contract);
        (minutes(it.stretch.open), minutes(it.stretch.close))
    };
    found.into_iter().map(stretch).collect()
}

const MOVING: [&str; 4] = ["5", "6", "5", "5.5"];

#[test]
fn more_than_ten_minutes_without_a_change_of_the_mark_are_reported() {
    use HistoryState::{Complete, Gapped, ListedLate, Unfilled, VendorUnavailable};
    let changes = |minutes: &[i64]| -> Vec<Bar> {
        minutes
            .iter()
            .map(|minute| bar(at(*minute, 0), MOVING))
            .collect()
    };
    // Between the bars of the minutes 0 and 12 lie ten minutes, between those of 12 and 26 twelve.
    let bars = changes(&[0, 12, 26]);
    // One that is listed late is only short and has no hole.
    for state in [Complete, ListedLate] {
        assert_eq!(quiet(at(28, 0), state, bars.clone()), [(14, 26)]);
    }
    // A history with a hole says nothing: there the feed may have been away.
    for state in [Gapped, Unfilled, VendorUnavailable, HistoryState::Filling] {
        assert_eq!(quiet(at(28, 0), state, bars.clone()), []);
    }
    // Up to now, as far as the buckets have ended.
    assert_eq!(quiet(at(39, 59), Complete, bars.clone()), [(14, 26)]);
    assert_eq!(quiet(at(40, 0), Complete, bars), [(14, 26), (28, 40)]);
    // Before the first bar nobody knows a mark that could stand still.
    let late = quiet(at(389, 59), Complete, changes(&[12]));
    assert_eq!(late, [(14, 388)]);
}

#[test]
fn a_mark_can_stand_still_from_the_open_on() {
    use HistoryState::Complete;
    let yesterday = |minute: i64| at(minute - 1440, 0);
    let bars: Vec<_> = (0..195)
        .map(|step| bar(yesterday(2 * step), MOVING))
        .collect();
    // It is known from yesterday, and today's first bar repeats it.
    let today = [flat(at(0, 0), "5.5"), bar(at(12, 0), MOVING)];
    let with_today = bars.iter().copied().chain(today).collect();
    assert_eq!(quiet(at(14, 0), Complete, with_today), [(0, 12)]);
    // Not one bar today.
    assert_eq!(quiet(at(389, 0), Complete, bars), [(0, 388)]);
}

/// The answer is about today (19 §4).
#[test]
fn only_the_stretches_of_the_regular_session_of_today_are_named() {
    use HistoryState::Complete;
    // Yesterday the mark stood still from minute 2 to 100, and from 102 to the close.
    let bars = || vec![bar(at(-1440, 0), MOVING), bar(at(100 - 1440, 0), MOVING)];
    for underlying in [UnderlyingId::Spx, UnderlyingId::Spy, UnderlyingId::Qqq] {
        let now = |minute| quiet_of(underlying, at(minute, 0), Complete, bars());
        // SPY and QQQ trade from 04:00 on, and the bars of their options begin at 09:30.
        assert_eq!(now(-300), []);
        assert_eq!(now(10), []);
        assert_eq!(now(12), [(0, 12)]);
        // From the close on the session is that of tomorrow, and this contract has expired.
        assert_eq!(now(390), []);
    }
}

#[test]
fn a_bar_without_another_price_is_no_change() {
    let same = |minute| flat(at(minute, 0), "5.5");
    let bars = vec![bar(at(0, 0), MOVING), same(2), same(4), same(8), same(10)];
    let with = |third: Bar| {
        let mut bars = bars.clone();
        bars[2] = third;
        quiet(at(14, 0), HistoryState::Complete, bars)
    };
    assert_eq!(with(same(4)), [(2, 14)]);
    // Another price in a flat bar is one, and so is a price that went and came back.
    assert_eq!(with(flat(at(4, 0), "5.6")), []);
    assert_eq!(with(bar(at(4, 0), ["5.5", "5.6", "5.5", "5.5"])), []);
}

#[test]
fn the_night_is_no_quiet_stretch() {
    let yesterday = |minute| TsNs(at(minute, 0).0 - 24 * 60 * MINUTE);
    let bars = (0..195).map(|step| bar(yesterday(2 * step), MOVING));
    let bars = bars.chain([bar(at(0, 0), MOVING)]).collect();
    assert_eq!(quiet(at(2, 0), HistoryState::Complete, bars), []);
}

#[test]
fn a_number_that_does_not_fit_is_said_and_never_wraps() {
    let mut options = chain();
    options[2].held(i64::MAX);
    options[2].greeks().gamma = Some(reading("9000000"));
    assert_eq!(figures(&options).gamma, Err(Unknown::OutOfRange));
}

#[test]
fn a_price_changes_against_the_close_before_its_day() {
    let days = [day(2, "110"), day(1, "80"), flat(at(0, 0), "101")];
    let changed = |source: Option<TsNs>, recv_ts, price: &str, days: &[Bar]| {
        let last = Timed {
            source_ts: source,
            recv_ts,
            ..timed(LastPrice {
                price: px(price),
                size: None,
                day_volume: None,
            })
        };
        change(registry(), InstrumentId::Spx, &last, days)
    };
    let shown = |change: &str, share: &str| Some((px(change), share.parse().unwrap()));
    // From midnight to midnight in Chicago, the zone of its calendar. So before the open and in the
    // evening too.
    for now in [at(-510, 0), at(0, 0), at(390, 0), at(929, 59)] {
        assert_eq!(changed(None, now, "90", &days), shown("10", "0.125"));
        assert_eq!(changed(None, now, "79.9", &days), shown("-0.1", "-0.00125"));
    }
    let next_day = changed(None, at(930, 0), "101", &days);
    assert_eq!(next_day, shown("0", "0"));
    // The price is of the day of its provider's time.
    let before = changed(Some(at(-510, -1)), at(0, 0), "121", &days);
    assert_eq!(before, shown("11", "0.1"));
    // No older close takes the place of yesterday's, and an unknown day has none.
    assert_eq!(changed(None, at(0, 0), "90", &days[..1]), None);
    assert_eq!(changed(None, TsNs(0), "90", &days), None);
}

/// Regular hours and those around them: the price at 17:00 is of the day that is over, and at
/// midnight in New York the next one begins.
#[test]
fn the_day_of_a_price_of_spy_ends_at_midnight_in_new_york() {
    let days = [day(1, "590"), flat(at(0, 0), "600")];
    let changed = |recv_ts| {
        let last = Timed {
            recv_ts,
            ..price("601")
        };
        change(registry(), InstrumentId::Spy, &last, &days)
            .unwrap()
            .0
    };
    let midnight = at(870, 0);
    // 16:00, 17:00, 20:00 and the last moment of the day.
    for evening in [at(390, 0), at(450, 0), at(630, 0), TsNs(midnight.0 - 1)] {
        assert_eq!(changed(evening), px("11"));
    }
    assert_eq!(changed(midnight), px("1"));
    assert_eq!(changed(at(900, 0)), px("1"));
}

fn price(text: &str) -> Timed<LastPrice> {
    timed(LastPrice {
        price: px(text),
        size: None,
        day_volume: None,
    })
}

/// SPX, received at this second after the open.
fn last(second: i64) -> Timed<LastPrice> {
    Timed {
        recv_ts: at(0, second),
        ..price("5990")
    }
}

fn quote(bid: &str, ask: &str, recv_ts: TsNs) -> Quote {
    let side = |text| {
        let value = QuoteSide {
            price: px(text),
            size: Some(Qty::new(1)),
        };
        Some(Timed {
            recv_ts,
            ..timed(value)
        })
    };
    let (bid, ask) = (side(bid), side(ask));
    Quote { bid, ask }
}

/// What the call and the put of 6000 give for SPX. `alive`: when the feed showed for the last time
/// that it lives, `None` when it never connected.
fn parity(
    [call, put]: [Quote; 2],
    underlying: &Timed<LastPrice>,
    now: TsNs,
    alive: Option<TsNs>,
) -> Option<Px> {
    let stale_after = Duration::from_secs(15);
    let limits = FeedLimits {
        stale_after,
        down_after: 4 * stale_after,
    };
    let mut book = QuoteBook::new(Provider::Synthetic);
    for event in [FeedEvent::Connected, FeedEvent::Alive] {
        if let Some(recv_ts) = alive {
            let message = FeedMessage {
                recv_ts,
                epoch: FeedEpoch(1),
                seq: None,
                event,
            };
            book.apply(&message, recv_ts, &limits);
        }
    }
    let [call, put] = [call, put].map(|quote| {
        let mut values = Values::default();
        values.quote = Some(quote);
        values
    });
    let max_age = Duration::from_secs(2);
    let connection = book.connection();
    implied(
        px("6000"),
        [&call, &put],
        connection,
        underlying,
        now,
        max_age,
    )
}

/// REQ-MD-013.
#[test]
fn parity_stands_in_for_an_underlying_that_lags_its_options_by_more_than_two_seconds() {
    let pair = [
        quote("4.10", "4.30", at(0, 13)),
        quote("6.00", "6.30", at(0, 14)),
    ];
    let now = at(0, 14);
    let gives = |pair, last: &Timed<LastPrice>| parity(pair, last, now, Some(now));
    // 6000 + 4.20 − 6.15.
    let expected = Some(px("5998.05"));
    assert_eq!(gives(pair, &last(10)), expected);
    // Two seconds are no lag yet, and what is newer than its options never lags.
    assert_eq!(gives(pair, &last(11)), None);
    assert_eq!(gives(pair, &last(14)), None);
    // The provider's own time counts before the receipt.
    let late = Timed {
        source_ts: Some(at(0, 10)),
        ..last(14)
    };
    assert_eq!(gives(pair, &late), expected);

    // The oldest one of the four sides counts, by its receipt and by the time of the provider.
    for old in 0..4 {
        let mut received = pair;
        side(&mut received, old).recv_ts = at(0, 12);
        let mut said = pair;
        side(&mut said, old).source_ts = Some(at(0, 12));
        for pair in [received, said] {
            assert_eq!(gives(pair, &last(10)), None, "{old}");
            assert_eq!(gives(pair, &last(9)), expected, "{old}");
        }
    }
}

/// Bid and ask of the call, then those of the put.
fn side([call, put]: &mut [Quote; 2], number: usize) -> &mut Timed<QuoteSide> {
    let sides = [&mut call.bid, &mut call.ask, &mut put.bid, &mut put.ask];
    sides.into_iter().nth(number).unwrap().as_mut().unwrap()
}

/// It stands in for a price, so both quotes must be good enough to act on now.
#[test]
fn parity_needs_two_quotes_that_are_good_at_this_moment() {
    let made = |recv_ts| {
        [
            quote("4.10", "4.30", recv_ts),
            quote("6.00", "6.30", recv_ts),
        ]
    };
    let expected = Some(px("5998.05"));
    let (then, pair) = (at(0, 14), made(at(0, 14)));
    // Three seconds behind. No life was shown after the quotes, so their age is what counts.
    assert_eq!(parity(pair, &last(11), then, Some(then)), expected);
    let limit = at(0, 16);
    assert_eq!(parity(pair, &last(11), limit, Some(then)), expected);
    let past = TsNs(limit.0 + 1);
    assert_eq!(parity(pair, &last(11), past, Some(then)), None);
    // A feed that shows life says with it that nothing has changed.
    assert_eq!(parity(pair, &last(11), past, Some(past)), expected);
    assert_eq!(parity(pair, &last(11), then, None), None);
    // One that is not good is enough, whichever it is.
    for old in 0..4 {
        let mut pair = pair;
        side(&mut pair, old).recv_ts = TsNs(at(0, 12).0 - 1);
        assert_eq!(parity(pair, &last(5), then, Some(then)), None, "{old}");
    }

    // 16:50 of the day before, with SPX of 16:49.
    let yesterday = at(440 - 1440, 0);
    let spx = Timed {
        recv_ts: at(439 - 1440, 0),
        ..price("5990")
    };
    let old = made(yesterday);
    assert_eq!(parity(old, &spx, yesterday, Some(yesterday)), expected);
    for now in [at(-60, 0), at(0, 0), at(60, 0)] {
        assert_eq!(parity(old, &spx, now, Some(yesterday)), None);
    }

    // Nothing is worked out from a side that is missing or from a crossed quote.
    let [call, put] = pair;
    for bad in [
        Quote { bid: None, ..call },
        Quote { ask: None, ..call },
        Quote::default(),
        quote("4.40", "4.30", then),
        quote("0", "0.05", then),
    ] {
        assert_eq!(parity([bad, put], &last(10), then, Some(then)), None);
        assert_eq!(parity([call, bad], &last(10), then, Some(then)), None);
    }
}

#[test]
fn a_reason_is_said_in_words() {
    let part = Part::OpenInterest;
    for (unknown, text) in [
        (
            Unknown::Missing {
                part,
                have: 3,
                of: 22,
            },
            "the open interest is known for 3 of 22 options, and the figure needs them all",
        ),
        (
            Unknown::Warming { ready: 2, of: 7 },
            "warming: 2 of 7 strikes have a delta and a complete history, \
             and at least 4 are needed",
        ),
        (
            Unknown::FewBars { have: 12 },
            "warming: the strikes have 12 two-minute bars of today in common, and 35 are needed",
        ),
        (
            Unknown::FewDays { have: 1 },
            "1 daily closes are stored without a hole up to yesterday, and at least 3 are needed",
        ),
    ] {
        assert_eq!(unknown.to_string(), text);
    }
}
