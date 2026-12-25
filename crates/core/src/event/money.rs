//! What the journal keeps about executions, the ledger and the broker's positions (09).

use crate::contract::ExposureKey;
use crate::enums::Book;
use crate::id::{OrderId, ReceiptId, ReceiptRevision, TradeId};
use crate::num::{Money, Px, Qty};
use crate::scope::AccountRef;
use crate::signal_types::StrategyRef;
use crate::trading_types::{
    EntryKind, ExecutionReport, ExpiryReport, FeeReport, LedgerLine, OrderState, PositionReport,
    ReceiptFigures, ReceiptStatus, ReportSource, SettlementPrice,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

/// A broker fact that changes a quantity. Nothing else changes one (REQ-SAF-005).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionConfirmed {
    pub fact: BrokerFact,
    /// `None` when no trade owns it: it is outside the closed instruments, or it is a sale at the
    /// broker while several trades hold the contract, until the owner names the one (13 §1).
    pub trade_id: Option<TradeId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BrokerFact {
    Fill {
        execution: ExecutionReport,
        /// The order as it stands with this execution.
        order: OrderFill,
    },
    /// An execution that matches no order that the engine knows.
    Unmatched(ExecutionReport),
    /// The contract expired, and the broker said what became of the position (09 §5a).
    Expiry {
        report: ExpiryReport,
        /// The value per share at which the position is closed, with the source of the settlement
        /// price behind it. `None` while that price is not known: the ledger entry that is posted
        /// then names it.
        closed_at: Option<SettlementPrice>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrderFill {
    pub order_id: OrderId,
    pub state: OrderState,
    pub filled_qty: u32,
    /// `None` while none of its executions has a price that counts (09 §3).
    pub avg_px: Option<Px>,
    /// What the order still holds of its reservation, for the part that can still fill.
    pub reservation: Money,
}

/// The venue corrected an execution.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionCorrected {
    /// What is right now. Its key is that of the first report with a higher `correction_seq`.
    pub now: ExecutionConfirmed,
    /// The `correction_seq` that it replaces.
    pub corrects: NonZeroU32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommissionReported(pub FeeReport);

/// A balanced entry of the ledger. Its id is that of the record, and so is its time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntryPosted {
    pub account: AccountRef,
    pub book: Book,
    pub trade_id: Option<TradeId>,
    pub kind: EntryKind,
    pub lines: Vec<LedgerLine>,
}

/// What the broker holds in one contract. Of the same contract the newest is right.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BrokerPositionObserved {
    pub account: AccountRef,
    pub position: PositionReport,
    pub source: ReportSource,
    /// The `seq` of the last execution on this position when it was observed (REQ-PRT-017). `None`
    /// before the first one.
    pub after_exec_seq: Option<u64>,
}

/// The quantities of the broker, the ledger and the trades differ, which blocks new entries here
/// (REQ-ACC-007).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconcileMismatch {
    pub exposure: ExposureKey,
    /// `None` when the broker did not name the position. That is not zero (09 §5).
    pub broker_qty: Option<Qty>,
    pub ledger_qty: Qty,
    pub allocated_qty: Qty,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconcileResolved {
    pub exposure: ExposureKey,
}

/// One revision of a receipt. An earlier one is never changed (REQ-ACC-005).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiptIssued {
    pub receipt_id: ReceiptId,
    pub trade_id: TradeId,
    pub status: ReceiptStatus,
    pub figures: ReceiptFigures,
    pub account: AccountRef,
    pub book: Book,
    /// `None` for a trade that no strategy opened.
    pub strategy: Option<StrategyRef>,
    /// The number of the version that the trade was opened under.
    pub config_version: u64,
}

impl ReceiptIssued {
    pub fn revision(&self) -> ReceiptRevision {
        ReceiptRevision {
            receipt_id: self.receipt_id,
            revision: self.status.revision(),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::contract::Holding;
    use crate::enums::Side;
    use crate::event::Event;
    use crate::event::samples::{
        account, contract, event_id, exec, exposure, order_id, px, trade_id, usd,
    };
    use crate::num::Pct;
    use crate::scope::ExecKey;
    use crate::stored::is_its_sample;
    use crate::time::TsNs;
    use crate::trading_types::{
        Delivery, ExpiryOutcome, LedgerAccount, Posting, ReceiptLot, ReceiptReturn,
        ReportedContract, ReportedIds, SettlementSource,
    };

    fn reported() -> ReportedContract {
        ReportedContract {
            native: "SPXW 5900C".to_owned(),
            holding: Some(Holding::Contract(contract())),
        }
    }

    fn execution() -> ExecutionReport {
        ExecutionReport {
            key: exec("E1"),
            ids: ReportedIds {
                connection: Some("7".parse().unwrap()),
                native_order_id: Some("30412".parse().unwrap()),
                host_ids: vec!["1840023391".parse().unwrap()],
                client_ref: Some("I2K7Q3M9X1P0".parse().unwrap()),
            },
            contract: reported(),
            side: Side::Buy,
            qty: Qty::new(4),
            px: px(400),
            venue_ts: Some(TsNs(1_000_000_000)),
        }
    }

    fn of_our_trade(fact: BrokerFact) -> ExecutionConfirmed {
        let trade_id = Some(trade_id());
        ExecutionConfirmed { fact, trade_id }
    }

    fn filled(execution: ExecutionReport) -> ExecutionConfirmed {
        let order = OrderFill {
            order_id: order_id(),
            state: OrderState::Partial,
            filled_qty: 8,
            avg_px: Some(px(399)),
            reservation: usd(2_400),
        };
        of_our_trade(BrokerFact::Fill { execution, order })
    }

    /// The receipt of 09 §7 as it becomes final.
    fn figures() -> ReceiptFigures {
        let lot = |opened: &str, closed: &str, qty, realized, hold_s| ReceiptLot {
            opened_by: exec(opened),
            closed_by: vec![exec(closed)],
            qty: Qty::new(qty),
            cost: px(400),
            exit_vwap: px(420),
            realized: usd(realized),
            hold_s,
        };
        ReceiptFigures {
            lots: vec![
                lot("E1", "E2", 200, 4_000, 128),
                lot("E3", "E4", 300, 6_000, 1_030),
            ],
            entry_vwap: Some(px(400)),
            exit_vwap: Some(px(420)),
            gross: usd(10_000),
            fees: usd(950),
            fees_estimated: usd(285),
            net: usd(9_050),
            returns: ReceiptReturn::OnPremium {
                premium: usd(200_000),
                net_pct: Some(Pct::from_micros(45_300)),
                gross_pct: Some(Pct::from_micros(50_000)),
            },
            first_entry_ts: TsNs(1_000_000_000),
            last_exit_ts: TsNs(1_239_000_000_000),
            cycle_hold_s: 1_238,
        }
    }

    fn revised(correction: u32) -> ReceiptStatus {
        ReceiptStatus::Revised {
            correction: NonZeroU32::new(correction).unwrap(),
            before: Box::new(figures()),
        }
    }

    fn receipt(status: ReceiptStatus) -> ReceiptIssued {
        ReceiptIssued {
            receipt_id: ReceiptId::from_bytes(*event_id().as_bytes()).unwrap(),
            trade_id: trade_id(),
            status,
            figures: figures(),
            account: account(),
            book: Book::Dry,
            strategy: None,
            config_version: 12,
        }
    }

    /// Three kinds. `ledger` has the position of every kind and of every account.
    fn entries() -> [(Event, &'static str); 3] {
        let entry = |trade_id, kind, debit, credit, dollars| {
            Event::LedgerEntryPosted(LedgerEntryPosted {
                account: account(),
                book: Book::Dry,
                trade_id,
                kind,
                lines: vec![
                    LedgerLine {
                        account: debit,
                        amount: Posting::Debit(usd(dollars)),
                    },
                    LedgerLine {
                        account: credit,
                        amount: Posting::Credit(usd(dollars)),
                    },
                ],
            })
        };
        let settled = EntryKind::Settlement {
            key: exec("X1"),
            underlying: Some(SettlementPrice {
                price: px(590_300),
                source: SettlementSource::OfficialClose,
            }),
        };
        let (cash, trade) = (LedgerAccount::Cash, Some(trade_id()));
        let position = LedgerAccount::Position(Holding::Contract(contract()));
        let fill = EntryKind::Fill(exec("E1"));
        let (profit, deposits) = (LedgerAccount::RealizedPnl, LedgerAccount::Deposits);
        [
            (
                entry(trade, fill, position, cash.clone(), 2),
                "0e73696d3a70617065723a53494d310201019b76daa87b7f5a875ca9ea93f1ed01000e73696d3a70\
                 617065723a53494d310245310102010018535058573a5350583a32303236313131323a353930303a\
                 43008092f4010000018092f40100",
            ),
            (
                entry(trade, settled, cash.clone(), profit, 100),
                "0e73696d3a70617065723a53494d310201019b76daa87b7f5a875ca9ea93f1ed01050e73696d3a70\
                 617065723a53494d3102583101018087c5fd2b010200008084af5f0004018084af5f00",
            ),
            (
                entry(None, EntryKind::Deposit, cash, deposits, 500),
                "0e73696d3a70617065723a53494d310200060200008094ebdc030005018094ebdc0300",
            ),
        ]
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let foreign = ExecutionConfirmed {
            fact: BrokerFact::Unmatched(ExecutionReport {
                key: exec("X1"),
                ids: ReportedIds::default(),
                contract: ReportedContract {
                    native: "IWM".to_owned(),
                    holding: None,
                },
                side: Side::Sell,
                venue_ts: None,
                ..execution()
            }),
            trade_id: None,
        };
        let settled = ExpiryReport {
            key: exec("X1"),
            contract: reported(),
            qty: Qty::new(4),
            outcome: ExpiryOutcome::CashSettled(Delivery {
                cash: usd(1_600),
                settlement_px: Some(px(590_400)),
            }),
            venue_ts: None,
        };
        let spy = "SPY:SPY:20261112:500:C".parse().unwrap();
        let exercised = ExpiryReport {
            contract: ReportedContract {
                native: "SPY 500C".to_owned(),
                holding: Some(Holding::Contract(spy)),
            },
            qty: Qty::new(1),
            outcome: ExpiryOutcome::Exercised(Delivery {
                cash: usd(-50_000),
                settlement_px: None,
            }),
            ..settled.clone()
        };
        let expired = |report, closed_at| {
            Event::ExecutionConfirmed(of_our_trade(BrokerFact::Expiry { report, closed_at }))
        };
        let closed_at = SettlementPrice {
            price: px(400),
            source: SettlementSource::BrokerReport,
        };
        let corrected = ExecutionCorrected {
            now: filled(ExecutionReport {
                key: ExecKey::new(account(), "E1", NonZeroU32::new(2).unwrap()).unwrap(),
                px: px(405),
                ..execution()
            }),
            corrects: NonZeroU32::MIN,
        };
        let fees = FeeReport {
            key: exec("E1"),
            commission: usd(3),
            exchange: Some(usd(1)),
        };
        let observed = BrokerPositionObserved {
            account: account(),
            position: PositionReport {
                contract: reported(),
                qty: Qty::new(4),
                avg_cost: Some(px(400)),
            },
            source: ReportSource::Query,
            after_exec_seq: Some(300),
        };
        let mismatch = ReconcileMismatch {
            exposure: exposure(),
            broker_qty: None,
            ledger_qty: Qty::new(4),
            allocated_qty: Qty::new(-4),
        };
        let counted = ReconcileMismatch {
            broker_qty: Some(Qty::new(3)),
            ..mismatch.clone()
        };
        let exposure = exposure();
        let mut all = vec![
            (
                Event::ExecutionConfirmed(filled(execution())),
                "000e73696d3a70617065723a53494d310245310101013701053330343132010a3138343030323333\
                 3931010c49324b3751334d39583150300a53505857203539303043010018535058573a5350583a32\
                 303236313131323a353930303a43000880a4e8030180a8d6b907019b76daa87b7f5a875ca9ea93f1\
                 ed02040801e087e70380e0e8f0110001019b76daa87b7f5a875ca9ea93f1ed01",
            ),
            (
                Event::ExecutionConfirmed(foreign),
                "010e73696d3a70617065723a53494d3102583101000000000349574d00010880a4e8030000",
            ),
            (
                expired(settled, Some(closed_at)),
                "020e73696d3a70617065723a53494d31025831010a53505857203539303043010018535058573a53\
                 50583a32303236313131323a353930303a43080180c0f0f50b00018090bffe2b000180a4e8030001\
                 019b76daa87b7f5a875ca9ea93f1ed01",
            ),
            (
                expired(exercised, None),
                "020e73696d3a70617065723a53494d31025831010853505920353030430100165350593a5350593a\
                 32303236313131323a3530303a430202ffcfdbc3f4020000000001019b76daa87b7f5a875ca9ea93\
                 f1ed01",
            ),
            (
                Event::ExecutionCorrected(corrected),
                "000e73696d3a70617065723a53494d310245310201013701053330343132010a3138343030323333\
                 3931010c49324b3751334d39583150300a53505857203539303043010018535058573a5350583a32\
                 303236313131323a353930303a430008a0b1ee030180a8d6b907019b76daa87b7f5a875ca9ea93f1\
                 ed02040801e087e70380e0e8f0110001019b76daa87b7f5a875ca9ea93f1ed0101",
            ),
            (
                Event::CommissionReported(CommissionReported(fees)),
                "0e73696d3a70617065723a53494d3102453101809bee02000180897a00",
            ),
            (
                Event::BrokerPositionObserved(observed),
                "0e73696d3a70617065723a53494d310a53505857203539303043010018535058573a5350583a3230\
                 3236313131323a353930303a43080180a4e8030001ac02",
            ),
            (
                Event::ReconcileMismatch(mismatch),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43000807",
            ),
            (
                Event::ReconcileMismatch(counted),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 4301060807",
            ),
            (
                Event::ReconcileResolved(ReconcileResolved { exposure }),
                "0e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930303a\
                 43",
            ),
            (
                Event::ReceiptIssued(receipt(ReceiptStatus::Final)),
                "019b76daa87b7f5a875ca9ea93f1ed04019b76daa87b7f5a875ca9ea93f1ed0101020e73696d3a70\
                 617065723a53494d3102453101010e73696d3a70617065723a53494d3102453201900380a4e80380\
                 d9800480a0d9e61d0080010e73696d3a70617065723a53494d3102453301010e73696d3a70617065\
                 723a53494d3102453401d80480a4e80380d9800480f085da2c0086080180a4e8030180d980048090\
                 dfc04a0080e6fe8907008085e68f020080aae0b643000080c0ee8ed20b0001e8c30501a08d0680a8\
                 d6b9078098bda28f48d6090e73696d3a70617065723a53494d3102000c",
            ),
            (
                Event::ReceiptIssued(receipt(revised(1))),
                "019b76daa87b7f5a875ca9ea93f1ed04019b76daa87b7f5a875ca9ea93f1ed010301020e73696d3a\
                 70617065723a53494d3102453101010e73696d3a70617065723a53494d3102453201900380a4e803\
                 80d9800480a0d9e61d0080010e73696d3a70617065723a53494d3102453301010e73696d3a706170\
                 65723a53494d3102453401d80480a4e80380d9800480f085da2c0086080180a4e8030180d9800480\
                 90dfc04a0080e6fe8907008085e68f020080aae0b643000080c0ee8ed20b0001e8c30501a08d0680\
                 a8d6b9078098bda28f48d609020e73696d3a70617065723a53494d3102453101010e73696d3a7061\
                 7065723a53494d3102453201900380a4e80380d9800480a0d9e61d0080010e73696d3a7061706572\
                 3a53494d3102453301010e73696d3a70617065723a53494d3102453401d80480a4e80380d9800480\
                 f085da2c0086080180a4e8030180d980048090dfc04a0080e6fe8907008085e68f020080aae0b643\
                 000080c0ee8ed20b0001e8c30501a08d0680a8d6b9078098bda28f48d6090e73696d3a7061706572\
                 3a53494d3102000c",
            ),
        ];
        all.extend(entries());
        all
    }

    /// The names of `status` and of `return_metric` are fixed in 10 §3, and so is the revision that
    /// goes with a status. Their positions in the journal are permanent.
    #[test]
    fn a_receipt_has_the_revisions_and_the_names_of_its_table() {
        for (status, stored, revision, name) in [
            (ReceiptStatus::Provisional, 0, 0, "PROVISIONAL"),
            (ReceiptStatus::Final, 1, 1, "FINAL"),
            (ReceiptStatus::Void, 2, 1, "VOID"),
            (revised(1), 3, 2, "REVISED"),
            (revised(7), 3, 8, "REVISED"),
        ] {
            assert_eq!(status.to_string(), name);
            assert_eq!(postcard::to_allocvec(&status).unwrap()[0], stored);
            let receipt = receipt(status);
            let receipt_id = receipt.receipt_id;
            let expected = ReceiptRevision {
                receipt_id,
                revision,
            };
            assert_eq!(receipt.revision(), expected);
        }
        let on_risk = ReceiptReturn::OnRisk {
            max_loss: usd(400),
            net_pct: Some(Pct::from_micros(1)),
            credit_captured_pct: Some(Pct::from_micros(2)),
            on_credit_pct: None,
        };
        let names = [figures().returns, on_risk].map(|returns| returns.to_string());
        assert_eq!(names, ["RETURN_ON_PREMIUM", "RETURN_ON_RISK"]);
        is_its_sample(&on_risk, "018090bcfd02000102010400");
    }
}
