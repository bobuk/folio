//! Ordinary Markdown as a document (SPEC §3.1): no `folio: 1`, no ids, and nothing in it is
//! folio's: `{#id}`, `q>`, `a>` and `own:` are words. The source is never written. What people
//! and agents add ([`Notes`]) is kept by the host apart from it and read over it here: the
//! threads, the lists a person made decisions, and the ids of the sections.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::checklist::{self, List, SIZES};
use super::lines::{self, Line};
use super::place;
use super::sections::{self, Known, Sect};
use super::{Parsed, SpanMap, front};
use crate::error::{Error, Result, Thing};
use crate::model::{
    Attrs, Author, Block, Content, ContentVersion, Decision, DecisionOption, DocState, Document, OptionId, Thread,
};

/// What is kept about an ordinary Markdown file, apart from it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notes {
    pub state: DocState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_at: Option<i64>,
    pub sections: Vec<Known>,
    pub decisions: Vec<Agreed>,
    pub threads: Vec<Thread>,
}

/// A list of boxes that a person made a decision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    /// The id of its block.
    pub block: String,
    /// The section it is in.
    pub section: String,
    /// The words right before the list: they tell it from another list with the same options.
    #[serde(default)]
    pub lead: String,
    /// No other list of the section had the same options.
    #[serde(default)]
    pub only: bool,
    pub options: Vec<DecisionOption>,
    /// The boxes as they were in the file when the person agreed.
    #[serde(default)]
    pub marked: Vec<bool>,
    #[serde(default)]
    pub chosen: Option<usize>,
    #[serde(default)]
    pub own: Option<String>,
    pub decided_by: Author,
    #[serde(default)]
    pub confirmed_at: Option<ContentVersion>,
}

/// A decision whose list is not in the file as it was: its choice is kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LostChoice {
    pub block: String,
    /// The words that stood before the list.
    pub question: String,
    pub options: Vec<DecisionOption>,
    pub chosen: Option<usize>,
    pub own: Option<String>,
    pub decided_by: Author,
    /// More than one list may be it; `false`: none is.
    pub ambiguous: bool,
}

/// One option of a [`Checklist`], with its box as the file has it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListOption {
    pub label: String,
    pub text: String,
    pub marked: bool,
}

/// A list of boxes a person may make a decision. Until then it is text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checklist {
    pub block: String,
    /// The version of the block it was seen in.
    pub version: ContentVersion,
    /// Its place among such lists of the block, from 0.
    pub number: usize,
    /// The words right before it.
    pub lead: String,
    pub options: Vec<ListOption>,
}

impl Checklist {
    /// The options with a mark.
    pub fn marked(&self) -> Vec<usize> {
        (0..self.options.len()).filter(|&i| self.options[i].marked).collect()
    }
}

/// A decision block and the list it is made of.
#[derive(Clone, Debug)]
pub(crate) struct Live {
    /// The index in [`Notes::decisions`].
    pub agreed: usize,
    pub list: usize,
}

/// A run of lines of the file that is one block.
#[derive(Clone, Debug)]
pub(crate) struct Piece {
    pub block: String,
    /// The index of its section.
    pub section: usize,
    /// Its lines without blank ones around them, `from..to`.
    pub body: (usize, usize),
    pub live: Option<Live>,
}

/// What the parser of ordinary Markdown knows of a file.
#[derive(Clone, Debug)]
pub(crate) struct Plain {
    pub lines: Vec<Line>,
    pub sections: Vec<Sect>,
    pub lists: Vec<List>,
    /// One for each block of the document, in order.
    pub pieces: Vec<Piece>,
    pub notes: Notes,
    lost: Vec<(usize, bool)>,
}

/// The file says it is folio's, also with a version this folio does not read or a front matter
/// that is broken: it is not ordinary Markdown.
pub fn claims_folio(src: &str) -> bool {
    let from = src.len() - src.trim_start_matches('\u{feff}').len();
    let all = lines::split(src, from);
    if let Some((f, _)) = front::find(src, &all) {
        let named = f.keys.iter().any(|(k, _)| k == "folio");
        return named || front::read(&src[all[0].next..f.close]).folio.is_some();
    }
    let mut open = all.iter().map(|l| l.text(src)).skip_while(|t| t.trim().is_empty());
    let fence = open.next().is_some_and(|t| t.trim_end() == "---");
    fence
        && open
            .take_while(|t| !t.trim().is_empty())
            .any(|t| t.starts_with("folio:"))
}

/// Reads ordinary Markdown with what is kept about it. Never fails: every text is Markdown.
pub fn parse_plain(src: &str, notes: &Notes) -> Parsed {
    let bom = if src.starts_with('\u{feff}') { 3 } else { 0 };
    let all = lines::split(src, bom);
    // A line `---` with words of the text under it is a rule, not a front matter.
    let found = front::find(src, &all).filter(|(f, n)| !f.keys.is_empty() || *n == 2);
    let (body_start, first_line) = found.as_ref().map_or((bom, 0), |(f, n)| (f.range.end, *n));
    let mut doc = Document::default();
    if let Some((f, _)) = &found {
        let read = front::read(&src[all[0].next..f.close]);
        doc.meta.title = read.meta.title;
        doc.meta.extra = read.meta.extra;
    }
    doc.meta.state = notes.state;
    doc.meta.done_at = notes.done_at;
    let mut sections = sections::split(src, body_start, first_line, &all);
    let mut reserved: BTreeSet<String> = notes.decisions.iter().map(|d| d.block.clone()).collect();
    reserved.extend(notes.decisions.iter().map(|d| d.section.clone()));
    reserved.extend(notes.threads.iter().map(|t| t.block().to_string()));
    sections::name(&mut sections, &notes.sections, reserved);
    let lists = checklist::find(src, body_start, &all);
    let mut plain = Plain {
        lines: all,
        sections,
        lists,
        pieces: Vec::new(),
        notes: notes.clone(),
        lost: Vec::new(),
    };
    plain.cut(src);
    doc.blocks = plain.pieces.iter().map(|p| plain.block(src, p)).collect();
    doc.threads = notes
        .threads
        .iter()
        .map(|t| place::of(&plain, src, &doc.blocks, t))
        .collect();
    Parsed {
        src: src.to_string(),
        doc,
        diagnostics: Vec::new(),
        folio: false,
        map: SpanMap {
            eol: lines::eol(src),
            body_start,
            front: found.map(|(f, _)| f),
            ..SpanMap::default()
        },
        plain: Some(Box::new(plain)),
    }
}

impl Plain {
    /// The section list `i` is in.
    fn section_of(&self, i: usize) -> usize {
        let at = self.lists[i].lines().0;
        self.sections.iter().rposition(|s| s.body.0 <= at).unwrap_or(0)
    }

    /// The words right before list `i`: the lines over it up to a blank one.
    fn lead(&self, src: &str, i: usize) -> String {
        let from = self.sections[self.section_of(i)].body.0;
        let to = sections::trim(src, &self.lines, (from, self.lists[i].lines().0)).1;
        let over = (from..to).rev().take_while(|&l| !self.lines[l].blank(src)).last();
        over.map_or(String::new(), |first| sections::join(src, &self.lines, (first, to)))
    }

    /// By their words alone: a number or a letter before them says only the place.
    fn same_options(&self, i: usize, want: &[DecisionOption]) -> bool {
        let options = self.lists[i].options();
        let words = |all: &'_ [DecisionOption]| {
            let mut w: Vec<String> = all.iter().map(|o| o.text.clone()).collect();
            w.sort();
            w
        };
        words(&options) == words(want)
    }

    /// The list `a` is about: the one with its options after the same words, in its section or,
    /// with such words, elsewhere; or, when it was the only one there, the only one there now.
    /// The error: how many it may be.
    fn seek(&self, src: &str, a: &Agreed) -> std::result::Result<usize, usize> {
        let home = self.sections.iter().position(|s| s.id == a.section);
        let all: Vec<usize> = (0..self.lists.len())
            .filter(|&i| self.same_options(i, &a.options))
            .collect();
        let near: Vec<usize> = all
            .iter()
            .copied()
            .filter(|&i| Some(self.section_of(i)) == home)
            .collect();
        let led =
            |of: &[usize]| -> Vec<usize> { of.iter().copied().filter(|&i| self.lead(src, i) == a.lead).collect() };
        match led(&near).as_slice() {
            [one] => return Ok(*one),
            [] => {}
            many => return Err(many.len()),
        }
        if let ([one], true) = (near.as_slice(), a.only) {
            return Ok(*one);
        }
        if !near.is_empty() || a.lead.is_empty() {
            return Err(near.len());
        }
        match led(&all).as_slice() {
            [one] => Ok(*one),
            many => Err(many.len()),
        }
    }

    /// Finds the lists of the decisions and cuts the sections into blocks.
    fn cut(&mut self, src: &str) {
        let mut live: Vec<Live> = Vec::new();
        for (agreed, a) in self.notes.decisions.iter().enumerate() {
            match self.seek(src, a) {
                Ok(list) if live.iter().all(|l| l.list != list) => live.push(Live { agreed, list }),
                Ok(_) => self.lost.push((agreed, false)),
                Err(count) => self.lost.push((agreed, count > 1)),
            }
        }
        live.sort_by_key(|l| l.list);
        let mut taken: BTreeSet<String> = self.sections.iter().map(|s| s.id.clone()).collect();
        taken.extend(self.notes.decisions.iter().map(|a| a.block.clone()));
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (section, s) in self.sections.iter().enumerate() {
            let of: Vec<&Live> = live.iter().filter(|l| self.section_of(l.list) == section).collect();
            if of.is_empty() {
                let block = if used.insert(s.id.clone()) {
                    s.id.clone()
                } else {
                    sections::free(&s.id, &taken)
                };
                taken.insert(block.clone());
                self.pieces.push(Piece {
                    block,
                    section,
                    body: s.body,
                    live: None,
                });
                continue;
            }
            let mut from = s.body.0;
            for (n, l) in of.iter().enumerate() {
                let to = match n + 1 == of.len() {
                    true => s.body.1,
                    false => self.lists[l.list].lines().1 + 1,
                };
                let wanted = &self.notes.decisions[l.agreed].block;
                let foreign = self.sections.iter().any(|o| o.id == *wanted && o.id != s.id);
                let block = if !foreign && used.insert(wanted.clone()) {
                    wanted.clone()
                } else {
                    sections::free(wanted, &taken)
                };
                taken.insert(block.clone());
                self.pieces.push(Piece {
                    block,
                    section,
                    body: sections::trim(src, &self.lines, (from, to)),
                    live: Some((*l).clone()),
                });
                from = to;
            }
        }
    }

    /// The lines of a decision's question and reason.
    pub fn around(&self, src: &str, p: &Piece, list: usize) -> [(usize, usize); 2] {
        let (first, last) = self.lists[list].lines();
        let cut = |r| sections::trim(src, &self.lines, r);
        [cut((p.body.0, first)), cut((last + 1, p.body.1))]
    }

    /// The first block of its section has the heading.
    fn heading(&self, p: &Piece) -> Option<String> {
        let first = self.pieces.iter().find(|o| o.section == p.section)?;
        let heading = self.sections[p.section].heading.clone()?;
        (first.block == p.block && !heading.is_empty()).then_some(heading)
    }

    fn block(&self, src: &str, p: &Piece) -> Block {
        let text = |r| sections::join(src, &self.lines, r);
        let content = match &p.live {
            None => Content::Text { text: text(p.body) },
            Some(live) => {
                let [question, reason] = self.around(src, p, live.list);
                let a = &self.notes.decisions[live.agreed];
                let mut options = self.lists[live.list].options();
                // The options may have another order now: the choice and the ids go by the words.
                let mut free: Vec<usize> = (0..a.options.len()).collect();
                let mut chosen = None;
                for (i, o) in options.iter_mut().enumerate() {
                    let same = |j: &usize| a.options[*j].text == o.text;
                    if let Some(at) = free.iter().position(same) {
                        let was = free.remove(at);
                        o.id = a.options[was].id.clone();
                        chosen = chosen.or((a.chosen == Some(was)).then_some(i));
                    }
                }
                Content::Decision(Decision {
                    question: text(question),
                    options,
                    chosen,
                    own: a.own.clone(),
                    recommended: None,
                    reason: text(reason),
                    decided_by: a.decided_by,
                    confirmed_at: a.confirmed_at,
                    waits: None,
                    product: false,
                })
            }
        };
        Block {
            id: p.block.clone(),
            section: None,
            heading: self.heading(p),
            attrs: Attrs::default(),
            author: Author::Agent,
            depends_on: Vec::new(),
            rewrite: false,
            seen: true,
            content,
        }
    }

    /// The other lists of the section with the same options.
    fn twins(&self, i: usize) -> Vec<usize> {
        let options = self.lists[i].options();
        let same = |j: &usize| *j != i && self.section_of(*j) == self.section_of(i) && self.same_options(*j, &options);
        (0..self.lists.len()).filter(same).collect()
    }

    /// The lists that may become decisions, with their index.
    fn offers(&self, src: &str, doc: &Document) -> Vec<(usize, Checklist)> {
        let mut out: Vec<(usize, Checklist)> = Vec::new();
        for (i, l) in self.lists.iter().enumerate() {
            let decided = self.pieces.iter().any(|p| p.live.as_ref().is_some_and(|x| x.list == i));
            let lead = self.lead(src, i);
            // Two lists that read the same cannot be told apart later.
            let twice = self.twins(i).into_iter().any(|j| self.lead(src, j) == lead);
            if decided || twice || !SIZES.contains(&l.items.len()) {
                continue;
            }
            let at = l.lines().0;
            let inside = |p: &&Piece| p.body.0 <= at && at < p.body.1;
            let Some(b) = self.pieces.iter().find(inside).and_then(|p| doc.block(&p.block)) else {
                continue;
            };
            let options = l.options().into_iter().zip(l.marked());
            let list = Checklist {
                block: b.id.clone(),
                version: b.content_version(),
                number: out.iter().filter(|(_, o)| o.block == b.id).count(),
                lead,
                options: options
                    .map(|(o, marked)| ListOption {
                        label: o.label,
                        text: o.text,
                        marked,
                    })
                    .collect(),
            };
            out.push((i, list));
        }
        out
    }

    /// The decisions as they are now in `doc`, and the lost ones as they were.
    fn agreed(&self, src: &str, doc: &Document) -> Vec<Agreed> {
        let now = |i: usize, a: &Agreed| -> Option<Agreed> {
            let of = |p: &&Piece| p.live.as_ref().is_some_and(|l| l.agreed == i);
            let p = self.pieces.iter().find(of)?;
            let list = p.live.as_ref()?.list;
            let d = doc.block(&p.block)?.content.decision()?;
            Some(Agreed {
                block: p.block.clone(),
                section: self.sections[p.section].id.clone(),
                lead: self.lead(src, list),
                only: self.twins(list).is_empty(),
                options: d.options.clone(),
                marked: a.marked.clone(),
                chosen: d.chosen,
                own: d.own.clone(),
                decided_by: d.decided_by,
                confirmed_at: d.confirmed_at,
            })
        };
        let all = self.notes.decisions.iter().enumerate();
        all.map(|(i, a)| now(i, a).unwrap_or_else(|| a.clone())).collect()
    }
}

/// What the file itself says: `b` may differ from `a` only in the rest.
fn same_text(a: &Document, b: &Document) -> bool {
    let words = |x: &Content, y: &Content| match (x, y) {
        (Content::Text { text: x }, Content::Text { text: y }) => x == y,
        (Content::Decision(x), Content::Decision(y)) => {
            x.question_version() == y.question_version() && x.reason == y.reason
        }
        _ => false,
    };
    let block = |(x, y): (&Block, &Block)| x.id == y.id && x.heading == y.heading && words(&x.content, &y.content);
    a.meta.title == b.meta.title
        && a.meta.extra == b.meta.extra
        && a.tldr == b.tldr
        && a.preamble == b.preamble
        && a.blocks.len() == b.blocks.len()
        && a.blocks.iter().zip(&b.blocks).all(block)
}

impl Parsed {
    /// Ordinary Markdown: read by [`parse_plain`], and its source is never written.
    pub fn ordinary(&self) -> bool {
        self.plain.is_some()
    }

    /// The lists of 2 to 6 boxes a person may make decisions; none in a folio file.
    pub fn checklists(&self) -> Vec<Checklist> {
        let of = |p: &Plain| p.offers(&self.src, &self.doc).into_iter().map(|(_, l)| l).collect();
        self.plain.as_deref().map_or(Vec::new(), of)
    }

    /// Decisions whose list the file does not have any more, or has more than once.
    pub fn lost_choices(&self) -> Vec<LostChoice> {
        let Some(p) = self.plain.as_deref() else {
            return Vec::new();
        };
        let choice = |&(i, ambiguous): &(usize, bool)| {
            let a = p.notes.decisions[i].clone();
            LostChoice {
                block: a.block,
                question: a.lead,
                options: a.options,
                chosen: a.chosen,
                own: a.own,
                decided_by: a.decided_by,
                ambiguous,
            }
        };
        p.lost.iter().map(choice).collect()
    }

    /// What is to be kept so that the file reads as `doc`. Refused when `doc` has other text:
    /// the text is the file's, and folio does not write it.
    pub fn notes(&self, doc: &Document) -> Result<Notes> {
        let Some(p) = self.plain.as_deref().filter(|_| same_text(&self.doc, doc)) else {
            return Err(Error::refused(
                "ordinary",
                "this is ordinary Markdown: folio keeps what is said about it and never changes its text",
            ));
        };
        Ok(Notes {
            state: doc.meta.state,
            done_at: doc.meta.done_at,
            sections: p.sections.iter().map(Sect::known).collect(),
            decisions: p.agreed(&self.src, doc),
            threads: doc.threads.clone(),
        })
    }

    /// Makes `seen` a decision with nothing chosen: what is to be kept, and the id of its block.
    /// Refused when the list is not there as the person saw it.
    pub fn agree(&self, doc: &Document, seen: &Checklist) -> Result<(Notes, String)> {
        let mut notes = self.notes(doc)?;
        let block = doc
            .block(&seen.block)
            .ok_or_else(|| Error::not_found(Thing::Block, &seen.block))?;
        let p = self.plain.as_deref().expect("the notes are of ordinary Markdown");
        let offers = p.offers(&self.src, &self.doc);
        let Some((i, _)) = offers.iter().find(|(_, l)| l == seen) else {
            return Err(Error::Stale {
                what: Thing::Block,
                id: seen.block.clone(),
                current: block.content_version().to_string(),
            });
        };
        let section = &p.sections[p.section_of(*i)].id;
        let mut options = p.lists[*i].options();
        for (n, o) in (1..).zip(options.iter_mut()) {
            o.id = OptionId::from_number(n);
        }
        let mut taken: BTreeSet<String> = p
            .pieces
            .iter()
            .filter(|p| p.live.is_some())
            .map(|p| p.block.clone())
            .collect();
        taken.extend(p.sections.iter().map(|s| s.id.clone()).filter(|id| id != section));
        let id = sections::free(section, &taken);
        notes.decisions.push(Agreed {
            block: id.clone(),
            section: section.clone(),
            lead: seen.lead.clone(),
            only: p.twins(*i).is_empty(),
            options,
            marked: p.lists[*i].marked(),
            chosen: None,
            own: None,
            decided_by: Author::Agent,
            confirmed_at: None,
        });
        Ok((notes, id))
    }
}
