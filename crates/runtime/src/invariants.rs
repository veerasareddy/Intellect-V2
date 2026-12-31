//! The invariants of 20 that have a source in this build: what each is measured against, and what a
//! value means. Nothing here repairs, blocks or halts anything; `health` measures and tells.

use api::types::system::{InvariantReading, Measured, SafetyScope};
use api::types::text::{Masked, Word};
use intellect_core::contract::ExposureKey;
use intellect_core::enums::InvariantTier::{self, Halt, Heal, Report, Scope};
use intellect_core::num::{CurrencyCode, Money};
use storage::read::{Broken, Fault};
use trading::alert_policy::{Checked, Raise, of_a_check};

/// A row of the table of 20. The texts are those of the table.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Invariant {
    pub name: &'static str,
    pub tier: InvariantTier,
    pub target: &'static str,
    pub warning: Option<&'static str>,
    pub critical: &'static str,
    /// The values from which on it is a warning, and critical.
    limits: (Option<u64>, u64),
    unit: Unit,
    /// How the owner is told. `None`: a record of the breach tells it, or the halt does, or 17 §8
    /// has no key for it. Then it stands in Diagnostics only.
    alert: Option<(Checked, &'static str)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Count,
    /// The value is in microseconds.
    Millis,
    /// The value is in millionths of a dollar.
    Dollars,
}

impl Unit {
    fn show(self, value: u64) -> String {
        match self {
            Self::Count => value.to_string(),
            Self::Millis => format!("{}.{:03} ms", value / 1_000, value % 1_000),
            Self::Dollars => {
                format!(
                    "${}",
                    Money::from_micros(value.into(), CurrencyCode::Usd).amount_text()
                )
            }
        }
    }
}

/// A row whose value is a count: healthy at zero.
const fn count(
    name: &'static str,
    tier: InvariantTier,
    warning: Option<&'static str>,
    critical: &'static str,
    limits: (Option<u64>, u64),
) -> Invariant {
    Invariant {
        name,
        tier,
        target: "0",
        warning,
        critical,
        limits,
        unit: Unit::Count,
        alert: None,
    }
}

const fn slow(
    name: &'static str,
    target: &'static str,
    (warning, critical): (&'static str, &'static str),
    (warns, fails): (u64, u64),
    alert: Option<(Checked, &'static str)>,
) -> Invariant {
    Invariant {
        name,
        tier: InvariantTier::Report,
        target,
        warning: Some(warning),
        critical,
        limits: (Some(warns), fails),
        unit: Unit::Millis,
        alert,
    }
}

const fn told(of: Invariant, checked: Checked, found: &'static str) -> Invariant {
    Invariant {
        alert: Some((checked, found)),
        ..of
    }
}

pub(crate) const JOURNAL: Invariant =
    count("journal_append_failures", Halt, None, "≥ 1", (None, 1));
pub(crate) const DATABASE: Invariant = Invariant {
    target: "ok",
    ..count("database_integrity", Halt, None, "fail", (None, 1))
};
pub(crate) const UNBALANCED: Invariant =
    count("ledger_unbalanced_entries", Halt, None, "≥ 1", (None, 1));
pub(crate) const OVER_COVERAGE: Invariant = count(
    "protection_over_coverage",
    Scope,
    None,
    "≥ 1 key",
    (None, 1),
);
pub(crate) const UNKNOWN_ORDERS: Invariant =
    count("unknown_orders", Scope, Some("1"), "≥ 3", (Some(1), 3));
pub(crate) const LATE_FILLS: Invariant =
    count("late_fill_watches", Report, Some("1"), "≥ 3", (Some(1), 3));
pub(crate) const OVERSOLD: Invariant = told(
    count("oversell_events", Scope, None, "≥ 1", (None, 1)),
    Checked::Books,
    "The books of Intellect hold less than nothing of an option that is only ever bought",
);
pub(crate) const MISMATCHES: Invariant = count(
    "reconcile_mismatches",
    Scope,
    Some("1"),
    "≥ 3",
    (Some(1), 3),
);
pub(crate) const SELLS_OVER_LONG: Invariant = count(
    "executable_sell_over_long",
    Scope,
    None,
    "≥ 1 allocation",
    (None, 1),
);
/// The net tells the owner itself, and only when nothing else has (13 §6).
pub(crate) const WITHOUT_COVER: Invariant = Invariant {
    unit: Unit::Millis,
    ..count(
        "unprotected_exposure_seconds_over_budget",
        Scope,
        Some("> 0"),
        "> 2 s on any key",
        (Some(1), 2_000_001),
    )
};
pub(crate) const REPLACE_GAP: Invariant = slow(
    "replace_gap_ms_max",
    "< 2,000",
    ("1,000", "2,000"),
    (1_000_000, 2_000_000),
    None,
);
pub(crate) const ALLOCATIONS: Invariant = told(
    count(
        "allocation_ledger_mismatch",
        Scope,
        None,
        "≥ 1 key",
        (None, 1),
    ),
    Checked::Books,
    "The books of Intellect do not agree with themselves: what a trade holds is not what its \
     purchases and sales give, or its result is not its proceeds less its fees",
);
pub(crate) const BOOKED_TWICE: Invariant = told(
    count("fill_booked_twice", Scope, None, "≥ 1 key", (None, 1)),
    Checked::Books,
    "The books of Intellect count one fill more than once in a trade, so its quantity and its \
     result can be wrong",
);
pub(crate) const OVER_CAPITAL: Invariant = told(
    Invariant {
        unit: Unit::Dollars,
        ..count(
            "risk_committed_over_capital",
            Scope,
            None,
            "> $0",
            (None, 1),
        )
    },
    Checked::Books,
    "What is open and ordered can lose more than your risk capital, or nobody can say how much it \
     can lose. No new trade is approved while that is so",
);
pub(crate) const STALE_FEEDS: Invariant = count(
    "feed_stale_instruments",
    Heal,
    Some("1"),
    "≥ 2",
    (Some(1), 2),
);
pub(crate) const BACKLOG: Invariant = Invariant {
    target: "< 10",
    ..count(
        "alert_critical_backlog",
        Report,
        Some("10"),
        "50",
        (Some(10), 50),
    )
};
pub(crate) const FILL_TO_PROTECTION: Invariant = slow(
    "fill_to_protection_p999",
    "≤ 35 ms",
    ("20 ms", "35 ms"),
    (20_000, 35_000),
    Some((
        Checked::Pace,
        "The sell order that protects a fill takes longer to leave than it should",
    )),
);
pub(crate) const SIGNAL_TO_HANDOFF: Invariant = slow(
    "signal_to_handoff_p999",
    "≤ 35 ms",
    ("20 ms", "35 ms"),
    (20_000, 35_000),
    Some((
        Checked::Pace,
        "The order of a new trade takes longer to leave than it should",
    )),
);
pub(crate) const COMMIT: Invariant = slow(
    "journal_commit_p999_ms",
    "< 10",
    ("10", "25"),
    (10_000, 25_000),
    Some((
        Checked::Journal,
        "Storing a record takes longer than it should",
    )),
);
/// The less is free, the worse, so `health/disk` judges the value by the limits of the table and not
/// by `limits` (25 §9).
pub(crate) const DISK: Invariant = Invariant {
    target: "> 2,048",
    ..count("disk_free_mb", Scope, Some("2,048"), "512", (None, 1))
};
/// Nothing in this build can measure it: the clock of somebody else needs the network. So it has no
/// value, and it is never called healthy.
pub(crate) const CLOCK: Invariant = Invariant {
    target: "< 100",
    ..count(
        "clock_drift_ms",
        Report,
        Some("100"),
        "1,000",
        (Some(100), 1_000),
    )
};

/// What the tables say (`Reader::faults`).
const OF_THE_TABLES: [(Broken, &Invariant); 8] = [
    (Broken::UnbalancedEntry, &UNBALANCED),
    (Broken::SellOverLong, &SELLS_OVER_LONG),
    (Broken::OverCoverage, &OVER_COVERAGE),
    (Broken::UnknownOrder, &UNKNOWN_ORDERS),
    (Broken::Oversold, &OVERSOLD),
    (Broken::NotReconciled, &MISMATCHES),
    (Broken::AllocationMismatch, &ALLOCATIONS),
    (Broken::BookedTwice, &BOOKED_TWICE),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Level {
    OnTarget,
    Warning,
    Critical,
    /// Nothing has given it a value yet, or nothing in this build can. No fault, and not healthy.
    NotYet,
    /// Its source failed. That is a fault (20).
    Failed,
}

/// What was measured of an invariant in one scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Found {
    pub of: &'static Invariant,
    /// `None`: on the whole platform.
    pub exposure: Option<ExposureKey>,
    pub level: Level,
    value: u64,
}

impl Invariant {
    pub(crate) fn level(&self, value: u64) -> Level {
        let (warns, fails) = self.limits;
        if value >= fails {
            Level::Critical
        } else if warns.is_some_and(|from| value >= from) {
            Level::Warning
        } else {
            Level::OnTarget
        }
    }

    pub(crate) fn found(&'static self, value: u64) -> Found {
        Found {
            of: self,
            exposure: None,
            level: self.level(value),
            value,
        }
    }

    /// A value whose level was judged elsewhere.
    pub(crate) fn found_at(&'static self, level: Level, value: u64) -> Found {
        Found {
            level,
            ..self.found(value)
        }
    }
    pub(crate) fn without_value(&'static self, level: Level) -> Found {
        Found {
            of: self,
            exposure: None,
            level,
            value: 0,
        }
    }
}

/// One reading for each contract in which a rule is broken. How bad that is goes by all of them
/// together. `None`: the tables could not be read.
pub(crate) fn of_the_tables(faults: Option<&[Fault]>) -> Vec<Found> {
    let of_one = |(broken, of): (Broken, &'static Invariant)| {
        let Some(faults) = faults else {
            return vec![of.without_value(Level::Failed)];
        };
        let own: Vec<_> = faults.iter().filter(|it| it.broken == broken).collect();
        let all = own
            .iter()
            .fold(0, |sum: u64, it| sum.saturating_add(it.count));
        if own.is_empty() {
            return vec![of.found(0)];
        }
        let found = own.iter().map(|it| Found {
            exposure: it.exposure.clone(),
            value: it.count,
            ..Found {
                level: of.level(all),
                ..of.found(0)
            }
        });
        found.collect()
    };
    OF_THE_TABLES.into_iter().flat_map(of_one).collect()
}

impl Found {
    pub(crate) fn is_breached(&self) -> bool {
        matches!(self.level, Level::Warning | Level::Critical | Level::Failed)
    }

    /// The state for the inbox, when the owner is told of this one here.
    pub(crate) fn alert(&self) -> Option<Raise> {
        let (checked, found) = self.of.alert?;
        let weight = match self.level {
            Level::OnTarget | Level::NotYet => return None,
            Level::Warning => 1,
            Level::Critical | Level::Failed => 2,
        };
        let text = match self.level {
            Level::Failed => {
                let what = "A check of Intellect could not be done, so it counts as failed";
                format!("{what}. It looks for this: {found}")
            }
            _ => found.to_owned(),
        };
        let exposure = self.exposure.as_ref();
        Some(of_a_check(checked, self.of.name, exposure, &text, weight))
    }

    pub(crate) fn reading(&self) -> InvariantReading {
        let Self { of, value, .. } = self;
        let shown = || match (of.name == DATABASE.name, *value) {
            (true, 0) => "ok".to_owned(),
            (true, _) => "fail".to_owned(),
            _ => of.unit.show(*value),
        };
        let exposure = self.exposure.clone();
        InvariantReading {
            invariant: of.name.to_owned(),
            scope: exposure.map_or(SafetyScope::Platform, |it| {
                SafetyScope::Exposure(Masked(it))
            }),
            tier: Word(of.tier),
            target: of.target.to_owned(),
            warning: of.warning.map(str::to_owned),
            critical: of.critical.to_owned(),
            reading: match self.level {
                Level::OnTarget => Measured::OnTarget(shown()),
                Level::Warning => Measured::Warning(shown()),
                Level::Critical => Measured::Critical(shown()),
                Level::NotYet | Level::Failed => Measured::NotMeasured,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use intellect_core::contract::Holding;
    use serde_json::{json, to_value};

    const SPEC: &str = include_str!("../../../docs/spec/quality/20-invariants.md");

    const ALL: [&Invariant; 21] = [
        &WITHOUT_COVER,
        &JOURNAL,
        &DATABASE,
        &UNBALANCED,
        &OVER_COVERAGE,
        &UNKNOWN_ORDERS,
        &LATE_FILLS,
        &OVERSOLD,
        &MISMATCHES,
        &SELLS_OVER_LONG,
        &REPLACE_GAP,
        &ALLOCATIONS,
        &BOOKED_TWICE,
        &OVER_CAPITAL,
        &STALE_FEEDS,
        &BACKLOG,
        &FILL_TO_PROTECTION,
        &SIGNAL_TO_HANDOFF,
        &COMMIT,
        &DISK,
        &CLOCK,
    ];

    #[test]
    fn req_a_022_each_invariant_has_the_one_tier_and_the_limits_of_the_table() {
        for of in ALL {
            let row = format!("| `{}` |", of.name);
            let rows: Vec<_> = SPEC.lines().filter(|line| line.starts_with(&row)).collect();
            let [row] = rows[..] else {
                panic!("{} has {} rows", of.name, rows.len());
            };
            let cells: Vec<_> = row.split(" | ").collect();
            assert_eq!(cells[1], of.target, "{}", of.name);
            assert_eq!(cells[2], of.warning.unwrap_or("—"), "{}", of.name);
            assert!(cells[3].starts_with(of.critical), "{}", of.name);
            let tier = to_value(Word(of.tier)).unwrap();
            let is_one = cells[4].starts_with(tier.as_str().unwrap());
            assert!(is_one, "{}: {}", of.name, cells[4]);
            // A halt is said by the halt itself.
            assert!(of.tier != Halt || of.alert.is_none(), "{}", of.name);
        }
        let halts = ALL.iter().filter(|of| of.tier == Halt).map(|of| of.name);
        for name in halts {
            let four = SPEC.split_once("Only these four may be HALT:").unwrap().1;
            let four = four.split_once("\n\n").unwrap().0;
            assert!(four.contains(&format!("`{name}`")), "{name}");
        }
    }

    #[test]
    fn a_value_at_its_limit_has_reached_it() {
        let levels = |of: &Invariant, values: &[u64]| -> Vec<_> {
            values.iter().map(|value| of.level(*value)).collect()
        };
        use Level::{Critical, OnTarget, Warning};
        assert_eq!(levels(&BOOKED_TWICE, &[0, 1]), [OnTarget, Critical]);
        let unknown = levels(&UNKNOWN_ORDERS, &[0, 1, 2, 3]);
        assert_eq!(unknown, [OnTarget, Warning, Warning, Critical]);
        let commit = levels(&COMMIT, &[9_999, 10_000, 24_999, 25_000]);
        assert_eq!(commit, [OnTarget, Warning, Warning, Critical]);
        let backlog = levels(&BACKLOG, &[9, 10, 49, 50]);
        assert_eq!(backlog, [OnTarget, Warning, Warning, Critical]);
    }

    fn exposure(strike: u32) -> ExposureKey {
        let contract = format!("SPXW:SPX:20261112:{strike}:C");
        ExposureKey {
            account: "sim:paper:SIM1".parse().unwrap(),
            holding: Holding::Contract(contract.parse().unwrap()),
        }
    }

    fn fault(broken: Broken, strike: u32, count: u64) -> Fault {
        Fault {
            broken,
            exposure: Some(exposure(strike)),
            count,
        }
    }

    #[test]
    fn a_broken_rule_is_named_for_each_contract_and_weighs_by_all_of_them() {
        let faults = [
            fault(Broken::UnknownOrder, 6000, 1),
            fault(Broken::UnknownOrder, 6010, 2),
            fault(Broken::BookedTwice, 6000, 1),
        ];
        let found = of_the_tables(Some(&faults));
        assert_eq!(found.len(), OF_THE_TABLES.len() + 1);
        let breached: Vec<_> = found.iter().filter(|it| it.is_breached()).collect();
        let named = breached.iter().map(|it| (it.of.name, it.value, it.level));
        assert_eq!(
            named.collect::<Vec<_>>(),
            [
                ("unknown_orders", 1, Level::Critical),
                ("unknown_orders", 2, Level::Critical),
                ("fill_booked_twice", 1, Level::Critical),
            ]
        );
        let told: Vec<_> = found.iter().filter_map(Found::alert).collect();
        // The record of an unknown order has told that already.
        assert_eq!(told.len(), 1);
        assert_eq!(told[0].state.as_deref(), Some("fill_booked_twice"));
        assert!(
            of_the_tables(Some(&[]))
                .iter()
                .all(|it| it.level == Level::OnTarget)
        );
    }

    #[test]
    fn what_cannot_be_measured_is_a_fault_and_never_healthy() {
        for found in of_the_tables(None) {
            assert!(found.is_breached());
            let reading = to_value(found.reading()).unwrap();
            assert_eq!(reading["reading"], json!({"level": "NOT_MEASURED"}));
        }
        let failed = BOOKED_TWICE.without_value(Level::Failed).alert().unwrap();
        assert!(failed.text.contains("could not be done"), "{}", failed.text);
        let not_yet = COMMIT.without_value(Level::NotYet);
        assert!(!not_yet.is_breached() && not_yet.alert().is_none());
        let reading = to_value(not_yet.reading()).unwrap();
        assert_eq!(reading["reading"], json!({"level": "NOT_MEASURED"}));
    }

    #[test]
    fn a_reading_has_its_value_with_its_unit() {
        let shown = |found: Found| to_value(found.reading()).unwrap()["reading"].clone();
        let expected = json!({"level": "WARNING", "value": "12.034 ms"});
        assert_eq!(shown(COMMIT.found(12_034)), expected);
        let expected = json!({"level": "ON_TARGET", "value": "ok"});
        assert_eq!(shown(DATABASE.found(0)), expected);
        let over = shown(OVER_CAPITAL.found(250_000_000));
        assert_eq!(over["level"], "CRITICAL");
        assert!(
            over["value"].as_str().unwrap().starts_with("$250"),
            "{over}"
        );
        let of_one = &of_the_tables(Some(&[fault(Broken::Oversold, 6000, 1)]));
        let of_one = of_one.iter().find(|it| it.is_breached()).unwrap();
        let of_one = to_value(of_one.reading()).unwrap();
        assert_eq!(of_one["scope"], "EXPOSURE");
        assert_eq!(of_one["tier"], "SCOPE");
    }
}
