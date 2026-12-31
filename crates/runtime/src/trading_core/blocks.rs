//! What the core tells the ModeController of the blocks of 16 §7 that only it can judge: the
//! committed risk above the risk capital (30 §4), the quote of a contract at stake that is not
//! good enough (ADR-0044), and a long without full cover for too long (ADR-0060). It judges them
//! at the pace of the invariants of 20.
use super::{Core, Seat};
use crate::mode_controller::Action;
use intellect_core::contract::Holding;
use intellect_core::num::{CurrencyCode, Money};
use intellect_core::reason::ReasonCode;
use trading::account::Account;
use trading::risk::approve::RiskAuthority;

impl Core {
    /// Tells them, and returns by how much the committed risk is above the risk capital, for the
    /// invariant of 20. `None` when nobody can say it.
    pub(super) fn judge_the_blocks(&self) -> Option<Money> {
        let cap = self.world.in_force.now().settings().risk_capital_cap;
        let over = self.world.lend(Action::AutomatedEntry, |sources| {
            RiskAuthority.over_capital(cap, &self.seats, sources)
        });
        // When nobody knows it, the RiskAuthority refuses every entry by the venue itself.
        let blocks = over.as_ref().filter(|over| over.by.is_some());
        self.world
            .modes
            .over_capital(blocks.map(|over| over.reason.clone()));
        let now = self.now();
        let at_stake = self
            .seats
            .iter()
            .map(Seat::account)
            .flat_map(Account::at_stake);
        let unqualified = at_stake.filter_map(|key| {
            let Holding::Contract(contract) = &key.holding else {
                return None;
            };
            let reason = self.world.quote(contract, now).err()?;
            // A feed that is not live has its own block.
            (reason.code == ReasonCode::QuoteNotQualified).then_some((key, reason))
        });
        self.world.modes.unqualified(unqualified.collect());
        let accounts = self.seats.iter().map(Seat::account);
        let uncovered = accounts.flat_map(Account::uncovered);
        self.world.modes.uncovered(uncovered.collect());
        let none = Money::from_micros(0, CurrencyCode::Usd);
        over.map_or(Some(none), |over| over.by)
    }
}
