//! The stand-in for the secret store of the computer: a file in the temporary data directory
//! (25 §4). Only a `Check` hands one out, so an app that a person starts cannot get it.

use api::ops::session::Secret;
use runtime::engine::DataDir;
use runtime::owner::store::{SecretStore, StoreError};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;

const FILE: &str = "self-check-secrets.json";

type Items = BTreeMap<String, String>;

pub(super) struct FileStore(PathBuf);

impl FileStore {
    /// That of the first step, which makes the file.
    pub(super) fn create(dir: &DataDir) -> io::Result<Self> {
        let file = dir.path().join(FILE);
        let mut created = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?;
        created.write_all(b"{}")?;
        Ok(Self(file))
    }

    /// `None` says that the first step did not make this directory.
    pub(super) fn of_the_first_step(dir: &DataDir) -> Option<Self> {
        let file = dir.path().join(FILE);
        file.is_file().then_some(Self(file))
    }

    fn items(&self) -> io::Result<Items> {
        Ok(serde_json::from_str(&fs::read_to_string(&self.0)?)?)
    }
}

impl SecretStore for FileStore {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        let mut items = self.items().map_err(|_| StoreError::Refused)?;
        Ok(items.remove(name).map(Secret::new))
    }

    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        let mut items = self.items().map_err(|_| StoreError::Refused)?;
        items.insert(name.to_owned(), item.text().to_owned());
        let written = serde_json::to_string(&items).map_err(io::Error::from);
        let written = written.and_then(|text| fs::write(&self.0, text));
        written.map_err(|_| StoreError::Refused)
    }
}
