//! The rules a host chooses (SPEC §1): standalone files and CM differ in a few places.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Policy {
    /// A thread whose last message is a question holds Done (CM decisions 157, 166:
    /// no Accept with open comments). Standalone allows open threads at Done; the
    /// result lists them.
    pub open_threads_hold: bool,
    /// The agent's decision content is taken as it is, `decided_by = person` too, as
    /// CM's Analyst sends it. Standalone: an agent cannot state the person's choice;
    /// it keeps the person's confirmation only on an unchanged question.
    pub agent_states_person_choice: bool,
    /// Option labels of a decision are unique (standalone: they are the labels of
    /// the file's task list). CM never checked it.
    pub unique_labels: bool,
    /// The agent may finish the document. The person (and CM's daemon) always may.
    pub agent_may_finish: bool,
    /// The person may still change a done document: an edit, a choice, an own answer, a question
    /// or a reply. It stays done, and nobody else writes in it. Off unless the host says so
    /// ([`Policy::with_done_edits`]).
    #[serde(default)]
    pub person_edits_done: bool,
}

impl Policy {
    /// A Markdown file with a coding agent.
    pub const fn standalone() -> Policy {
        Policy {
            open_threads_hold: false,
            agent_states_person_choice: false,
            unique_labels: true,
            agent_may_finish: false,
            person_edits_done: false,
        }
    }

    /// CM's Draft: the rules of cm-model as they are.
    pub const fn cm() -> Policy {
        Policy {
            open_threads_hold: true,
            agent_states_person_choice: true,
            unique_labels: false,
            agent_may_finish: false,
            person_edits_done: false,
        }
    }

    /// The same rules, and the person may change a done document.
    pub const fn with_done_edits(self) -> Policy {
        Policy {
            person_edits_done: true,
            ..self
        }
    }
}
