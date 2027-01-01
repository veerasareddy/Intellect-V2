//! The answer to `orders.cancel_all` (19 §4, ADR-0060). It stands beside the types of trades, whose
//! file is longer than ADR-0059 lets grow.
use crate::envelope::{Accepted, ShownReason};
use crate::types::identity::Id;
use intellect_core::id::OrderId;
use serde::Serialize;
use ts_rs::{Config, TS};
/// The answer to `orders.cancel_all`. An empty `left_out` says that it cancelled every order that
/// could still fill.
#[derive(Debug, Serialize, TS)]
pub struct AllCancelled {
    #[serde(flatten)]
    pub accepted: Accepted,
    pub left_out: Vec<LeftOutOrder>,
}
/// An order that could still fill and that Cancel all did not cancel, with the refusal that
/// `orders.cancel` would give for it. The `LeftOut` of `positions.flatten_all` is keyed by the trade.
#[derive(Debug, Serialize, TS)]
pub struct LeftOutOrder {
    pub order_id: Id<OrderId>,
    #[serde(flatten)]
    pub reason: ShownReason,
}
pub(crate) fn declarations(cfg: &Config) -> Vec<String> {
    vec![AllCancelled::decl(cfg), LeftOutOrder::decl(cfg)]
}
#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::id::CommandId;
    use intellect_core::reason::ReasonCode;
    use serde_json::{from_value, json, to_value};
    const ORDER: &str = "019b76da-a87b-7f5a-875c-a9ea93f1ed03";
    /// T-API-033, 19 §4: each order with the code and the words of its refusal, keyed by `order_id`.
    #[test]
    fn t_api_033_cancel_all_names_each_order_it_left_out_with_its_refusal() {
        let evidence = json!({"venue": "ibkr", "state": "SYNCING"});
        let reason = ShownReason::new(ReasonCode::VenueNotReady, evidence.as_object().unwrap());
        let shown = to_value(&reason).unwrap();
        let number = 0x019b_76da_a87b_7f5a_875c_a9ea_93f1_ed03_u128;
        let written = to_value(AllCancelled {
            accepted: Accepted {
                command_id: CommandId::from_bytes(number.to_be_bytes()).unwrap(),
            },
            left_out: vec![LeftOutOrder {
                order_id: from_value(json!(ORDER)).unwrap(),
                reason,
            }],
        });
        let expected = json!({
            "command_id": ORDER,
            "left_out": [{
                "order_id": ORDER,
                "reason_code": shown["reason_code"], "message": shown["message"],
            }],
        });
        assert_eq!(written.unwrap(), expected);
    }
}
