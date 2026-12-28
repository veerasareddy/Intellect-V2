//! How an account is read back from its records, and its first step after a restart.

use super::ladder::Ladder;
use super::net::Net;
use super::orders::Orders;
use super::owner_target::OwnerTargets;
use super::protection::Protection;
use super::shield::Shields;
use super::trade::Replay;
use super::window::Window;
use super::{Account, Asked, Difference, Lent, Step, Turn, Wiring};
use intellect_core::event::Record;
use intellect_core::id::{EventId, IdError, OrderId};
use intellect_core::scope::AccountRef;
use intellect_core::time::{MonoNs, TsNs};
use std::error::Error;
use std::fmt;

/// Why the records of an account cannot be read as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RestoreError {
    /// This record is about an order that no record before it has created.
    NoSuchOrder(EventId, OrderId),
    /// This record is about a trade that no record before it has planned.
    NoSuchTrade(EventId),
    /// There is no record of the contract, in the version that this order was made under.
    NoSeries(EventId),
}

impl fmt::Display for RestoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchOrder(record, order) => {
                write!(f, "no record before {record:?} has created {order:?}")
            }
            Self::NoSuchTrade(record) => {
                write!(f, "no record before {record:?} has planned its trade")
            }
            Self::NoSeries(record) => write!(f, "the contract of {record:?} has no record"),
        }
    }
}

impl Error for RestoreError {}

/// An account as its records say it was. It becomes one again only with the questions that a
/// restart asks, so nobody can use it without them.
#[derive(Debug)]
pub struct Restored {
    pub(super) account: Account,
    pub(super) differences: Vec<Difference>,
    pub(super) without_a_timeout: Vec<OrderId>,
}

impl Restored {
    /// The entries that can still fill and whose strategy version cannot be read, so nobody knows
    /// how long they may wait. The first step cancels them; whoever starts the account logs why.
    pub fn without_a_timeout(&self) -> &[OrderId] {
        &self.without_a_timeout
    }

    /// As the records tell it, before the first step.
    pub fn account(&self) -> &Account {
        &self.account
    }

    /// Where this build works out something else than the records say. The account goes on with the
    /// quantities of the executions and with the money of the records.
    pub fn differences(&self) -> &[Difference] {
        &self.differences
    }

    /// The first step after a restart, at this time. Nobody knows what became of an order while the
    /// engine was away: each that can still fill is unknown, and the venue is asked for it.
    pub fn resume(
        self,
        ts_ns: TsNs,
        mono_ns: MonoNs,
        wiring: &mut Wiring,
    ) -> Result<(Account, Step), IdError> {
        let Self { mut account, .. } = self;
        let mut turn = Turn {
            account: account.account.clone(),
            ts_ns,
            mono_ns,
            command: None,
            wiring,
            asked: account.asked,
            step: Step::default(),
        };
        account.orders.restarted(&mut turn)?;
        account.trades.returns(false, &turn);
        // What the owner has ordered stands before any rule is judged (T-FSM-298).
        (account.ladder).takes_up(&account.orders, &mut account.trades, &turn);
        account.follow(&mut turn)?;
        account.asked = turn.asked;
        Ok((account, turn.step))
    }
}

impl Account {
    /// Reads an account back from its records, which come in the order of the journal.
    pub fn restored(
        account: AccountRef,
        records: impl IntoIterator<Item = Record>,
        lent: &Lent,
    ) -> Result<Restored, RestoreError> {
        let mut orders = Orders::default();
        let mut trades = Replay::new(lent);
        let mut protection = Protection::default();
        let mut shields = Shields::default();
        let mut ladder = Ladder::default();
        let mut net = Net::default();
        let mut owner_targets = OwnerTargets::default();
        for record in records {
            orders.replay(&record)?;
            trades.read(&record, &orders)?;
            protection.replay(&record);
            if let Some(trade_id) = shields.replay(&record) {
                owner_targets.ends(trade_id);
            }
            owner_targets.replay(&record.event);
            ladder.replay(&record, &orders);
            net.replay(&record, &orders);
        }
        let (mut trades, differences) = trades.done();
        trades.owner_targets = owner_targets;
        let without_a_timeout =
            orders.give_time_again(|trade_id| trades.strategy_of(trade_id).map(lent.entry_timeout));
        let account = Self {
            account,
            orders,
            trades,
            protection,
            shields,
            ladder,
            window: Window::default(),
            net,
            asked: Asked::default(),
        };
        Ok(Restored {
            account,
            differences,
            without_a_timeout,
        })
    }
}
