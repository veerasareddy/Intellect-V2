//! An alert of the app (17 §1a).

use super::trade::WealthPlan;
use crate::contract::ExposureKey;
use crate::enums::{Environment, closed_enum};
use crate::id::{OrderId, TradeId};
use crate::scope::{AccountRef, InstrumentId, VenueId};
use serde::{Deserialize, Serialize};

closed_enum! {
    AlertSeverity { Info = "INFO", Warning = "WARNING", Critical = "CRITICAL" }
}

/// What an alert is about. One alert is open for each cause and scope.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AlertScope {
    Platform,
    Trade(TradeId),
    Order(OrderId),
    /// A contract in one account.
    Exposure(ExposureKey),
    Instrument(InstrumentId),
    Venue(VenueId),
    Account(AccountRef),
    /// A wealth plan in one environment.
    Plan(WealthPlan, Environment),
}
