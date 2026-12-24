//! Ops on threads: ask, reply, answer, suggest, accept, reject, close, reanchor.

use super::{Changes, CharRange};
use crate::error::{Error, Result, Thing};
use crate::model::{
    Anchor, Author, Content, ContentVersion, Message, MessageId, MessageKind, Resolution, Suggestion, SuggestionId,
    SuggestionStatus, Thread, ThreadId, ThreadState,
};

impl Changes {
    pub(super) fn thread_mut(&mut self, id: &ThreadId) -> Result<&mut Thread> {
        self.document
            .threads
            .iter_mut()
            .find(|t| &t.id == id)
            .ok_or_else(|| Error::not_found(Thing::Thread, id))
    }

    fn open_thread_mut(&mut self, id: &ThreadId) -> Result<&mut Thread> {
        let t = self.thread_mut(id)?;
        if t.closed() {
            return Err(Error::refused("thread.closed", "the thread is closed; reopen it first"));
        }
        Ok(t)
    }

    /// The anchor of `range` in a block's current text.
    pub(super) fn anchor(&self, block: &str, range: Option<CharRange>) -> Result<Anchor> {
        let b = self
            .document
            .block(block)
            .ok_or_else(|| Error::not_found(Thing::Block, block))?;
        match range {
            None => Ok(Anchor::whole(block)),
            Some(r) => Anchor::capture(block, &b.text(), r.start, r.end)
                .ok_or_else(|| Error::refused("ask.range", "the range is outside the block text")),
        }
    }

    /// A new thread at `anchor` with the person's message.
    pub(super) fn ask(&mut self, id: Option<ThreadId>, anchor: Anchor, text: String, kind: MessageKind) -> Result<()> {
        let threads = &self.document.threads;
        let id = match id {
            Some(id) if threads.iter().any(|t| t.id == id) => {
                return Err(Error::refused("thread.id", format!("thread {id} exists")));
            }
            Some(id) => id,
            None => {
                let next = threads.iter().map(|t| t.id.number() + 1).max().unwrap_or(1);
                ThreadId::from_number(next).ok_or_else(|| Error::refused("thread.id", "no thread ids left"))?
            }
        };
        self.document.threads.push(Thread {
            anchor,
            state: ThreadState::Open,
            messages: vec![Message::by_person(MessageId::new(id.clone(), 1), text, kind)],
            suggestions: Vec::new(),
            id,
        });
        Ok(())
    }

    /// The person's next message in a thread.
    pub(super) fn reply(&mut self, id: &ThreadId, text: String, kind: MessageKind) -> Result<()> {
        let t = self.open_thread_mut(id)?;
        t.messages.push(Message::by_person(t.next_message_id(), text, kind));
        Ok(())
    }

    /// The agent's answer to `to`, or to the person's latest message; an answer to `to` with
    /// the same words as one already there is a no-op.
    pub(super) fn answer(&mut self, id: &ThreadId, to: Option<MessageId>, text: String) -> Result<()> {
        let t = self.open_thread_mut(id)?;
        let in_reply_to = match to {
            Some(to) => {
                let q = t.message(&to).ok_or_else(|| Error::not_found(Thing::Message, &to))?;
                if q.author != Author::Person {
                    return Err(Error::refused("answer.to", "only a question takes an answer"));
                }
                let again = t
                    .messages
                    .iter()
                    .any(|m| m.in_reply_to.as_ref() == Some(&to) && m.author == Author::Agent && m.text == text);
                if again {
                    self.noop = true;
                    return Ok(());
                }
                Some(to)
            }
            None => t.last_question().map(|m| m.id.clone()),
        };
        t.messages.push(Message {
            id: t.next_message_id(),
            author: Author::Agent,
            text,
            in_reply_to,
            kind: None,
            activations: Vec::new(),
        });
        Ok(())
    }

    pub(super) fn suggest(
        &mut self,
        thread: &ThreadId,
        id: Option<SuggestionId>,
        to: Option<MessageId>,
        base: ContentVersion,
        text: String,
    ) -> Result<()> {
        let block = self.open_thread_mut(thread)?.block().to_string();
        let b = self.block_at(&block, Some(base))?;
        if !matches!(b.content, Content::Text { .. }) {
            return Err(Error::refused(
                "suggest.decision",
                "a suggestion changes text, not a decision",
            ));
        }
        let all: Vec<u32> = self
            .document
            .threads
            .iter()
            .flat_map(|t| &t.suggestions)
            .map(|s| s.id.number())
            .collect();
        let id = match id {
            Some(id) if all.contains(&id.number()) => {
                return Err(Error::refused("suggestion.id", format!("suggestion {id} exists")));
            }
            Some(id) => id,
            None => SuggestionId::from_number(all.iter().map(|n| n + 1).max().unwrap_or(1))
                .ok_or_else(|| Error::refused("suggestion.id", "no suggestion ids left"))?,
        };
        let t = self.thread_mut(thread)?;
        if let Some(to) = &to
            && t.message(to).is_none()
        {
            return Err(Error::not_found(Thing::Message, to));
        }
        t.suggestions.push(Suggestion {
            id,
            in_reply_to: to,
            base,
            text,
            status: SuggestionStatus::Proposed,
        });
        Ok(())
    }

    fn find_suggestion(&self, id: &SuggestionId) -> Result<(ThreadId, Suggestion)> {
        self.document
            .suggestion(id)
            .map(|(t, s)| (t.id.clone(), s.clone()))
            .ok_or_else(|| Error::not_found(Thing::Suggestion, id))
    }

    fn set_status(&mut self, thread: &ThreadId, id: &SuggestionId, status: SuggestionStatus) -> Result<()> {
        let t = self.thread_mut(thread)?;
        if let Some(s) = t.suggestions.iter_mut().find(|s| &s.id == id) {
            s.status = status;
        }
        Ok(())
    }

    /// Accepts a suggestion: its words replace the anchored ones, as the person's edit.
    /// An ambiguous or orphaned anchor refuses it: it never widens to the whole block.
    pub(super) fn accept(&mut self, id: &SuggestionId, base: ContentVersion) -> Result<()> {
        let (thread, s) = self.find_suggestion(id)?;
        match s.status {
            SuggestionStatus::Proposed => {}
            SuggestionStatus::Stale => {}
            _ => {
                return Err(Error::refused(
                    "suggestion.decided",
                    "the suggestion is decided already",
                ));
            }
        }
        let stale = |current: String| Error::Stale {
            what: Thing::Suggestion,
            id: id.to_string(),
            current,
        };
        if base != s.base {
            return Err(stale(s.base.to_string()));
        }
        let anchor = self
            .document
            .thread(&thread)
            .map(|t| t.anchor.clone())
            .unwrap_or_else(|| Anchor::whole(""));
        let b = self.block_at(&anchor.block, Some(s.base)).map_err(|e| match e {
            Error::Stale { current, .. } => stale(current),
            other => other,
        })?;
        let place = b.resolve(&anchor);
        let Content::Text { text } = &mut b.content else {
            return Err(Error::refused(
                "suggest.decision",
                "a suggestion changes text, not a decision",
            ));
        };
        let start = match place {
            Resolution::WholeBlock => {
                *text = s.text.clone();
                None
            }
            Resolution::Resolved { start, end } => {
                let r = crate::model::byte_range(text, start..end);
                text.replace_range(r, &s.text);
                Some(start)
            }
            Resolution::Ambiguous { .. } | Resolution::Orphaned => {
                return Err(Error::refused(
                    "suggestion.anchor",
                    "the thread's words are not found once; anchor the thread again first",
                ));
            }
        };
        let new_anchor = start
            .and_then(|at| Anchor::capture(&anchor.block, text, at, at + s.text.chars().count()))
            .unwrap_or_else(|| Anchor::whole(&anchor.block));
        b.rewrite = false;
        let block = anchor.block.clone();
        self.touch(&block, Author::Person);
        self.mark_dependents(&block);
        self.text_changed = true;
        self.set_status(&thread, id, SuggestionStatus::Accepted)?;
        self.thread_mut(&thread)?.anchor = new_anchor;
        Ok(())
    }

    pub(super) fn reject(&mut self, id: &SuggestionId) -> Result<()> {
        let (thread, s) = self.find_suggestion(id)?;
        if matches!(s.status, SuggestionStatus::Accepted | SuggestionStatus::Rejected) {
            return Err(Error::refused(
                "suggestion.decided",
                "the suggestion is decided already",
            ));
        }
        self.set_status(&thread, id, SuggestionStatus::Rejected)
    }

    /// Closes or reopens a thread; doing it twice is a no-op.
    pub(super) fn set_thread_state(&mut self, id: &ThreadId, close: bool) -> Result<()> {
        let t = self.thread_mut(id)?;
        let state = if close { ThreadState::Closed } else { ThreadState::Open };
        let same = t.state == state;
        t.state = state;
        self.noop = same;
        Ok(())
    }

    pub(super) fn reanchor(
        &mut self,
        id: &ThreadId,
        find: impl FnOnce(&mut Self, &str) -> Result<Anchor>,
    ) -> Result<()> {
        let block = self.thread_mut(id)?.block().to_string();
        let anchor = find(self, &block)?;
        self.thread_mut(id)?.anchor = anchor;
        Ok(())
    }
}
