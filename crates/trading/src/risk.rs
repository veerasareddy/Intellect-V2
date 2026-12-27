//! The one risk authority (30): nothing else sizes, applies a rail, reserves risk or approves an
//! entry. It never gates an exit.

pub mod approve;
pub mod budget;
mod equity;
pub mod intent;
mod rails;
mod size;
pub mod today;

pub use rails::too_far;
pub use size::{budget_of_one_trade, cost};

use intellect_core::time::{MonoNs, TsNs};

/// The moment of an input, by both clocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub ts_ns: TsNs,
    pub mono_ns: MonoNs,
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else {
                found.push(path);
            }
        }
    }

    /// 06 L19: a plan lowers a size through one value, and that one is not built yet. Until then
    /// nothing that proposes, judges or orders an entry reads anything of a plan.
    #[test]
    fn t_wm_015_no_code_of_an_entry_imports_the_wealth_module() {
        let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for module in ["risk", "signal", "account"] {
            let mut found = vec![own.join(format!("{module}.rs"))];
            sources(&own.join(module), &mut found);
            assert!(found.len() > 3, "{module}");
            for path in found {
                let text = fs::read_to_string(&path).unwrap();
                let at = path.display();
                // Written apart, so that this file does not find itself.
                for named in [["wealth", "::"].concat(), ["::", "wealth"].concat()] {
                    assert!(!text.contains(&named), "{named} in {at}");
                }
                let lines: Vec<_> = text.split('\n').map(str::trim_start).collect();
                let text = lines.join("\n");
                for import in text.split("\nuse ").skip(1) {
                    let import = import.split(';').next().unwrap();
                    assert!(!import.contains("wealth"), "{import} in {at}");
                }
            }
        }
    }
}
