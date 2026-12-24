//! Whose words are whose, when the agent and the person changed one block (SPEC §4). The agent
//! made `after` of `before`, the text the person read last; then the person made `now` of it.
//! [`baseline`] gives the text to compare `now` with: what the person read, with the person's own
//! changes in it, so that only what is left of the agent's work differs. It goes by words; a word
//! both changed is the person's.

use std::ops::Range;

use folio_core::{Body, Choice, DecisionOption, Passage, Question, pair_options};
use similar::{Algorithm, DiffTag, capture_diff_slices};

/// The words of a text, each with the space before it.
fn split(t: &str) -> (Vec<&str>, Vec<&str>) {
    let (mut words, mut spaces) = (Vec::new(), Vec::new());
    let mut rest = t;
    while let Some(start) = rest.find(|c: char| !c.is_whitespace()) {
        let end = rest[start..]
            .find(char::is_whitespace)
            .map_or(rest.len(), |e| start + e);
        spaces.push(&rest[..start]);
        words.push(&rest[start..end]);
        rest = &rest[end..];
    }
    (words, spaces)
}

/// What became of the words of `old` in `new`: for each, its place there, and before each (and at
/// the end) the places of the words that are only in `new`.
struct Fate {
    kept: Vec<Option<usize>>,
    put: Vec<Range<usize>>,
}

fn fate(old: &[&str], new: &[&str]) -> Fate {
    let mut f = Fate {
        kept: vec![None; old.len()],
        put: vec![0..0; old.len() + 1],
    };
    for op in capture_diff_slices(Algorithm::Myers, old, new) {
        let (_, was, now) = op.as_tag_tuple();
        if op.tag() == DiffTag::Equal {
            was.zip(now).for_each(|(i, j)| f.kept[i] = Some(j));
        } else if !now.is_empty() {
            f.put[was.start] = now;
        }
    }
    f
}

fn same_words(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// [`baseline`] of one text.
fn words(before: &str, after: &str, now: &str) -> String {
    if after == now {
        return before.to_owned();
    }
    if before == after || same_words(before, now) {
        return now.to_owned();
    }
    let ((b, b_space), (a, _), (n, n_space)) = (split(before), split(after), split(now));
    let (agent, person) = (fate(&a, &b), fate(&a, &n));
    let mut out = String::new();
    let mut push = |space: &str, word: &str| {
        if !out.is_empty() {
            out.push_str(if space.is_empty() { " " } else { space });
        }
        out.push_str(word);
    };
    for at in 0..=a.len() {
        // The agent's words here, up to the next one that was there before.
        let mut theirs = (at..a.len()).take_while(|&i| agent.kept[i].is_none()).peekable();
        // The person wrote over all the agent had put in place of the words that went: the change
        // is the person's now.
        let over = theirs.peek().is_some() && theirs.all(|i| person.kept[i].is_none());
        let gone = if over { 0..0 } else { agent.put[at].clone() };
        let mine = person.put[at].clone();
        // Words the person wrote back are not gone.
        for op in capture_diff_slices(Algorithm::Myers, &b[gone.clone()], &n[mine.clone()]) {
            let (_, was, now) = op.as_tag_tuple();
            if op.tag() != DiffTag::Equal {
                was.for_each(|i| push(b_space[gone.start + i], b[gone.start + i]));
            }
            now.for_each(|j| push(n_space[mine.start + j], n[mine.start + j]));
        }
        if let (true, Some(j)) = (
            at < a.len() && agent.kept[at].is_some(),
            person.kept.get(at).copied().flatten(),
        ) {
            push(n_space[j], n[j]);
        }
    }
    if same_words(&out, now) { now.to_owned() } else { out }
}

fn line(before: &Option<String>, after: &Option<String>, now: &Option<String>) -> Option<String> {
    let t = |s: &Option<String>| s.clone().unwrap_or_default();
    Some(words(&t(before), &t(after), &t(now))).filter(|w| !w.trim().is_empty())
}

/// The text to compare `now` with, after the person made it of the agent's `after`.
pub fn baseline(before: &Passage, after: &Passage, now: &Passage) -> Passage {
    let body = match (&before.body, &after.body, &now.body) {
        (Body::Text(b), Body::Text(a), Body::Text(n)) => Body::Text(words(b, a, n)),
        (Body::Decision(b), Body::Decision(a), Body::Decision(n)) => Body::Decision(question(b, a, n)),
        // The agent made a decision of a text, or the other way round: nothing to go by words.
        (b, Body::Text(_), Body::Text(_)) | (b, Body::Decision(_), Body::Decision(_)) => b.clone(),
        _ => now.body.clone(),
    };
    Passage {
        section: now.section,
        heading: line(&before.heading, &after.heading, &now.heading),
        body,
    }
}

/// The person's own words in a block the agent added, `after`, as it is `now`; `None`: there are
/// none.
pub fn own_words(after: &Passage, now: &Passage) -> Option<Passage> {
    let nothing = Passage {
        section: None,
        heading: None,
        body: match &after.body {
            Body::Text(_) => Body::Text(String::new()),
            Body::Decision(_) => Body::Decision(Question::default()),
        },
    };
    let mine = baseline(&nothing, after, now);
    (!mine.reads_as(&nothing)).then_some(mine)
}

fn question(before: &Question, after: &Question, now: &Question) -> Question {
    let chose = |of: fn(&Question) -> &Option<Choice>| {
        let theirs = after.same_choice(of(after), now, of(now));
        of(if theirs { before } else { now }).clone()
    };
    Question {
        question: words(&before.question, &after.question, &now.question),
        options: options(&before.options, &after.options, &now.options),
        recommended: chose(|q| &q.recommended),
        choice: chose(|q| &q.choice),
        reason: words(&before.reason, &after.reason, &now.reason),
    }
}

fn options(before: &[DecisionOption], after: &[DecisionOption], now: &[DecisionOption]) -> Vec<DecisionOption> {
    let agent = pair_options(before, after);
    let person = pair_options(after, now);
    let to_now = |a: usize| person.iter().find(|p| p.0 == Some(a)).and_then(|p| p.1);
    let mixed = |b: Option<usize>, a: usize, n: usize| {
        let was = |of: fn(&DecisionOption) -> &String| b.map_or("", |b| of(&before[b]));
        DecisionOption {
            id: now[n].id.clone().or_else(|| before[b?].id.clone()),
            label: words(was(|o| &o.label), &after[a].label, &now[n].label),
            text: words(was(|o| &o.text), &after[a].text, &now[n].text),
        }
    };
    // Each with its place among the options of now.
    let mut out: Vec<(Option<usize>, DecisionOption)> = Vec::new();
    for (b, a) in agent {
        match (b, a) {
            (Some(b), None) => {
                // Taken out by the agent; one the person wrote back is theirs, below.
                let back = |p: &&(Option<usize>, Option<usize>)| {
                    p.0.is_none() && p.1.is_some_and(|n| now[n].label == before[b].label)
                };
                if !person.iter().any(|p| back(&p)) {
                    out.push((None, before[b].clone()));
                }
            }
            (b, Some(a)) => {
                let Some(n) = to_now(a) else { continue };
                let o = mixed(b, a, n);
                if b.is_some() || !(o.label.trim().is_empty() && o.text.trim().is_empty()) {
                    out.push((Some(n), o));
                }
            }
            (None, None) => {}
        }
    }
    for n in person.iter().filter(|p| p.0.is_none()).filter_map(|p| p.1) {
        let after = out.iter().rposition(|(at, _)| at.is_some_and(|at| at < n));
        out.insert(after.map_or(0, |i| i + 1), (Some(n), now[n].clone()));
    }
    out.into_iter().map(|(_, o)| o).collect()
}

#[cfg(test)]
mod tests {
    use folio_core::Passage;
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;

    #[rstest]
    // Changes in different places.
    #[case("one two three", "one TWO three", "one TWO four", "one two four")]
    // The person wrote over the agent's word: nothing of the agent's is left.
    #[case("one two three", "one TWO three", "one deux three", "one deux three")]
    // The person wrote in the middle of what the agent added.
    #[case("x y", "x alpha beta gamma y", "x alpha BETA gamma y", "x BETA y")]
    // The agent's words went again, and its deletion was taken back.
    #[case("x y", "x alpha y", "x y", "x y")]
    #[case("one two three", "one three", "one two three", "one two three")]
    // The agent's deletion stays, whatever the person wrote there.
    #[case("one two three", "one three", "one deux three", "one two deux three")]
    fn the_baseline_has_the_persons_changes_and_not_the_agents(
        #[case] before: &str,
        #[case] after: &str,
        #[case] now: &str,
        #[case] want: &str,
    ) {
        let got = words(before, after, now);
        assert!(same_words(&got, want), "{got:?} is not {want:?}");
    }

    /// A text of `len` words the test can tell apart, and edits of it: (place, words out, words in).
    fn edits() -> impl Strategy<Value = Vec<(usize, usize, usize)>> {
        prop::collection::vec((0usize..12, 0usize..3, 0usize..3), 0..4)
    }

    fn edit(words: &[String], edits: &[(usize, usize, usize)], who: &str) -> Vec<String> {
        let mut out = words.to_vec();
        for (n, (at, gone, put)) in edits.iter().enumerate() {
            let at = (*at).min(out.len());
            let end = (at + gone).min(out.len());
            out.splice(at..end, (0..*put).map(|i| format!("{who}{n}.{i}")));
        }
        out
    }

    proptest! {
        #[test]
        fn no_word_of_the_person_is_ever_marked_and_every_word_of_the_agent_is(agent in edits(), person in edits()) {
            let start: Vec<String> = (0..10).map(|i| format!("w{i}")).collect();
            let after = edit(&start, &agent, "agent");
            let now = edit(&after, &person, "person");
            let (b, a, n) = (start.join(" "), after.join(" "), now.join(" "));
            let base = words(&b, &a, &n);
            let base: Vec<&str> = base.split_whitespace().collect();
            prop_assert!(!base.iter().any(|w| w.starts_with("agent")), "{:?}", base);
            for w in &now {
                prop_assert_eq!(!base.contains(&w.as_str()), w.starts_with("agent"), "{} in {:?}", w, base);
            }
            for w in base {
                // Struck out: only words the agent took out, never the person.
                if !now.iter().any(|n| n == w) {
                    prop_assert!(!after.iter().any(|a| a == w), "{}", w);
                }
            }
        }
    }

    fn passage(options: &[(&str, &str)], choice: &str) -> Passage {
        let option = |(label, text): &(&str, &str)| DecisionOption {
            id: None,
            label: (*label).into(),
            text: (*text).into(),
        };
        Passage {
            section: None,
            heading: None,
            body: Body::Decision(Question {
                question: "Where?".into(),
                options: options.iter().map(option).collect(),
                choice: Some(Choice::Option(choice.into())),
                ..Question::default()
            }),
        }
    }

    #[test]
    fn a_choice_of_the_person_is_not_a_change_of_the_agent() {
        let before = passage(&[("a", "in files"), ("b", "in a base")], "a");
        let after = passage(&[("a", "in files"), ("b", "in SQLite")], "a");
        let now = passage(&[("a", "in files"), ("b", "in SQLite")], "b");
        let base = baseline(&before, &after, &now);
        assert_eq!(base, passage(&[("a", "in files"), ("b", "in a base")], "b"));
    }

    #[test]
    fn an_option_of_the_person_stays_and_the_agents_one_is_left_out() {
        let before = passage(&[("a", "x"), ("b", "y")], "a");
        let after = passage(&[("a", "x"), ("b", "y"), ("c", "z")], "a");
        let now = passage(&[("a", "x"), ("b", "y"), ("c", "z"), ("mine", "w")], "a");
        let base = baseline(&before, &after, &now);
        assert_eq!(base, passage(&[("a", "x"), ("b", "y"), ("mine", "w")], "a"));
    }
}
