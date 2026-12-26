//! The money of an account between two summaries of its broker (30 §3). It only falls: what was
//! lost since the last summary is taken off at once, and a gain waits for the next one.

use super::Now;
use crate::account::{AtRisk, OpenLot, Realized, not_ready};
use intellect_core::id::TradeId;
use intellect_core::num::Money;
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::{AccountRef, ExecKey, VenueId};
use intellect_core::time::TsNs;
use intellect_core::trading_types::AccountSummary;
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

/// The last summary of one account. The journal has none of them, so after a start there is no
/// equity until the broker says it again.
#[derive(Debug)]
pub(super) struct Summaries {
    /// When the engine took the account up. A summary from before that counts no more.
    since: TsNs,
    last: Option<Heard>,
    /// When the engine heard that the venue has corrected an execution or has taken it back. Nobody
    /// can tell what of it the broker had counted before, so no entry is made until a summary that
    /// is later than this. It is no part of the last one: a summary from before it leaves it.
    ///
    /// Known limit: a summary without an own time counts from its receipt (30 §3), so one that was
    /// made before the correction and comes in after it ends this too. The adapter of such a broker
    /// has to ask for a new one after a correction, and to pass on only the answer to that. When a
    /// balance has last changed is no own time of a summary.
    corrected: Option<TsNs>,
}

#[derive(Debug)]
pub(super) struct Heard {
    summary: AccountSummary,
    at: Now,
    known: Known,
    /// The lowest equity that there was since then.
    lowest: Money,
    /// The lowest buying power in the same way.
    least_power: Money,
}

/// What the summary has counted: what was known of the account when it came in, and what was
/// reported later and happened before it.
#[derive(Debug)]
struct Known {
    /// What each closing had brought.
    results: BTreeMap<InTrade, Option<Money>>,
    /// What had opened something that was still open.
    open: BTreeSet<InTrade>,
}

/// The id of an execution and the trade in which it has opened or closed something.
type InTrade = (String, TradeId);

impl Summaries {
    pub(super) const fn since(since: TsNs) -> Self {
        Self {
            since,
            last: None,
            corrected: None,
        }
    }

    pub(super) const fn is_corrected(&mut self, received: TsNs) {
        self.corrected = Some(received);
    }

    /// Only a newer one takes the place of the last one. Of two from the same moment nobody knows
    /// which is right, so the lower figures count.
    pub(super) fn hears(&mut self, summary: AccountSummary, known: &AtRisk, at: Now) {
        let mut heard = Heard {
            lowest: summary.equity,
            least_power: summary.buying_power,
            summary,
            at,
            known: Known::of(known),
        };
        heard.follows(known);
        let made_at = heard.made_at().0;
        if made_at < self.since.0 {
            return;
        }
        match &mut self.last {
            Some(last) if made_at < last.made_at().0 => {}
            Some(last) if made_at == last.made_at().0 && heard.is_ambiguous() => {
                last.summary.equity = lower(last.summary.equity, heard.summary.equity);
                last.summary.buying_power =
                    lower(last.summary.buying_power, heard.summary.buying_power);
                last.follows(known);
            }
            last => {
                // The simulator tells everything in its order, so what comes in now has it.
                let is_older = |at: &TsNs| !heard.is_simulated() && heard.is_before(*at);
                self.corrected = self.corrected.filter(is_older);
                *last = Some(heard);
            }
        }
    }

    /// The account has taken a step. The lowest figures that there were in between stay.
    pub(super) fn follows(&mut self, now: &AtRisk) {
        if let Some(last) = &mut self.last {
            last.follows(now);
        }
    }

    /// However old it is.
    pub(super) const fn last(&self) -> Option<&Heard> {
        self.last.as_ref()
    }

    pub(super) const fn is_empty(&self) -> bool {
        self.last.is_none()
    }

    /// The last one, when it is not older than its venue allows and nothing was corrected since. One
    /// of the simulator does not age.
    pub(super) fn of(
        &self,
        account: &AccountRef,
        now: Now,
        max_age: Option<Duration>,
    ) -> Result<&Heard, Reason> {
        let heard = self.last().ok_or_else(|| {
            let state = "it has not reported the money of the account since the start";
            not_ready(account.venue(), state)
        })?;
        let seconds = |ns: u128| i64::try_from(ns.div_ceil(1_000_000_000)).unwrap_or(i64::MAX);
        let age_ns = heard.age_ns(now);
        let limit = max_age.map(|it| it.as_nanos());
        let is_young = heard.is_simulated() || limit.is_some_and(|limit| age_ns <= limit);
        let since = match (is_young, self.corrected) {
            (true, None) => return Ok(heard),
            (true, Some(_)) => "since one of its trades was corrected".to_owned(),
            (false, _) => format!("for more than {} seconds", limit.map_or(0, seconds)),
        };
        let limit = limit.map(|it| EvidenceValue::Integer(seconds(it)));
        let evidence = [
            ("account", EvidenceValue::Text(account.to_string())),
            ("since", EvidenceValue::Text(since)),
            ("age_s", EvidenceValue::Integer(seconds(age_ns))),
            ("limit_s", limit.unwrap_or(EvidenceValue::Absent)),
        ];
        Err(Reason::new(ReasonCode::BrokerSummaryStale, evidence))
    }
}

impl Heard {
    /// By its own time, and no later than its receipt: the clock of the venue can run ahead.
    fn made_at(&self) -> TsNs {
        let own = self.summary.venue_ts.unwrap_or(self.at.ts_ns);
        TsNs(own.0.min(self.at.ts_ns.0))
    }

    /// Whether another one of the same moment can be a repetition, or its successor. Without an own
    /// time the one that comes in later is newer, and the simulator tells them in their order.
    fn is_ambiguous(&self) -> bool {
        self.has_its_own_time() && !self.is_simulated()
    }

    fn follows(&mut self, now: &AtRisk) {
        self.learns(now);
        if let Some(equity) = self.equity(now) {
            self.lowest = equity;
            self.least_power = self.buying_power(equity).unwrap_or(self.least_power);
        }
    }

    /// Takes in what is reported now. It only matters for what happened before the summary.
    fn learns(&mut self, now: &AtRisk) {
        for closing in &now.realized {
            let closed = in_trade(&closing.by, closing.trade_id);
            let known = self.known.results.get(&closed).copied();
            if known.flatten().is_some() {
                continue;
            }
            let is_counted = self.has_its_own_time() && known.is_none();
            // When nobody knows what the summary has counted of it, a loss is taken off, and of a
            // gain what goes of it later.
            let result = if is_counted {
                Some(closing.result)
            } else {
                closing.result.map(|it| Some(positive(it)))
            };
            if let Some(result) = result {
                self.known.results.insert(closed, result);
            }
        }
    }

    /// By the clock that nobody sets, or by the other one when that says more.
    fn age_ns(&self, now: Now) -> u128 {
        let since = |then: i64, now: i64| u128::try_from(i128::from(now) - i128::from(then));
        let own = self.summary.venue_ts.unwrap_or(self.at.ts_ns);
        let ages = [
            since(self.at.mono_ns.0, now.mono_ns.0),
            since(own.0, now.ts_ns.0),
        ];
        ages.into_iter().flatten().max().unwrap_or(0)
    }

    /// What is left of it with this equity: what was lost since the summary buys nothing any more.
    /// It never rises either.
    pub(super) fn buying_power(&self, equity: Money) -> Option<Money> {
        let lost = self.summary.equity.checked_sub(equity).ok()?;
        let left = self.summary.buying_power.checked_sub(lost).ok()?;
        Some(lower(left, self.least_power))
    }

    /// The equity of now: the lowest one since the summary, and never above it. `None` when nobody
    /// can say what a closing since then has lost.
    pub(super) fn equity(&self, now: &AtRisk) -> Option<Money> {
        let mut equity = self.summary.equity;
        for closing in &now.realized {
            equity = equity.checked_sub(self.lost_since(closing)?).ok()?;
        }
        Some(lower(equity, self.lowest))
    }

    /// What this closing has lost that is not in the summary.
    fn lost_since(&self, closing: &Realized) -> Option<Money> {
        let nothing = Money::from_micros(0, self.summary.equity.currency());
        let closed = in_trade(&closing.by, closing.trade_id);
        let known = self.known.results.get(&closed).copied();
        let before = match known {
            _ if self.is_surely_before(closing.ts) => nothing,
            // It is from the same moment: a loss may not be in the summary, and a gain may be.
            Some(known) if self.is_before(closing.ts) => known.map_or(nothing, positive),
            Some(known) if known == closing.result => return Some(nothing),
            // Its fees became known since then, or an execution of its trade was reported late.
            Some(known) => known.unwrap_or(nothing),
            None => nothing,
        };
        before.checked_sub(closing.result?).ok().map(positive)
    }

    /// Whether the buying power of the summary does not have the cost of this: it was bought later,
    /// or nobody knows whether it was. No broker knows what the simulator of Dry Run holds.
    pub(super) fn is_bought_since(&self, lot: &OpenLot) -> bool {
        let is_known = self.has_its_own_time() && *lot.by.account() == self.summary.account
            || self.known.open.contains(&in_trade(&lot.by, lot.trade_id));
        self.is_before(lot.ts) || !is_known
    }

    /// Whether the summary was made before this moment. When it is the same one, only the simulator
    /// is known to have counted what happened: it reports a summary after each result (30 §3).
    fn is_before(&self, ts: TsNs) -> bool {
        self.is_surely_before(ts) || (self.made_at() == ts && !self.is_simulated())
    }

    fn is_surely_before(&self, ts: TsNs) -> bool {
        self.made_at().0 < ts.0
    }

    fn is_simulated(&self) -> bool {
        self.summary.account.venue() == VenueId::Sim
    }

    const fn has_its_own_time(&self) -> bool {
        self.summary.venue_ts.is_some()
    }
}

impl Known {
    fn of(at_risk: &AtRisk) -> Self {
        let results = at_risk.realized.iter();
        let results = results.map(|it| (in_trade(&it.by, it.trade_id), it.result));
        let open = at_risk.open.iter();
        let open = open.map(|it| in_trade(&it.by, it.trade_id));
        Self {
            results: results.collect(),
            open: open.collect(),
        }
    }
}

fn in_trade(by: &ExecKey, trade_id: TradeId) -> InTrade {
    (by.native_exec_id().to_owned(), trade_id)
}

fn positive(amount: Money) -> Money {
    Money::from_micros(amount.micros().max(0), amount.currency())
}

/// Both are of one account, so they have one currency.
fn lower(one: Money, other: Money) -> Money {
    if other.micros() < one.micros() {
        other
    } else {
        one
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::Holding;
    use intellect_core::num::{CurrencyCode, Multiplier, Qty};
    use intellect_core::time::MonoNs;
    use proptest::prelude::*;
    use std::num::NonZeroU32;
    use std::slice;

    const SECOND: i64 = 1_000_000_000;
    const IBKR: &str = "ibkr:paper:DU1234567";
    const SIM: &str = "sim:paper:RUN1";
    /// When the summary comes in.
    const RECEIVED: i64 = 100;

    fn usd(dollars: i128) -> Money {
        Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
    }

    /// Both clocks, in seconds.
    fn at(seconds: i64) -> Now {
        Now {
            ts_ns: TsNs(seconds * SECOND),
            mono_ns: MonoNs(seconds * SECOND),
        }
    }

    fn key(account: &str, id: &str) -> ExecKey {
        ExecKey::new(account.parse().unwrap(), id, NonZeroU32::MIN).unwrap()
    }

    fn trade(number: u128) -> TradeId {
        let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1ed00_u128 + number;
        TradeId::from_bytes(bytes.to_be_bytes()).unwrap()
    }

    /// A closing at this second.
    fn closing(id: &str, at: i64, result: Option<i128>) -> Realized {
        Realized {
            by: key(IBKR, id),
            trade_id: trade(0),
            ts: TsNs(at * SECOND),
            expiry: None,
            result: result.map(usd),
        }
    }

    fn lot(id: &str, at: i64) -> OpenLot {
        OpenLot {
            by: key(IBKR, id),
            trade_id: trade(0),
            holding: Holding::Contract("SPY:SPY:20261112:590:C".parse().unwrap()),
            ts: TsNs(at * SECOND),
            qty: Qty::new(1),
            multiplier: Multiplier::new(100),
            paid: Some(usd(100)),
            fees: None,
            last_trade: None,
        }
    }

    fn at_risk(open: &[OpenLot], realized: &[Realized]) -> AtRisk {
        AtRisk {
            open: open.to_vec(),
            realized: realized.to_vec(),
            entries: Vec::new(),
        }
    }

    fn summary(account: &str, equity: i128, venue_ts: Option<i64>) -> AccountSummary {
        AccountSummary {
            account: account.parse().unwrap(),
            equity: usd(equity),
            buying_power: usd(equity),
            cash: None,
            day_trades_left: None,
            venue_ts: venue_ts.map(|it| TsNs(it * SECOND)),
        }
    }

    /// A summary of 5,000 dollars that came in at `RECEIVED`.
    fn heard(account: &str, venue_ts: Option<i64>, known: &[Realized]) -> Heard {
        Heard {
            summary: summary(account, 5_000, venue_ts),
            at: at(RECEIVED),
            known: Known::of(&at_risk(&[], known)),
            lowest: usd(5_000),
            least_power: usd(5_000),
        }
    }

    fn since_the_start() -> Summaries {
        Summaries::since(TsNs(0))
    }

    /// After a step of the account, without what was the lowest one.
    fn equity(heard: &mut Heard, now: &[Realized]) -> Option<Money> {
        let now = at_risk(&[], now);
        heard.learns(&now);
        heard.equity(&now)
    }

    #[test]
    fn t_rsk_001_only_a_loss_after_the_own_time_of_the_summary_is_taken_off() {
        for (account, when, left) in [
            (IBKR, 89, 5_000),
            // Nobody knows which was first.
            (IBKR, 90, 4_970),
            (IBKR, 91, 4_970),
            (IBKR, 101, 4_970),
            // The simulator reports one after each result.
            (SIM, 90, 5_000),
            (SIM, 91, 4_970),
        ] {
            let mut heard = heard(account, Some(90), &[]);
            let equity = equity(&mut heard, &[closing("S1", when, Some(-30))]);
            assert_eq!(equity, Some(usd(left)), "{account} at {when}");
        }
    }

    #[test]
    fn t_rsk_001_without_an_own_time_the_moment_of_its_receipt_counts() {
        let loss = |at| [closing("S1", at, Some(-30))];
        for (at, is_known, left) in [
            (99, true, 5_000),
            // It was reported after the summary, so nobody knows whether that one counts it.
            (99, false, 4_970),
            (100, true, 4_970),
            (101, false, 4_970),
        ] {
            let known = if is_known { &loss(at)[..] } else { &[] };
            let equity = equity(&mut heard(IBKR, None, known), &loss(at));
            assert_eq!(equity, Some(usd(left)), "{at} {is_known}");
        }
    }

    /// The summary was made before the loss and came in after it. Then the fees of the loss turn out
    /// to be lower than their estimate.
    #[test]
    fn t_rsk_001_what_was_lost_at_the_receipt_of_the_summary_does_not_come_back() {
        let mut all = since_the_start();
        let of = |result| at_risk(&[], &[closing("S1", 95, Some(result))]);
        all.hears(summary(IBKR, 5_000, Some(90)), &of(-30), at(RECEIVED));
        all.follows(&of(-20));
        let last = all.last().unwrap();
        assert_eq!(last.equity(&of(-20)), Some(usd(4_970)));
        assert_eq!(last.buying_power(usd(4_980)), Some(usd(4_970)));
    }

    #[test]
    fn t_rsk_001_a_gain_since_the_summary_is_not_added_nor_set_off_against_a_loss() {
        let of = |results: &[i128]| {
            let all = results.iter().zip(101..);
            let all: Vec<_> = all
                .map(|(result, at)| closing(&format!("S{at}"), at, Some(*result)))
                .collect();
            equity(&mut heard(IBKR, Some(90), &[]), &all).unwrap()
        };
        assert_eq!(of(&[40]), usd(5_000));
        assert_eq!(of(&[0]), usd(5_000));
        assert_eq!(of(&[40, -30]), usd(4_970));
        assert_eq!(of(&[-30, 40, -5]), usd(4_965));
        // It can be more than there is.
        assert_eq!(of(&[-6_000]), usd(-1_000));
    }

    /// Its fees became known, or an execution of its trade was reported late.
    #[test]
    fn t_rsk_001_what_makes_a_result_worse_is_taken_off() {
        for (before, now, left) in [
            (Some(-30), Some(-50), 4_980),
            (Some(-30), Some(-10), 5_000),
            (Some(40), Some(-10), 4_950),
            (Some(40), Some(60), 5_000),
            (Some(-30), Some(-30), 5_000),
            // What was unknown then and now is in the summary, for the broker knows it.
            (None, None, 5_000),
            (None, Some(-30), 4_970),
        ] {
            for venue_ts in [None, Some(90)] {
                let mut heard = heard(IBKR, venue_ts, &[closing("S1", 80, before)]);
                let equity = equity(&mut heard, &[closing("S1", 80, now)]);
                assert_eq!(equity, Some(usd(left)), "{before:?} {now:?} {venue_ts:?}");
            }
        }
    }

    #[test]
    fn t_rsk_001_a_loss_that_nobody_can_name_leaves_no_equity() {
        let mut heard = heard(IBKR, Some(90), &[closing("S0", 80, Some(-30))]);
        assert_eq!(equity(&mut heard, &[closing("S1", 91, None)]), None);
        assert_eq!(equity(&mut heard, &[closing("S0", 80, None)]), None);
        // The summary was made after it.
        assert_eq!(
            equity(&mut heard, &[closing("S1", 89, None)]),
            Some(usd(5_000))
        );
        // Without an own time nobody knows whether the summary has it.
        let mut heard = self::heard(IBKR, None, &[]);
        assert_eq!(equity(&mut heard, &[closing("S1", 95, None)]), None);
    }

    #[test]
    fn t_rsk_004_the_buying_power_does_not_know_what_was_bought_since() {
        let of = |number, lot| OpenLot {
            trade_id: trade(number),
            ..lot
        };
        // The second one has closed what a trade held, and opened something in another one.
        let open = [of(1, lot("B1", 80)), of(3, lot("S1", 85))];
        let known = at_risk(&open, &[closing("S1", 85, Some(1))]);
        for (venue_ts, id, when, is_since) in [
            (Some(90), "B2", 89, false),
            (Some(90), "B2", 90, true),
            (Some(90), "B2", 91, true),
            (None, "B1", 80, false),
            (None, "S1", 85, false),
            (None, "B2", 80, true),
            (None, "B1", 100, true),
        ] {
            let mut heard = Heard {
                known: Known::of(&known),
                ..heard(IBKR, venue_ts, &[])
            };
            let number = match id {
                "B1" => 1,
                "B2" => 2,
                _ => 3,
            };
            let lot = of(number, lot(id, when));
            heard.learns(&at_risk(slice::from_ref(&lot), &known.realized));
            let is = heard.is_bought_since(&lot);
            assert_eq!(is, is_since, "{venue_ts:?} {id} {when}");
        }
        // The broker knows nothing of what the simulator of Dry Run holds.
        let of_the_simulator = OpenLot {
            by: key(SIM, "B2"),
            ..lot("B2", 80)
        };
        for venue_ts in [None, Some(90)] {
            assert!(heard(IBKR, venue_ts, &[]).is_bought_since(&of_the_simulator));
        }
    }

    /// Its fees can be missing at first.
    #[test]
    fn t_rsk_001_a_loss_that_became_known_late_is_taken_off() {
        for venue_ts in [None, Some(90)] {
            let mut heard = heard(IBKR, venue_ts, &[closing("S1", 80, None)]);
            let loss = [closing("S1", 80, Some(-30))];
            assert_eq!(equity(&mut heard, &loss), Some(usd(4_970)), "{venue_ts:?}");
        }
    }

    /// The summary has the whole gain, for the broker knew it.
    #[test]
    fn t_rsk_001_a_gain_that_became_known_late_can_shrink_too() {
        for venue_ts in [None, Some(90)] {
            let unknown = [closing("S1", 80, None)];
            for known in [&unknown[..], &[]] {
                let mut heard = heard(IBKR, venue_ts, known);
                equity(&mut heard, &unknown);
                let mut of = |result| equity(&mut heard, &[closing("S1", 80, result)]);
                assert_eq!(of(Some(40)), Some(usd(5_000)), "{venue_ts:?}");
                assert_eq!(of(Some(10)), Some(usd(4_970)), "{venue_ts:?}");
            }
        }
    }

    /// 30 §3, with the moment at which the engine heard of the correction. `None`: no summary.
    #[test]
    fn t_rsk_001_after_a_correction_only_a_later_summary_counts() {
        let limit = Some(Duration::from_secs(60));
        for (account, venue_ts, received, is_good) in [
            // It was made before that, whenever it came in.
            (IBKR, Some(109), 120, false),
            (IBKR, Some(110), 120, false),
            (IBKR, Some(111), 120, true),
            (IBKR, None, 110, false),
            (IBKR, None, 111, true),
            // The simulator has booked the correction before it tells its money, and the engine can
            // hear of both later than that.
            (SIM, None, 109, true),
            (SIM, None, 110, true),
            (SIM, Some(105), 110, true),
            (SIM, Some(110), 115, true),
        ] {
            let mut all = since_the_start();
            let none = at_risk(&[], &[]);
            // Before the first one it is kept too.
            for has_one in [true, false] {
                if has_one {
                    all.hears(summary(account, 5_000, None), &none, at(100));
                }
                all.is_corrected(TsNs(110 * SECOND));
                let named = account.parse().unwrap();
                assert!(all.of(&named, at(120), limit).is_err());
                all.hears(summary(account, 5_000, venue_ts), &none, at(received));
                let is = all.of(&named, at(120), limit).is_ok();
                assert_eq!(is, is_good, "{account} {venue_ts:?} {received} {has_one}");
                all = since_the_start();
            }
        }
    }

    /// The clock was set back after the last summary, and then something is corrected.
    #[test]
    fn t_rsk_001_a_summary_from_before_a_correction_never_ends_it() {
        let mut all = since_the_start();
        let none = at_risk(&[], &[]);
        let account = IBKR.parse().unwrap();
        let limit = Some(Duration::from_secs(60));
        all.hears(summary(IBKR, 5_000, Some(100)), &none, at(100));
        all.is_corrected(TsNs(50 * SECOND));
        // The same one again, and one that is older than the last one.
        for made_at in [100, 60] {
            all.hears(summary(IBKR, 5_000, Some(made_at)), &none, at(100));
            assert!(all.of(&account, at(100), limit).is_err(), "{made_at}");
        }
    }

    /// Nobody can tell which of the two is right, and time does not pass for either.
    #[test]
    fn t_rsk_001_the_same_summary_again_is_not_younger() {
        let mut all = since_the_start();
        let none = at_risk(&[], &[]);
        for mono in [0, 50] {
            let received = Now {
                mono_ns: MonoNs(mono * SECOND),
                ..at(RECEIVED)
            };
            all.hears(summary(IBKR, 5_000, Some(RECEIVED)), &none, received);
        }
        let now = Now {
            mono_ns: MonoNs(61 * SECOND),
            ..at(RECEIVED)
        };
        let account = IBKR.parse().unwrap();
        let limit = Some(Duration::from_secs(60));
        assert!(all.of(&account, now, limit).is_err());
    }

    fn age(venue_ts: Option<i64>, now: Now) -> Option<Reason> {
        let mut all = since_the_start();
        let none = at_risk(&[], &[]);
        all.hears(summary(IBKR, 5_000, venue_ts), &none, at(RECEIVED));
        let account = IBKR.parse().unwrap();
        let limit = Some(Duration::from_secs(60));
        all.of(&account, now, limit).err()
    }

    #[test]
    fn t_rsk_001_a_summary_is_too_old_after_the_limit_of_its_venue() {
        let one_more = |now: Now| Now {
            mono_ns: MonoNs(now.mono_ns.0 + 1),
            ..now
        };
        let too_old = |age_s| {
            let evidence = [
                (
                    "account",
                    EvidenceValue::Text("ibkr:paper:••••4567".to_owned()),
                ),
                (
                    "since",
                    EvidenceValue::Text("for more than 60 seconds".to_owned()),
                ),
                ("age_s", EvidenceValue::Integer(age_s)),
                ("limit_s", EvidenceValue::Integer(60)),
            ];
            Some(Reason::new(ReasonCode::BrokerSummaryStale, evidence))
        };
        assert_eq!(age(None, at(160)), None);
        // Never "60 of 60".
        assert_eq!(age(None, one_more(at(160))), too_old(61));
        assert_eq!(age(None, at(190)), too_old(90));
        // It was made before it came in.
        assert_eq!(age(Some(90), at(150)), None);
        assert_eq!(age(Some(90), at(151)), too_old(61));
        // A clock that was set back, and one that runs ahead, make nothing younger.
        let set_back = Now {
            ts_ns: TsNs(0),
            ..at(161)
        };
        assert_eq!(age(None, set_back), too_old(61));
        assert_eq!(age(Some(500), at(161)), too_old(61));
    }

    #[test]
    fn t_rsk_001_a_summary_of_the_simulator_does_not_age_and_no_limit_is_no_leave() {
        for (account, is_good) in [(SIM, true), (IBKR, false)] {
            let mut all = since_the_start();
            all.hears(summary(account, 1, None), &at_risk(&[], &[]), at(0));
            let account = account.parse().unwrap();
            assert_eq!(all.of(&account, at(1_000_000), None).is_ok(), is_good);
        }
    }

    #[test]
    fn t_rsk_001_the_newest_summary_of_the_account_counts() {
        for (account, of_one_moment) in [(IBKR, 30), (SIM, 40)] {
            let mut all = Summaries::since(TsNs(49 * SECOND));
            let mut hears = |equity, venue_ts, received| {
                let none = at_risk(&[], &[]);
                all.hears(summary(account, equity, venue_ts), &none, at(received));
                all.last.as_ref().map(|it| it.lowest.micros() / 1_000_000)
            };
            // From before the start, by one time or by the other.
            assert_eq!(hears(10, Some(48), 60), None);
            assert_eq!(hears(10, None, 48), None);
            assert_eq!(hears(10, Some(60), 48), None);
            assert_eq!(hears(10, Some(49), 60), Some(10));
            assert_eq!(hears(30, Some(50), 60), Some(30));
            assert_eq!(hears(20, Some(49), 61), Some(30));
            assert_eq!(hears(40, Some(50), 62), Some(of_one_moment));
            assert_eq!(hears(50, None, 63), Some(50));
            // Two without an own time come in one after the other.
            assert_eq!(hears(60, None, 63), Some(60));
            assert_eq!(hears(70, Some(62), 64), Some(60));
            // Its own time lies ahead, so it is from its receipt.
            assert_eq!(hears(80, Some(90), 65), Some(80));
            assert_eq!(hears(90, None, 66), Some(90));
        }
    }

    #[test]
    fn t_rsk_001_before_the_first_summary_nothing_is_known() {
        let account = IBKR.parse().unwrap();
        let limit = Some(Duration::from_secs(60));
        let reason = since_the_start().of(&account, at(0), limit).unwrap_err();
        assert_eq!(reason.code, ReasonCode::VenueNotReady);
        assert!(reason.fits_schema());
    }

    /// One execution can have closed something in two trades, each with its own result.
    #[test]
    fn t_rsk_001_each_trade_of_an_execution_counts_by_itself() {
        let of = |number, result| Realized {
            trade_id: trade(number),
            ..closing("S1", 80, Some(result))
        };
        let mut heard = heard(IBKR, None, &[of(1, 40), of(2, -10)]);
        let mut left = |now: &[Realized]| equity(&mut heard, now);
        assert_eq!(left(&[of(1, 40), of(2, -10)]), Some(usd(5_000)));
        assert_eq!(left(&[of(1, -10), of(2, 40)]), Some(usd(4_950)));
    }

    /// The results by the number of the closing. It happened at 84 seconds and 4 more for each
    /// number.
    type Closings = BTreeMap<u8, i128>;

    fn listed(closings: &Closings) -> Vec<Realized> {
        let all = closings.iter();
        let all = all.map(|(number, result)| {
            let at = 84 + 4 * i64::from(*number);
            closing(&format!("S{number}"), at, Some(*result))
        });
        all.collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        /// 30 §3: between two summaries it is at or below the figure of the broker, and nothing
        /// that happens raises it. It is worked out a second time, from all that happened.
        #[test]
        fn t_rsk_001_the_equity_between_two_summaries_only_falls(
            known in proptest::collection::btree_map(0..9_u8, -90..90_i128, 0..6),
            changes in proptest::collection::vec((0..9_u8, -90..90_i128), 0..12),
            venue_ts in proptest::option::of(80..=RECEIVED + 5),
        ) {
            let mut heard = heard(IBKR, venue_ts, &listed(&known));
            let made_at = venue_ts.unwrap_or(RECEIVED).min(RECEIVED);
            // What the summary has counted of each.
            let mut counted = known.clone();
            let mut left = |now: &Closings| {
                let lost = now.iter().map(|(number, brought)| {
                    let at = 84 + 4 * i64::from(*number);
                    if at > made_at {
                        return (-brought).max(0);
                    }
                    if at == made_at {
                        counted.entry(*number).and_modify(|it| *it = (*it).max(0));
                    }
                    let is_sure = venue_ts.is_some() && at < made_at;
                    let most = if is_sure { *brought } else { (*brought).max(0) };
                    (*counted.entry(*number).or_insert(most) - brought).max(0)
                });
                5_000 - lost.sum::<i128>()
            };
            let mut now = known.clone();
            let mut lowest = left(&now);
            heard.follows(&at_risk(&[], &listed(&now)));
            for (number, result) in changes {
                now.insert(number, result);
                lowest = lowest.min(left(&now));
                let mut all = listed(&now);
                prop_assert_eq!(equity(&mut heard, &all), Some(usd(lowest)));
                // In whichever order they stand.
                all.reverse();
                heard.follows(&at_risk(&[], &all));
                prop_assert_eq!(equity(&mut heard, &all), Some(usd(lowest)));
            }
        }
    }
}
