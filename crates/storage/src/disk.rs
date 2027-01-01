//! The free space of the disk that holds a folder (25 §9, ADR-0058). The one module that may use
//! `fs4`, and of it only `available_space` (02); the architecture test refuses it everywhere else.
use std::io;
use std::path::Path;
/// The bytes that this user may still write on the disk that holds this folder. It asks the system
/// and waits for its answer, so it runs on no thread that the trading core waits for.
pub fn free_bytes(folder: &Path) -> io::Result<u64> {
    // Windows answers for the volume of any path, also of a folder that is not there. A folder
    // that is gone is held by no disk, on every system.
    folder.metadata()?;
    fs4::available_space(folder)
}
#[cfg(test)]
mod tests {
    use super::*;
    /// T-REL-009: a real measurement on each system, and a folder that is not there is the error
    /// of the system, never a number.
    #[test]
    fn t_rel_009_the_free_space_is_the_answer_of_the_system_or_its_error() {
        let folder = std::env::temp_dir();
        assert!(free_bytes(&folder).unwrap() > 0);
        let missing = folder.join(format!("intellect-no-such-folder-{}", std::process::id()));
        let error = free_bytes(&missing).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }
}
