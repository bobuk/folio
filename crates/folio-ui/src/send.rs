//! Sends what the person wrote: a question at its words, a reply, and the words selected for them.

use folio_core::{CharRange, Kind, Resolution, Selected, ThreadId};

use crate::composer::Composer;
use crate::unfinished::Place;
use crate::win::{Shown, Window, refusal};
use crate::{quotation, texts};

impl Window {
    /// Sends the question being written: an Ask on its words where they are now.
    pub fn send_ask(&mut self) {
        self.keep_typed();
        let Some(c) = self.composer.take() else { return };
        let text = c.edit.text.trim().to_owned();
        if c.words.is_some() {
            return self.send_part(c, text);
        }
        let here = self.snap.document.block(&c.block).is_some();
        let range = match self.snap.document.block(&c.block) {
            Some(b) => match c.anchor.resolve(&b.text()) {
                Resolution::WholeBlock => Ok(None),
                Resolution::Resolved { start, end } => Ok(Some(CharRange { start, end })),
                Resolution::Ambiguous { count } => {
                    Err(texts::tf(self.lang(), "why_ambiguous", &[("n", &count.to_string())]))
                }
                Resolution::Orphaned => Err(texts::t(self.lang(), "why_orphaned").to_owned()),
            },
            None => Err(texts::t(self.lang(), "why_orphaned").to_owned()),
        };
        // All the selected words go with the question, also when the first ones changed.
        let range = range.or_else(|why| {
            if self.about.is_some() && here {
                Ok(None)
            } else {
                Err(why)
            }
        });
        let range = match range {
            Ok(r) if !text.is_empty() => r,
            Ok(_) => {
                self.composer = Some(c);
                return;
            }
            Err(why) => {
                self.error = Some(Shown { at: None, text: why });
                self.composer = Some(c);
                return;
            }
        };
        let kind = Kind::Ask {
            thread: None,
            block: c.block.clone(),
            range,
            text,
            kind: c.kind,
        };
        let kind = self.quoting(self.about.clone(), kind);
        if self.op(kind, None) {
            self.sent();
        } else {
            self.composer = Some(c);
        }
    }

    /// The question was sent.
    fn sent(&mut self) {
        self.about = None;
        if let Some(rec) = self.kept.ask.take() {
            self.forget(&rec.place);
        }
    }

    /// `say` with all the words selected for it: apart from its text where the host keeps them so
    /// ([`Host::wide_quotes`]), else as a quote before it.
    fn quoting(&self, about: Option<Selected>, mut say: Kind) -> Kind {
        let Some(selected) = about else { return say };
        if self.host.wide_quotes() {
            let say = Box::new(say);
            return Kind::Quoting { selected, say };
        }
        if let Kind::Ask { text, .. } | Kind::AskPart { text, .. } | Kind::Reply { text, .. } = &mut say {
            *text = quotation::folded(&selected, text);
        }
        say
    }

    /// Sends a question on words of one part as they were picked. The host looks for them in the
    /// document it has now; refused, the question stays in its field with the reason.
    fn send_part(&mut self, mut c: Composer, text: String) {
        let Some(words) = c.words.clone().filter(|_| !text.is_empty()) else {
            self.composer = Some(c);
            return;
        };
        let block = self.snap.document.block(&c.block);
        let kind = match block.is_some_and(|b| self.about.is_some() && words.find(b).is_err()) {
            // The first words changed: the question is on the block, and says all of them.
            true => Kind::Ask {
                thread: None,
                block: c.block.clone(),
                range: None,
                text,
                kind: c.kind,
            },
            false => Kind::AskPart {
                thread: None,
                block: c.block.clone(),
                words,
                text,
                kind: c.kind,
            },
        };
        let kind = self.quoting(self.about.clone(), kind);
        if let Err(e) = self.op_result(kind, None) {
            self.error = None;
            c.refused = Some(match e.rule().starts_with("part.") {
                true => texts::t(self.lang(), "part_moved").to_owned(),
                false => refusal(self.lang(), &e),
            });
            self.composer = Some(c);
        } else {
            self.sent();
        }
    }

    pub fn send_reply(&mut self, thread: &ThreadId) {
        self.keep_typed();
        let Some(edit) = self.replies.get(thread) else { return };
        let text = edit.text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        let reply = Kind::Reply {
            thread: thread.clone(),
            text,
            kind: self.kind_of_field(Some(thread)),
        };
        let reply = self.quoting(self.reply_about.get(thread).cloned(), reply);
        if self.op(reply, None) {
            self.replies.remove(thread);
            self.reply_about.remove(thread);
            self.reply_kinds.remove(thread);
            self.forget(&Place::Reply(thread.clone()));
            self.look_thread(thread);
        }
    }
}
