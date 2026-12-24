//! The program `gen-contract` as `cargo xtask` and the `rust` CI job start it (REQ-API-008).

#![forbid(unsafe_code)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

const FILES: [&str; 3] = [
    "crates/api/src/contract_version.rs",
    "ui/src/contract/types.ts",
    "ui/src/contract/version.ts",
];

/// A workspace without generated files under the system's temporary folder, removed at the end.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn t_apireq_008_the_program_checks_without_writing_and_writes_only_when_told() {
    let name = format!("intellect-gen-contract-{}", std::process::id());
    let root = std::env::temp_dir().join(name);
    fs::create_dir(&root).unwrap();
    let temp = Temp(root);
    for folder in ["crates/api/src", "ui/src"] {
        fs::create_dir_all(temp.0.join(folder)).unwrap();
    }
    let run = |args: &[&str]| {
        let mut program = Command::new(env!("CARGO_BIN_EXE_gen-contract"));
        let output = program.args(args).current_dir(&temp.0).output().unwrap();
        let errors = String::from_utf8(output.stderr).unwrap();
        (output.status.success(), errors)
    };
    let nothing_is_created = || {
        FILES.iter().all(|file| !temp.0.join(file).exists())
            && !temp.0.join("ui/src/contract").exists()
    };

    for args in [&[][..], &["chek"]] {
        let (success, errors) = run(args);
        assert!(!success, "{args:?}");
        assert!(errors.contains("`cargo xtask gen-contract`"), "{errors}");
        assert!(nothing_is_created(), "{args:?}");
    }

    let (success, errors) = run(&["check"]);
    assert!(!success, "a check accepted a workspace without the files");
    for file in FILES {
        assert!(errors.contains(&format!("\n{file}: missing")), "{errors}");
    }
    assert!(nothing_is_created(), "a check wrote");

    assert_eq!(run(&["write"]), (true, String::new()));
    assert!(FILES.iter().all(|file| temp.0.join(file).is_file()));
    assert_eq!(run(&["check"]), (true, String::new()));
}
