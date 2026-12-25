//! The one way to build the database of an earlier build for a test. SQL stands in this crate alone,
//! so the tests of `runtime` get it through a feature. The architecture test refuses a feature of
//! our own crates in the app.

use crate::paths::DataDir;
use rusqlite::Connection;
use std::fs::File;
use std::io;

/// Makes `intellect.db` in this folder with these statements. A folder that has one is refused.
pub fn build(dir: &DataDir, sql: &str) -> io::Result<()> {
    let path = dir.intellect_db();
    File::create_new(&path)?;
    let db = Connection::open(path).map_err(io::Error::other)?;
    db.execute_batch(sql).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn it_makes_a_new_file_and_never_changes_one() {
        let name = format!("intellect-sql-for-tests-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir(&folder).unwrap();
        let dir = DataDir::open(Some(&folder)).unwrap();
        build(&dir, "CREATE TABLE a (b); INSERT INTO a VALUES (7)").unwrap();
        let before = fs::read(dir.intellect_db()).unwrap();
        let again = build(&dir, "DROP TABLE a").unwrap_err();
        let after = fs::read(dir.intellect_db()).unwrap();
        fs::remove_file(dir.intellect_db()).unwrap();
        let wrong = build(&dir, "nothing").unwrap_err();
        fs::remove_dir_all(folder).unwrap();

        assert_eq!(again.kind(), io::ErrorKind::AlreadyExists);
        assert!(after == before);
        assert!(wrong.to_string().contains("syntax error"), "{wrong}");
    }
}
