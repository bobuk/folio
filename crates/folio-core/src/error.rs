//! Why an operation was refused, and the exit code each refusal has in the CLI (SPEC §5).

use std::fmt;

/// What an id names, for messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Block,
    Thread,
    Message,
    Suggestion,
}

impl fmt::Display for Thing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Thing::Block => "block",
            Thing::Thread => "thread",
            Thing::Message => "message",
            Thing::Suggestion => "suggestion",
        })
    }
}

/// Exit codes of SPEC §5.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExitCode {
    Ok = 0,
    Usage = 2,
    NotFound = 3,
    Refused = 4,
    PreconditionFailed = 5,
    NotFolio = 6,
    CheckErrors = 7,
}

impl ExitCode {
    pub fn code(self) -> i32 {
        self as i32
    }
}

/// A refused operation. `rule()` names the rule for every surface; nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("{what} {id} does not exist")]
    NotFound { what: Thing, id: String },
    /// A precondition failed: the op was made on another version. `current` is the
    /// version now, so the writer redoes the op on it.
    #[error("{}", stale(.what, .id, .current))]
    Stale { what: Thing, id: String, current: String },
    /// A rule of the document refuses the op.
    #[error("{message}")]
    Refused { rule: &'static str, message: String },
    /// The input is not well formed (an id, a version).
    #[error("{message}")]
    Invalid { rule: &'static str, message: String },
}

/// A message moves by activations of its instruction, everything else by content versions.
fn stale(what: &Thing, id: &str, current: &str) -> String {
    match what {
        Thing::Message => {
            format!(
                "instruction {id} is now at activation {current}; this report is on another one, nothing is written"
            )
        }
        _ => format!("{what} {id} moved on to version {current}; redo on the new text"),
    }
}

impl Error {
    pub fn rule(&self) -> &'static str {
        match self {
            Error::NotFound { what, .. } => match what {
                Thing::Block => "no_block",
                Thing::Thread => "no_thread",
                Thing::Message => "no_message",
                Thing::Suggestion => "no_suggestion",
            },
            Error::Stale { .. } => "stale",
            Error::Refused { rule, .. } | Error::Invalid { rule, .. } => rule,
        }
    }

    pub fn exit_code(&self) -> ExitCode {
        match self {
            Error::NotFound { .. } => ExitCode::NotFound,
            Error::Stale { .. } => ExitCode::PreconditionFailed,
            Error::Refused { .. } => ExitCode::Refused,
            Error::Invalid { .. } => ExitCode::Usage,
        }
    }

    pub(crate) fn not_found(what: Thing, id: impl fmt::Display) -> Error {
        Error::NotFound {
            what,
            id: id.to_string(),
        }
    }

    pub(crate) fn refused(rule: &'static str, message: impl Into<String>) -> Error {
        Error::Refused {
            rule,
            message: message.into(),
        }
    }

    pub(crate) fn invalid(rule: &'static str, message: impl Into<String>) -> Error {
        Error::Invalid {
            rule,
            message: message.into(),
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case(Error::not_found(Thing::Block, "p1"), 3, "no_block")]
    #[case(Error::Stale { what: Thing::Block, id: "p1".into(), current: "ab".into() }, 5, "stale")]
    #[case(Error::refused("done", "x"), 4, "done")]
    #[case(Error::invalid("id", "x"), 2, "id")]
    fn every_error_has_an_exit_code_and_a_rule(#[case] e: Error, #[case] code: i32, #[case] rule: &str) {
        assert_eq!(e.exit_code().code(), code);
        assert_eq!(e.rule(), rule);
    }
}
