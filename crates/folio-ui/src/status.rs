//! The live status of a thread (SPEC §5): «в очереди», «агент отвечает · note», «агент не
//! слушает». Pure: the window gives the time, so tests give theirs.

use folio_core::Thread;

use crate::host::AgentStatus;

/// How long a status or a call of the agent counts, in seconds.
pub const FRESH: i64 = 120;

/// What the agent does about a thread that waits for an answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    /// The question waits its turn.
    Queued,
    /// The agent works on it; the note says on what.
    Answering(String),
    /// The agent has not called for two minutes.
    NotListening,
}

/// The agent's last sign of life: its last call, or the window's opening when it is later
/// (a window gives the agent two minutes to come).
fn last_sign(agent: &AgentStatus, opened: i64) -> i64 {
    let working = agent.working.values().map(|w| w.at).max();
    agent.last_seen.max(working).unwrap_or(opened).max(opened)
}

/// The agent called within two minutes.
pub fn listening(agent: &AgentStatus, opened: i64, now: i64) -> bool {
    now - last_sign(agent, opened) < FRESH
}

/// The status of a thread at `now`; `None` when it waits for nobody.
pub fn live(thread: &Thread, agent: &AgentStatus, opened: i64, now: i64) -> Option<Live> {
    if !thread.awaits_answer() {
        return None;
    }
    if !listening(agent, opened, now) {
        return Some(Live::NotListening);
    }
    let question = thread.messages.last()?;
    match agent.working.get(&question.id) {
        Some(w) if now - w.at < FRESH => Some(Live::Answering(w.note.clone())),
        _ => Some(Live::Queued),
    }
}

#[cfg(test)]
mod tests {
    use folio_core::{Anchor, Author, Message, MessageId, ThreadId, ThreadState};
    use rstest::rstest;

    use super::*;
    use crate::host::Working;

    fn thread(answered: bool) -> Thread {
        let id = ThreadId::from_number(1).unwrap();
        let mut messages = vec![Message {
            id: MessageId::new(id.clone(), 1),
            author: Author::Person,
            text: "почему?".into(),
            in_reply_to: None,
        }];
        if answered {
            messages.push(Message {
                id: MessageId::new(id.clone(), 2),
                author: Author::Agent,
                text: "потому".into(),
                in_reply_to: Some(MessageId::new(id.clone(), 1)),
            });
        }
        Thread {
            id,
            anchor: Anchor::whole("p1"),
            state: ThreadState::Open,
            messages,
            suggestions: vec![],
        }
    }

    fn agent(seen: Option<i64>, working_at: Option<i64>) -> AgentStatus {
        let mut a = AgentStatus {
            last_seen: seen,
            ..AgentStatus::default()
        };
        if let Some(at) = working_at {
            let to = MessageId::new(ThreadId::from_number(1).unwrap(), 1);
            a.working.insert(
                to,
                Working {
                    note: "reads src/store.rs".into(),
                    at,
                },
            );
        }
        a
    }

    #[rstest]
    #[case::fresh_work(agent(Some(1000), Some(1000)), 1060, Some(Live::Answering("reads src/store.rs".into())))]
    #[case::old_work_is_queued(agent(Some(1100), Some(1000)), 1150, Some(Live::Queued))]
    #[case::no_call_for_two_minutes(agent(Some(1000), None), 1200, Some(Live::NotListening))]
    #[case::a_new_window_gives_two_minutes(agent(None, None), 1060, Some(Live::Queued))]
    fn a_waiting_thread_says_what_the_agent_does(#[case] a: AgentStatus, #[case] now: i64, #[case] want: Option<Live>) {
        assert_eq!(live(&thread(false), &a, 1000, now), want);
    }

    #[test]
    fn an_answered_thread_has_no_status() {
        assert_eq!(live(&thread(true), &agent(None, None), 0, 10_000), None);
    }
}
