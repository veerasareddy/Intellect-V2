//! What the stored samples of the events share.

use crate::contract::{ContractId, ExposureKey, Holding};
use crate::id::{DecisionId, EventId, OrderId, TradeId};
use crate::num::{CurrencyCode, Money, Px};
use crate::reason::{EvidenceValue, Reason, ReasonCode};
use crate::scope::{AccountRef, ExecKey};
use std::num::NonZeroU32;

/// The ids differ in their last byte, so that a sample shows it when two of them are mixed up.
fn id(last: u8) -> [u8; 16] {
    let mut id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
    id[15] = last;
    id
}

pub fn trade_id() -> TradeId {
    TradeId::from_bytes(id(0x01)).unwrap()
}

pub fn order_id() -> OrderId {
    OrderId::from_bytes(id(0x02)).unwrap()
}

pub fn decision_id() -> DecisionId {
    DecisionId::from_bytes(id(0x03)).unwrap()
}

pub fn event_id() -> EventId {
    EventId::from_bytes(id(0x04)).unwrap()
}

pub fn account() -> AccountRef {
    "sim:paper:SIM1".parse().unwrap()
}

pub fn contract() -> ContractId {
    "SPXW:SPX:20261112:5900:C".parse().unwrap()
}

pub fn exposure() -> ExposureKey {
    ExposureKey {
        account: account(),
        holding: Holding::Contract(contract()),
    }
}

/// The first report of an execution.
pub fn exec(native_exec_id: &str) -> ExecKey {
    ExecKey::new(account(), native_exec_id, NonZeroU32::MIN).unwrap()
}

pub fn reason() -> Reason {
    let value = EvidenceValue::Text("database_integrity".to_owned());
    Reason::new(ReasonCode::HaltedResumeRequired, [("halt_reason", value)])
}

pub fn px(cents: i64) -> Px {
    Px::from_micros(cents * 10_000)
}

pub fn usd(dollars: i128) -> Money {
    Money::from_micros(dollars * 1_000_000, CurrencyCode::Usd)
}
