//! What a selection of the page is about (SPEC §7): the place its comment belongs to and all the
//! words, as they are in the source. A comment holds to one place: words of one block or part as
//! they are, words of several to the first of them, words of a message to its thread. The rest of
//! what was selected goes with the message ([`Selected`]).
//!
//! The words the window itself adds (the name of a section, «Рекомендую») are copied with a
//! selection, but a comment does not quote them: no words of a language go into the file.

use folio_core::{Anchor, Content, Document, MessageId, PartKind, PartRange, Selected, Thread, ThreadId};
use rune::{ElementInfo, SelectedText, TextSelection};

use crate::composer::drawn_at;
use crate::picked::{self, Drawn};
use crate::unfinished::Place;
use crate::win::Window;
use crate::{pieces, texts, threads};

/// Where a comment on a selection goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum About {
    /// A question at a place of the text.
    Text(Place),
    /// A reply in an open thread.
    Thread(ThreadId, Selected),
}

/// Where one drawn text of the page is from.
#[derive(Clone, Debug, PartialEq)]
enum Home {
    /// The words of a text block.
    Words(String),
    /// A part of a decision.
    Part(Drawn),
    /// Something else a block says: its heading, a comparison of its versions.
    Block(String),
    /// The title, the TL;DR or the text before the blocks.
    Page,
}

impl Home {
    fn block(&self) -> Option<&str> {
        match self {
            Home::Words(b) | Home::Block(b) => Some(b),
            Home::Part(at) => Some(&at.block),
            Home::Page => None,
        }
    }
}

/// The words of one home, and their place when it is clear.
struct Piece {
    home: Home,
    text: String,
    at: Option<Place>,
}

/// What a block says now, or said when its field opened, stands beside the field under these.
const BESIDE_FIELD: [&str; 4] = ["edit-now", "edit-was", "own-now", "own-was"];

/// The words of `path` are beside the open field of their block, not in the block itself.
pub(crate) fn beside_field(path: &str) -> bool {
    BESIDE_FIELD.iter().any(|key| within(path, key))
}

/// The part of `path` after the key that starts with `mark`: `(goal, b0/#1)` of
/// `doc/block-goal/b0/#1` for `block-`.
fn under<'a>(path: &'a str, mark: &str) -> Option<(&'a str, &'a str)> {
    let mut at = 0;
    path.split('/').find_map(|part| {
        at += part.len() + 1;
        Some((part.strip_prefix(mark)?, path.get(at..).unwrap_or("")))
    })
}

/// The drawn text `t` is of reads `whole`.
fn reads(t: &SelectedText, whole: &str) -> bool {
    let is = |w: &str| w.len() == t.len() && w.get(t.range()) == Some(t.text());
    is(whole) || is(whole.trim())
}

fn within(path: &str, key: &str) -> bool {
    path.split('/').any(|p| p == key)
}

/// Everything the block says that the window may draw as one plain text.
fn says(d: &Document, block: &str, t: &SelectedText) -> bool {
    let Some(b) = d.block(block) else { return false };
    let is = |whole: &str| reads(t, whole);
    b.heading.as_deref().is_some_and(is)
        || match &b.content {
            Content::Text { .. } => false,
            Content::Decision(dec) => {
                is(&dec.question)
                    || is(&dec.reason)
                    || dec.own.as_deref().is_some_and(is)
                    || dec.options.iter().any(|o| is(&o.label) || is(&o.text))
            }
        }
}

/// `None`: words of the window, not of the document.
fn home(s: &Window, t: &SelectedText) -> Option<Home> {
    let (d, path) = (&s.snap.document, t.path());
    if let Some((block, ..)) = pieces::of_path(path) {
        return d.block(block).map(|_| Home::Words(block.to_owned()));
    }
    if let Some((at, _)) = Drawn::of_path(path) {
        return Some(Home::Part(at));
    }
    let ours = || texts::is_word(s.lang(), |w| reads(t, w));
    // A comparison of two versions, the reasons of a change, and what a block says now or said
    // before beside its open field; the titles are the window's.
    let compared = ["compare-", "reason-", "version-view", "version-why-"].iter();
    let compared = compared.chain(&BESIDE_FIELD).any(|m| under(path, m).is_some()) && !ours();
    if let Some((block, _)) = under(path, "block-") {
        return (compared || says(d, block, t)).then(|| Home::Block(block.to_owned()));
    }
    let title = || within(path, "head") && d.meta.title.as_deref().is_some_and(|w| reads(t, w));
    let page = compared || within(path, "preamble") || within(path, "tldr") && !ours() || title();
    page.then_some(Home::Page)
}

/// The words of `texts`, all of one home, from its source where they are found there.
fn piece<'a>(s: &Window, home: Home, texts: &[&SelectedText], drawn: impl Fn(&str) -> Option<&'a str>) -> Piece {
    let d = &s.snap.document;
    let mut text = texts.iter().map(|t| t.text()).collect::<Vec<_>>().join("\n");
    let mut at = None;
    match &home {
        Home::Words(id) => {
            let full = d.block(id).map(|b| b.text()).unwrap_or_default();
            if let Some(r) = picked::in_words(&full, texts, drawn) {
                at = Anchor::capture(id, &full, r.start, r.end).map(Place::Ask);
            }
            if let Some(Place::Ask(a)) = &at {
                text = a.quote.clone();
            }
        }
        Home::Part(part) => {
            let dec = d.block(&part.block).and_then(|b| b.content.decision());
            let words: Option<PartRange> = dec.and_then(|dec| picked::in_part(part, dec, texts, drawn));
            if let Some(words) = words {
                if let Some(a) = words.picked(&part.block) {
                    text = a.quote;
                }
                let block = part.block.clone();
                at = Some(Place::AskPart { block, words });
            }
        }
        Home::Block(_) | Home::Page => {}
    }
    Piece {
        home,
        text: text.trim().to_owned(),
        at,
    }
}

/// How two pieces stand together: blocks apart, a label before its text, parts on lines.
fn between(a: &Home, b: &Home) -> &'static str {
    match (a, b) {
        (Home::Part(x), Home::Part(y)) if x.block == y.block && x.option.is_some() && x.option == y.option => {
            let label = x.kind == PartKind::OptionLabel && y.kind == PartKind::OptionText;
            if label { " " } else { "\n" }
        }
        _ if a.block().is_some() && a.block() == b.block() => "\n",
        _ => "\n\n",
    }
}

/// What a selection over the text is about; `None`: nothing a comment can be on. The drawn texts
/// `els` say where in the source the words are. With none of them the answer still is whether a
/// comment can be on the words, but not the exact place.
pub(crate) fn about(s: &Window, sel: &TextSelection, els: &[ElementInfo]) -> Option<About> {
    let drawn = |path: &str| drawn_at(els, path);
    let texts: Vec<_> = sel.texts().iter().filter(|t| !t.text().trim().is_empty()).collect();
    let d = &s.snap.document;
    if let Some((id, _)) = texts.first().and_then(|t| under(t.path(), "thread-")) {
        let t = d.threads.iter().find(|t| t.id.as_str() == id)?;
        return of_thread(s, t, &texts, drawn);
    }
    let mut groups: Vec<(Home, Vec<&SelectedText>)> = Vec::new();
    for t in texts {
        let Some(home) = home(s, t) else { continue };
        match groups.last_mut() {
            Some((h, all)) if *h == home && !matches!(home, Home::Page) => all.push(t),
            _ => groups.push((home, vec![t])),
        }
    }
    let mut all: Vec<Piece> = groups.into_iter().map(|(h, t)| piece(s, h, &t, drawn)).collect();
    if let [one] = &mut all[..]
        && let Some(at) = one.at.take()
    {
        return Some(About::Text(at));
    }
    let mut blocks: Vec<String> = Vec::new();
    for b in all.iter().filter_map(|p| p.home.block()) {
        if !blocks.iter().any(|x| x == b) {
            blocks.push(b.to_owned());
        }
    }
    // Words that are on no block stand before the first one.
    let first = blocks.first().or(d.blocks.first().map(|b| &b.id))?.clone();
    let mine = all.iter_mut().filter(|p| p.home.block() == Some(first.as_str()));
    let at = mine.filter_map(|p| p.at.take()).next();
    let mut text = String::new();
    for (i, p) in all.iter().enumerate() {
        if i > 0 {
            text.push_str(between(&all[i - 1].home, &p.home));
        }
        text.push_str(&p.text);
    }
    if text.trim().is_empty() {
        return None;
    }
    let at = at.unwrap_or_else(|| Place::Ask(Anchor::whole(&first)));
    Some(About::Text(at.with(Some(Selected { text, blocks, of: None }))))
}

/// The words of a message, without «Кто: » before them.
fn said<'a>(
    who: &str,
    words: &str,
    rest: &str,
    t: &SelectedText,
    drawn: impl Fn(&str) -> Option<&'a str>,
) -> Option<String> {
    // The name above a message of several paragraphs is no text of its Markdown.
    let of_text = |p: &str| {
        p.strip_prefix('b')
            .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
    };
    if !rest.split('/').any(of_text) {
        return None;
    }
    let (src, name) = threads::drawn(who, words);
    // Only of the name, which begins the first text. An image in the line makes more texts of it, and
    // each counts its bytes from its own start.
    if rest.split('/').next() == Some("b0") && t.range().end <= name {
        return None;
    }
    let found = drawn(t.path()).and_then(|whole| picked::source(&src, rest, t, whole));
    let text = match found {
        Some(r) => src.get(r.start.max(name)..r.end.max(name))?.to_owned(),
        None => t.text().to_owned(),
    };
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Words selected in one thread: a reply in it, or, when it is closed, a new question on its block.
fn of_thread<'a>(
    s: &Window,
    t: &Thread,
    texts: &[&SelectedText],
    drawn: impl Fn(&str) -> Option<&'a str> + Copy,
) -> Option<About> {
    let mut of: Option<MessageId> = None;
    let mut all: Vec<String> = Vec::new();
    for x in texts {
        let path = x.path();
        let message = |id: &str| t.messages.iter().find(|m| m.id.to_string() == id);
        if let Some((id, rest)) = under(path, "msg-") {
            let Some(m) = message(id) else { continue };
            let Some(words) = said(threads::who(m, s.lang()), &m.text, rest, x, drawn) else {
                continue;
            };
            of.get_or_insert_with(|| m.id.clone());
            all.push(words);
        } else if let Some((id, rest)) = under(path, "report-") {
            let Some((id, n)) = id.rsplit_once('-') else { continue };
            let Some(m) = message(id) else { continue };
            let report = n.parse().ok().and_then(|n: usize| {
                let r = m.activations.get(n.checked_sub(1)?)?.report.as_ref()?;
                Some((crate::instructions::report_name(m, n, s.lang())?, r))
            });
            let Some(words) = report.and_then(|(who, r)| said(&who, &r.text, rest, x, drawn)) else {
                continue;
            };
            of.get_or_insert_with(|| m.id.clone());
            all.push(words);
        } else {
            let quote = |q: &str| reads(x, &format!("«{q}»"));
            let selected = |m: &folio_core::Message| m.selected.as_ref().is_some_and(|q| quote(&q.text));
            if under(path, "diff-").is_some() || quote(&t.anchor.quote) || t.messages.iter().any(selected) {
                all.push(x.text().trim_matches(['«', '»', ' ', '\n']).to_owned());
            }
        }
    }
    let text = all.join("\n\n");
    if text.trim().is_empty() {
        return None;
    }
    let d = &s.snap.document;
    if !t.closed() {
        let blocks = Vec::new();
        return Some(About::Thread(t.id.clone(), Selected { text, blocks, of }));
    }
    d.block(t.block())?;
    let blocks = vec![t.block().to_owned()];
    let at = Place::Ask(Anchor::whole(t.block()));
    Some(About::Text(at.with(Some(Selected { text, blocks, of }))))
}

/// `text` with the selected words before it as a quote, for a host that keeps no [`Selected`]: its
/// agent reads all of it in the message.
pub(crate) fn folded(about: &Selected, text: &str) -> String {
    let line = |l: &str| if l.is_empty() { ">".to_owned() } else { format!("> {l}") };
    let mut out: Vec<String> = about.text.lines().map(line).collect();
    if about.blocks.len() > 1 {
        out.push(">".into());
        out.push(format!("> — {}", about.blocks.join(", ")));
    }
    format!("{}\n\n{text}", out.join("\n"))
}
