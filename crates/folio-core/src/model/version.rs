//! Content versions (SPEC §2): the first 128 bits of SHA-256 over what a block means,
//! as 32 hex characters. Computed, never stored in the file; every op that changes a
//! block names the version it was made on.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::Error;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ContentVersion([u8; 16]);

impl ContentVersion {
    /// The version of a value: SHA-256 over its JSON, cut to 128 bits. The JSON of a
    /// struct keeps its field order, so the bytes are the same on every run.
    pub(crate) fn of(value: &impl Serialize) -> ContentVersion {
        let bytes = serde_json::to_vec(value).unwrap_or_default();
        let hash = Sha256::digest(&bytes);
        let mut v = [0u8; 16];
        v.copy_from_slice(&hash[..16]);
        ContentVersion(v)
    }
}

impl fmt::Display for ContentVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02x}"))
    }
}

impl fmt::Debug for ContentVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ContentVersion({self})")
    }
}

impl FromStr for ContentVersion {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bad = || Error::invalid("version", format!("{s} is not a content version"));
        if s.len() != 32 || !s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) {
            return Err(bad());
        }
        let mut v = [0u8; 16];
        for (i, out) in v.iter_mut().enumerate() {
            *out = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| bad())?;
        }
        Ok(ContentVersion(v))
    }
}

impl TryFrom<String> for ContentVersion {
    type Error = Error;
    fn try_from(s: String) -> Result<Self, Error> {
        s.parse()
    }
}

impl From<ContentVersion> for String {
    fn from(v: ContentVersion) -> String {
        v.to_string()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn a_version_and_its_hex_round_trip(bytes in any::<[u8; 16]>()) {
            let v = ContentVersion(bytes);
            let s = v.to_string();
            prop_assert_eq!(s.len(), 32);
            prop_assert_eq!(s.parse::<ContentVersion>().unwrap(), v);
        }
    }

    #[test]
    fn a_version_is_a_sha256_prefix() {
        // SHA-256 of the JSON string "" is the hash of the two bytes `""`.
        let v = ContentVersion::of(&"");
        assert_eq!(v.to_string(), "12ae32cb1ec02d01eda3581b127c1fee");
        assert!("12AE32CB1EC02D01EDA3581B127C1FEE".parse::<ContentVersion>().is_err());
    }
}
