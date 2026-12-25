//! The types of the trading side, without any logic: `trading` decides with them, `adapters` carry
//! them to a venue and back, and the journal stores what they say (06, 08).

mod alert;
mod ledger;
mod mode;
mod order;
mod protection;
mod trade;
mod venue;

pub use alert::*;
pub use ledger::*;
pub use mode::*;
pub use order::*;
pub use protection::*;
pub use trade::*;
pub use venue::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use std::fmt::Display;

    /// Reads the value at this position. What the value itself holds is written as ones, as zeros
    /// or as an id. One of them is a valid content of every value here.
    fn at<T: DeserializeOwned>(position: u8) -> Option<T> {
        let id = 0x019b76da_a87b_7f5a_875c_a9ea93f1edc5_u128.to_be_bytes();
        let contents = [[1; 16], [0; 16], id];
        contents.iter().find_map(|content| {
            let bytes = [&[position][..], content, &[1; 24]].concat();
            let (value, _) = postcard::take_from_bytes(&bytes).ok()?;
            Some(value)
        })
    }

    fn has_positions<T: DeserializeOwned + Display>(name: &str, texts: &str) {
        let mut position = 0;
        for text in texts.split(' ') {
            let value = at::<T>(position).unwrap_or_else(|| panic!("{name} {position}"));
            assert_eq!(value.to_string(), text, "{name} {position}");
            position += 1;
        }
        assert!(at::<T>(position).is_none(), "{name} has a further value");
    }

    // A line of this list is permanent: a value is only ever added at its end. A changed or a moved
    // one would give every stored record another meaning.
    #[test]
    fn every_closed_enum_of_the_trading_side_keeps_its_positions() {
        macro_rules! check {
            ($($name:ident: $texts:literal;)+) => {$(
                has_positions::<$name>(stringify!($name), $texts);
            )+};
        }
        check! {
            TimeInForce: "DAY";
            OrderMark: "FILL_PROTECTION SHIELD_REPRICE SOFT_STOP TIME_STOP_PROFIT_LOCK \
                EXTENSION_LOSS HARD_STOP MAX_HOLD STALE_SELL_RESCUE LIQUIDATION_WINDOW \
                OWNER_MODIFY OWNER_FLATTEN OWNER_LIMIT_EXIT";
            RejectClass: "TEMPORARY PERMANENT UNCLASSIFIED";
            UnknownCause: "SUBMIT_UNANSWERED POSSIBLY_SENT RESTARTED NOT_FOUND CANCEL_UNANSWERED \
                CHANGE_UNANSWERED EXECUTIONS_MISSING";
            OrderState: "CREATED NOT_SENT SUBMITTING ACKED PARTIAL FILLED REJECTED CANCEL_PENDING \
                CANCELLED REPLACE_PENDING EXPIRED UNKNOWN UNKNOWN_OWNER_ACKNOWLEDGED \
                OFF_PLATFORM_RESOLVED NOT_ACCEPTED";
            ReplaceMode: "ATOMIC_AMEND BROKER_CANCEL_REPLACE CANCEL_THEN_PLACE";
            OrderLookup: "BY_HOST_ID BY_CLIENT_REF BY_NATIVE_ID HISTORY_ONLY NONE";
            OrderClass: "ENTRY TARGET STOP_LADDER OWNER_EXIT SPREAD_COMBINATION LEG_BUY_BACK";
            ReportSource: "QUERY STREAM";
            TradeState: "PLANNED ENTRY_WORKING OPEN EXITING FLAT_ENTRY_WORKING FLAT_PENDING_FINAL \
                EXPIRY_PENDING_SETTLEMENT CLOSED_FINAL ABANDONED";
            ProtectionState: "NONE OBLIGATED PLACING COVERED GAP REPLACING OVERLAP_DETECTED \
                SLOW_RETRY CANNOT_PLACE EXIT_MODE";
            StopExit: "HARD_STOP MAX_HOLD STALE_SELL_RESCUE LIQUIDATION_WINDOW";
            ShieldState: "ARMED TIME_STOP_GREEN TIME_STOP_RED EXTENDED SOFT_STOP_DONE \
                EXTENSION_LOSS_DONE EXITING";
            StopPriceSource: "FRESH_BID MARK STALE_BID";
            WorkingState: "ACKED PARTIAL CANCEL_PENDING";
            CancelCause: "OWNER OWNER_TAKES_OVER ENTRY_TIMEOUT KILL_SWITCH TRADE_WINDOW_CLOSED \
                PLATFORM_STOPPING STRATEGY_NOT_ACTIVE ENTRY_REMAINDER REPLACEMENT STOP_LADDER \
                EXCESS_RULE CAME_BACK";
            SettlementSource: "BROKER_REPORT OFFICIAL_CLOSE";
            ManualRoute: "ACCOUNT SIM";
            HaltCause: "journal_append_failures database_integrity engine_heartbeat_age \
                ledger_unbalanced_entries";
            VenueState: "DISCONNECTED CONNECTING AUTHENTICATED SYNCING PROTECTION_SWEEP READY \
                DEGRADED DOWN";
            StopProtection: "AT_BROKER WITH_ENGINE EXIT_RUNS LEG_EXPOSED AWAITS_SETTLEMENT NONE";
            OrderAtStop: "CANCELLED STAYS ENDS MAY_FILL";
            AlertSeverity: "INFO WARNING CRITICAL";
        }
    }
}
