//! The three-way merge of SPEC §4: `base` is the last version folio wrote, `disk` what a
//! plain editor left, `ours` the op applied to `base`. It goes by parts: the front matter,
//! the preamble, each block, each thread's anchor, its state, each message and suggestion.
//! A part one side changed takes that side; a part both changed differently is a clash and
//! the disk wins. A part the disk dropped is lost: an editor may have saved an old copy. So is
//! what a message said about its instruction (its kind, a report, a withdrawal).

use folio_core::markdown::canonical;
use folio_core::{Block, Document, Message, MessageId, Suggestion, Thread, ThreadId};

/// The merged document, what clashed and what the disk lost (by name).
#[derive(Debug, Default)]
pub struct Merged {
    pub doc: Document,
    pub clashes: Vec<String>,
    pub lost: Vec<String>,
}

/// One part of three versions.
fn pick3<T: Clone + PartialEq>(
    name: impl Fn() -> String,
    b: Option<&T>,
    d: Option<&T>,
    o: Option<&T>,
    m: &mut Merged,
) -> Option<T> {
    let out = if d == o || o == b {
        d
    } else if d == b {
        o
    } else {
        m.clashes.push(name());
        d
    };
    if b.is_some() && d.is_none() && o.is_some() {
        m.lost.push(name());
    }
    out.cloned()
}

/// A block without its state: `seen` is not in the file, `rewrite` merges on its own.
fn block(b: &Block) -> Block {
    let mut b = b.clone();
    b.seen = true;
    b.rewrite = false;
    b
}

/// The `rewrite` mark: the side that changed it wins (both can only change it the same way),
/// so a choice marks a block the person edits by hand at that moment.
fn rewrite(b: Option<&Block>, d: Option<&Block>, o: Option<&Block>) -> bool {
    let mark = |x: Option<&Block>| x.is_some_and(|x| x.rewrite);
    match (b, d, o) {
        (_, None, o) => mark(o),
        (b, d, Some(o)) if mark(d) == mark(b) => o.rewrite,
        (_, d, _) => mark(d),
    }
}

/// Ids in order: `first`'s, then the ones only `second` has, each after its neighbour.
pub(super) fn order<'a>(first: &[&'a str], second: &[&'a str]) -> Vec<&'a str> {
    let mut out: Vec<&str> = first.to_vec();
    for (i, id) in second.iter().enumerate() {
        if out.contains(id) {
            continue;
        }
        let at = second[..i]
            .iter()
            .rev()
            .find_map(|p| out.iter().position(|x| x == p))
            .map_or(0, |p| p + 1);
        out.insert(at, id);
    }
    out
}

pub fn merge3(base: &Document, disk: &Document, ours: &Document) -> Merged {
    let (base, disk, mut ours) = (canonical(base), canonical(disk), canonical(ours));
    move_new_threads(&base, &disk, &mut ours);
    let mut m = Merged::default();
    m.doc.meta = pick3(
        || "the front matter".into(),
        Some(&base.meta),
        Some(&disk.meta),
        Some(&ours.meta),
        &mut m,
    )
    .unwrap_or_default();
    m.doc.tldr = pick3(
        || "the TL;DR".into(),
        Some(&base.tldr),
        Some(&disk.tldr),
        Some(&ours.tldr),
        &mut m,
    )
    .unwrap_or_default();
    m.doc.preamble = pick3(
        || "the preamble".into(),
        Some(&base.preamble),
        Some(&disk.preamble),
        Some(&ours.preamble),
        &mut m,
    )
    .unwrap_or_default();
    let ids = |d: &Document| d.blocks.iter().map(|b| b.id.clone()).collect::<Vec<_>>();
    let (di, oi) = (ids(&disk), ids(&ours));
    let ord = order(
        &di.iter().map(String::as_str).collect::<Vec<_>>(),
        &oi.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    for id in ord {
        let get = |d: &Document| d.block(id).map(block);
        let (b, d, o) = (get(&base), get(&disk), get(&ours));
        if let Some(x) = pick3(|| format!("block {id}"), b.as_ref(), d.as_ref(), o.as_ref(), &mut m) {
            let rewrite = rewrite(base.block(id), disk.block(id), ours.block(id));
            m.doc.blocks.push(Block { rewrite, ..x });
        }
    }
    let mut threads: Vec<ThreadId> = disk.threads.iter().map(|t| t.id.clone()).collect();
    for t in &ours.threads {
        if !threads.contains(&t.id) {
            threads.push(t.id.clone());
        }
    }
    for id in threads {
        if let Some(t) = thread(&id, base.thread(&id), disk.thread(&id), ours.thread(&id), &mut m) {
            m.doc.threads.push(t);
        }
    }
    m
}

/// Both sides started a thread with one id (a question typed by hand gets the next id
/// too): the disk's keeps it, ours takes the next free one.
fn move_new_threads(base: &Document, disk: &Document, ours: &mut Document) {
    let mut next = disk
        .threads
        .iter()
        .chain(&ours.threads)
        .map(|t| t.id.number())
        .max()
        .unwrap_or(0)
        + 1;
    for t in &mut ours.threads {
        let clash = base.thread(&t.id).is_none() && disk.thread(&t.id).is_some_and(|d| d != t);
        if let (true, Some(id)) = (clash, ThreadId::from_number(next)) {
            next += 1;
            let was = std::mem::replace(&mut t.id, id.clone());
            for m in &mut t.messages {
                m.id = MessageId::new(id.clone(), m.id.n);
                if let Some(r) = &mut m.in_reply_to {
                    *r = MessageId::new(id.clone(), r.n);
                }
                // Words of a message of this very thread go with it.
                if let Some(of) = m.selected.as_mut().and_then(|s| s.of.as_mut())
                    && of.thread == was
                {
                    of.thread = id.clone();
                }
            }
            for s in &mut t.suggestions {
                if let Some(r) = &mut s.in_reply_to {
                    *r = MessageId::new(id.clone(), r.n);
                }
            }
        }
    }
}

fn thread<'t>(
    id: &ThreadId,
    b: Option<&'t Thread>,
    d: Option<&'t Thread>,
    o: Option<&'t Thread>,
    m: &mut Merged,
) -> Option<Thread> {
    let name = || format!("thread {id}");
    let place = |t: Option<&'t Thread>| t.map(|t| &t.anchor);
    let anchor = pick3(name, place(b), place(d), place(o), m)?;
    // One side may move a thread while the other closes it. What is said about the thread as a
    // whole is said above.
    let mut heads = Merged::default();
    let state = |t: Option<&'t Thread>| t.map(|t| &t.state);
    let state = pick3(name, state(b), state(d), state(o), &mut heads)?;
    if !heads.clashes.is_empty() && !m.clashes.contains(&name()) {
        m.clashes.append(&mut heads.clashes);
    }
    let mut ids: Vec<MessageId> = d
        .map(|t| t.messages.iter().map(|x| x.id.clone()).collect())
        .unwrap_or_default();
    for x in o.iter().flat_map(|t| &t.messages) {
        if !ids.contains(&x.id) {
            ids.push(x.id.clone());
        }
    }
    let msg = |t: Option<&Thread>, id: &MessageId| t.and_then(|t| t.message(id)).cloned();
    let mut messages: Vec<Message> = Vec::new();
    let mut moved: Vec<Message> = Vec::new();
    for mid in ids {
        let (mb, md, mo) = (msg(b, &mid), msg(d, &mid), msg(o, &mid));
        if let (None, Some(x), Some(y)) = (&mb, &md, &mo)
            && x != y
        {
            // Both sides added a message with this number: the disk's keeps it.
            messages.push(x.clone());
            moved.push(y.clone());
            continue;
        }
        let clashes = m.clashes.len();
        if let Some(x) = pick3(|| format!("message {mid}"), mb.as_ref(), md.as_ref(), mo.as_ref(), m) {
            if clashes == m.clashes.len() && mb.is_some_and(|b| !x.keeps_history_of(&b)) {
                m.lost.push(format!("the state of message {mid}"));
            }
            messages.push(x);
        }
    }
    for mut x in moved {
        x.id = MessageId::new(id.clone(), messages.iter().map(|y| y.id.n).max().unwrap_or(0) + 1);
        messages.push(x);
    }
    let mut sids: Vec<_> = d
        .map(|t| t.suggestions.iter().map(|s| s.id.clone()).collect())
        .unwrap_or_default();
    for s in o.iter().flat_map(|t| &t.suggestions) {
        if !sids.contains(&s.id) {
            sids.push(s.id.clone());
        }
    }
    let sug = |t: Option<&Thread>, id| -> Option<Suggestion> {
        t.and_then(|t| t.suggestions.iter().find(|s| &s.id == id)).cloned()
    };
    let mut suggestions = Vec::new();
    for sid in &sids {
        let (sb, sd, so) = (sug(b, sid), sug(d, sid), sug(o, sid));
        if let Some(x) = pick3(|| format!("suggestion {sid}"), sb.as_ref(), sd.as_ref(), so.as_ref(), m) {
            suggestions.push(x);
        }
    }
    // The suggestions were made for the block the thread was in, by whatever hand it moved.
    if b.is_some_and(|b| b.block() != anchor.block) {
        suggestions.iter_mut().for_each(Suggestion::expire);
    }
    Some(Thread {
        id: id.clone(),
        anchor,
        state,
        messages,
        suggestions,
    })
}

#[cfg(test)]
mod tests {
    use folio_core::markdown::parse;

    use super::*;

    const BASE: &str = "---\nfolio: 1\n---\n\n## A {#a}\n\nAlpha.\n\nq> {#t0001.1}\nq> why?\n\n## B {#b}\n\nBeta.\n";

    fn doc(s: &str) -> Document {
        parse(s).doc
    }

    #[test]
    fn each_side_keeps_the_parts_it_changed() {
        let disk = doc(&BASE.replace("Beta.", "Beta, edited."));
        let ours = doc(&BASE.replace("q> why?\n", "q> why?\na> {#t0001.2 re=t0001.1}\na> because\n"));
        let m = merge3(&doc(BASE), &disk, &ours);
        assert!(m.clashes.is_empty() && m.lost.is_empty());
        assert_eq!(m.doc.block("b").unwrap().text(), "Beta, edited.");
        assert_eq!(m.doc.threads[0].messages.len(), 2);
    }

    #[test]
    fn a_thread_that_gets_another_number_keeps_the_words_its_reply_is_about() {
        let more = |text: &str| doc(&BASE.replace("## B", &format!("{text}\n## B")));
        let disk = more("q> {#t0002.1}\nq> by hand\n");
        let ours = more(
            "q> {#t0002.1}\nq> and\na> {#t0002.2 re=t0002.1}\na> so\nq> {#t0002.3 selected=\"so\" of=t0002.2}\nq> how?\n",
        );
        assert!(ours.threads[1].messages[2].selected.is_some(), "{:?}", ours.threads);
        let m = merge3(&doc(BASE), &disk, &ours);
        assert_eq!(m.doc.threads.len(), 3);
        let t = m.doc.threads.iter().find(|t| t.messages.len() == 3).unwrap();
        let words = t.messages[2].selected.as_ref().unwrap();
        assert_ne!(t.id.to_string(), "t0002");
        assert_eq!(words.of.as_ref(), Some(&t.messages[1].id));
    }

    #[test]
    fn a_clash_keeps_the_disk() {
        let disk = doc(&BASE.replace("Alpha.", "Alpha by hand."));
        let ours = doc(&BASE.replace("Alpha.", "Alpha by folio."));
        let m = merge3(&doc(BASE), &disk, &ours);
        assert_eq!(m.clashes, ["block a"]);
        assert_eq!(m.doc.block("a").unwrap().text(), "Alpha by hand.");
    }

    #[test]
    fn a_rewrite_mark_and_an_edit_by_hand_both_stay() {
        let disk = doc(&BASE.replace("Beta.", "Beta by hand."));
        let ours = doc(&BASE.replace("{#b}", "{#b .rewrite}"));
        for (base, ours, marked) in [(doc(BASE), ours.clone(), true), (ours, doc(BASE), false)] {
            let mut disk = disk.clone();
            disk.blocks[1].rewrite = !marked;
            let m = merge3(&base, &disk, &ours);
            assert!(m.clashes.is_empty(), "{:?}", m.clashes);
            let b = m.doc.block("b").unwrap();
            assert_eq!((b.text().as_str(), b.rewrite), ("Beta by hand.", marked));
        }
    }

    #[test]
    fn an_old_copy_saved_over_loses_a_part_and_says_so() {
        let base = doc(&BASE.replace("q> why?\n", "q> why?\na> {#t0001.2 re=t0001.1}\na> because\n"));
        let disk = doc(BASE);
        let m = merge3(&base, &disk, &base);
        assert_eq!(m.lost, ["message t0001.2"]);
    }

    #[test]
    fn two_states_of_one_instruction_are_a_clash_and_an_old_state_is_a_loss() {
        let with = |attrs: &str| doc(&BASE.replace("{#t0001.1}", &format!("{{#t0001.1 {attrs}}}")));
        let open = with("kind=instruction state.1=open");
        let withdrawn = with("kind=question state.1=withdrawn");
        let completed = with("kind=instruction state.1=completed report.1=Moved.");
        let m = merge3(&open, &withdrawn, &completed);
        assert_eq!((m.clashes, m.lost), (vec!["message t0001.1".to_string()], vec![]));
        assert_eq!(m.doc.threads, canonical(&withdrawn).threads, "the disk wins");
        // An editor saved the copy it opened before the report.
        let m = merge3(&completed, &open, &completed);
        assert!(m.clashes.is_empty());
        assert_eq!(m.lost, ["the state of message t0001.1"]);
        let both = merge3(&open, &open, &completed);
        assert!(both.clashes.is_empty() && both.lost.is_empty());
        assert_eq!(both.doc.threads, canonical(&completed).threads);
    }

    #[test]
    fn two_new_messages_with_one_number_both_stay() {
        let disk = doc(&BASE.replace("q> why?\n", "q> why?\nq> {#t0001.2}\nq> and?\n"));
        let ours = doc(&BASE.replace("q> why?\n", "q> why?\na> {#t0001.2 re=t0001.1}\na> because\n"));
        let m = merge3(&doc(BASE), &disk, &ours);
        let ids: Vec<String> = m.doc.threads[0].messages.iter().map(|x| x.id.to_string()).collect();
        assert_eq!(ids, ["t0001.1", "t0001.2", "t0001.3"]);
    }

    #[test]
    fn blocks_only_ours_has_go_after_their_neighbour() {
        assert_eq!(order(&["a", "c"], &["a", "b", "c"]), ["a", "b", "c"]);
        assert_eq!(order(&["c"], &["x", "c"]), ["x", "c"]);
    }
}
