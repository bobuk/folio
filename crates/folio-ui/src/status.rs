//! What the agent does, as the window says it (SPEC §5): on a thread («в очереди», «агент
//! отвечает · note», «агент не слушает»), on a decision ([`step`]) and on the one line of the
//! window ([`line`]). Pure: the window gives the time, so tests give theirs.
//!
//! A heartbeat says only that a program polls. An event waits until the agent's own word about
//! it, however long the program polls.

use std::collections::BTreeSet;

use folio_core::{Document, Thread};

use crate::host::{AgentStatus, PickWork};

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

/// What the agent did about the person's current choice of a decision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// It has not said that it saw the choice.
    Waiting,
    /// It saw the choice; the note of its fresh work.
    Seen(String),
    /// It rewrites these blocks now.
    Rewriting(Vec<String>),
    /// It finished with the choice.
    Complete,
}

/// The one line of the window about the agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// The window has just opened and nobody reads the events yet.
    Connecting,
    /// Somebody reads the events; nothing waits.
    Listening,
    /// Somebody reads the events; so many wait for the agent's word.
    Awaiting(usize),
    /// The agent works, and nothing else waits.
    Working { note: String, blocks: Vec<String> },
    /// The agent works on something else; so many events wait.
    Busy(usize),
    /// Events are read, but the agent has said nothing for two minutes about so many.
    Silent(usize),
    /// Nobody reads the events any more.
    Stopped,
}

impl Line {
    /// The person has to call the agent back.
    pub fn needs_person(&self) -> bool {
        matches!(self, Line::Silent(_) | Line::Stopped)
    }
}

fn fresh(at: i64, now: i64) -> bool {
    now - at < FRESH
}

/// The state of a choice at `now`.
pub fn step(p: &PickWork, now: i64) -> Step {
    if p.completed.is_some() {
        return Step::Complete;
    }
    match p.work.as_ref().filter(|w| fresh(w.at, now)) {
        Some(w) if !w.blocks.is_empty() => Step::Rewriting(w.blocks.clone()),
        Some(w) => Step::Seen(w.note.clone()),
        None if p.acked.is_some() => Step::Seen(String::new()),
        None => Step::Waiting,
    }
}

/// The blocks the agent said it rewrites, while its word is fresh.
pub fn rewriting(agent: &AgentStatus, now: i64) -> BTreeSet<String> {
    let works = agent.picks.values().filter_map(|p| p.work.as_ref());
    works
        .filter(|w| fresh(w.at, now))
        .flat_map(|w| w.blocks.iter().cloned())
        .collect()
}

/// The time of the freshest work with what it is on.
fn work(agent: &AgentStatus, now: i64) -> Option<(i64, Line)> {
    let questions = agent.working.values().map(|w| (w.at, &w.note, &[][..]));
    let picks = agent.picks.values().filter_map(|p| p.work.as_ref());
    questions
        .chain(picks.map(|w| (w.at, &w.note, &w.blocks[..])))
        .filter(|(at, ..)| fresh(*at, now))
        .max_by_key(|(at, ..)| *at)
        .map(|(at, note, blocks)| {
            let (note, blocks) = (note.clone(), blocks.to_vec());
            (at, Line::Working { note, blocks })
        })
}

/// Since when each event waits for the agent. One whose work went stale waits again from then;
/// a choice the agent saw waits only while a block must still be rewritten for it.
fn waiting(d: &Document, agent: &AgentStatus, opened: i64, now: i64) -> Vec<i64> {
    let questions = d.threads.iter().filter(|t| t.awaits_answer()).filter_map(|t| {
        let q = &t.messages.last()?.id;
        match agent.working.get(q) {
            Some(w) => (!fresh(w.at, now)).then_some(w.at + FRESH),
            None => Some(agent.asked.get(q).copied().unwrap_or(opened)),
        }
    });
    let picks = agent.picks.values().filter_map(|p| {
        let Some(acked) = p.acked else { return Some(p.at) };
        let last = p.work.as_ref().map_or(acked, |w| w.at);
        (p.completed.is_none() && !p.needs.is_empty() && !fresh(last, now)).then_some(last + FRESH)
    });
    questions.chain(picks).collect()
}

/// What the window says about the agent at `now`; nothing once the document is done.
pub fn line(d: &Document, agent: &AgentStatus, opened: i64, now: i64) -> Option<Line> {
    if d.done() {
        return None;
    }
    let waiting = waiting(d, agent, opened, now);
    let n = waiting.len();
    let beat = agent.last_seen.filter(|_| !agent.stopped);
    let watching = beat.is_some_and(|b| fresh(b, now));
    // An agent with a `wait` loop polls nothing while it works: its own calls speak for it.
    let quiet = || {
        let at = agent.active.filter(|a| !watching && !agent.stopped && fresh(*a, now))?;
        let (note, blocks) = Default::default();
        Some((at, Line::Working { note, blocks }))
    };
    if let Some((at, line)) = work(agent, now).or_else(quiet) {
        // Work begun before the reader stopped says nothing about what came after it.
        let deaf = agent.stopped && agent.last_seen >= Some(at);
        match n {
            0 => return Some(line),
            _ if !deaf => return Some(Line::Busy(n)),
            _ => {}
        }
    }
    if watching {
        // A reader that came back, or any word of the agent, gives it two minutes more.
        let again = agent.since.max(agent.active).unwrap_or(i64::MIN);
        let oldest = waiting.into_iter().map(|at| at.max(again)).min();
        return Some(match oldest {
            None => Line::Listening,
            Some(at) if fresh(at, now) => Line::Awaiting(n),
            Some(_) => Line::Silent(n),
        });
    }
    Some(if !agent.stopped && fresh(opened, now) {
        Line::Connecting
    } else {
        Line::Stopped
    })
}

/// The agent's last sign of life: its last call, or the window's opening when it is later
/// (a window gives the agent two minutes to come).
fn last_sign(agent: &AgentStatus, opened: i64) -> i64 {
    let working = agent.working.values().map(|w| w.at).max();
    if agent.stopped {
        return working.unwrap_or(i64::MIN / 2);
    }
    agent
        .last_seen
        .max(working)
        .max(agent.active)
        .unwrap_or(opened)
        .max(opened)
}

/// Somebody read the events or the agent called within two minutes.
pub fn listening(agent: &AgentStatus, opened: i64, now: i64) -> bool {
    fresh(last_sign(agent, opened), now)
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
