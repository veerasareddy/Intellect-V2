//! The operations this build serves (19 §2) and the types of their messages.

pub mod config;
pub mod market;
pub mod player;
pub mod session;
pub mod studio;
pub mod system;
pub mod transport;

/// One operation of the contract, as its row in 19 §2.
#[derive(Debug)]
pub struct Operation {
    pub kind: Kind,
    pub name: &'static str,
    /// The component that answers it.
    pub owner: &'static str,
    /// Its one contract test.
    pub test_id: &'static str,
    /// Whether a locked app answers it too, because the Login page needs it (19 §1).
    pub while_locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Query,
    Command,
    Event,
}

/// Every operation of this build. The engine answers what is declared here and nothing else.
pub const OPERATIONS: &[Operation] = &[
    Operation {
        kind: Kind::Query,
        name: "system.version",
        owner: "engine",
        test_id: "T-API-006",
        while_locked: true,
    },
    Operation {
        kind: Kind::Query,
        name: "system.status",
        owner: "engine",
        test_id: "T-API-005",
        while_locked: true,
    },
    Operation {
        kind: Kind::Command,
        name: "system.restart",
        owner: "ModeController",
        test_id: "T-API-007",
        while_locked: false,
    },
    // As long as there is no owner, the engine takes it without a session (19 §4).
    Operation {
        kind: Kind::Command,
        name: "system.shutdown",
        owner: "ModeController",
        test_id: "T-API-008",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "system.answer_stop",
        owner: "ModeController",
        test_id: "T-API-169",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.system",
        owner: "engine",
        test_id: "T-API-143",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.create",
        owner: "api (session)",
        test_id: "T-API-001",
        while_locked: true,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.confirm_recovery_code",
        owner: "api (session)",
        test_id: "T-API-180",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.set_password",
        owner: "api (session)",
        test_id: "T-API-175",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.recover",
        owner: "api (session)",
        test_id: "T-API-176",
        while_locked: true,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.new_recovery_code",
        owner: "api (session)",
        test_id: "T-API-177",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "owner.finish_setup",
        owner: "api (session)",
        test_id: "T-API-178",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "session.login",
        owner: "api (session)",
        test_id: "T-API-002",
        while_locked: true,
    },
    Operation {
        kind: Kind::Command,
        name: "session.logout",
        owner: "api (session)",
        test_id: "T-API-003",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "config.schema",
        owner: "ConfigAuthority",
        test_id: "T-API-064",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "config.section",
        owner: "ConfigAuthority",
        test_id: "T-API-065",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "config.save_draft",
        owner: "ConfigAuthority",
        test_id: "T-API-066",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "config.validate",
        owner: "ConfigAuthority",
        test_id: "T-API-067",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "config.apply",
        owner: "ConfigAuthority",
        test_id: "T-API-068",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "config.rollback",
        owner: "ConfigAuthority",
        test_id: "T-API-069",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "config.versions",
        owner: "ConfigAuthority",
        test_id: "T-API-070",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "config.export",
        owner: "ConfigAuthority",
        test_id: "T-API-071",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "config.import",
        owner: "ConfigAuthority",
        test_id: "T-API-072",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.config",
        owner: "ConfigAuthority",
        test_id: "T-API-165",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "mode.get",
        owner: "ModeController",
        test_id: "T-API-009",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "mode.set_dry_run",
        owner: "ModeController",
        test_id: "T-API-011",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "mode.set_kill_switch",
        owner: "ModeController",
        test_id: "T-API-012",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.mode",
        owner: "ModeController",
        test_id: "T-API-144",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "safety.state",
        owner: "ModeController",
        test_id: "T-API-121",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "safety.resume",
        owner: "ModeController",
        test_id: "T-API-122",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.safety",
        owner: "ModeController",
        test_id: "T-API-145",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "alerts.inbox",
        owner: "notify",
        test_id: "T-API-073",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "alerts.ack",
        owner: "notify",
        test_id: "T-API-074",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.alerts",
        owner: "notify",
        test_id: "T-API-162",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "health.summary",
        owner: "engine",
        test_id: "T-API-079",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "health.invariants",
        owner: "engine",
        test_id: "T-API-080",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "health.latency",
        owner: "engine",
        test_id: "T-API-081",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "doctor.run",
        owner: "Doctor",
        test_id: "T-API-082",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "doctor.report",
        owner: "Doctor",
        test_id: "T-API-083",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.health",
        owner: "engine",
        test_id: "T-API-163",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.latency",
        owner: "engine",
        test_id: "T-API-164",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.quotes",
        owner: "MarketHub",
        test_id: "T-API-020",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.expiries",
        owner: "MarketHub",
        test_id: "T-API-021",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.chain",
        owner: "MarketHub",
        test_id: "T-API-022",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.bars",
        owner: "MarketHub",
        test_id: "T-API-023",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.feed_health",
        owner: "MarketHub",
        test_id: "T-API-024",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.history_readiness",
        owner: "MarketHub",
        test_id: "T-API-123",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.intelligence",
        owner: "MarketHub",
        test_id: "T-API-116",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.strikes",
        owner: "MarketHub",
        test_id: "T-API-117",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "market.context",
        owner: "MarketHub",
        test_id: "T-API-118",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "tracking.market_context",
        owner: "MarketHub",
        test_id: "T-API-026",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.quotes",
        owner: "MarketHub",
        test_id: "T-API-147",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.chain",
        owner: "MarketHub",
        test_id: "T-API-148",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.bars",
        owner: "MarketHub",
        test_id: "T-API-149",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "positions.list",
        owner: "api (read model)",
        test_id: "T-API-037",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "positions.limit_exit",
        owner: "AccountAuthority",
        test_id: "T-API-038",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "positions.flatten",
        owner: "AccountAuthority",
        test_id: "T-API-039",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "positions.flatten_all",
        owner: "AccountAuthority",
        test_id: "T-API-040",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "positions.set_policy",
        owner: "AccountAuthority",
        test_id: "T-API-041",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "positions.assign_execution",
        owner: "AccountAuthority",
        test_id: "T-API-168",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.preflight",
        owner: "AccountAuthority",
        test_id: "T-API-029",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.place",
        owner: "AccountAuthority",
        test_id: "T-API-030",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.modify",
        owner: "AccountAuthority",
        test_id: "T-API-031",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.cancel",
        owner: "AccountAuthority",
        test_id: "T-API-032",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.cancel_all",
        owner: "AccountAuthority",
        test_id: "T-API-033",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "orders.trace",
        owner: "api (read model)",
        test_id: "T-API-095",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "orders.owner_resolution",
        owner: "AccountAuthority",
        test_id: "T-API-094",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "trades.list",
        owner: "api (read model)",
        test_id: "T-API-042",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "trades.get",
        owner: "api (read model)",
        test_id: "T-API-043",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "trades.timeline",
        owner: "api (read model)",
        test_id: "T-API-044",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "trades.study",
        owner: "api (read model)",
        test_id: "T-API-115",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "receipts.get",
        owner: "api (read model)",
        test_id: "T-API-045",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "portfolio.summary",
        owner: "api (read model)",
        test_id: "T-API-046",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.orders",
        owner: "AccountAuthority",
        test_id: "T-API-150",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.positions",
        owner: "AccountAuthority",
        test_id: "T-API-151",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.protection",
        owner: "AccountAuthority",
        test_id: "T-API-153",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.trades",
        owner: "AccountAuthority",
        test_id: "T-API-154",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.receipts",
        owner: "AccountAuthority",
        test_id: "T-API-155",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "scanners.list",
        owner: "SignalEngine read model",
        test_id: "T-API-054",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "signals.tape",
        owner: "SignalEngine read model",
        test_id: "T-API-129",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "decisions.list",
        owner: "api (read model)",
        test_id: "T-API-055",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "decisions.get",
        owner: "api (read model)",
        test_id: "T-API-056",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.decisions",
        owner: "SignalEngine read model",
        test_id: "T-API-158",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.scanners",
        owner: "SignalEngine read model",
        test_id: "T-API-159",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "stats.single",
        owner: "api (read model)",
        test_id: "T-API-057",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "portfolio.growth",
        owner: "api (read model)",
        test_id: "T-API-047",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "dashboard.summary",
        owner: "api (read model)",
        test_id: "T-API-061",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "risk.settings",
        owner: "RiskAuthority",
        test_id: "T-API-130",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "venues.list",
        owner: "venue registry",
        test_id: "T-API-013",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.risk",
        owner: "RiskAuthority",
        test_id: "T-API-185",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "studio.catalogue",
        owner: "ConfigAuthority",
        test_id: "T-API-098",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "studio.definitions",
        owner: "ConfigAuthority",
        test_id: "T-API-099",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "studio.templates",
        owner: "ConfigAuthority",
        test_id: "T-API-179",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "studio.definition",
        owner: "ConfigAuthority",
        test_id: "T-API-100",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.create",
        owner: "ConfigAuthority",
        test_id: "T-API-101",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.duplicate",
        owner: "ConfigAuthority",
        test_id: "T-API-102",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.save_draft",
        owner: "ConfigAuthority",
        test_id: "T-API-103",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.rename",
        owner: "ConfigAuthority",
        test_id: "T-API-104",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.discard_draft",
        owner: "ConfigAuthority",
        test_id: "T-API-119",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.validate",
        owner: "ConfigAuthority",
        test_id: "T-API-105",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.preview",
        owner: "runtime backtest runner (read-only replay)",
        test_id: "T-API-106",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.apply",
        owner: "ConfigAuthority",
        test_id: "T-API-107",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.pause",
        owner: "ConfigAuthority",
        test_id: "T-API-108",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.resume",
        owner: "ConfigAuthority",
        test_id: "T-API-109",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "studio.archive_impact",
        owner: "ConfigAuthority",
        test_id: "T-API-110",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.archive",
        owner: "ConfigAuthority",
        test_id: "T-API-111",
        while_locked: false,
    },
    Operation {
        kind: Kind::Command,
        name: "studio.restore",
        owner: "ConfigAuthority",
        test_id: "T-API-112",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.studio",
        owner: "ConfigAuthority",
        test_id: "T-API-160",
        while_locked: false,
    },
    Operation {
        kind: Kind::Query,
        name: "player.sessions",
        owner: "replay adapter",
        test_id: "T-API-139",
        while_locked: false,
    },
    // Only LEAVE is served while the app is locked, and only while a session is played. The engine
    // judges that.
    Operation {
        kind: Kind::Command,
        name: "player.control",
        owner: "replay adapter",
        test_id: "T-API-140",
        while_locked: true,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.player",
        owner: "replay adapter",
        test_id: "T-API-167",
        while_locked: false,
    },
    Operation {
        kind: Kind::Event,
        name: "topic.events",
        owner: "Journal writer",
        test_id: "T-API-157",
        while_locked: false,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const LIST: &str = include_str!("../../../../docs/proposals/2026-12-24-m1-task-list.md");
    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");

    /// Every operation that is served has its row in the M1 list. One that has a row and is not
    /// served yet is no fault.
    fn served_in_m1(operations: &[Operation], list: &str) -> Result<(), String> {
        let listed = ids_of_m1(list)?;
        let mut served = BTreeSet::new();
        for Operation { name, test_id, .. } in operations {
            if !listed.contains(*test_id) {
                return Err(format!("`{name}`: `{test_id}` has no row in §9"));
            }
            if !served.insert(test_id) {
                return Err(format!("`{name}`: `{test_id}` is served twice"));
            }
        }
        Ok(())
    }

    /// The test ids in the table of operations in §9 of the M1 list. Whatever is not exactly such a
    /// table is an error, so that a changed document never reads as one with fewer rows.
    fn ids_of_m1(list: &str) -> Result<BTreeSet<String>, String> {
        const HEADING: &str = "\n## 9. Proof: every row has one task\n";
        const COLUMNS: &str = "\n| T-API | Task | T-API | Task | T-API | Task |\n\
                               |---|---|---|---|---|---|\n";
        let section = after_the_one(list, HEADING, "\n## ")?;
        let (mut ids, mut new) = (BTreeSet::new(), 0);
        for row in after_the_one(section, COLUMNS, "\n\n")?.lines() {
            let cells = row.strip_prefix('|').and_then(|row| row.strip_suffix('|'));
            let cells = cells.unwrap_or_default().split('|').map(str::trim);
            let [a, b, c, d, e, f] = cells.collect::<Vec<_>>()[..] else {
                return Err(format!("not a row of six cells: {row}"));
            };
            for (numbers, task) in [(a, b), (c, d), (e, f)] {
                if numbers.is_empty() && task.is_empty() {
                    continue;
                }
                if task != "M0" && !list.contains(&format!("\n| M1-{task} | ")) {
                    return Err(format!("`{task}` is no task: {row}"));
                }
                for number in numbers_of(numbers)? {
                    let id = format!("T-API-{number:03}");
                    if ids.contains(&id) {
                        return Err(format!("{id} stands there twice"));
                    }
                    ids.insert(id);
                    new += usize::from(task != "M0");
                }
            }
        }
        // The text above the table counts its rows, so none is lost behind an empty line.
        let old = ids.len() - new;
        let counted = format!(" Five are served since M0, and {new} get their\n");
        if old != 5 || !section.contains(&counted) {
            return Err(format!(
                "the text does not say that {old} are old and {new} are new"
            ));
        }
        Ok(ids)
    }

    fn after_the_one<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str, String> {
        let [_, rest] = text.split(start).collect::<Vec<_>>()[..] else {
            return Err(format!("not there exactly once: {start}"));
        };
        Ok(rest.split(end).next().unwrap_or(rest))
    }

    /// Of a cell like `001…003, 005`.
    fn numbers_of(cell: &str) -> Result<Vec<u16>, String> {
        let number = |text: &str| {
            let digits = text.len() == 3 && text.bytes().all(|byte| byte.is_ascii_digit());
            let number = text.parse::<u16>().ok().filter(|_| digits);
            number.ok_or_else(|| format!("not a list of numbers: `{cell}`"))
        };
        let mut numbers = Vec::new();
        for part in cell.split(", ") {
            let (first, last) = part.split_once('…').unwrap_or((part, part));
            let (first, last) = (number(first)?, number(last)?);
            if first > last {
                return Err(format!("a range that runs backwards: `{cell}`"));
            }
            numbers.extend(first..=last);
        }
        Ok(numbers)
    }

    fn operation(test_id: &'static str) -> Operation {
        Operation {
            kind: Kind::Query,
            name: "planted",
            owner: "engine",
            test_id,
            while_locked: false,
        }
    }

    /// Live needs Go Live with the owner's password, which M3 builds (ADR-0015). Until then what
    /// this build serves is written out here, so nobody adds a way to live without changing this.
    /// Whoever adds one also has `owner.recover` end the live environment (21 §5), which has nothing
    /// to end until then: `Core::record_recovery`.
    #[test]
    fn t_a_005_no_operation_of_this_build_switches_to_live() {
        let of = |owner: &str| {
            let served = OPERATIONS.iter().filter(|one| one.owner == owner);
            served.map(|one| one.name).collect::<Vec<_>>()
        };
        assert_eq!(
            of("ModeController"),
            [
                "system.restart",
                "system.shutdown",
                "system.answer_stop",
                "mode.get",
                "mode.set_dry_run",
                "mode.set_kill_switch",
                "topic.mode",
                "safety.state",
                "safety.resume",
                "topic.safety",
            ]
        );
        for one in OPERATIONS {
            let name = one.name;
            let is_way = ["live", "environment"].iter().any(|it| name.contains(it));
            assert!(!is_way, "{name}");
            let is_of_modes = ["mode.", "safety.", "topic.mode", "topic.safety"];
            let is_of_modes = is_of_modes.iter().any(|it| name.starts_with(it));
            let stops = ["system.restart", "system.shutdown", "system.answer_stop"];
            let is_of_modes = is_of_modes || stops.contains(&name);
            assert_eq!(is_of_modes, one.owner == "ModeController", "{name}");
        }
    }

    #[test]
    fn t_g_011_every_served_operation_has_its_row_in_the_m1_list() {
        assert_eq!(served_in_m1(OPERATIONS, LIST), Ok(()));
        // The first, one inside a range, and the last of the table.
        for test_id in ["T-API-006", "T-API-044", "T-API-178"] {
            assert_eq!(served_in_m1(&[operation(test_id)], LIST), Ok(()));
        }
        // The second factor and Go Live are not M1; the rest is no test id at all.
        for test_id in ["T-API-004", "T-API-120", "T-API-6", "006", ""] {
            let refused = format!("`planted`: `{test_id}` has no row in §9");
            assert_eq!(served_in_m1(&[operation(test_id)], LIST), Err(refused));
        }
        let twice = ["T-API-006", "T-API-006"].map(operation);
        let refused = "`planted`: `T-API-006` is served twice".to_owned();
        assert_eq!(served_in_m1(&twice, LIST), Err(refused));
    }

    #[test]
    fn t_g_011_a_table_that_cannot_be_read_is_never_taken_as_one_with_fewer_rows() {
        let columns = "| T-API | Task | T-API | Task | T-API | Task |\n";
        for (written, planted, refused) in [
            ("\n## 9. Proof: every", "\n## 9. Proofs: every", "once"),
            ("\n## 9. Proof: every", "\n### 9. Proof: every", "once"),
            (
                columns,
                "| Test | Task | T-API | Task | T-API | Task |\n",
                "once",
            ),
            (columns, "", "once"),
            ("|---|---|---|---|---|---|\n| 006", "| 006", "once"),
            // An id that stands there twice: in its own cell, in a range, in another row.
            (
                "| 006, 065,",
                "| 006, 006, 065,",
                "T-API-006 stands there twice",
            ),
            (
                "| 106, 107 |",
                "| 106, 107, 043 |",
                "T-API-043 stands there twice",
            ),
            ("| 175…177 |", "| 175…178 |", "T-API-178 stands there twice"),
            // A row of too few or too many cells, or without its first or last line.
            ("| 011, 178 | 103 | | |", "| 011, 178 | 103 |", "six cells"),
            (
                "| 011, 178 | 103 | | |",
                "| 011, 178 | 103 | | | |",
                "six cells",
            ),
            ("\n| 175…177 |", "\n175…177 |", "six cells"),
            ("| 106, 107 | 20 |", "| 106, 107 | 20", "six cells"),
            // A cell that is empty or not of its form.
            ("| 064 | 52 |", "| | 52 |", "not a list of numbers: ``"),
            ("| 064 | 52 |", "| 064 | |", "`` is no task"),
            ("| 064 | 52 |", "| 064 | later |", "`later` is no task"),
            ("| 064 | 52 |", "| 064 | 95 |", "`95` is no task"),
            ("| 064 | 52 |", "| 64 | 52 |", "not a list of numbers: `64`"),
            (
                "| 064 | 52 |",
                "| +64 | 52 |",
                "not a list of numbers: `+64`",
            ),
            (
                "| 064 | 52 |",
                "| 0640 | 52 |",
                "not a list of numbers: `0640`",
            ),
            ("| 064 | 52 |", "| `064` | 52 |", "not a list of numbers: "),
            ("| 175…177 |", "| 175-177 |", "not a list of numbers: "),
            ("| 175…177 |", "| 177…175 |", "runs backwards"),
            ("| 106, 107 |", "| 106 107 |", "not a list of numbers: "),
            // One more that is said to be served since M0.
            (
                "| 006, 065,",
                "| 006, 014, 065,",
                "6 are old and 107 are new",
            ),
            // A row that the table lost, and one behind an empty line.
            ("| 064 | 52 |", "| | |", "5 are old and 106 are new"),
            ("\n| 175…177 |", "\n\n| 175…177 |", " are new"),
        ] {
            assert_eq!(LIST.matches(written).count(), 1, "{written}");
            let found = served_in_m1(&[], &LIST.replace(written, planted));
            let message = found.expect_err(planted);
            assert!(message.contains(refused), "{planted}: {message}");
        }
        assert!(served_in_m1(&[], "").is_err());
        assert!(served_in_m1(&[], &LIST.repeat(2)).is_err());
    }

    /// The operation, the owner and the test id of each row under `heading`.
    fn rows(document: &'static str, heading: &str) -> Vec<[&'static str; 3]> {
        let (_, section) = document.split_once(heading).unwrap();
        let section = section.split("\n## ").next().unwrap();
        let rows = section.lines().filter(|line| line.starts_with("| `"));
        rows.map(|row| {
            let cells: Vec<_> = row.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells.len(), 4, "{row}");
            [cells[0].trim_matches('`'), cells[1], cells[3]]
        })
        .collect()
    }

    fn listed() -> Vec<[String; 3]> {
        let row = |operation: &Operation| {
            let kind = format!("{:?}", operation.kind).to_uppercase();
            let name = format!("{kind} {}", operation.name);
            [name, operation.owner.into(), operation.test_id.into()]
        };
        OPERATIONS.iter().map(row).collect()
    }

    #[test]
    fn a_locked_app_is_served_what_19_names_and_nothing_else() {
        let start = "only the operations the Login page needs are served\n  (";
        let named = after_the_one(SPEC, start, ")").unwrap();
        for operation in OPERATIONS {
            let is_named = named.contains(&format!("`{}`", operation.name));
            assert_eq!(operation.while_locked, is_named, "{}", operation.name);
        }
    }

    #[test]
    fn every_operation_has_its_row_in_19() {
        let specified = rows(SPEC, "\n## 2. Operations\n");
        for operation in listed() {
            let same_name = specified.iter().filter(|row| row[0] == operation[0]);
            assert_eq!(same_name.collect::<Vec<_>>(), [&operation]);
        }
    }
}
