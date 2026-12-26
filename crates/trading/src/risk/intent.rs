//! What the RiskAuthority hands to the account (30 §1). The journal has no record of its own for
//! it: what it was judged by goes into the Decision, and its terms, its plan and its reservation go
//! into the trade and the order.

use intellect_core::enums::{Book, WealthPlan};
use intellect_core::id::{ConfigVersion, DecisionId, OrderId};
use intellect_core::num::{Money, Pct, Px};
use intellect_core::reason::Evidence;
use intellect_core::scope::AccountRef;
use intellect_core::signal_types::{Ticket, TradeProposal};
use intellect_core::time::TsNs;
use std::fmt;
use std::num::NonZeroU32;

/// An entry that the RiskAuthority approved. The account takes nothing else (06 L12).
///
/// Everybody can read it:
///
/// ```
/// use trading::risk::intent::{ApprovedIntent, Intent};
///
/// fn read(approved: &ApprovedIntent) -> &Intent {
///     approved.intent()
/// }
/// ```
///
/// Nobody outside `trading::risk` can make one:
///
/// ```compile_fail
/// use trading::risk::intent::{ApprovedIntent, Intent};
///
/// fn approve(intent: Intent) -> ApprovedIntent {
///     ApprovedIntent(intent)
/// }
/// ```
///
/// Nobody can copy one, so that one approval with its one reservation is never two orders:
///
/// ```compile_fail
/// use trading::risk::intent::ApprovedIntent;
///
/// fn copy(approved: &ApprovedIntent) -> ApprovedIntent {
///     approved.clone()
/// }
/// ```
#[cfg_attr(
    not(feature = "approve-for-tests"),
    doc = "
The door for tests is there with its feature only:

```compile_fail
use trading::risk::intent::{ApprovedIntent, Intent};

fn approve(intent: Intent) -> ApprovedIntent {
    ApprovedIntent::for_tests(intent)
}
```
"
)]
#[derive(Debug, PartialEq, Eq)]
pub struct ApprovedIntent(Intent);

impl ApprovedIntent {
    pub const fn intent(&self) -> &Intent {
        &self.0
    }

    /// Only `approve` calls it, after every bound and rail.
    pub(super) const fn passed(intent: Intent) -> Self {
        Self(intent)
    }

    /// Without any approval.
    #[cfg(any(test, feature = "approve-for-tests"))]
    pub const fn for_tests(intent: Intent) -> Self {
        Self(intent)
    }
}

/// A change of the owner's entry that adds exposure, judged for the new total (30 §5). It is good
/// for this order and these terms only.
///
/// Everybody can read it, and nobody outside `trading::risk` can make one:
///
/// ```compile_fail
/// use trading::risk::intent::{ApprovedChange, Change};
///
/// fn approve(change: Change) -> ApprovedChange {
///     ApprovedChange(change)
/// }
/// ```
///
/// Nobody can copy one:
///
/// ```compile_fail
/// use trading::risk::intent::ApprovedChange;
///
/// fn copy(approved: &ApprovedChange) -> ApprovedChange {
///     approved.clone()
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct ApprovedChange(Change);

impl ApprovedChange {
    /// ```
    /// use trading::risk::intent::{ApprovedChange, Change};
    ///
    /// fn read(approved: &ApprovedChange) -> &Change {
    ///     approved.change()
    /// }
    /// ```
    pub const fn change(&self) -> &Change {
        &self.0
    }

    /// Only `approve` calls it, after every bound and rail.
    pub(super) const fn passed(change: Change) -> Self {
        Self(change)
    }

    /// Without any approval.
    #[cfg(test)]
    pub(crate) const fn for_tests(change: Change) -> Self {
        Self(change)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    pub order_id: OrderId,
    /// The whole quantity, what has filled included.
    pub qty: NonZeroU32,
    pub limit: Px,
    /// The most that the whole order can lose then.
    pub reservation: Money,
    /// As for an entry.
    pub expires_at: TsNs,
}

/// What was approved, and what it was judged by. It has no verdict: one that did not pass every
/// bound and rail is no intent.
#[derive(Debug, PartialEq, Eq)]
pub struct Intent {
    pub entry: Entry,
    /// The book whose capital carries the risk, in the account of the entry (30 §5). An order of
    /// the DRY book goes to the simulator.
    pub book: Book,
    /// The equity of the account, limited by `risk.capital_cap`. A manual entry is judged against
    /// it too.
    pub risk_capital: Money,
    /// What the bounds of 30 §4 compared.
    pub bounds: Evidence,
    /// What the rails of 30 §4 compared.
    pub rails: Evidence,
    /// The most that the order can lose.
    pub reservation: Money,
    /// From this moment on it is no approval any more (REQ-RSK-006).
    pub expires_at: TsNs,
}

/// The proposal, unchanged, with its quantity. Both cases buy one option.
#[derive(Debug, PartialEq, Eq)]
pub enum Entry {
    /// A strategy proposes no quantity: the RiskAuthority sized the entry (30 §3).
    Strategy {
        proposal: TradeProposal,
        /// The proposal names none.
        account: AccountRef,
        /// The evaluation plan in force, for the record of the trade (10 §3).
        plan_epoch: u64,
        qty: NonZeroU32,
        /// The part of the risk capital that one trade may risk. 0.01 is 1 %.
        risk_fraction: Pct,
        loss_per_unit: Money,
        plan_step: PlanStep,
        /// The plan of the lane. A lane always has one.
        wealth_plan: WealthPlan,
    },
    /// The owner's ticket is its own proposal. Its quantity is checked and never changed (30 §6).
    Manual {
        decision_id: DecisionId,
        config: ConfigVersion,
        ticket: Ticket,
    },
}

impl Entry {
    pub const fn account(&self) -> &AccountRef {
        match self {
            Self::Strategy { account, .. } => account,
            Self::Manual { ticket, .. } => &ticket.account,
        }
    }

    pub const fn qty(&self) -> NonZeroU32 {
        match self {
            Self::Strategy { qty, .. } => *qty,
            Self::Manual { ticket, .. } => ticket.qty,
        }
    }

    /// The plan that the trade counts toward.
    pub const fn wealth_plan(&self) -> Option<WealthPlan> {
        match self {
            Self::Strategy { wealth_plan, .. } => Some(*wealth_plan),
            Self::Manual { ticket, .. } => ticket.wealth_plan,
        }
    }
}

/// What the stage of the wealth plan did to the size of an automated entry (30 §3a). These are the
/// two cases of a build that does not have the plan step yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanStep {
    NotConnected,
    /// A backtest, a preview and the session player read no plan.
    NoPlanRead,
}

/// The words that the Decision says.
impl fmt::Display for PlanStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotConnected => "plan not connected",
            Self::NoPlanRead => "no plan read",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::definition::DefinitionVersion;
    use intellect_core::enums::Shield;
    use intellect_core::market_types::{OptionFigures, Quote};
    use intellect_core::num::{CurrencyCode, Px};
    use intellect_core::reason::EvidenceValue;
    use intellect_core::signal_types::{
        EntryBasis, EntryMarket, EntryTerms, ExitTerms, OrderPrice, ScannerRef, StrategyRef,
        Target, TargetSource,
    };

    fn decision_id() -> DecisionId {
        let bytes = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        DecisionId::from_bytes(bytes).unwrap()
    }

    fn market() -> EntryMarket {
        EntryMarket {
            at: TsNs(110),
            underlying: None,
            atm_strike: None,
            quote: Quote::default(),
            greeks: None,
            vix: None,
            figures: OptionFigures::default(),
        }
    }

    fn usd(dollars: i128) -> Money {
        Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
    }

    /// The SPY option at 1.20 of the worked example in 30 §3.
    fn of_a_strategy() -> Entry {
        let proposal = TradeProposal {
            decision_id: decision_id(),
            strategy: StrategyRef {
                id: "spy_oss_2m".parse().unwrap(),
                version: DefinitionVersion::new(3).unwrap(),
            },
            scanner: ScannerRef {
                id: "spy_oss_call_2m".parse().unwrap(),
                version: DefinitionVersion::FIRST,
            },
            config: ConfigVersion::of(43, b"{}"),
            contract: "SPY:SPY:20261112:590:C".parse().unwrap(),
            series_version: NonZeroU32::MIN,
            entry: EntryTerms {
                basis: EntryBasis::Bid,
                limit: Px::from_micros(1_200_000),
                timeout_s: 300,
            },
            exit: ExitTerms {
                shield: Shield::Rapid,
                target: Target {
                    pct: Pct::from_micros(250_000),
                    source: TargetSource::Lane,
                },
            },
            market: market(),
        };
        Entry::Strategy {
            proposal,
            account: "ibkr:live:U7654321".parse().unwrap(),
            plan_epoch: 7,
            qty: NonZeroU32::new(2).unwrap(),
            risk_fraction: Pct::from_micros(10_000),
            loss_per_unit: usd(24),
            plan_step: PlanStep::NotConnected,
            wealth_plan: WealthPlan::Wm235k,
        }
    }

    fn of_the_owner(wealth_plan: Option<WealthPlan>) -> Entry {
        Entry::Manual {
            decision_id: decision_id(),
            config: ConfigVersion::of(43, b"{}"),
            ticket: Ticket {
                account: "ibkr:paper:DU1234567".parse().unwrap(),
                contract: "SPY:SPY:20261112:590:C".parse().unwrap(),
                series_version: NonZeroU32::MIN,
                qty: NonZeroU32::new(10).unwrap(),
                price: OrderPrice::Limit(Px::from_micros(1_200_000)),
                target: None,
                wealth_plan,
                market: market(),
            },
        }
    }

    fn intent(entry: Entry) -> Intent {
        let cost = EvidenceValue::Money(usd(240));
        let open = EvidenceValue::Integer(0);
        Intent {
            entry,
            book: Book::Dry,
            risk_capital: usd(5_000),
            bounds: Evidence::from([("position_cost".to_owned(), cost)]),
            rails: Evidence::from([("open_positions".to_owned(), open)]),
            reservation: usd(240),
            expires_at: TsNs(2_000_000_110),
        }
    }

    #[test]
    fn what_was_approved_is_read_unchanged() {
        for entry in [of_a_strategy, || of_the_owner(None)] {
            let approved = ApprovedIntent::for_tests(intent(entry()));
            assert_eq!(*approved.intent(), intent(entry()));
        }
    }

    #[test]
    fn the_account_the_quantity_and_the_plan_are_those_of_the_approval_or_of_the_ticket() {
        let entry = of_a_strategy();
        assert_eq!(entry.account().full_text(), "ibkr:live:U7654321");
        assert_eq!(entry.qty().get(), 2);
        assert_eq!(entry.wealth_plan(), Some(WealthPlan::Wm235k));
        for plan in [None, Some(WealthPlan::Wm231k)] {
            let entry = of_the_owner(plan);
            assert_eq!(entry.account().full_text(), "ibkr:paper:DU1234567");
            assert_eq!(entry.qty().get(), 10);
            assert_eq!(entry.wealth_plan(), plan);
        }
    }

    #[test]
    fn the_plan_step_says_the_words_of_30() {
        let spec = include_str!("../../../../docs/spec/trading/30-risk-authority.md");
        let (_, section) = spec.split_once("\n## 3a. The plan step").unwrap();
        let (section, _) = section.split_once("\n## ").unwrap();
        for (step, words) in [
            (PlanStep::NotConnected, "plan not connected"),
            (PlanStep::NoPlanRead, "no plan read"),
        ] {
            assert_eq!(step.to_string(), words);
            assert!(section.contains(&format!("\"{words}\"")), "{words}");
        }
    }
}
