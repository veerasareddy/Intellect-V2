//! The secret store of the computer: the Keychain of macOS, the Credential Manager of Windows and
//! the Secret Service of Linux (21 §2). No test opens it before M1-65, which measures what each
//! system really says.

use super::store::{SecretStore, StoreError};
use api::ops::session::Secret;
use keyring::{Entry, Error};
use std::env::consts::OS;

/// The account that the system shows beside the name of each item.
const ACCOUNT: &str = "Intellect V2";

pub struct Keychain;

impl SecretStore for Keychain {
    fn read(&self, name: &str) -> Result<Option<Secret>, StoreError> {
        let entry = Entry::new(name, ACCOUNT);
        found(entry.and_then(|entry| entry.get_password()), OS)
    }

    fn write(&self, name: &str, item: &Secret) -> Result<(), StoreError> {
        let entry = Entry::new(name, ACCOUNT);
        let written = entry.and_then(|entry| entry.set_password(item.text()));
        written.map_err(|error| problem(&error, OS))
    }
}

fn found(read: Result<String, Error>, system: &str) -> Result<Option<Secret>, StoreError> {
    match read {
        Ok(item) => Ok(Some(Secret::new(item))),
        // Every item of ours is a text, so the second one is not ours.
        Err(Error::NoEntry | Error::BadEncoding(_)) => Ok(None),
        Err(error) => Err(problem(&error, system)),
    }
}

/// What the library tells apart on this system. The system's own words go into the log.
fn problem(error: &Error, system: &str) -> StoreError {
    tracing::error!("the secret store of the computer: {error}");
    match error {
        // On Linux: it is locked, or the question to unlock it was dismissed.
        Error::NoStorageAccess(_) if system == "linux" => StoreError::Locked,
        // On Linux: nothing answers as a secret service.
        Error::PlatformFailure(_) if system == "linux" => StoreError::Missing,
        // On macOS: no keychain. On Windows: no logon session that has one.
        Error::NoStorageAccess(_) => StoreError::Missing,
        _ => StoreError::Refused,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyring::credential::CredentialPersistence;
    use std::io;

    /// The library falls back to a store that forgets everything when the feature for a system is
    /// missing. Only its builder is asked, so no store is opened.
    #[test]
    fn the_items_last_and_a_later_version_finds_them() {
        let store = keyring::default::default_credential_builder();
        assert!(matches!(
            store.persistence(),
            CredentialPersistence::UntilDelete
        ));
        // Under another account the owner's item would be missing after an update.
        assert_eq!(ACCOUNT, "Intellect V2");
    }

    #[test]
    fn a_missing_item_is_no_error_and_each_other_problem_has_its_own() {
        let ours = found(Ok("an item".to_owned()), "macos").unwrap();
        assert_eq!(ours.unwrap().text(), "an item");
        assert!(found(Err(Error::NoEntry), "macos").unwrap().is_none());
        let not_a_text = Error::BadEncoding(vec![0xff]);
        assert!(found(Err(not_a_text), "macos").unwrap().is_none());

        let why = || Box::new(io::Error::other("why"));
        for (system, no_access, failed) in [
            ("linux", StoreError::Locked, StoreError::Missing),
            ("macos", StoreError::Missing, StoreError::Refused),
            ("windows", StoreError::Missing, StoreError::Refused),
        ] {
            let read = |error| found(Err(error), system).unwrap_err();
            assert_eq!(read(Error::NoStorageAccess(why())), no_access);
            assert_eq!(read(Error::PlatformFailure(why())), failed);
            let too_long = Error::TooLong("user".to_owned(), 1);
            assert_eq!(read(too_long), StoreError::Refused);
        }
    }
}
