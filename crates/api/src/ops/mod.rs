//! The operations this build serves (19 §2) and the types of their messages.

pub mod config;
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Query,
    Command,
    Event,
}

/// Every operation of this build. No handler checks an owner session yet, so nothing is added
/// before that check exists.
pub const OPERATIONS: &[Operation] = &[
    Operation {
        kind: Kind::Query,
        name: "system.version",
        owner: "engine",
        test_id: "T-API-006",
    },
    Operation {
        kind: Kind::Query,
        name: "config.section",
        owner: "ConfigAuthority",
        test_id: "T-API-065",
    },
    Operation {
        kind: Kind::Command,
        name: "config.save_draft",
        owner: "ConfigAuthority",
        test_id: "T-API-066",
    },
    Operation {
        kind: Kind::Command,
        name: "config.apply",
        owner: "ConfigAuthority",
        test_id: "T-API-068",
    },
    Operation {
        kind: Kind::Event,
        name: "topic.config",
        owner: "ConfigAuthority",
        test_id: "T-API-165",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = include_str!("../../../../docs/proposals/2026-12-23-m0-task-list.md");
    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");

    /// The operation, the owner and the test id of each row under `heading`. Both documents have
    /// them in the same columns.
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
    fn the_operations_are_exactly_those_of_the_m0_list() {
        assert_eq!(listed(), rows(LIST, "\n## 5. The contract M0 serves\n"));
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
