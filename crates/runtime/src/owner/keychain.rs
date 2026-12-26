//! The secret store of the computer: the Keychain of macOS, the Credential Manager of Windows and
//! the Secret Service of Linux (21 §2). Only `tests/keychain.rs` opens it, on the machines of the
//! workflow and never on the computer of a person.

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

    /// Some wallets of Linux show no item while they are locked. The two other systems say so.
    fn hides_items(&self) -> bool {
        OS == "linux"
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
    // The library has no case of its own for these.
    if let Error::PlatformFailure(why) = error
        && let Some(named) = named(&format!("{why:?}"), system)
    {
        return named;
    }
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

/// The words of the systems themselves, and what they say.
const NAMED: [(&str, &str, StoreError); 5] = [
    // errSecInteractionNotAllowed and errSecInteractionRequired: macOS would have to ask the
    // person and must not. That is its answer for a locked keychain without a screen.
    ("macos", "-25308", StoreError::Locked),
    ("macos", "-25315", StoreError::Locked),
    (
        "linux",
        "org.freedesktop.Secret.Error.IsLocked",
        StoreError::Locked,
    ),
    (
        "linux",
        "org.freedesktop.DBus.Error.NoReply",
        StoreError::NoAnswer,
    ),
    (
        "linux",
        "org.freedesktop.DBus.Error.Timeout",
        StoreError::NoAnswer,
    ),
];

fn named(why: &str, system: &str) -> Option<StoreError> {
    let mut all = NAMED.into_iter();
    let found = all.find(|(of, words, _)| *of == system && why.contains(words));
    found.map(|(_, _, error)| error)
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

        let locked = "D-Bus error: Object is locked (org.freedesktop.Secret.Error.IsLocked)";
        for (system, why, expected) in [
            ("macos", "Error { code: -25308 }", StoreError::Locked),
            ("macos", "Error { code: -25315 }", StoreError::Locked),
            // The person said no, and a password was wrong.
            ("macos", "Error { code: -128 }", StoreError::Refused),
            ("macos", "Error { code: -25293 }", StoreError::Refused),
            ("macos", locked, StoreError::Refused),
            ("linux", locked, StoreError::Locked),
            (
                "linux",
                "D-Bus error: late (org.freedesktop.DBus.Error.NoReply)",
                StoreError::NoAnswer,
            ),
            (
                "linux",
                "D-Bus error: late (org.freedesktop.DBus.Error.Timeout)",
                StoreError::NoAnswer,
            ),
            ("linux", "Error { code: -25308 }", StoreError::Missing),
            ("windows", locked, StoreError::Refused),
        ] {
            let error = Error::PlatformFailure(Box::new(io::Error::other(why)));
            assert_eq!(problem(&error, system), expected, "{system}: {why}");
        }
        assert_eq!(Keychain.hides_items(), OS == "linux");
    }
}
