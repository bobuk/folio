//! Ids of threads, messages and suggestions (SPEC §2): a thread is `t` and 4 base32
//! characters, a message is `<thread>.<n>`, a suggestion is `s` and 4 base32 characters, an
//! option of a decision is `o` and 4 (unique in its decision).
//! Block ids are free text (`goal`, `p1`, `r1`): the agent or the person picks them.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Lowercase base32 with no look-alikes (Crockford's alphabet): digits first, so the
/// id of number n sorts by n.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// How many ids 4 base32 characters hold.
pub const ID_SPACE: u32 = 32 * 32 * 32 * 32;

fn encode(n: u32) -> Option<String> {
    (n < ID_SPACE).then(|| {
        (0..4)
            .rev()
            .map(|i| ALPHABET[((n >> (5 * i)) & 31) as usize] as char)
            .collect()
    })
}

fn decode(s: &str) -> Option<u32> {
    if s.len() != 4 {
        return None;
    }
    s.bytes().try_fold(0u32, |n, b| {
        let d = ALPHABET.iter().position(|&a| a == b)?;
        Some(n * 32 + d as u32)
    })
}

macro_rules! short_id {
    ($name:ident, $prefix:literal, $what:literal) => {
        #[doc = concat!("The id of a ", $what, ": `", $prefix, "` and 4 base32 characters.")]
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name(String);

        impl $name {
            /// The id of number `n`; `None` when `n` does not fit in 4 characters.
            pub fn from_number(n: u32) -> Option<Self> {
                encode(n).map(|s| Self(format!("{}{s}", $prefix)))
            }

            /// The number this id encodes.
            pub fn number(&self) -> u32 {
                decode(&self.0[1..]).unwrap_or(0)
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl FromStr for $name {
            type Err = Error;
            fn from_str(s: &str) -> Result<Self, Error> {
                match s.strip_prefix($prefix).and_then(decode) {
                    Some(_) => Ok(Self(s.to_string())),
                    None => Err(Error::invalid(
                        "id",
                        format!(concat!("{} is not a ", $what, " id"), s),
                    )),
                }
            }
        }

        impl TryFrom<String> for $name {
            type Error = Error;
            fn try_from(s: String) -> Result<Self, Error> {
                s.parse()
            }
        }

        impl From<$name> for String {
            fn from(id: $name) -> String {
                id.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

short_id!(ThreadId, "t", "thread");
short_id!(SuggestionId, "s", "suggestion");
short_id!(OptionId, "o", "option");

/// The id of a message: its thread and its place there, from 1 (`t7f2.1`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct MessageId {
    pub thread: ThreadId,
    pub n: u32,
}

impl MessageId {
    pub fn new(thread: ThreadId, n: u32) -> Self {
        MessageId { thread, n }
    }
}

impl FromStr for MessageId {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        let bad = || Error::invalid("id", format!("{s} is not a message id"));
        let (t, n) = s.split_once('.').ok_or_else(bad)?;
        let n: u32 = n.parse().map_err(|_| bad())?;
        if n == 0 || n.to_string().len() != s.len() - t.len() - 1 {
            return Err(bad());
        }
        Ok(MessageId { thread: t.parse()?, n })
    }
}

impl TryFrom<String> for MessageId {
    type Error = Error;
    fn try_from(s: String) -> Result<Self, Error> {
        s.parse()
    }
}

impl From<MessageId> for String {
    fn from(id: MessageId) -> String {
        id.to_string()
    }
}

impl fmt::Display for MessageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.thread, self.n)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("t7f2a", true)]
    #[case("t0001", true)]
    #[case("t7f2", false)]
    #[case("tabcil", false)]
    #[case("x0001", false)]
    #[case("t000u", false)]
    fn thread_ids_are_t_and_four_base32_chars(#[case] s: &str, #[case] ok: bool) {
        assert_eq!(s.parse::<ThreadId>().is_ok(), ok);
    }

    #[rstest]
    #[case("t0001.1", true)]
    #[case("t0001.12", true)]
    #[case("t0001.0", false)]
    #[case("t0001.01", false)]
    #[case("t0001", false)]
    #[case("s0001.1", false)]
    fn message_ids_are_thread_dot_number(#[case] s: &str, #[case] ok: bool) {
        assert_eq!(s.parse::<MessageId>().is_ok(), ok);
    }

    #[test]
    fn ids_are_json_strings() {
        let m = MessageId::new(ThreadId::from_number(1).unwrap(), 2);
        assert_eq!(serde_json::to_string(&m).unwrap(), "\"t0001.2\"");
        assert!(serde_json::from_str::<ThreadId>("\"nope\"").is_err());
    }

    proptest! {
        #[test]
        fn a_number_and_its_id_round_trip(n in 0..ID_SPACE) {
            let t = ThreadId::from_number(n).unwrap();
            prop_assert_eq!(t.number(), n);
            prop_assert_eq!(t.as_str().parse::<ThreadId>().unwrap(), t.clone());
            let s = SuggestionId::from_number(n).unwrap();
            prop_assert_eq!(s.number(), n);
            let m = MessageId::new(t, n + 1);
            prop_assert_eq!(m.to_string().parse::<MessageId>().unwrap(), m);
        }
    }

    #[test]
    fn numbers_past_the_space_have_no_id() {
        assert!(ThreadId::from_number(ID_SPACE).is_none());
    }
}
