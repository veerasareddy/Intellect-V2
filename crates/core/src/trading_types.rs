//! The types of the trading side, without any logic: `trading` decides with them, `adapters` carry
//! them to a venue and back, and the journal stores what they say (06, 08).

mod order;
mod venue;

pub use order::*;
pub use venue::*;

#[cfg(test)]
mod tests {
    use super::*;
    use serde::de::DeserializeOwned;
    use std::fmt::Display;

    /// Reads the value at this position. What the value itself holds is written as ones, which is a
    /// valid content of every one here.
    fn at<T: DeserializeOwned>(position: u8) -> postcard::Result<T> {
        let bytes = [&[position][..], &[1; 40]].concat();
        postcard::take_from_bytes(&bytes).map(|(value, _)| value)
    }

    fn has_positions<T: DeserializeOwned + Display>(name: &str, texts: &str) {
        let mut position = 0;
        for text in texts.split(' ') {
            let value = at::<T>(position).unwrap_or_else(|_| panic!("{name} {position}"));
            assert_eq!(value.to_string(), text, "{name} {position}");
            position += 1;
        }
        let next = at::<T>(position).err();
        assert_eq!(next, Some(postcard::Error::SerdeDeCustom), "{name}");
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
        }
    }
}
