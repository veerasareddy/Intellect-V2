//! Committed risk (30 §5): the most that everything open and ordered on an account can still lose.
//! It is worked out anew from the account each time and kept nowhere, so nothing frees a part of it
//! but the end of its cause.

use super::approve::{Held, RiskAuthority, Seat, Sources, held, plus};
use super::{Now, size};
use crate::account::{AtRisk, OpenLot, not_ready};
use intellect_core::config::Settings;
use intellect_core::contract::Holding;
use intellect_core::num::{Money, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;

/// Why the equity is not known although the broker has reported it.
pub(super) const LOST_UNKNOWN: &str =
    "what the account has lost since its last report cannot be worked out";

/// An account whose trades and orders can lose more than its risk capital allows now, or of which
/// nobody can say whether they can.
#[derive(Debug)]
pub struct Over {
    /// How much more. `None` when nobody knows it.
    pub by: Option<Money>,
    pub reason: Reason,
}

impl RiskAuthority {
    /// The first such account. While there is one, no account takes an entry (16 §7). `cap` is
    /// `risk.capital_cap`.
    pub fn over_capital(
        &self,
        cap: Option<Money>,
        seats: &[Seat],
        sources: &Sources,
    ) -> Option<Over> {
        self.over(cap, &held(seats, sources), sources)
    }

    /// What the size of an entry is worked out from (30 §3), for each account of a broker or of a
    /// session that is played, or why nobody knows it now. An entry asks for it in the same way.
    pub fn risk_capitals(
        &self,
        settings: &Settings,
        now: Now,
        seats: &[Seat],
        sources: &Sources,
    ) -> Vec<(AccountRef, Result<Money, Reason>)> {
        let all = held(seats, sources);
        let own = all
            .iter()
            .filter(|it| it.seat.account.named() == &it.seat.capital);
        let capitals = own.map(|it| {
            let account = it.seat.capital.clone();
            let mut ages = settings.venue_account_summary_max_age_s.iter();
            let max_age = ages.find(|(venue, _)| *venue == account.venue());
            let max_age = max_age.map(|(_, age)| *age);
            let capital = it
                .seat
                .summaries
                .of(&account, now, max_age)
                .and_then(|heard| {
                    let equity = heard.equity(&it.at_risk);
                    let equity = equity.ok_or_else(|| not_ready(account.venue(), LOST_UNKNOWN))?;
                    Ok(size::risk_capital(equity, settings.risk_capital_cap))
                });
            (account, capital)
        });
        capitals.collect()
    }

    /// The last report of its money counts, however old it is: an old one keeps entries from its
    /// own account only.
    pub(super) fn over(&self, cap: Option<Money>, all: &[Held], sources: &Sources) -> Option<Over> {
        all.iter().find_map(|own| {
            let account = own.seat.account.named();
            let committed = committed(&own.at_risk, &|of| (sources.price)(account, of));
            if committed.is_some_and(|it| it.micros() == 0) {
                return None;
            }
            let capital = || {
                let named = &own.seat.capital;
                let lender = all.iter().find(|it| it.seat.account.named() == named)?;
                let equity = lender.seat.summaries.last()?.equity(&lender.at_risk)?;
                Some(size::risk_capital(equity, cap))
            };
            let known = committed.zip(capital());
            let known = known.and_then(|(committed, capital)| {
                Some((committed, capital, committed.checked_sub(capital).ok()?))
            });
            let Some((committed, capital, by)) = known else {
                let state = "what its open trades and orders can lose, or its money, is not known";
                let reason = not_ready(account.venue(), state);
                return Some(Over { by: None, reason });
            };
            let evidence = [
                ("account", EvidenceValue::Text(account.to_string())),
                ("committed", EvidenceValue::Money(committed)),
                ("capital", EvidenceValue::Money(capital)),
            ];
            (by.micros() > 0).then(|| Over {
                by: Some(by),
                reason: Reason::new(ReasonCode::RiskCommittedOverCapital, evidence),
            })
        })
    }
}

/// `None` when nobody can say it. `price` is that of `Sources`.
pub(super) fn committed(at_risk: &AtRisk, price: &dyn Fn(&Holding) -> Option<Px>) -> Option<Money> {
    let open = at_risk.open.iter().map(|lot| at_worst(lot, price));
    open.fold(at_risk.reserved(), plus)
}

/// What is long can lose what it cost. Shares that an exercise has sold count with what it takes to
/// buy them back now. Nothing limits what a short option can lose.
fn at_worst(lot: &OpenLot, price: &dyn Fn(&Holding) -> Option<Px>) -> Option<Money> {
    match &lot.holding {
        _ if lot.qty.get() > 0 => lot.paid,
        Holding::DeliveredStock(_) => lot.worth(price(&lot.holding)?)?.checked_neg().ok(),
        Holding::Contract(_) => None,
    }
}
