//! Only the ModeController halts the platform. A part of the engine that stops for a fault of its own
//! tells it by `report`, or no page would show the halt.
//!
//! These tests look for texts. They remind whoever adds such a place, and prove nothing.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// What a part does that halts, or that refuses because it has halted.
const SIGNS: [&str; 3] = [
    "ReasonCode::HaltedResumeRequired",
    "ModeChanged::Halted(",
    " halt: Option<",
];

/// Every file with such a sign, and how what it finds gets to the ModeController: the file and the
/// text of the call. `None`: it halts nothing.
const PLACES: &[(&str, Option<(&str, &str)>)] = &[
    // The word in the contract.
    ("crates/api/src/types/system.rs", None),
    // It stores the latch of a start that failed. The engine that stands in is halted by the same
    // cause.
    (
        "crates/runtime/src/boot/failed.rs",
        Some((
            "crates/runtime/src/engine/opening.rs",
            "parts.modes.halt(failed.cause)",
        )),
    ),
    (
        "crates/runtime/src/config_authority.rs",
        Some((
            "crates/runtime/src/engine.rs",
            "if let Some(fault) = self.authority.halt()",
        )),
    ),
    (
        "crates/runtime/src/definitions.rs",
        Some((
            "crates/runtime/src/definitions.rs",
            "self.modes.report(&fault)",
        )),
    ),
    // The authority itself, and which of its records the emergency log takes.
    ("crates/runtime/src/mode_controller/failing.rs", None),
    ("crates/runtime/src/mode_controller/latch.rs", None),
    ("crates/runtime/src/mode_controller/state.rs", None),
    // It only knows the record of a halt that the owner was told of before.
    ("crates/runtime/src/notify.rs", None),
    (
        "crates/runtime/src/owner.rs",
        Some((
            "crates/runtime/src/engine.rs",
            "recorded.inspect_err(|fault| self.modes.report(fault))",
        )),
    ),
    // It only reads what the owner's journal says, before its engine is there.
    ("crates/runtime/src/player.rs", None),
    // It only shows the halt in the list of a planned stop.
    ("crates/runtime/src/stop/seen.rs", None),
    (
        "crates/runtime/src/trading_core.rs",
        Some((
            "crates/runtime/src/trading_core/failing.rs",
            "self.world.modes.halt(HaltCause::JournalAppendFailures)",
        )),
    ),
    // It makes the record itself, because the file has to have it when the modes cannot be asked.
    (
        "crates/runtime/src/watchdog.rs",
        Some(("crates/runtime/src/watchdog.rs", "modes.halts_by(record)")),
    ),
    // It only knows the latch among the records that the file takes.
    ("crates/storage/src/emergency/admitted.rs", None),
    // The table that keeps it.
    ("crates/storage/src/projection/mode.rs", None),
    // It only says to the owner that it is halted.
    ("crates/trading/src/alert_policy.rs", None),
];

/// The code of every file of this folder without its tests, by the path from the repository.
fn code(root: &Path, folder: &str, found: &mut BTreeMap<String, String>) {
    for entry in fs::read_dir(root.join(folder)).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().into_string().unwrap();
        let path = format!("{folder}/{name}");
        if entry.file_type().unwrap().is_dir() {
            if name != "tests" {
                code(root, &path, found);
            }
        } else if name.ends_with(".rs") && !["tests.rs", "samples.rs"].contains(&&*name) {
            let text = fs::read_to_string(entry.path()).unwrap();
            let text = text.split("mod tests {").next().unwrap_or_default();
            found.insert(path, text.to_owned());
        }
    }
}

/// The changes that no command of this build makes.
const NOT_APPLIED: [&str; 4] = [
    "ModeChanged::StartSafe",
    "ModeChanged::GoLive",
    "ModeChanged::ManualRoute",
    "ModeChanged::Environment",
];

fn root() -> &'static Path {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    root.parent().and_then(Path::parent).unwrap()
}

/// The controller takes these changes without a word and does nothing.
#[test]
fn t_a_005_a_change_that_the_controller_does_not_apply_has_no_command() {
    let mut files = BTreeMap::new();
    code(root(), "crates/runtime/src", &mut files);
    for change in NOT_APPLIED {
        let found = files.iter().filter(|(_, text)| text.contains(change));
        let found: Vec<&str> = found.map(|(path, _)| &**path).collect();
        assert_eq!(
            found,
            ["crates/runtime/src/mode_controller/state.rs"],
            "{change} has a command now: `Modes::apply` and `tight` have to say what it does"
        );
    }
}

#[test]
fn t_fsm_096_nobody_else_halts_the_platform() {
    let root = root();
    let mut files = BTreeMap::new();
    for entry in fs::read_dir(root.join("crates")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        if root.join("crates").join(&name).is_dir() {
            code(root, &format!("crates/{name}/src"), &mut files);
        }
    }
    code(root, "desktop/src", &mut files);
    let halts = |text: &str| SIGNS.iter().any(|sign| text.contains(sign));
    let found = files.iter().filter(|(_, text)| halts(text));
    let found: Vec<&str> = found.map(|(path, _)| &**path).collect();
    let known: Vec<&str> = PLACES.iter().map(|(path, _)| *path).collect();
    assert_eq!(
        found, known,
        "a part that stops for a fault tells the ModeController by `report`, and has a row here"
    );
    for (path, tells) in PLACES {
        let Some((file, call)) = tells else { continue };
        assert!(
            files[*file].contains(call),
            "{path} does not tell its fault"
        );
    }
}
