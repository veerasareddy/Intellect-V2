//! What the journal keeps about the platform itself: its modes, its venues, the values of the
//! configuration that took effect, and its alerts (10 §2 to §3a, 16, 17 §1a).

use crate::enums::Environment;
use crate::id::{EventId, IdempotencyKey};
use crate::scope::VenueId;
use crate::time::TsNs;
use crate::trading_types::{
    AlertScope, AlertSeverity, HaltCause, ManualRoute, OpenOrderAtStop, PositionAtStop, VenueState,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A mode of the platform was changed, by the owner or by the engine. The platform mode itself is
/// worked out and never stored.
///
/// The journal stores the position in this list, so a new case goes at its end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModeChanged {
    /// A start with a live account: live Dry Run is on, and the live manual route is the simulator.
    StartSafe,
    /// Live Dry Run is off until the next start.
    GoLive { manual_route: ManualRoute },
    /// The first run ended without a paper account: paper Dry Run is on, and the paper manual route
    /// is the simulator.
    NoPaperAccount,
    DryRun { environment: Environment, on: bool },
    ManualRoute {
        environment: Environment,
        route: ManualRoute,
    },
    /// The environment in force from here on.
    Environment(Environment),
    KillSwitch { engaged: bool },
    /// The latch that only `Resume` releases, also after a restart.
    Halted(HaltCause),
    Resume,
    /// The mark of the planned stop: the last record that a run writes (ADR-0044).
    PlannedStop {
        positions: Vec<PositionAtStop>,
        orders: Vec<OpenOrderAtStop>,
    },
    /// The run before this one ended without its mark.
    UnplannedStopFound {
        /// The time of its last record.
        last_record: TsNs,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VenueStateChanged {
    pub venue: VenueId,
    pub state: VenueState,
}

/// Values of the configuration that waited took effect (10 §3a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigFieldsActivated {
    /// The version that holds the value of each field, by the id of the field.
    pub fields: BTreeMap<String, u64>,
}

impl ConfigFieldsActivated {
    /// The key of the record: the SHA-256 of one line for each field, in the order of their ids.
    /// A line is the id, one space, the version in decimal and a line feed. An id has no space, so
    /// no two lists have the same bytes.
    pub fn key(&self) -> IdempotencyKey {
        let lines = self.fields.iter();
        let lines: String = lines
            .map(|(field, version)| format!("{field} {version}\n"))
            .collect();
        IdempotencyKey::of(lines.as_bytes())
    }
}

/// An alert opened, or was raised again: its whole row as it is now (17 §1a).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertIntentCreated {
    /// The id of the first record of the alert, which all later ones name.
    pub alert_id: EventId,
    /// The canonical key of 17 §8.
    pub key: String,
    /// With the key and the scope it says whether an alert is raised again or another one opens.
    pub cause: String,
    pub scope: AlertScope,
    pub severity: AlertSeverity,
    pub text: String,
    pub first_ts: TsNs,
    pub last_ts: TsNs,
    pub times: u32,
    /// The event that raised it last.
    pub last_event_id: EventId,
    /// `None` while the owner has not seen it, also when it waits for the owner again.
    pub acknowledged_ts: Option<TsNs>,
}

/// The cause of the alert is gone. A critical one still waits for the owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertClosed {
    pub alert_id: EventId,
}

/// The owner has seen the alert.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertAcknowledged {
    pub alert_id: EventId,
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::enums::Side;
    use crate::event::Event;
    use crate::event::samples::{account, contract, event_id, exposure, order_id, trade_id};
    use crate::num::Qty;
    use crate::scope::InstrumentId;
    use crate::trading_types::{
        OrderAtStop, OrderState, StopProtection, UnknownCause, WealthPlan,
    };
    use std::num::NonZeroU32;

    fn activated() -> ConfigFieldsActivated {
        let fields = [("ladder.rung_interval_ms", 300), ("backups.keep", 2)];
        ConfigFieldsActivated {
            fields: fields.map(|(field, version)| (field.to_owned(), version)).into(),
        }
    }

    fn modes() -> Vec<ModeChanged> {
        vec![
            ModeChanged::StartSafe,
            ModeChanged::GoLive {
                manual_route: ManualRoute::Account,
            },
            ModeChanged::NoPaperAccount,
            ModeChanged::DryRun {
                environment: Environment::Live,
                on: true,
            },
            ModeChanged::ManualRoute {
                environment: Environment::Paper,
                route: ManualRoute::Sim,
            },
            ModeChanged::Environment(Environment::Live),
            ModeChanged::KillSwitch { engaged: true },
            ModeChanged::Halted(HaltCause::EngineHeartbeatAge),
            ModeChanged::Resume,
            ModeChanged::PlannedStop {
                positions: vec![PositionAtStop {
                    position: exposure(),
                    qty: Qty::new(10),
                    simulated: true,
                    protection: StopProtection::WithEngine,
                }],
                orders: vec![OpenOrderAtStop {
                    order_id: order_id(),
                    account: account(),
                    contract: contract(),
                    side: Side::Buy,
                    open_qty: NonZeroU32::new(5).unwrap(),
                    simulated: true,
                    state: OrderState::Unknown(UnknownCause::Restarted),
                    at_stop: OrderAtStop::MayFill,
                }],
            },
            ModeChanged::UnplannedStopFound {
                last_record: TsNs(1_000_000_000),
            },
        ]
    }

    fn scopes() -> Vec<AlertScope> {
        vec![
            AlertScope::Platform,
            AlertScope::Trade(trade_id()),
            AlertScope::Order(order_id()),
            AlertScope::Exposure(exposure()),
            AlertScope::Instrument(InstrumentId::Vix),
            AlertScope::Venue(VenueId::Tastytrade),
            AlertScope::Account(account()),
            AlertScope::Plan(WealthPlan::Wm2320k, Environment::Paper),
        ]
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let alert_id = event_id();
        let alert = |scope| {
            Event::AlertIntentCreated(AlertIntentCreated {
                alert_id,
                key: "order.rejected.v1".to_owned(),
                cause: "VENUE".to_owned(),
                scope,
                severity: AlertSeverity::Warning,
                text: "Rejected".to_owned(),
                first_ts: TsNs(1_000_000_000),
                last_ts: TsNs(2_000_000_000),
                times: 3,
                last_event_id: alert_id,
                acknowledged_ts: Some(TsNs(1_500_000_000)),
            })
        };
        let venue = |state| {
            let venue = VenueId::Sim;
            Event::VenueStateChanged(VenueStateChanged { venue, state })
        };
        let modes = modes().into_iter().map(Event::ModeChanged);
        let mut all: Vec<_> = modes.zip([""; 11]).collect();
        all.extend(scopes().into_iter().map(alert).zip([""; 8]));
        all.extend([
            (
                venue(VenueState::Disconnected {
                    sign_in_refused: true,
                }),
                "",
            ),
            (venue(VenueState::Ready), ""),
            (Event::ConfigFieldsActivated(activated()), ""),
            (Event::AlertClosed(AlertClosed { alert_id }), ""),
            (Event::AlertAcknowledged(AlertAcknowledged { alert_id }), ""),
        ]);
        all
    }

    #[test]
    fn the_key_of_an_activation_is_the_hash_of_its_fields_in_their_order() {
        // Computed outside this program, over `backups.keep 2` and `ladder.rung_interval_ms 300`,
        // each with a line feed.
        let key = "91176ec42fed91b93d494e66b5219dce2b050c2c77220740e1047c9dd9f1c17a";
        assert_eq!(activated().key().to_string(), key);
    }
}
