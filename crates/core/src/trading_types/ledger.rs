//! What the ledger holds: lots, entries and receipts (09).

use crate::contract::Holding;
use crate::enums::closed_enum;
use crate::num::{Money, Pct, Px, Qty};
use crate::scope::ExecKey;
use crate::time::TsNs;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::num::NonZeroU32;

/// What one execution opened for one trade. The two together are its identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lot {
    /// The key of the first report. It stays when the venue corrects the execution.
    pub opened_by: ExecKey,
    /// Plus is long, minus is short, and so is what remains.
    pub qty_open: Qty,
    pub qty_remaining: Qty,
    /// The price per share; of a short lot the premium received. `None` while the money of its
    /// execution cannot be booked (09 §3).
    pub cost: Option<Px>,
    pub opened_ts: TsNs,
}

/// An account of the chart of 09 §1.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LedgerAccount {
    Cash,
    /// At cost.
    Position(Holding),
    Commission,
    ExchangeFees,
    RealizedPnl,
    Deposits,
    Withdrawals,
}

/// The code of the account.
impl fmt::Display for LedgerAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cash => f.write_str("CASH"),
            Self::Position(holding) => write!(f, "POS:{holding}"),
            Self::Commission => f.write_str("FEES:COMMISSION"),
            Self::ExchangeFees => f.write_str("FEES:EXCHANGE"),
            Self::RealizedPnl => f.write_str("PNL:REALIZED"),
            Self::Deposits => f.write_str("EQUITY:DEPOSITS"),
            Self::Withdrawals => f.write_str("EQUITY:WITHDRAWALS"),
        }
    }
}

/// One line of an entry.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerLine {
    pub account: LedgerAccount,
    pub amount: Posting,
}

/// The side of a line with its amount, which is never negative.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Posting {
    Debit(Money),
    Credit(Money),
}

/// What an entry posts (09 §2, §5a). Each but the last two names its execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EntryKind {
    Fill(ExecKey),
    /// Takes back a fill that the venue corrected. The right fill is an entry of its own.
    Reversal(ExecKey),
    Fee(ExecKey),
    /// Posted after the fee timeout, from the venue's fee schedule.
    FeeEstimate(ExecKey),
    FeeCorrection(ExecKey),
    /// The end of a position at its expiry.
    Settlement {
        key: ExecKey,
        /// The settlement price of the underlying. `None` when the outcome needs none, as with a
        /// worthless end.
        underlying: Option<SettlementPrice>,
    },
    Deposit,
    Withdrawal,
}

/// The name of the kind, without its execution.
impl fmt::Display for EntryKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Fill(_) => "FILL",
            Self::Reversal(_) => "REVERSAL",
            Self::Fee(_) => "FEE",
            Self::FeeEstimate(_) => "FEE_ESTIMATE",
            Self::FeeCorrection(_) => "FEE_CORRECTION",
            Self::Settlement { .. } => "SETTLEMENT",
            Self::Deposit => "DEPOSIT",
            Self::Withdrawal => "WITHDRAWAL",
        })
    }
}

/// A price at expiry: the settlement price of the underlying, or a value that follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementPrice {
    pub price: Px,
    pub source: SettlementSource,
}

closed_enum! {
    /// Where the settlement price of the underlying came from (09 §5a).
    SettlementSource {
        BrokerReport = "BROKER_REPORT",
        /// The official close of the underlying's session, as the market data has it.
        OfficialClose = "OFFICIAL_CLOSE",
    }
}

/// Which revision of its receipt this is (09 §4). A row is never changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptStatus {
    /// Revision 0: the trade is flat, and its fees can still change.
    Provisional,
    /// Revision 1.
    Final,
    /// Revision 1 in the place of `Final`: the trade was opened again. It is never counted.
    Void,
    Revised {
        /// Counts from 1. The first correction is revision 2.
        correction: NonZeroU32,
        /// The figures of the revision before this one.
        before: Box<ReceiptFigures>,
    },
}

impl ReceiptStatus {
    pub fn revision(&self) -> u32 {
        match self {
            Self::Provisional => 0,
            Self::Final | Self::Void => 1,
            Self::Revised { correction, .. } => correction.saturating_add(1).get(),
        }
    }
}

/// The name of the status, without what it holds.
impl fmt::Display for ReceiptStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Provisional => "PROVISIONAL",
            Self::Final => "FINAL",
            Self::Void => "VOID",
            Self::Revised { .. } => "REVISED",
        })
    }
}

/// Everything on a receipt that a later revision can change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptFigures {
    pub lots: Vec<ReceiptLot>,
    /// `None`, like the other one, when the venue took back every execution of the trade.
    pub entry_vwap: Option<Px>,
    pub exit_vwap: Option<Px>,
    pub gross: Money,
    pub fees: Money,
    /// The part of `fees` that the venue has not reported.
    pub fees_estimated: Money,
    pub net: Money,
    pub returns: ReceiptReturn,
    pub first_entry_ts: TsNs,
    pub last_exit_ts: TsNs,
    /// In market time, like the hold of a lot.
    pub cycle_hold_s: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptLot {
    pub opened_by: ExecKey,
    pub closed_by: Vec<ExecKey>,
    /// Plus is long, minus is short.
    pub qty: Qty,
    pub cost: Px,
    pub exit_vwap: Px,
    pub realized: Money,
    pub hold_s: u64,
}

/// The return of a trade by the measure of its structure (09 §3). A percentage is `None` when
/// nothing can be divided by what was paid or risked.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReceiptReturn {
    OnPremium {
        premium: Money,
        net_pct: Option<Pct>,
        gross_pct: Option<Pct>,
    },
    OnRisk {
        /// The most that could be lost, fixed at the entry.
        max_loss: Money,
        net_pct: Option<Pct>,
        credit_captured_pct: Option<Pct>,
        on_credit_pct: Option<Pct>,
    },
}

/// The name of the measure.
impl fmt::Display for ReceiptReturn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OnPremium { .. } => "RETURN_ON_PREMIUM",
            Self::OnRisk { .. } => "RETURN_ON_RISK",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scope::UnderlyingId;

    fn position<T: Serialize>(value: &T) -> u8 {
        postcard::to_allocvec(value).unwrap()[0]
    }

    /// Both are stored by their position, which is permanent.
    #[test]
    fn an_account_has_the_code_of_09_and_its_position() {
        let option = Holding::Contract("SPXW:SPX:20261112:5900:C".parse().unwrap());
        let stock = Holding::DeliveredStock(UnderlyingId::Spy);
        let accounts = [
            (LedgerAccount::Cash, 0, "CASH"),
            (
                LedgerAccount::Position(option),
                1,
                "POS:SPXW:SPX:20261112:5900:C",
            ),
            (LedgerAccount::Position(stock), 1, "POS:STK:SPY"),
            (LedgerAccount::Commission, 2, "FEES:COMMISSION"),
            (LedgerAccount::ExchangeFees, 3, "FEES:EXCHANGE"),
            (LedgerAccount::RealizedPnl, 4, "PNL:REALIZED"),
            (LedgerAccount::Deposits, 5, "EQUITY:DEPOSITS"),
            (LedgerAccount::Withdrawals, 6, "EQUITY:WITHDRAWALS"),
        ];
        for (account, stored, code) in accounts {
            assert_eq!(account.to_string(), code);
            assert_eq!(position(&account), stored, "{code}");
        }
    }

    #[test]
    fn a_kind_of_entry_has_its_name_and_its_position() {
        let account = "sim:paper:SIM1".parse().unwrap();
        let key = ExecKey::new(account, "E1", NonZeroU32::MIN).unwrap();
        let kinds = [
            EntryKind::Fill(key.clone()),
            EntryKind::Reversal(key.clone()),
            EntryKind::Fee(key.clone()),
            EntryKind::FeeEstimate(key.clone()),
            EntryKind::FeeCorrection(key.clone()),
            EntryKind::Settlement {
                key,
                underlying: None,
            },
            EntryKind::Deposit,
            EntryKind::Withdrawal,
        ];
        let names = "FILL REVERSAL FEE FEE_ESTIMATE FEE_CORRECTION SETTLEMENT DEPOSIT WITHDRAWAL";
        for ((kind, name), stored) in kinds.iter().zip(names.split(' ')).zip(0..) {
            assert_eq!(kind.to_string(), name);
            assert_eq!(position(kind), stored, "{name}");
        }
    }
}
