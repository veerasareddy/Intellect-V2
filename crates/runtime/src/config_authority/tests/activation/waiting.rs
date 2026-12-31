//! Scenario 80, `CONFIG_WAITING_VALUES`, in the ConfigAuthority (M1-106): one draft with a value of
//! each class while a position is open on SPX, a restart, a later version, and the close. What is
//! open is what the venues are seen to hold. At every step the tables that a rebuild makes from the
//! journal alone are those of the authority (`all_waiting`).
use super::*;

#[test]
fn scenario_80_t_cfg_004_t_cfg_009_config_waiting_values() {
    let temp = Temp::new("scenario-80");
    let mut authority = start(&temp);
    let edits = [(KEEP, 15), (WINDOW, 25), (SESSIONS, 5)];
    let outcome = change_while(&mut authority, 1, edits, &[SPX]);
    let waits = [
        item(WINDOW, [20, 25], 2, "NEXT_FLAT"),
        item(SESSIONS, [10, 5], 2, "RESTART"),
    ];
    assert_eq!(outcome, waiting(2, &waits));
    assert_eq!(all_waiting(&temp, &authority), json!(waits));
    // What an entry decided now gets for its receipt: the version that is journaled, the values in
    // force and not those of its body, and the two fields that wait.
    let now = authority.in_force().now();
    assert_eq!(
        now.version(),
        temp.reader().journaled_version().unwrap().unwrap()
    );
    assert_eq!(now.version().number, 2);
    assert_eq!(now.settings().backups_keep, 15);
    assert_eq!(now.settings().market_option_bar_sessions, 10);
    assert_eq!(now.waiting(), [WINDOW, SESSIONS]);
    drop(authority);

    // The engine starts again with the position still open.
    let mut authority = start(&temp);
    activated(&temp, &[(SESSIONS, 2)]);
    let now = authority.in_force().now();
    assert_eq!(now.settings().market_option_bar_sessions, 5);
    assert_eq!(now.waiting(), [WINDOW]);
    let waits = [item(WINDOW, [20, 25], 2, "NEXT_FLAT")];
    assert_eq!(all_waiting(&temp, &authority), json!(waits));
    assert_eq!(activate_while(&mut authority, &[SPX]), NOTHING_DUE);

    // A later version changes the strike window again, so the value that waited never takes effect.
    let outcome = change_while(&mut authority, 3, [(WINDOW, 30)], &[SPX]);
    let waits = [item(WINDOW, [20, 30], 3, "NEXT_FLAT")];
    assert_eq!(outcome, waiting(3, &waits));
    assert_eq!(all_waiting(&temp, &authority), json!(waits));
    let replaced = ConfigChange {
        waits_for: WaitsFor::NextFlat,
        old_was_waiting: true,
        ..line(WINDOW, ["25", "30"])
    };
    assert_eq!(lines_of(&temp, 3), [replaced]);

    // The position closes, and nothing is open any more.
    let outcome = activate_while(&mut authority, &[]);
    assert_eq!(outcome, took_effect(WINDOW, 30, 3));
    activated(&temp, &[(WINDOW, 3)]);
    assert_eq!(all_waiting(&temp, &authority), json!([]));
    assert!(authority.in_force().now().waiting().is_empty());
}
