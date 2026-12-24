//! Writing a changed decision over its source, part by part: a box, a brace or the lines of
//! one part change; the other parts, threads between them and attributes folio does not know
//! stay byte for byte.

use std::ops::Range;

use super::Seg;
use super::attrs::AttrList;
use super::decision::{self, Layout, Lines};
use super::lines::Line;
use super::list;
use super::print::Out;
use crate::model::Decision;

/// The lines of a part, in as many pieces as threads cut it into.
type Pieces = Vec<Seg>;

/// Where an option is in the file.
#[derive(Clone, Debug, Default)]
pub(crate) struct OptionSpan {
    pub lines: Pieces,
    /// `[x]` or `[ ]` in the source.
    pub checked: Option<bool>,
    /// The character in the box.
    pub mark: Range<usize>,
    /// The option's brace.
    pub brace: Option<(Range<usize>, AttrList)>,
    /// The end of the first line's words.
    end: usize,
}

/// Where a decision's parts are.
#[derive(Clone, Debug, Default)]
pub(crate) struct DecisionSpan {
    question: Option<Pieces>,
    pub items: Vec<OptionSpan>,
    pub own: Option<Pieces>,
    reason: Option<Pieces>,
    /// The end of the list: where a missing own line goes.
    list_end: Seg,
}

/// The runs of lines `a..=b`; `None` in `file` is a place where threads cut the body.
fn pieces(file: &[Option<Line>], (a, b): Lines) -> Pieces {
    file[a..=b]
        .split(Option::is_none)
        .filter_map(|run| {
            let (first, last) = (run.first()?.as_ref()?, run.last()?.as_ref()?);
            Some(Seg {
                start: first.start,
                end: last.next,
                eol: last.has_eol(),
            })
        })
        .collect()
}

impl DecisionSpan {
    /// The places of `layout` in the file, by the line each body line came from.
    pub fn of(layout: Layout, file: &[Option<Line>]) -> DecisionSpan {
        let last = layout
            .items
            .iter()
            .map(|i| i.lines)
            .chain(layout.own)
            .map(|l| l.1)
            .max();
        let end = last.and_then(|i| file[i]);
        let items = layout.items.into_iter().map(|place| {
            let at = file[place.lines.0].map_or(0, |l| l.start);
            OptionSpan {
                lines: pieces(file, place.lines),
                checked: place.checked,
                mark: at + place.mark..at + place.mark + 1,
                brace: place.brace.map(|(i, attrs)| (at + i..at + place.end, attrs)),
                end: at + place.end,
            }
        });
        DecisionSpan {
            items: items.collect(),
            question: layout.question.map(|l| pieces(file, l)),
            own: layout.own.map(|l| pieces(file, l)),
            reason: layout.reason.map(|l| pieces(file, l)),
            list_end: end.map_or(Seg::default(), |l| Seg {
                start: l.next,
                end: l.next,
                eol: l.has_eol(),
            }),
        }
    }
}

/// Lines in place of all the pieces of a part.
fn replace(out: &mut Out, pieces: &[Seg], lines: &[String]) {
    for (i, seg) in pieces.iter().enumerate() {
        out.replace(*seg, if i == 0 { lines } else { &[] });
    }
}

/// Rewrites only the decision's parts that changed; false when it cannot.
pub(super) fn edit(out: &mut Out, a: &Decision, b: &Decision, ds: &DecisionSpan) -> bool {
    if a.options.len() != ds.items.len() || ds.items.is_empty() || b.options.is_empty() {
        return false;
    }
    if a.question != b.question {
        let Some(q) = ds.question.as_ref().filter(|_| !b.question.is_empty()) else {
            return false;
        };
        replace(out, q, &decision::render_question(b));
    }
    options(out, a, b, ds);
    // A reason that starts with a task item needs an own line before it: with none, the list
    // could take that item for an option.
    let words = |d: &Decision| -> Vec<String> { d.options.iter().map(|o| o.text.clone()).collect() };
    let bound = list::joins_the_list(&b.reason) && (a.reason != b.reason || words(a) != words(b));
    match &ds.own {
        Some(p) if a.own != b.own => replace(out, p, &decision::render_own(b)),
        None if a.own != b.own || bound => out.insert(ds.list_end, &decision::render_own(b), false),
        _ => {}
    }
    if a.reason != b.reason {
        let lines = decision::render_reason(b);
        match &ds.reason {
            Some(p) => replace(out, p, &lines),
            None => out.insert(ds.list_end, &lines, true),
        }
    }
    true
}

fn options(out: &mut Out, a: &Decision, b: &Decision, ds: &DecisionSpan) {
    // The brace an option had, found by its id; by its place only while it has none.
    let base = |i: usize| {
        let old = match &b.options[i].id {
            Some(id) => a.options.iter().position(|o| o.id.as_ref() == Some(id)),
            None => None,
        };
        let old = old.or_else(|| a.options.get(i).filter(|o| o.id.is_none()).map(|_| i))?;
        ds.items[old].brace.as_ref().map(|(_, attrs)| attrs)
    };
    if a.options.len() != b.options.len() {
        let lines: Vec<String> = (0..b.options.len())
            .flat_map(|i| decision::render_option(b, i, base(i)))
            .collect();
        let all: Pieces = ds.items.iter().flat_map(|i| i.lines.clone()).collect();
        return replace(out, &all, &lines);
    }
    // A source an older folio wrote may mark an option beside the own answer: a new choice
    // takes that mark away too, any other change leaves the line.
    let chose = (a.chosen, &a.own) != (b.chosen, &b.own);
    for (i, item) in ds.items.iter().enumerate() {
        let (old, new) = (&a.options[i], &b.options[i]);
        let marked = decision::marked(b, i);
        let remark = decision::marked(a, i) != marked || (chose && item.checked.unwrap_or(false) != marked);
        let same = (&old.label, &old.text) == (&new.label, &new.text) && (old.id.is_none() || old.id == new.id);
        if !same || (remark && item.checked.is_none()) {
            replace(out, &item.lines, &decision::render_option(b, i, base(i)));
            continue;
        }
        if remark {
            out.push(item.mark.clone(), if marked { "x" } else { " " }.to_string());
        }
        let written = item.brace.as_ref().map(|(_, attrs)| attrs);
        let now = decision::state_attrs(b, i, written);
        if now == written.cloned().unwrap_or_default() {
            continue;
        }
        match &item.brace {
            Some((r, _)) if now.tokens.is_empty() => {
                let words = out.src[..r.start].trim_end().len();
                out.push(words..r.end, String::new());
            }
            Some((r, _)) => out.push(r.clone(), now.render()),
            None => out.push(item.end..item.end, format!(" {}", now.render())),
        }
    }
}
