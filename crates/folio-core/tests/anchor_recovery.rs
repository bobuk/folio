//! Finding the words of a thread after an edit (SPEC §2): the corpus against the lookup before
//! this one, and the limits of every threshold.

#[path = "anchor_recovery/bare.rs"]
mod bare;
#[path = "anchor_recovery/corpus.rs"]
mod corpus;
#[path = "anchor_recovery/old.rs"]
mod old;
#[path = "anchor_recovery/rules.rs"]
mod rules;

use std::collections::BTreeMap;

use corpus::{Case, Place, cases};
use folio_core::{Found, Resolution};

fn new_place(c: &Case) -> Option<Place> {
    match c.after.find(&c.anchor) {
        Found::At(t) => Some(Place {
            block: t.block,
            part: t.part,
            start: t.start,
            end: t.end,
        }),
        Found::Ambiguous { .. } | Found::Orphaned => None,
        other => panic!("{}: {other:?}", c.name),
    }
}

fn old_place(c: &Case) -> Option<Place> {
    match old::resolve_in(c.after.block(&c.anchor.block)?, &c.anchor) {
        Resolution::Resolved { start, end } => Some(Place {
            block: c.anchor.block.clone(),
            part: c.anchor.part.clone(),
            start,
            end,
        }),
        _ => None,
    }
}

/// What came of the cases: found where the label is, found elsewhere, not found though there is
/// a label, refused as it must be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    correct: usize,
    wrong: usize,
    missing: usize,
    refused: usize,
}

impl Tally {
    fn add(&mut self, want: &Option<Place>, got: &Option<Place>) {
        match (want, got) {
            (Some(w), Some(g)) if w == g => self.correct += 1,
            (_, Some(_)) => self.wrong += 1,
            (Some(_), None) => self.missing += 1,
            (None, None) => self.refused += 1,
        }
    }
}

#[test]
fn more_threads_find_their_words_than_before_and_none_a_wrong_place() {
    let all = cases();
    let (mut before, mut after) = (Tally::default(), Tally::default());
    let mut groups: BTreeMap<&str, (usize, Tally, Tally)> = BTreeMap::new();
    let mut faults = Vec::new();
    for c in &all {
        let (was, now) = (old_place(c), new_place(c));
        before.add(&c.want, &was);
        after.add(&c.want, &now);
        let g = groups.entry(c.group).or_default();
        g.0 += 1;
        g.1.add(&c.want, &was);
        g.2.add(&c.want, &now);
        if was.is_some() && was == c.want && now != c.want {
            faults.push(format!("lost: {} | {}: {now:?}", c.group, c.name));
        }
        if now != c.want {
            faults.push(format!(
                "{} | {}: {:?}, not {:?}",
                c.group,
                c.name,
                c.after.find(&c.anchor),
                c.want
            ));
        }
    }
    let to_find = all.iter().filter(|c| c.want.is_some()).count();
    let to_refuse = all.len() - to_find;
    println!(
        "corpus: {} cases, {to_find} with a place, {to_refuse} to refuse",
        all.len()
    );
    for (name, t) in [("before", before), ("after", after)] {
        println!(
            "{name:>6}: correct {}, wrong {}, missing {}; expected refusals {} of {to_refuse}",
            t.correct, t.wrong, t.missing, t.refused
        );
    }
    for (group, (n, was, now)) in &groups {
        println!("  {group}: {n} cases, before {was:?}, after {now:?}");
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(after.correct > before.correct, "{before:?} {after:?}");
    assert_eq!((after.wrong, after.refused), (0, to_refuse));
}

#[test]
fn the_corpus_has_every_kind_of_edit() {
    let all = cases();
    for group in [
        "paragraph shift",
        "markup",
        "small edit",
        "move",
        "move and edit",
        "repeated words",
        "deletion",
        "unicode",
        "decision",
        "old answer anchor",
    ] {
        assert!(all.iter().filter(|c| c.group == group).count() >= 2, "{group}");
    }
    let mut names: Vec<(&str, &str)> = all.iter().map(|c| (c.group, c.name)).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), all.len(), "every case has its own name");
}
