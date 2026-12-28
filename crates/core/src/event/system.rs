//! What the journal keeps about the platform itself: its modes, its venues, the values of the
//! configuration that took effect, its alerts and its builds (10 §2 to §3a, 16, 17 §1a, 25 §5).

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
    GoLive {
        manual_route: ManualRoute,
    },
    /// The first run ended without a paper account: paper Dry Run is on, and the paper manual route
    /// is the simulator.
    NoPaperAccount,
    DryRun {
        environment: Environment,
        on: bool,
    },
    ManualRoute {
        environment: Environment,
        route: ManualRoute,
    },
    /// The environment in force from here on.
    Environment(Environment),
    KillSwitch {
        engaged: bool,
    },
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
    /// A start found a log of the database that SQLite cannot read whole (10 §4, ADR-0056). It sets
    /// the HALTED latch with the cause `database_integrity`.
    LogSetAside {
        /// The name of the copy beside the database. `None`: the log could not be put aside.
        file: Option<String>,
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

/// The installed build changed (10 §3a).
///
/// The journal stores the position in this list, so a new case goes at its end.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpdateStateChanged {
    /// The first start of this build on this database, after the checks of 08 §Update by hand.
    /// `build` is its version and its commit.
    Installed { build: String },
}

impl UpdateStateChanged {
    /// The key of the record that this build is installed: the SHA-256 of the text `INSTALLED`, one
    /// space and the build. So a database holds one for each build.
    pub fn installed_key(build: &str) -> IdempotencyKey {
        IdempotencyKey::of(format!("INSTALLED {build}").as_bytes())
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::enums::{Side, WealthPlan};
    use crate::event::Event;
    use crate::event::samples::{account, contract, event_id, exposure, order_id, trade_id};
    use crate::num::Qty;
    use crate::scope::InstrumentId;
    use crate::stored::is_its_sample;
    use crate::trading_types::{OrderAtStop, OrderState, StopProtection, UnknownCause};
    use std::num::NonZeroU32;

    const BUILD: &str = "2.1.0 0123abc";

    fn activated() -> ConfigFieldsActivated {
        let fields = [("ladder.rung_interval_ms", 300), ("backups.keep", 2)];
        ConfigFieldsActivated {
            fields: fields
                .map(|(field, version)| (field.to_owned(), version))
                .into(),
        }
    }

    /// One of each case, in the order of their permanent positions.
    fn modes() -> Vec<(ModeChanged, &'static str)> {
        let stop = ModeChanged::PlannedStop {
            positions: vec![PositionAtStop {
                position: exposure(),
                qty: Qty::new(10),
                simulated: false,
                protection: StopProtection::ExitRuns,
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
        };
        let manual_route = ManualRoute::Account;
        let dry_run = ModeChanged::DryRun {
            environment: Environment::Live,
            on: false,
        };
        let route = ModeChanged::ManualRoute {
            environment: Environment::Paper,
            route: ManualRoute::Sim,
        };
        let last_record = TsNs(1_000_000_000);
        vec![
            (ModeChanged::StartSafe, "00"),
            (ModeChanged::GoLive { manual_route }, "0100"),
            (ModeChanged::NoPaperAccount, "02"),
            (dry_run, "030100"),
            (route, "040001"),
            (ModeChanged::Environment(Environment::Live), "0501"),
            (ModeChanged::KillSwitch { engaged: true }, "0601"),
            (ModeChanged::Halted(HaltCause::EngineHeartbeatAge), "0702"),
            (ModeChanged::Resume, "08"),
            (
                stop,
                "09010e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a353930\
                 303a4314000201019b76daa87b7f5a875ca9ea93f1ed020e73696d3a70617065723a53494d311853\
                 5058573a5350583a32303236313131323a353930303a430005010b0203",
            ),
            (
                ModeChanged::UnplannedStopFound { last_record },
                "0a80a8d6b907",
            ),
            (
                ModeChanged::LogSetAside {
                    file: Some("intellect-log_set-aside_2026-12-26T14-54-03.123456789Z".to_owned()),
                },
                "0b0136696e74656c6c6563742d6c6f675f7365742d61736964655f323032362d\
                 31322d32365431342d35342d30332e3132333435363738395a",
            ),
            (ModeChanged::LogSetAside { file: None }, "0b00"),
        ]
    }

    pub fn samples() -> Vec<(Event, &'static str)> {
        let alert_id = event_id();
        let alert = AlertIntentCreated {
            alert_id,
            key: "order.rejected.v1".to_owned(),
            cause: "VENUE".to_owned(),
            scope: AlertScope::Order(order_id()),
            severity: AlertSeverity::Warning,
            text: "Rejected".to_owned(),
            first_ts: TsNs(1_000_000_000),
            last_ts: TsNs(2_000_000_000),
            times: 3,
            last_event_id: EventId::from_bytes(*trade_id().as_bytes()).unwrap(),
            acknowledged_ts: Some(TsNs(1_500_000_000)),
        };
        let venue = |state| {
            let venue = VenueId::Sim;
            Event::VenueStateChanged(VenueStateChanged { venue, state })
        };
        let refused = VenueState::Disconnected {
            sign_in_refused: true,
        };
        let mut all: Vec<_> = modes()
            .into_iter()
            .map(|(mode, bytes)| (Event::ModeChanged(mode), bytes))
            .collect();
        all.extend([
            (
                Event::AlertIntentCreated(alert),
                "019b76daa87b7f5a875ca9ea93f1ed04116f726465722e72656a65637465642e76310556454e5545\
                 02019b76daa87b7f5a875ca9ea93f1ed02010852656a656374656480a8d6b90780d0acf30e03019b\
                 76daa87b7f5a875ca9ea93f1ed010180bcc1960b",
            ),
            (venue(refused), "020001"),
            (venue(VenueState::Ready), "0205"),
            (
                Event::ConfigFieldsActivated(activated()),
                "020c6261636b7570732e6b65657002176c61646465722e72756e675f696e74657276616c5f6d73ac\
                 02",
            ),
            (
                Event::AlertClosed(AlertClosed { alert_id }),
                "019b76daa87b7f5a875ca9ea93f1ed04",
            ),
            (
                Event::AlertAcknowledged(AlertAcknowledged { alert_id }),
                "019b76daa87b7f5a875ca9ea93f1ed04",
            ),
            (
                Event::UpdateStateChanged(UpdateStateChanged::Installed {
                    build: BUILD.to_owned(),
                }),
                "000d322e312e302030313233616263",
            ),
        ]);
        all
    }

    #[test]
    fn the_scope_of_an_alert_keeps_its_position() {
        for (scope, bytes) in [
            (AlertScope::Platform, "00"),
            (
                AlertScope::Trade(trade_id()),
                "01019b76daa87b7f5a875ca9ea93f1ed01",
            ),
            (
                AlertScope::Order(order_id()),
                "02019b76daa87b7f5a875ca9ea93f1ed02",
            ),
            (
                AlertScope::Exposure(exposure()),
                "030e73696d3a70617065723a53494d310018535058573a5350583a32303236313131323a35393030\
                 3a43",
            ),
            (AlertScope::Instrument(InstrumentId::Vix), "0403"),
            (AlertScope::Venue(VenueId::Tastytrade), "0501"),
            (
                AlertScope::Account(account()),
                "060e73696d3a70617065723a53494d31",
            ),
            (
                AlertScope::Plan(WealthPlan::Wm2320k, Environment::Paper),
                "070400",
            ),
        ] {
            is_its_sample(&scope, bytes);
        }
    }

    #[test]
    fn the_key_of_an_activation_is_the_hash_of_its_fields_in_their_order() {
        // Computed outside this program, over `backups.keep 2` and `ladder.rung_interval_ms 300`,
        // each with a line feed.
        let key = "91176ec42fed91b93d494e66b5219dce2b050c2c77220740e1047c9dd9f1c17a";
        assert_eq!(activated().key().to_string(), key);
    }

    #[test]
    fn the_key_of_an_installed_build_is_the_hash_of_its_name() {
        // Computed outside this program, over `INSTALLED 2.1.0 0123abc`.
        let key = "97bd4ab7f4c142c1153cc1e4feedb1aaafdcb6eb114bfb37b2aded7467a7cf6d";
        assert_eq!(UpdateStateChanged::installed_key(BUILD).to_string(), key);
    }
}
