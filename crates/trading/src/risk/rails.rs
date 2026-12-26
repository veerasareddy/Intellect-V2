//! The rails of an entry (30 §4). Each says what it compared, also after another one has refused.
//! None changes a quantity, and none is asked about an exit, a cancel or a protection.

use super::Now;
use super::approve::{Check, Held, Sources, Subject, evidence, money};
use crate::account::{AtRisk, OpenLot, Realized};
use intellect_core::calendar::SessionDate;
use intellect_core::config::Settings;
use intellect_core::contract::{ContractId, Holding};
use intellect_core::enums::Book;
use intellect_core::id::TradeId;
use intellect_core::num::{CurrencyCode, Money, Pct, Px};
use intellect_core::reason::{EvidenceValue, Reason, ReasonCode};
use intellect_core::scope::AccountRef;
use intellect_core::time::TsNs;
use std::collections::BTreeSet;
use std::num::NonZeroU32;

const SECOND_NS: i64 = 1_000_000_000;

/// What the rails read, whoever wants the entry.
pub(super) struct Rails<'a> {
    pub(super) entry: &'a Subject,
    /// The new total, when it is a change.
    pub(super) qty: NonZeroU32,
    pub(super) limit: Option<Px>,
    pub(super) settings: &'a Settings,
    pub(super) now: Now,
    /// Every account. The rails pick those that they hold over.
    pub(super) held: &'a [Held<'a>],
    pub(super) sources: &'a Sources<'a>,
}

/// The rows when nobody knows the limits.
pub(super) fn unknown(missing: &Reason) -> Vec<Check> {
    let names = [
        "daily_loss_owner",
        "daily_loss_account",
        "open_positions",
        "contract_qty",
        "orders_per_second",
        "entry_limit",
        "entries",
    ];
    let row = |name| Check {
        name,
        values: evidence([(name, EvidenceValue::Absent)]),
        refusal: Some(missing.clone()),
    };
    names.map(row).into()
}

impl<'a> Rails<'a> {
    pub(super) fn judge(&self) -> Vec<Check> {
        let mut rows = vec![
            self.daily_loss_of_all(),
            self.daily_loss_of_one(),
            self.open_positions(),
        ];
        rows.extend(self.strategy_trades());
        rows.extend([
            self.contract_qty(),
            self.orders_per_second(),
            self.entry_limit(),
            self.entries(),
        ]);
        rows
    }

    /// Real and simulated trades never count together, and neither do paper and live.
    fn scope(&self) -> impl Iterator<Item = &'a Held<'a>> {
        let book = self.entry.book;
        let environment = self.entry.account.environment();
        let is_in =
            move |it: &&Held| it.seat.book == book && it.seat.capital.environment() == environment;
        self.held.iter().filter(is_in)
    }

    /// The same without what a changed order holds and has filled, because its new total has both.
    fn others(&self) -> impl Iterator<Item = AtRisk> {
        let own = self.entry.of;
        self.scope().map(move |it| it.at_risk.without(own))
    }

    fn daily_loss_of_all(&self) -> Check {
        let limit = self.settings.risk_max_daily_loss_owner;
        let counted = self.counted_today(self.scope());
        let names = ("daily_loss_owner", "daily_loss_owner_limit");
        self.daily_loss(names, "over all your accounts", counted, limit)
    }

    fn daily_loss_of_one(&self) -> Check {
        let limit = self.settings.risk_max_daily_loss_account;
        let account = &self.entry.account;
        let own = self.scope().filter(|it| it.seat.capital == *account);
        let counted = self.counted_today(own);
        let names = ("daily_loss_account", "daily_loss_account_limit");
        let mut row = self.daily_loss(names, "on this account", counted, limit);
        // Zero is no limit here (18).
        row.refusal.take_if(|_| limit.micros() == 0);
        row
    }

    fn daily_loss(
        &self,
        (name, limit_name): (&'static str, &'static str),
        scope: &str,
        counted: Option<Money>,
        limit: Money,
    ) -> Check {
        let is_kept = counted.is_some_and(|it| it.micros() < limit.micros());
        let is_dry = self.entry.book == Book::Dry;
        let scope = format!("{scope}{}", if is_dry { " in Dry Run" } else { "" });
        let values = [("counted", money(counted)), ("limit", money(Some(limit)))];
        let refuse = || {
            let [counted, limit] = values.clone();
            let evidence = [("scope", EvidenceValue::Text(scope)), counted, limit];
            Reason::new(ReasonCode::RiskDailyLoss, evidence)
        };
        Check {
            name,
            values: evidence([(name, money(counted)), (limit_name, money(Some(limit)))]),
            refusal: (!is_kept).then(refuse),
        }
    }

    /// The loss counted today (30 §4). `None` when nobody can say it.
    fn counted_today(&self, accounts: impl Iterator<Item = &'a Held<'a>>) -> Option<Money> {
        let today = (self.sources.day)(self.now.ts_ns)?;
        let mut counted: i128 = 0;
        for it in accounts {
            let account = it.seat.account.named();
            // The lots of a trade stand together. It holds one thing: delivered shares are a trade
            // of their own.
            let lots = it.at_risk.open.chunk_by(|a, b| a.trade_id == b.trade_id);
            for position in lots {
                counted = counted.checked_add(self.open_loss(position, account, today)?)?;
            }
            for closing in &it.at_risk.realized {
                if self.day_of(closing)? == today {
                    counted = counted.checked_sub(closing.result?.micros())?;
                }
            }
        }
        Some(Money::from_micros(counted.max(0), CurrencyCode::Usd))
    }

    /// The end at an expiry belongs to that day, whenever it is reported.
    fn day_of(&self, closing: &Realized) -> Option<SessionDate> {
        closing.expiry.or_else(|| (self.sources.day)(closing.ts))
    }

    /// What a position would lose now. A gain is none.
    fn open_loss(
        &self,
        lots: &[OpenLot],
        account: &AccountRef,
        today: SessionDate,
    ) -> Option<i128> {
        let mut loss: i128 = 0;
        for lot in lots {
            let price = (self.sources.price)(account, &lot.holding);
            let worth = match &lot.holding {
                // It waits for its settlement and belongs to an earlier day.
                Holding::Contract(contract) if contract.expiry() < today => return Some(0),
                // Nobody says what it takes to buy it back.
                Holding::Contract(_) if lot.qty.get() < 0 => return None,
                Holding::Contract(_) => {
                    let has_a_price = lot.last_trade.is_none_or(|end| self.now.ts_ns.0 < end.0);
                    // Without one the whole cost counts.
                    let price = price.filter(|_| has_a_price);
                    lot.worth(price.unwrap_or(Px::from_micros(0)))?
                }
                Holding::DeliveredStock(_) => lot.worth(price?)?,
            };
            let paid = lot.paid?.checked_add(lot.fees?).ok()?;
            loss = loss.checked_add(paid.checked_sub(worth).ok()?.micros())?;
        }
        Some(loss.max(0))
    }

    fn open_positions(&self) -> Check {
        let mut trades: BTreeSet<TradeId> = BTreeSet::new();
        for it in self.others() {
            trades.extend(it.open.iter().map(|lot| lot.trade_id));
            trades.extend(it.entries.iter().map(|entry| entry.trade_id));
        }
        let limit = self.settings.risk_max_open_positions;
        let names = ("open_positions", "open_positions_limit");
        up_to(names, trades.len(), 1, limit, |open, limit| {
            Reason::new(
                ReasonCode::RiskMaxPositions,
                [("open", open), ("limit", limit)],
            )
        })
    }

    /// `None` for an order of the owner. The trades of a strategy count over all its versions, each
    /// while it holds something or has an entry that can still fill.
    fn strategy_trades(&self) -> Option<Check> {
        let (strategy, limit) = self.entry.strategy.as_ref()?;
        let mut trades: BTreeSet<TradeId> = BTreeSet::new();
        for it in self.scope() {
            let open = it.at_risk.open.iter().map(|lot| lot.trade_id);
            let entries = it.at_risk.entries.iter().map(|entry| entry.trade_id);
            let opened = open
                .chain(entries)
                .filter_map(|trade_id| it.seat.account.opened_by(trade_id));
            trades.extend(opened.filter(|(by, _)| *by == strategy).map(|(_, id)| id));
        }
        let names = ("strategy_trades", "strategy_trades_limit");
        let refuse = |open, limit| {
            let evidence = [
                ("strategy", EvidenceValue::Text(strategy.to_string())),
                ("open", open),
                ("limit", limit),
            ];
            Reason::new(ReasonCode::StrategyTradesFull, evidence)
        };
        Some(up_to(names, trades.len(), 1, *limit, refuse))
    }

    fn contract_qty(&self) -> Check {
        let contract = &self.entry.contract;
        let mut held: u64 = 0;
        for it in self.others() {
            let lots = it.open.iter().filter(|lot| is_of(&lot.holding, contract));
            // One that is short makes no room for others.
            held += lots.map(|lot| lot.qty.get().unsigned_abs()).sum::<u64>();
            let entries = it
                .entries
                .iter()
                .filter(|entry| entry.contract == *contract);
            held += entries.map(|entry| u64::from(entry.qty)).sum::<u64>();
        }
        let asked = self.qty.get();
        let limit = self.settings.risk_max_qty_per_contract;
        let names = ("contract_qty", "contract_qty_limit");
        let held = usize::try_from(held).unwrap_or(usize::MAX);
        up_to(names, held, asked, limit, |held, limit| {
            let evidence = [
                ("contract", EvidenceValue::Text(contract.to_string())),
                ("held", held),
                ("asked", EvidenceValue::Integer(asked.into())),
                ("limit", limit),
            ];
            Reason::new(ReasonCode::RiskMaxQty, evidence)
        })
    }

    /// Every order counts, also one that only reduces risk. Such a one never waits for this.
    fn orders_per_second(&self) -> Check {
        let since = TsNs(self.now.ts_ns.0.saturating_sub(SECOND_NS));
        let orders = self.scope().map(|it| it.seat.account.ordered_since(since));
        let limit = self.settings.risk_max_orders_per_second;
        let names = ("orders_per_second", "orders_per_second_limit");
        up_to(names, orders.sum(), 1, limit, |orders, limit| {
            Reason::new(
                ReasonCode::RiskOrderRate,
                [("orders", orders), ("limit", limit)],
            )
        })
    }

    fn entry_limit(&self) -> Check {
        let contract = &self.entry.contract;
        let nbbo = (self.sources.nbbo)(contract);
        let allowed = self.settings.risk_fat_finger_pct;
        let is_kept = self.limit.zip(nbbo).is_some_and(|it| is_near(it, allowed));
        let middle = nbbo.map(|(bid, ask)| Px::from_micros(bid.micros().midpoint(ask.micros())));
        let price = |it: Option<Px>| it.map_or(EvidenceValue::Absent, EvidenceValue::Price);
        let allowed = EvidenceValue::Percent(allowed);
        Check {
            name: "entry_limit",
            values: evidence([
                ("entry_limit", price(self.limit)),
                ("nbbo_middle", price(middle)),
                ("entry_limit_distance", allowed.clone()),
            ]),
            refusal: (!is_kept).then(|| {
                let evidence = [
                    ("contract", EvidenceValue::Text(contract.to_string())),
                    ("limit_price", price(self.limit)),
                    ("reference", price(middle)),
                    ("allowed_pct", allowed),
                ];
                Reason::new(ReasonCode::RiskFatFinger, evidence)
            }),
        }
    }

    /// The kill switch and the safety state (16 §7). An order of Dry Run is judged for the
    /// simulator and for the account that it stands for.
    fn entries(&self) -> Check {
        let account = &self.entry.account;
        let own = self.scope().find(|it| it.seat.capital == *account);
        let own = own.map(|it| it.seat.account.named());
        let blocked = |of| (self.sources.blocked)(of, &self.entry.contract);
        let refusal = own.and_then(blocked).or_else(|| blocked(account));
        let state = refusal.as_ref().map(|reason| reason.code.to_string());
        let state = state.unwrap_or_else(|| "allowed".to_owned());
        Check {
            name: "entries",
            values: evidence([("entries", EvidenceValue::Text(state))]),
            refusal,
        }
    }
}

fn is_of(holding: &Holding, contract: &ContractId) -> bool {
    matches!(holding, Holding::Contract(it) if it == contract)
}

/// Whether the limit is no further from the middle than this share of it. Everything is doubled, so
/// that nothing is rounded.
fn is_near((limit, (bid, ask)): (Px, (Px, Px)), allowed: Pct) -> bool {
    let middle = i128::from(bid.micros()) + i128::from(ask.micros());
    let distance = (2 * i128::from(limit.micros()) - middle).abs();
    distance * 1_000_000 <= i128::from(allowed.micros()) * middle
}

/// A row that is kept while this entry and what is there already are not more than the limit.
fn up_to(
    (name, limit_name): (&'static str, &'static str),
    there: usize,
    asked: u32,
    limit: u32,
    refuse: impl FnOnce(EvidenceValue, EvidenceValue) -> Reason,
) -> Check {
    let there = i64::try_from(there).unwrap_or(i64::MAX);
    let together = there.saturating_add(asked.into());
    let (there, limit_value) = (
        EvidenceValue::Integer(there),
        EvidenceValue::Integer(limit.into()),
    );
    Check {
        name,
        values: evidence([
            (name, EvidenceValue::Integer(together)),
            (limit_name, limit_value.clone()),
        ]),
        refusal: (together > limit.into()).then(|| refuse(there, limit_value)),
    }
}
