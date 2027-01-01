//! What the owner orders about a position, or about an order that nobody knows (19 §4). The core gives
//! it to the account that it is about, and says whether that has taken it over. What follows from it
//! the account decides (13 §5c).

use super::inbox::Request;
use super::{Core, Fault, Stopped, ToCore, halted};
use intellect_core::event::{OrderOwnerAcknowledged, OrderResolvedOffPlatform};
use intellect_core::id::{OrderId, TradeId};
use intellect_core::num::Money;
use intellect_core::scope::{AccountRef, ExecKey};
use intellect_core::time::TsNs;
use intellect_core::trading_types::OrderState;
use trading::account::{Account, LimitAt, OwnerCommand, Policy, Refusal, What};
use trading::risk::approve::Seat;

/// One order of the owner's.
#[derive(Debug)]
pub(crate) enum Word {
    LimitExit {
        trade_id: TradeId,
        at: LimitAt,
    },
    Flatten {
        trade_id: TradeId,
        is_confirmed: bool,
    },
    FlattenAll {
        /// The owner has confirmed that these go before the broker has said what is held.
        confirmed: Vec<TradeId>,
    },
    Policy {
        trade_id: TradeId,
        policy: Policy,
    },
    AssignSale {
        exec_key: ExecKey,
        trade_id: TradeId,
    },
    Settle {
        order_id: OrderId,
        /// What the owner was shown that it can still cost.
        shown: Money,
        how: Settlement,
    },
}

/// How the owner settles an order of which nobody knows what became of it (08 §Order).
#[derive(Debug)]
pub(crate) enum Settlement {
    TakesTheRisk,
    OffPlatform {
        broker_reference: String,
        note: String,
    },
}

/// The positions that a flatten of all does not sell, each with its refusal.
pub(crate) type LeftOut = Vec<(TradeId, Refusal)>;
/// The orders that could still fill and that a cancel of all did not cancel, each with its refusal.
pub(crate) type NotCancelled = Vec<(OrderId, Refusal)>;

impl Word {
    /// Whether it only sells what is held or closes a short. Such a one is judged as new when nobody
    /// can look up its key: more than is held is never sold by it (10 §8a).
    pub(crate) const fn only_exits(&self) -> bool {
        matches!(
            self,
            Self::LimitExit { .. } | Self::Flatten { .. } | Self::FlattenAll { .. }
        )
    }

    /// Whether `emergency.log` takes what it leaves while the journal is dead (10 §2). The others
    /// count in memory then.
    const fn outlives_the_journal(&self) -> bool {
        let is_takeover = matches!(
            self,
            Self::Policy {
                policy: Policy::UserManaged { .. },
                ..
            }
        );
        self.only_exits() || is_takeover
    }
}

impl ToCore {
    /// Whether the engine has taken it over, and what a flatten of all leaves out. What comes of it
    /// the pages see on the topics.
    pub(crate) fn owner_says(
        &self,
        command: OwnerCommand,
        word: Word,
    ) -> Result<Result<LeftOut, Refusal>, Stopped> {
        self.ask(|answer| Request::Owner {
            command,
            word,
            answer,
        })
    }

    /// What a flatten of all and a cancel of all at that time have left out. It changes nothing.
    pub(crate) fn left_out_at(&self, at: TsNs) -> Result<(LeftOut, NotCancelled), Stopped> {
        self.ask(|answer| Request::LeftOut { at, answer })
    }
    /// `orders.cancel_all`.
    pub(crate) fn cancel_all(
        &self,
        command: OwnerCommand,
    ) -> Result<Result<NotCancelled, Refusal>, Stopped> {
        self.ask(|answer| Request::CancelAll { command, answer })
    }
}

impl Core {
    pub(super) fn left_out_at(&self, at: TsNs) -> (LeftOut, NotCancelled) {
        let session = |underlying, at| self.world.session(underlying, at);
        let accounts = || self.seats.iter().map(Seat::account);
        let positions = accounts().flat_map(|account| account.left_out_at(at, &session));
        let orders = accounts().flat_map(|account| account.not_cancelled_at(at));
        (positions.collect(), orders.collect())
    }

    pub(super) fn owner_says(
        &mut self,
        command: OwnerCommand,
        word: Word,
    ) -> Result<Result<LeftOut, Refusal>, Fault> {
        if self.has_failed && !self.can_record() {
            // Nothing that follows from it could leave, and the owner has to know that.
            return Ok(Err(Refusal::Because(halted())));
        }
        let is_kept = word.outlives_the_journal();
        let (account, what) = match self.for_whom(word) {
            Whose::All(confirmed) => return self.flattens_all(command, &confirmed).map(Ok),
            Whose::One(account, what) => (account, what),
            Whose::Nobody(refusal) => return Ok(Err(refusal)),
        };
        if let Some(refusal) = self.does(&account, what, command)? {
            return Ok(Err(refusal));
        }
        // It counts, but a restart before the Resume would forget it: "not confirmed" (10 §2).
        let is_unconfirmed = self.has_failed && !is_kept;
        Ok(match is_unconfirmed {
            true => Err(Refusal::Because(halted())),
            false => Ok(LeftOut::new()),
        })
    }

    fn for_whom(&self, word: Word) -> Whose {
        let accounts = || self.seats.iter().map(Seat::account);
        let of_trade = |trade_id, what| {
            let account = accounts().find(|account| account.has_trade(trade_id));
            Whose::is(account, what, Refusal::NoTrade(trade_id))
        };
        match word {
            Word::FlattenAll { confirmed } => Whose::All(confirmed),
            Word::LimitExit { trade_id, at } => {
                of_trade(trade_id, What::LimitExit { trade_id, at })
            }
            Word::Flatten {
                trade_id,
                is_confirmed,
            } => {
                let what = What::Flatten {
                    trade_id,
                    is_confirmed,
                };
                of_trade(trade_id, what)
            }
            Word::Policy { trade_id, policy } => {
                of_trade(trade_id, What::Policy { trade_id, policy })
            }
            Word::AssignSale { exec_key, trade_id } => {
                of_trade(trade_id, What::AssignSale { exec_key, trade_id })
            }
            Word::Settle {
                order_id,
                shown,
                how,
            } => {
                let found = accounts().find_map(|it| Some((it, it.order(order_id)?)));
                let Some((account, order)) = found else {
                    return Whose::Nobody(Refusal::NoOpenOrder(order_id));
                };
                let is_unclear = matches!(
                    order.state(),
                    OrderState::Unknown(_) | OrderState::UnknownOwnerAcknowledged
                );
                let worst_case = order.reservation();
                if is_unclear && shown != worst_case {
                    return Whose::Nobody(Refusal::NotRepeated(worst_case));
                }
                let what = match how {
                    Settlement::TakesTheRisk => What::Acknowledge(OrderOwnerAcknowledged {
                        order_id,
                        worst_case,
                    }),
                    Settlement::OffPlatform {
                        broker_reference,
                        note,
                    } => What::ResolvedOffPlatform(OrderResolvedOffPlatform {
                        order_id,
                        broker_reference,
                        note,
                    }),
                };
                Whose::One(account.named().clone(), what)
            }
        }
    }

    /// Each position by itself, so that one that cannot be sold holds no other up.
    fn flattens_all(
        &mut self,
        command: OwnerCommand,
        confirmed: &[TradeId],
    ) -> Result<LeftOut, Fault> {
        let accounts = self.seats.iter().map(Seat::account);
        let held = accounts.flat_map(|it| it.holding().map(|id| (it.named().clone(), id)));
        let held: Vec<_> = held.collect();
        let mut left_out = LeftOut::new();
        for (account, trade_id) in held {
            let what = What::Flatten {
                trade_id,
                is_confirmed: confirmed.contains(&trade_id),
            };
            if let Some(refusal) = self.does(&account, what, command)? {
                left_out.push((trade_id, refusal));
            }
        }
        Ok(left_out)
    }

    /// Gives why the account has not done it.
    pub(super) fn does(
        &mut self,
        account: &AccountRef,
        what: What,
        command: OwnerCommand,
    ) -> Result<Option<Refusal>, Fault> {
        let mut step = self.step(account, what, Some(command))?;
        let refused = step.refused.take();
        self.keep(step, None);
        Ok(refused)
    }
}

enum Whose {
    One(AccountRef, What),
    /// Every position is meant.
    All(Vec<TradeId>),
    Nobody(Refusal),
}

impl Whose {
    fn is(account: Option<&Account>, what: What, otherwise: Refusal) -> Self {
        match account {
            Some(account) => Self::One(account.named().clone(), what),
            None => Self::Nobody(otherwise),
        }
    }
}
