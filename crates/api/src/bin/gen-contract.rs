//! Writes or checks the generated files of the contract. `cargo xtask` starts it in the workspace
//! root.

#![forbid(unsafe_code)]

use api::contract;
use std::env;
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let root = Path::new(".");
    let result = match env::args().nth(1).as_deref() {
        Some("write") => contract::write(root),
        Some("check") => contract::check(root),
        _ => {
            eprintln!("gen-contract: start it with `cargo xtask gen-contract`");
            return ExitCode::FAILURE;
        }
    };
    if let Err(error) = result {
        eprintln!("gen-contract: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
