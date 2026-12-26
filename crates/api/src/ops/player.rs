//! What is served while a session is played (19 §4, 33 §5). The messages of the player are in
//! [`crate::types::market`].

use super::{Kind, Operation};

/// The commands that act on the run alone, or that lead out of it. This is the one list: every
/// other command would change the owner's own data, and is refused with `SESSION_LOADED`.
const ALLOWED: [&str; 27] = [
    "alerts.ack",
    "doctor.run",
    "market.set_focus",
    "mode.set_kill_switch",
    "orders.cancel",
    "orders.cancel_all",
    "orders.modify",
    "orders.owner_resolution",
    "orders.place",
    "orders.preflight",
    "player.control",
    "positions.assign_execution",
    "positions.flatten",
    "positions.flatten_all",
    "positions.limit_exit",
    "positions.set_policy",
    "session.login",
    "session.logout",
    "spreads.cancel_order",
    "spreads.close",
    "spreads.modify_order",
    "spreads.place",
    "spreads.preflight",
    "spreads.set_exits",
    "system.answer_stop",
    "system.restart",
    "system.shutdown",
];

/// A query changes nothing, and a topic only tells. `action` is that of `player.control`, whose LOAD
/// is refused: the owner leaves the session first (33 §5, point 1).
pub fn is_served_while_played(operation: &Operation, action: Option<&str>) -> bool {
    let loads = operation.name == "player.control" && action == Some("LOAD");
    operation.kind != Kind::Command || ALLOWED.contains(&operation.name) && !loads
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::OPERATIONS;
    use std::collections::BTreeSet;

    const SPEC: &str = include_str!("../../../../docs/spec/interface/19-ui-contract.md");

    /// Each of them changes what is the owner's: their sign-in, modes, brokers, plan, settings,
    /// definitions, studies, channels, files or app.
    const REFUSED: [&str; 48] = [
        "alerts.enroll_recipient",
        "alerts.pair_telegram",
        "alerts.remove_recipient",
        "alerts.test",
        "alerts.verify_email",
        "backups.create",
        "backups.restore",
        "config.apply",
        "config.import",
        "config.rollback",
        "config.save_draft",
        "config.validate",
        "mode.go_live",
        "mode.set_dry_run",
        "mode.set_environment",
        "owner.confirm_recovery_code",
        "owner.create",
        "owner.finish_setup",
        "owner.new_recovery_code",
        "owner.recover",
        "owner.set_password",
        "owner.set_totp",
        "research.start_run",
        "routing.set",
        "safety.resume",
        "studio.apply",
        "studio.approve_live",
        "studio.archive",
        "studio.create",
        "studio.discard_draft",
        "studio.duplicate",
        "studio.pause",
        "studio.preview",
        "studio.rename",
        "studio.restore",
        "studio.resume",
        "studio.save_draft",
        "studio.validate",
        "studio.withdraw_live_approval",
        "support.create_bundle",
        "updates.apply",
        "venues.connect",
        "venues.disconnect",
        "venues.link",
        "venues.unlink",
        "wealth.adjust",
        "wealth.set_active_plan",
        "wealth.withdraw",
    ];

    /// The operations of this kind in 19 §2, also those that no build serves yet.
    fn specified(kind: &str) -> Vec<&'static str> {
        let (_, section) = SPEC.split_once("\n## 2. Operations\n").unwrap();
        let section = section.split("\n## ").next().unwrap();
        let start = format!("| `{kind} ");
        let rows = section.lines().filter_map(|row| row.strip_prefix(&start));
        rows.map(|row| row.split('`').next().unwrap()).collect()
    }

    fn operation(kind: Kind, name: &'static str) -> Operation {
        Operation {
            kind,
            name,
            owner: "engine",
            test_id: "",
            while_locked: false,
        }
    }

    #[test]
    fn every_command_of_19_is_either_allowed_or_refused_while_a_session_is_played() {
        let commands = specified("COMMAND");
        let decided: Vec<_> = ALLOWED.into_iter().chain(REFUSED).collect();
        // None stands in both lists, and none is left out.
        assert_eq!(decided.len(), commands.len());
        let sorted = |names: Vec<&'static str>| names.into_iter().collect::<BTreeSet<_>>();
        assert_eq!(sorted(decided), sorted(commands));
        let is_served = |name: &&'static str| {
            let command = operation(Kind::Command, name);
            is_served_while_played(&command, None)
        };
        assert!(ALLOWED.iter().all(is_served));
        assert!(!REFUSED.iter().any(is_served));
        for action in ["LOAD", "LEAVE", "PLAY", "PAUSE", "STEP"] {
            let player = operation(Kind::Command, "player.control");
            let is_served = is_served_while_played(&player, Some(action));
            assert_eq!(is_served, action != "LOAD", "{action}");
        }
        // One that nobody has decided about.
        assert!(!is_served(&"config.new"));
    }

    /// 19 §4 names the commands that go on, by their names or by the first half of them.
    #[test]
    fn the_allowed_commands_are_those_that_19_names() {
        let (_, rule) = SPEC.split_once("\nWhile a session is loaded, ").unwrap();
        let (rule, _) = rule.split_once(" work as always.").unwrap();
        let named: Vec<_> = rule.split('`').skip(1).step_by(2).collect();
        let is_named = |command: &&str| {
            named.iter().any(|named| match named.strip_suffix('*') {
                Some(first) => command.starts_with(first),
                None => command == named,
            })
        };
        let mut commands = specified("COMMAND");
        commands.retain(is_named);
        assert_eq!(BTreeSet::from(ALLOWED), commands.into_iter().collect());
    }

    #[test]
    fn a_query_and_a_topic_are_served_as_always() {
        for (kind, word) in [(Kind::Query, "QUERY"), (Kind::Event, "EVENT")] {
            let named = specified(word);
            assert!(named.len() > 20, "{word}");
            for name in named {
                let is_served = is_served_while_played(&operation(kind, name), None);
                assert!(is_served, "{name}");
            }
        }
        let mut served = OPERATIONS
            .iter()
            .map(|one| is_served_while_played(one, None));
        assert!(served.any(|is_served| !is_served));
    }
}
