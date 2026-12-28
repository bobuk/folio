//! Ops on the kind of the person's messages and on the work an instruction asks for: the
//! person says the kind and takes back, the agent reports. No other op touches either.

use super::Changes;
use crate::error::{Error, Result, Thing};
use crate::model::{Activation, Author, InstructionState, Message, MessageId, MessageKind, Report};

impl Message {
    /// A new message of the person; an instruction starts open.
    pub(super) fn by_person(id: MessageId, text: String, kind: MessageKind) -> Message {
        let activations = match kind {
            MessageKind::Question => Vec::new(),
            MessageKind::Instruction => vec![Activation::default()],
        };
        Message {
            id,
            author: Author::Person,
            text,
            in_reply_to: None,
            kind: Some(kind),
            activations,
            selected: None,
        }
    }
}

impl Changes {
    fn message_mut(&mut self, id: &MessageId) -> Result<&mut Message> {
        self.thread_mut(&id.thread)?
            .messages
            .iter_mut()
            .find(|m| &m.id == id)
            .ok_or_else(|| Error::not_found(Thing::Message, id))
    }

    pub(super) fn set_kind(&mut self, id: &MessageId, kind: MessageKind) -> Result<()> {
        let m = self.message_mut(id)?;
        if m.author != Author::Person {
            return Err(Error::refused("kind.author", "only the person's message has a kind"));
        }
        if m.kind == Some(kind) {
            self.noop = true;
            return Ok(());
        }
        m.kind = Some(kind);
        match kind {
            MessageKind::Instruction => m.activations.push(Activation::default()),
            MessageKind::Question => {
                if let Some(a) = m.activations.last_mut() {
                    a.withdrawn = true;
                }
            }
        }
        Ok(())
    }

    pub(super) fn report(&mut self, id: &MessageId, activation: u32, report: Report) -> Result<()> {
        let text = report.text.trim().to_string();
        if text.is_empty() {
            return Err(Error::invalid(
                "report.text",
                "a report says what changed, or why nothing did",
            ));
        }
        let report = Report { text, ..report };
        let m = self.message_mut(id)?;
        let Some(current) = m.activation() else {
            return Err(Error::refused(
                "report.kind",
                format!("message {id} is not an instruction"),
            ));
        };
        let withdrawn = m.instruction_state() == Some(InstructionState::Withdrawn);
        if activation != current || withdrawn {
            let ended = if withdrawn { " (withdrawn)" } else { "" };
            return Err(Error::Stale {
                what: Thing::Message,
                id: id.to_string(),
                current: format!("{current}{ended}"),
            });
        }
        let a = &mut m.activations[current as usize - 1];
        match &a.report {
            None => a.report = Some(report),
            Some(r) if *r == report => self.noop = true,
            Some(_) => {
                return Err(Error::refused(
                    "report.decided",
                    format!("instruction {id} has another report already"),
                ));
            }
        }
        Ok(())
    }
}
