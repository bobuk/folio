//! What a device may do to a document: the closed list [`Act`], each one an act the window has.
//! The person is the only author there is: nothing here takes one, and an act of an agent has no
//! name. A field nobody knows refuses the call.

use std::cell::Cell;

use folio_core::{CharRange, ContentVersion, Document, Error, Kind, MessageId, MessageKind, Op, PartRange};
use folio_core::{Selected, SuggestionId, Thing, ThreadId};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Relay;
use crate::host::actions::{self, Asked, Decided, Doing, Done, decided};
use crate::host::share::hex;
use crate::host::{Applied, HostError, Result};

/// The longest text of one act, in bytes.
const TEXT: usize = 64 * 1024;

/// An answer: a status as in HTTP, and JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: Value,
}

impl Reply {
    pub fn ok(body: Value) -> Reply {
        Reply { status: 200, body }
    }

    pub fn refused(status: u16, rule: &str, message: &str) -> Reply {
        Reply {
            status,
            body: json!({ "rule": rule, "message": message }),
        }
    }

    /// The one answer for an id nobody has, another person's document and one not shared.
    pub fn no_document() -> Reply {
        Reply::refused(404, "no_document", "no such document")
    }

    pub fn malformed(why: &str) -> Reply {
        Reply::refused(400, "malformed", why)
    }

    /// A refusal of the host. Its own words go out only where they cannot name a file of this
    /// computer.
    pub fn error(e: &HostError) -> Reply {
        match e {
            HostError::Core(e) => {
                let status = match e {
                    Error::NotFound { .. } => 404,
                    Error::Stale { .. } => 409,
                    Error::Refused { .. } => 422,
                    Error::Invalid { .. } => 400,
                };
                let mut r = Reply::refused(status, e.rule(), &e.to_string());
                if let Error::Stale { current, .. } = e {
                    r.body["current"] = json!(current);
                }
                r
            }
            HostError::Done(_) => Reply::refused(422, "done", "the document is done; reopen it to change it"),
            HostError::Clash { .. } => {
                let words = "the same part was changed in the file too: that change stays; redo yours on the new text";
                Reply::refused(409, "clash", words)
            }
            HostError::Missing(_)
            | HostError::NotFolio(_)
            | HostError::Check(..)
            | HostError::Unwritable(_)
            | HostError::Unknown(_) => Reply::refused(
                503,
                "unreadable",
                "the document cannot be used now; look at it on the computer",
            ),
            HostError::Io(_) => Reply::refused(503, "failed", "the computer could not do it; try again"),
            _ => Reply::refused(422, "refused", "the document does not take it now"),
        }
    }

    /// Trying the same action again may go otherwise.
    fn passes(&self) -> bool {
        self.status == 503
    }

    fn kept(&self) -> Value {
        json!({ "status": self.status, "body": self.body })
    }

    fn of_kept(v: &Value) -> Reply {
        let status = v["status"].as_u64().and_then(|s| u16::try_from(s).ok());
        Reply {
            status: status.unwrap_or(500),
            body: v["body"].clone(),
        }
    }
}

/// Refuses when the decisions of `doc` are not those of `seen`: one changed, came or went.
fn same_decisions(doc: &Document, seen: &Decided) -> Result<()> {
    let now = decided(doc);
    let new = now.iter().find(|(id, v)| seen.get(*id) != Some(*v));
    if let Some((id, v)) = new {
        return Err(HostError::Core(Error::Stale {
            what: Thing::Block,
            id: id.clone(),
            current: v.to_string(),
        }));
    }
    match seen.keys().find(|id| !now.contains_key(*id)) {
        Some(gone) => Err(HostError::Core(Error::NotFound {
            what: Thing::Block,
            id: gone.clone(),
        })),
        None => Ok(()),
    }
}

/// Everything a device may do. An op the window does not have, or that only an agent does, is not
/// here and has no way in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case", deny_unknown_fields)]
pub enum Act {
    /// Asks or instructs about a block, or about characters of its text in version `base`.
    Ask {
        block: String,
        #[serde(default)]
        range: Option<CharRange>,
        #[serde(default)]
        base: Option<ContentVersion>,
        text: String,
        #[serde(default)]
        kind: MessageKind,
        /// All the words selected, when the place above cannot hold them.
        #[serde(default)]
        selected: Option<Selected>,
    },
    /// The same about words of one part of a decision, as they were seen.
    AskPart {
        block: String,
        words: PartRange,
        text: String,
        #[serde(default)]
        kind: MessageKind,
        /// All the words selected, when the place above cannot hold them.
        #[serde(default)]
        selected: Option<Selected>,
    },
    Reply {
        thread: ThreadId,
        text: String,
        #[serde(default)]
        kind: MessageKind,
        /// All the words selected, when the place above cannot hold them.
        #[serde(default)]
        selected: Option<Selected>,
    },
    SetKind {
        message: MessageId,
        kind: MessageKind,
    },
    Pick {
        block: String,
        option: usize,
        base: ContentVersion,
    },
    Own {
        block: String,
        text: String,
        base: ContentVersion,
    },
    Edit {
        block: String,
        text: String,
        base: ContentVersion,
    },
    Accept {
        suggestion: SuggestionId,
        base: ContentVersion,
    },
    Reject {
        suggestion: SuggestionId,
    },
    Close {
        thread: ThreadId,
    },
    ReopenThread {
        thread: ThreadId,
    },
    /// `decisions`: the version of every decision as the person saw them. With it the document is
    /// finished only when they are the decisions it has now.
    Done {
        #[serde(default)]
        decisions: Option<Decided>,
    },
    Reopen {},
}

impl Act {
    fn text(&self) -> Option<&str> {
        match self {
            Act::Ask { text, .. }
            | Act::AskPart { text, .. }
            | Act::Reply { text, .. }
            | Act::Own { text, .. }
            | Act::Edit { text, .. } => Some(text),
            _ => None,
        }
    }

    fn selected(&self) -> Option<&Selected> {
        match self {
            Act::Ask { selected, .. } | Act::AskPart { selected, .. } | Act::Reply { selected, .. } => {
                selected.as_ref()
            }
            _ => None,
        }
    }

    /// Why the call is refused before anything looks at the document.
    fn wrong(&self) -> Option<Reply> {
        let ranged = matches!(
            self,
            Act::Ask {
                range: Some(_),
                base: None,
                ..
            }
        );
        if ranged {
            return Some(Reply::malformed("a range needs the version it counts in: `base`"));
        }
        let text = self.text()?;
        if text.trim().is_empty() {
            return Some(Reply::malformed("the text is empty"));
        }
        let quoted = self.selected().map_or(0, |s| s.text.len());
        let long = || Reply::refused(413, "too_long", "the text is too long");
        (text.len().max(quoted) > TEXT).then(long)
    }

    /// The person's op in the window for it, on `doc` at `now`. `None`: the window would do
    /// nothing, since the person chose that very option already.
    pub fn op(&self, doc: &Document, now: i64) -> Result<Option<Op>> {
        let words = |t: &String| t.trim().to_string();
        let kind = match self.clone() {
            Act::Ask {
                block,
                range,
                base,
                text,
                kind,
                selected,
            } => {
                if let (Some(base), Some(b)) = (base, doc.block(&block))
                    && b.content_version() != base
                {
                    return Err(HostError::Core(Error::Stale {
                        what: Thing::Block,
                        id: block,
                        current: b.content_version().to_string(),
                    }));
                }
                let ask = Kind::Ask {
                    thread: None,
                    block,
                    range,
                    text: words(&text),
                    kind,
                };
                quoting(selected, ask)
            }
            Act::AskPart {
                block,
                words: seen,
                text,
                kind,
                selected,
            } => {
                let ask = Kind::AskPart {
                    thread: None,
                    block,
                    words: seen,
                    text: words(&text),
                    kind,
                };
                quoting(selected, ask)
            }
            Act::Reply {
                thread,
                text,
                kind,
                selected,
            } => {
                let reply = Kind::Reply {
                    thread,
                    text: words(&text),
                    kind,
                };
                quoting(selected, reply)
            }
            Act::SetKind { message, kind } => Kind::SetKind { message, kind },
            Act::Pick { block, option, base } => {
                let d = doc.block(&block).filter(|b| b.content_version() == base);
                let d = d.and_then(|b| b.content.decision());
                if d.is_some_and(|d| d.chosen == Some(option) && d.own.is_none() && d.confirmed()) {
                    return Ok(None);
                }
                Kind::Pick {
                    block,
                    option,
                    base: Some(base),
                }
            }
            Act::Own { block, text, base } => Kind::Own {
                block,
                text: words(&text),
                base: Some(base),
            },
            Act::Edit { block, text, base } => Kind::Edit {
                block,
                base: Some(base),
                text: words(&text),
            },
            Act::Accept { suggestion, base } => Kind::Accept { suggestion, base },
            Act::Reject { suggestion } => Kind::Reject { suggestion },
            Act::Close { thread } => Kind::CloseThread { thread },
            Act::ReopenThread { thread } => Kind::ReopenThread { thread },
            Act::Done { decisions } => {
                if let Some(seen) = &decisions
                    && !doc.done()
                {
                    same_decisions(doc, seen)?;
                }
                Kind::Done { at: now }
            }
            Act::Reopen {} => Kind::Reopen,
        };
        Ok(Some(Op::person(kind)))
    }
}

/// `say` with the words selected for it.
fn quoting(selected: Option<Selected>, say: Kind) -> Kind {
    match selected {
        Some(selected) => Kind::Quoting {
            selected,
            say: Box::new(say),
        },
        None => say,
    }
}

/// What the device hears of an act that was done: ids only. The document as it is now is another
/// call.
fn done(a: Option<&Applied>) -> Reply {
    let events = a.map(|a| a.events.as_slice()).unwrap_or_default();
    let events = events.iter().map(|e| {
        json!({
            "id": e.id,
            "event": e.event,
            "block": e.block,
            "thread": e.thread,
            "message": e.message,
            "suggestion": e.suggestion,
        })
    });
    Reply::ok(json!({
        "changed": a.is_some_and(|a| !a.changes.noop),
        "events": events.collect::<Vec<_>>(),
        // The file had lost parts of folio's last version; that one is kept beside folio's files.
        "kept_aside": a.is_some_and(|a| a.conflict.is_some()),
    }))
}

/// An id of an action: the device makes it, once for each act.
fn is_id(id: &str) -> bool {
    let fits = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    (8..=64).contains(&id.len()) && id.bytes().all(fits)
}

const BAD_ID: &str = "an action needs an id of 8 to 64 letters, digits, `-` and `_`";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Body {
    action: String,
    op: Value,
}

fn asked(key: &[u8; 32], document: &str, action: String, request: Value) -> Asked {
    Asked {
        action,
        device: hex(key),
        document: document.to_string(),
        request,
    }
}

/// `POST /documents/{id}/actions`. The right is asked before the body is judged, so a stranger
/// learns nothing, and again under the document's lock, where it is held until the act is over.
pub(super) fn act(relay: &Relay, key: &[u8; 32], id: &str, body: Value) -> Result<Option<Reply>> {
    let Some(file) = relay.share().permit(key, id)?.map(|p| p.doc) else {
        return Ok(None);
    };
    let body: Body = match serde_json::from_value(body) {
        Ok(b) => b,
        Err(e) => return Ok(Some(Reply::malformed(&e.to_string()))),
    };
    if !is_id(&body.action) {
        return Ok(Some(Reply::malformed(BAD_ID)));
    }
    let act: Act = match serde_json::from_value(body.op.clone()) {
        Ok(a) => a,
        Err(e) => return Ok(Some(Reply::malformed(&e.to_string()))),
    };
    if let Some(wrong) = act.wrong() {
        return Ok(Some(wrong));
    }
    let asked = asked(key, id, body.action, body.op);
    let now = relay.now();
    let gone = Cell::new(false);
    let how = Doing {
        permit: &|| match relay.share().permit(key, id)? {
            Some(p) => Ok(p),
            None => {
                gone.set(true);
                Err(HostError::NotFound("no such document".into()))
            }
        },
        op: &|doc| act.op(doc, now),
        answer: &|out| {
            let r = match out {
                Ok(a) => done(a.as_ref()),
                Err(e) => Reply::error(e),
            };
            (!r.passes()).then(|| r.kept())
        },
        go_on: &*relay.inner.watch,
    };
    let out = actions::perform(&file, &asked, &how, now);
    if gone.get() {
        return Ok(None);
    }
    Ok(Some(match out? {
        Done::Now(v) | Done::Before(v) => Reply::of_kept(&v),
        Done::Reused => {
            let words = "this id was given to another action; a new action needs a new id";
            Reply::refused(409, "action_reused", words)
        }
    }))
}

/// `GET /documents/{id}/actions/{action}`: the answer that got lost.
pub(super) fn saved(relay: &Relay, key: &[u8; 32], id: &str, action: &str) -> Result<Option<Reply>> {
    let Some(file) = relay.share().permit(key, id)?.map(|p| p.doc) else {
        return Ok(None);
    };
    if !is_id(action) {
        return Ok(Some(Reply::malformed(BAD_ID)));
    }
    let asked = asked(key, id, action.to_string(), Value::Null);
    let kept = actions::answer_of(&file, &asked, relay.now())?;
    if relay.share().permit(key, id)?.is_none() {
        return Ok(None);
    }
    let none = || Reply::refused(404, "no_action", "no such action of this device; it was not done");
    Ok(Some(kept.as_ref().map_or_else(none, Reply::of_kept)))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::the_author(json!({ "do": "reply", "thread": "t1", "text": "x", "by": "agent" }))]
    #[case::the_author_of_done(json!({ "do": "done", "by": "agent" }))]
    #[case::the_time_of_done(json!({ "do": "done", "at": 1 }))]
    #[case::an_answer(json!({ "do": "answer", "thread": "t1", "text": "x" }))]
    #[case::a_rewrite(json!({ "do": "revise", "block": "p1", "text": "x" }))]
    #[case::a_report(json!({ "do": "report", "message": "t1.1", "activation": 1 }))]
    #[case::a_whole_document(json!({ "do": "write", "blocks": [] }))]
    #[case::an_op_of_the_model(json!({ "op": "done", "at": 1 }))]
    #[case::a_pick_without_its_version(json!({ "do": "pick", "block": "d1", "option": 0 }))]
    #[case::a_file(json!({ "do": "edit", "path": "/tmp/x", "text": "x" }))]
    fn only_acts_of_the_person_have_a_name(#[case] op: Value) {
        assert!(serde_json::from_value::<Act>(op).is_err());
    }

    #[rstest]
    #[case("0123abcd", true)]
    #[case("a-b_c-d-e", true)]
    #[case("short", false)]
    #[case("../../etc", false)]
    fn an_action_id_is_a_plain_word(#[case] id: &str, #[case] ok: bool) {
        assert_eq!(is_id(id), ok);
    }

    #[test]
    fn a_refusal_names_no_file_of_the_computer() {
        let path = std::path::PathBuf::from("/work/ann/secret/plan.md");
        for e in [
            HostError::Missing(path.clone()),
            HostError::NotFolio(path.clone()),
            HostError::Check(path.clone(), Vec::new()),
            HostError::Refused("a text with /work/ann/secret".into()),
            HostError::Unknown("a text with /work/ann/secret".into()),
            HostError::Clash {
                what: "p1".into(),
                kept: path,
            },
        ] {
            let said = Reply::error(&e).body.to_string();
            assert!(!said.contains("/work") && !said.contains("secret"), "{e:?}: {said}");
        }
    }
}
