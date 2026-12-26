//! What the market operations and topics of 19 are asked about. Their messages are in
//! [`crate::types::market`].

use crate::envelope::Refusal;
use intellect_core::contract::{ContractError, ContractId};
use intellect_core::reason::ReasonCode;
use intellect_core::scope::{InstrumentId, ScopeError, UnderlyingId};

/// One that this build does not know is refused with `OUT_OF_SCOPE` (REQ-G-010).
pub fn instrument(symbol: &str) -> Result<InstrumentId, Refusal> {
    symbol.parse().map_err(out_of_scope)
}

/// The same for what has options. The VIX has none here.
pub fn underlying(symbol: &str) -> Result<UnderlyingId, Refusal> {
    UnderlyingId::try_from(instrument(symbol)?).map_err(out_of_scope)
}

/// The contract with this text. One on an underlying outside the scope is refused with
/// `OUT_OF_SCOPE`.
pub fn contract(id: &str) -> Result<ContractId, Refusal> {
    id.parse().map_err(|error| match error {
        ContractError::Scope(error) => out_of_scope(error),
        other => Refusal::invalid_shape("contract_id", &other.to_string()),
    })
}

fn out_of_scope(error: ScopeError) -> Refusal {
    match error {
        ScopeError::OutOfScope { kind, value } => {
            let evidence = [("kind", kind.to_owned()), ("value", value)];
            let evidence = evidence.map(|(name, value)| (name.to_owned(), value.into()));
            Refusal::new(ReasonCode::OutOfScope, evidence.into_iter().collect())
        }
        other => Refusal::invalid_shape("request", &other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn t_g_010_a_symbol_outside_the_closed_set_is_refused() {
        assert_eq!(instrument("VIX").unwrap(), InstrumentId::Vix);
        assert_eq!(underlying("SPX").unwrap(), UnderlyingId::Spx);
        for symbol in ["ES", "spx", "SPXW"] {
            let refusal = json!(instrument(symbol).unwrap_err());
            assert_eq!(json!(underlying(symbol).unwrap_err()), refusal);
            let message = format!(
                "Intellect does not work with the instrument {symbol}. The list is fixed on \
                 purpose. Choose one from the list"
            );
            let expected = json!({
                "reason_code": "OUT_OF_SCOPE",
                "message": message,
                "evidence": {"kind": "instrument", "value": symbol},
            });
            assert_eq!(refusal, expected);
        }
        let refusal = json!(contract("ES:ES:20261112:5900:C").unwrap_err());
        assert_eq!(refusal["reason_code"], "OUT_OF_SCOPE");
        let evidence = json!({"kind": "underlying", "value": "ES"});
        assert_eq!(refusal["evidence"], evidence);
        let refusal = json!(underlying("VIX").unwrap_err());
        assert_eq!(refusal["reason_code"], "OUT_OF_SCOPE");
        let evidence = json!({"kind": "underlying", "value": "VIX"});
        assert_eq!(refusal["evidence"], evidence);
    }

    #[test]
    fn a_text_that_is_no_contract_says_what_is_wrong() {
        let id = "SPXW:SPX:20261112:5900:C";
        assert_eq!(contract(id).unwrap().to_string(), id);
        for (text, problem) in [
            ("SPX", "the contract is not CLASS:UNDERLYING:"),
            ("SPXW:SPX:20261112:5900.0:C", "the strike is "),
        ] {
            let refusal = json!(contract(text).unwrap_err());
            assert_eq!(refusal["reason_code"], "INVALID_SHAPE");
            assert_eq!(refusal["evidence"]["field"], "contract_id");
            let found = refusal["evidence"]["problem"].as_str().unwrap();
            assert!(found.starts_with(problem), "{found}");
        }
    }
}
