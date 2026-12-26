//! The hashes that the password and the recovery code are checked against, the one item of the
//! secret store that holds both, and the making of a code (21 §1, §2, §5).

use api::ops::session::Secret;
use argon2::{Algorithm, Argon2, Params, Version};
use intellect_core::id::PayloadHash;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::hint::black_box;

// 21 §1.
const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;
const LANES: u32 = 1;

/// How many characters a recovery code has.
const CODE: usize = 24;

/// Why a hash, a code or an item could not be made. Nothing here names a secret.
#[derive(Debug)]
pub enum SecretError {
    /// The operating system gave no random bytes.
    Random(getrandom::Error),
    /// There is no memory for the hash, for one.
    Hash(argon2::Error),
    NotWritten(serde_json::Error),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Random(error) => write!(f, "the system gave no random bytes: {error}"),
            Self::Hash(error) => write!(f, "the entry could not be hashed: {error}"),
            Self::NotWritten(error) => write!(f, "the hashes could not be written: {error}"),
        }
    }
}

impl std::error::Error for SecretError {}

/// The owner's item in the secret store.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    /// How both hashes were made. A build with other parameters does not take them for its own.
    made_with: String,
    password: Hash,
    /// `None` until the owner has confirmed one.
    recovery_code: Option<Hash>,
}

/// An Argon2id hash with the salt that was drawn for it.
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Hash {
    salt: [u8; 16],
    hash: [u8; 32],
}

impl Item {
    /// The item of a new owner, who has confirmed no code yet.
    pub fn new(password: &Secret) -> Result<Self, SecretError> {
        Ok(Self {
            made_with: made_with(),
            password: Hash::of(password)?,
            recovery_code: None,
        })
    }

    /// The same item with this code, as `counted` gives it, in place of the one before.
    pub fn with_code(&self, code: &Secret) -> Result<Self, SecretError> {
        Ok(Self {
            recovery_code: Some(Hash::of(code)?),
            ..self.clone()
        })
    }

    /// The same item with this password in place of the one before.
    pub fn with_password(&self, password: &Secret) -> Result<Self, SecretError> {
        Ok(Self {
            password: Hash::of(password)?,
            ..self.clone()
        })
    }

    /// The item after the code was used: it has this password, and no code any more.
    pub fn recovered(&self, password: &Secret) -> Result<Self, SecretError> {
        Ok(Self {
            recovery_code: None,
            ..self.with_password(password)?
        })
    }

    pub fn has_code(&self) -> bool {
        self.recovery_code.is_some()
    }

    pub fn is_password(&self, entry: &Secret) -> Result<bool, SecretError> {
        self.password.is_of(entry)
    }

    /// `entry` as `counted` gives it. Without a code none is right.
    pub fn is_code(&self, entry: &Secret) -> Result<bool, SecretError> {
        let code = self.recovery_code.as_ref();
        code.map_or(Ok(false), |code| code.is_of(entry))
    }

    /// `None` when the text is not an item of this build.
    pub fn read(text: &Secret) -> Option<Self> {
        let item: Self = serde_json::from_str(text.text()).ok()?;
        (item.made_with == made_with()).then_some(item)
    }

    pub fn written(&self) -> Result<Secret, SecretError> {
        let text = serde_json::to_string(self);
        text.map(Secret::new).map_err(SecretError::NotWritten)
    }
}

fn made_with() -> String {
    format!("argon2id v=19 m={MEMORY_KIB} t={PASSES} p={LANES}")
}

impl Hash {
    fn of(secret: &Secret) -> Result<Self, SecretError> {
        let mut salt = [0; 16];
        getrandom::fill(&mut salt).map_err(SecretError::Random)?;
        let hash = argon2id(secret, &salt)?;
        Ok(Self { salt, hash })
    }

    fn is_of(&self, entry: &Secret) -> Result<bool, SecretError> {
        Ok(are_equal(&self.hash, &argon2id(entry, &self.salt)?))
    }
}

fn argon2id(secret: &Secret, salt: &[u8]) -> Result<[u8; 32], SecretError> {
    let mut hash = [0; 32];
    let params = Params::new(MEMORY_KIB, PASSES, LANES, Some(hash.len()));
    let params = params.map_err(SecretError::Hash)?;
    let argon2id = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    let hashed = argon2id.hash_password_into(secret.text().as_bytes(), salt, &mut hash);
    hashed.map_err(SecretError::Hash)?;
    Ok(hash)
}

/// The SHA-256 of a secret, by which two are compared in memory: so the time says neither where
/// they differ nor how long they are. It is never stored.
pub fn digest(secret: &Secret) -> [u8; 32] {
    *PayloadHash::of(secret.text().as_bytes()).as_bytes()
}

/// Looks at every byte, wherever the first difference is.
pub fn are_equal(one: &[u8; 32], other: &[u8; 32]) -> bool {
    let pairs = one.iter().zip(other);
    black_box(pairs.fold(0, |difference, (a, b)| difference | (a ^ b))) == 0
}

/// A recovery code: characters of the base32 alphabet of RFC 4648 from the random source of the
/// operating system.
pub fn new_code() -> Result<Secret, SecretError> {
    let mut random = [0; CODE];
    getrandom::fill(&mut random).map_err(SecretError::Random)?;
    Ok(code_of(&mut random))
}

/// The code of these bytes. They are as secret as the code, so they are zeros afterwards.
fn code_of(random: &mut [u8; CODE]) -> Secret {
    let code = random.iter().map(|byte| base32(*byte)).collect();
    random.fill(0);
    // As if somebody read the zeros, or the compiler could leave them out.
    black_box(random);
    Secret::new(code)
}

/// 32 goes into 256 without a rest, so every character is as likely as any other.
fn base32(byte: u8) -> char {
    char::from(match byte % 32 {
        letter @ 0..26 => b'A' + letter,
        digit => b'2' + (digit - 26),
    })
}

/// A code without what does not count: case, spaces and hyphens.
pub fn counted(code: &Secret) -> Secret {
    // One piece of memory, so that no copy of a part of the code is left behind.
    let mut counted = String::with_capacity(code.text().len());
    let characters = code.text().chars();
    let characters = characters.filter(|one| !one.is_whitespace() && *one != '-');
    counted.extend(characters.map(|one| one.to_ascii_uppercase()));
    Secret::new(counted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn secret(text: &str) -> Secret {
        Secret::new(text.to_owned())
    }

    /// The hash that the numbers of 21 §1 give, written out here a second time.
    fn expected(text: &str, salt: &[u8]) -> [u8; 32] {
        let spec = include_str!("../../../../docs/spec/quality/21-security.md");
        assert!(spec.contains("Argon2id (m=64 MiB, t=3, p=1)"));
        let params = Params::new(65_536, 3, 1, None).unwrap();
        let mut hash = [0; 32];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
            .hash_password_into(text.as_bytes(), salt, &mut hash)
            .unwrap();
        hash
    }

    #[test]
    fn both_secrets_are_kept_as_argon2id_hashes_with_the_stated_parameters() {
        let item = Item::new(&secret("correct horse battery")).unwrap();
        assert!(!item.has_code());
        let item = item.with_code(&secret("ABCDEFGH2345")).unwrap();
        assert!(item.has_code());
        let text = item.written().unwrap();
        let stored: serde_json::Value = serde_json::from_str(text.text()).unwrap();
        assert_eq!(stored["made_with"], "argon2id v=19 m=65536 t=3 p=1");
        let mut salts = BTreeSet::new();
        for (name, hashed) in [
            ("password", "correct horse battery"),
            ("recovery_code", "ABCDEFGH2345"),
        ] {
            let bytes = |part: &str| -> Vec<u8> {
                serde_json::from_value(stored[name][part].clone()).unwrap()
            };
            let salt = bytes("salt");
            assert_eq!(bytes("hash"), expected(hashed, &salt), "{name}");
            assert_eq!(salt.len(), 16);
            assert!(salts.insert(salt), "each hash has a salt of its own");
        }
        assert_eq!(stored.as_object().unwrap().len(), 3);
        for secret in ["horse", "ABCD"] {
            assert!(!text.text().contains(secret));
        }

        let read = Item::read(&text).unwrap();
        assert!(read.is_password(&secret("correct horse battery")).unwrap());
        assert!(!read.is_password(&secret("Correct horse battery")).unwrap());
        assert!(read.is_code(&secret("ABCDEFGH2345")).unwrap());
        assert!(!read.is_code(&secret("ABCDEFGH2346")).unwrap());
    }

    /// Used up and changed are one item, so there is no moment with half of it.
    #[test]
    fn t_api_176_a_recovery_leaves_the_new_password_and_no_code() {
        let (old, new, code) = (secret("an old one"), secret("a new one"), secret("ABCD"));
        let item = Item::new(&old).unwrap();
        assert!(!item.is_code(&secret("")).unwrap());
        let item = item.with_code(&code).unwrap();
        let changed = item.with_password(&new).unwrap();
        assert!(changed.is_password(&new).unwrap() && !changed.is_password(&old).unwrap());
        assert!(changed.is_code(&code).unwrap());
        let recovered = item.recovered(&new).unwrap();
        assert!(recovered.is_password(&new).unwrap() && !recovered.is_password(&old).unwrap());
        assert!(!recovered.has_code() && !recovered.is_code(&code).unwrap());
    }

    #[test]
    fn a_text_that_is_no_item_of_this_build_is_not_read() {
        let item = Item::new(&secret("correct horse battery")).unwrap();
        let text = item.written().unwrap();
        let text = text.text();
        assert!(Item::read(&secret(text)).is_some());
        for other in [
            String::new(),
            "null".to_owned(),
            text.replace("t=3", "t=2"),
            text.replacen('{', r#"{"more":1,"#, 1),
            text.replacen(r#""salt""#, r#""more":1,"salt""#, 1),
            text.replace("password", "passwords"),
        ] {
            assert_ne!(other, text);
            assert!(Item::read(&secret(&other)).is_none(), "{other}");
        }
    }

    #[test]
    fn two_secrets_are_the_same_only_when_every_character_is() {
        let digest = |text: &str| digest(&secret(text));
        let same = |one: &str, other: &str| are_equal(&digest(one), &digest(other));
        assert!(same("", ""));
        assert!(same("correct horse", "correct horse"));
        for other in ["", "correct hors", "correct horse ", "Correct horse"] {
            assert!(!same("correct horse", other), "{other:?}");
        }
        let hash = [7; 32];
        assert!(are_equal(&hash, &hash));
        for at in 0..32 {
            let mut other = hash;
            other[at] ^= 0x80;
            assert!(!are_equal(&hash, &other), "{at}");
            // Two differences do not cancel each other.
            other[(at + 1) % 32] ^= 0x80;
            assert!(!are_equal(&hash, &other), "{at}");
        }
    }

    #[test]
    fn a_code_has_24_random_characters_of_the_base32_alphabet() {
        let alphabet: String = (0..32).map(base32).collect();
        assert_eq!(alphabet, "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567");
        assert!((0..=u8::MAX).all(|byte| base32(byte) == base32(byte % 32)));
        let mut random = [33; 24];
        assert_eq!(code_of(&mut random).text(), "B".repeat(24));
        assert_eq!(random, [0; 24]);
        let codes: BTreeSet<String> = (0..200)
            .map(|_| new_code().unwrap().text().to_owned())
            .collect();
        assert_eq!(codes.len(), 200);
        let mut used = BTreeSet::new();
        for code in codes {
            assert_eq!(code.len(), 24, "{code}");
            used.extend(code.chars());
        }
        // 4,800 random characters hold each one of the 32.
        assert_eq!(
            used.into_iter().collect::<BTreeSet<_>>(),
            alphabet.chars().collect()
        );
    }

    #[test]
    fn case_spaces_and_hyphens_of_a_code_do_not_count() {
        for written in ["ABCD-2345", "abcd2345", " aBcD 2 3\t45\n", "-a-b-c-d-2345-"] {
            assert_eq!(counted(&secret(written)).text(), "ABCD2345", "{written:?}");
        }
        assert_eq!(counted(&secret("ABCD_2345")).text(), "ABCD_2345");
    }

    #[test]
    fn an_error_says_what_could_not_be_made() {
        let error = serde_json::from_str::<u8>("x").unwrap_err();
        let written = format!("the hashes could not be written: {error}");
        assert_eq!(SecretError::NotWritten(error).to_string(), written);
        let error = SecretError::Hash(argon2::Error::OutOfMemory).to_string();
        assert!(
            error.starts_with("the entry could not be hashed: "),
            "{error}"
        );
        let error = SecretError::Random(getrandom::Error::UNEXPECTED).to_string();
        assert!(
            error.starts_with("the system gave no random bytes: "),
            "{error}"
        );
    }
}
