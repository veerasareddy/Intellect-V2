//! A secret store in the memory of the process, for tests only: it ends with the process, and no
//! test touches the store of the computer. Only a test build and the feature `contract-suite` have
//! it, and the gate refuses that feature in the app.

use api::ops::session::Secret;
use runtime::owner::store::{SecretStore, StoreError};
use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

#[derive(Default)]
pub struct MemoryStore(Mutex<BTreeMap<String, String>>);

impl SecretStore for MemoryStore {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        let items = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(items.get(name).cloned().map(Secret::new))
    }

    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        let mut items = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        items.insert(name.to_owned(), item.text().to_owned());
        Ok(())
    }

    fn delete(&self, name: &str) -> Result<(), StoreError> {
        let mut items = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        items.remove(name);
        Ok(())
    }
}
