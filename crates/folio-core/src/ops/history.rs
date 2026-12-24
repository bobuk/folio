//! The way back (SPEC §4): putting back a saved version of a block, and undoing one action of the
//! person. An [`Action`] keeps what it changed and what was there before, so its inverse touches
//! only that: a later change of anything else stays, and one over the same words stops it.

use super::Changes;
use super::action::{Action, Answer, Change, Words};
use crate::error::{Error, Result, Thing};
use crate::model::{
    Author, Body, Choice, Content, ContentVersion, Decision, Passage, Question, SuggestionId, SuggestionStatus,
};
use crate::policy::Policy;

/// `now` with the change `was` → `left` taken back, when what changed since stands apart from it.
/// By whole lines with one that both kept between them: half a sentence of one writer never joins
/// half of another's.
fn take_back(was: &str, left: &str, now: &str) -> Option<String> {
    if now == left {
        return Some(was.to_string());
    }
    let lines = |t: &'_ str| t.split('\n').map(str::to_string).collect::<Vec<_>>();
    let (was, left, now) = (lines(was), lines(left), lines(now));
    let (from, to) = differ(&left, &was);
    let (other_from, other_to) = differ(&left, &now);
    let back = &was[from..was.len() - (left.len() - to)];
    let grown = now.len() as isize - left.len() as isize;
    let at = if to < other_from {
        from..to
    } else if other_to < from {
        let moved = |i: usize| usize::try_from(i as isize + grown).ok();
        moved(from)?..moved(to)?
    } else {
        return None;
    };
    let mut out = now;
    out.splice(at, back.iter().cloned());
    Some(out.join("\n"))
}

/// The lines of `a` that are not the same in `b`: what stands between their common ends.
fn differ(a: &[String], b: &[String]) -> (usize, usize) {
    let start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let most = a.len().min(b.len()) - start;
    let end = a.iter().rev().zip(b.iter().rev()).take(most);
    let end = end.take_while(|(x, y)| x == y).count();
    (start, a.len() - end)
}

/// A later change lies over the action: nothing is taken back.
fn over(what: &str) -> Error {
    Error::refused("undo.over", format!("{what} changed after this action"))
}

impl Changes {
    pub(super) fn restore(
        &mut self,
        id: &str,
        base: ContentVersion,
        words: &Passage,
        stale: &[String],
        policy: &Policy,
    ) -> Result<()> {
        let b = self.block_at(id, Some(base))?;
        if Passage::of(b).reads_as(words) {
            self.noop = true;
            return Ok(());
        }
        let old = b.content.clone();
        let mut content = content(words, &old);
        super::blocks::check_content(&content, policy)?;
        super::parts::keep_option_ids(old.decision(), &mut content);
        b.heading.clone_from(&words.heading);
        b.content = content;
        let told = match (&old, &b.content) {
            // What the others follow is the answer.
            (Content::Decision(a), Content::Decision(b)) => a.text() != b.text(),
            (a, b) => a != b,
        };
        let owes = b.depends_on.iter().any(|d| stale.contains(d));
        let marked = owes && !b.rewrite;
        b.rewrite = owes;
        if marked {
            self.marked_rewrite.push(id.to_string());
        }
        self.touch(id, Author::Person);
        if told {
            self.mark_dependents(id);
        }
        self.text_changed = told;
        Ok(())
    }

    pub(super) fn undo(&mut self, a: &Action, settled: &[String]) -> Result<()> {
        match &a.change {
            Change::Thread => {
                let id = a
                    .thread
                    .as_ref()
                    .ok_or_else(|| Error::not_found(Thing::Thread, &a.block))?;
                self.set_thread_state(id, false)?;
                if self.noop {
                    return Err(over("the thread"));
                }
                return Ok(());
            }
            Change::Answer {
                wording,
                was,
                left,
                author,
                rewrite,
            } => {
                let b = self.block_mut(&a.block)?;
                let Content::Decision(d) = &mut b.content else {
                    return Err(over("the decision"));
                };
                if d.question_version() != *wording {
                    return Err(Error::refused(
                        "undo.wording",
                        "the question or its options changed after this choice; the earlier choice was made on other words",
                    ));
                }
                if Answer::of(d) != *left {
                    return Err(over("the answer"));
                }
                d.chosen = was.chosen;
                d.own.clone_from(&was.own);
                d.decided_by = was.decided_by;
                d.confirmed_at = was.confirmed_at;
                b.author = *author;
                b.rewrite |= *rewrite;
                b.seen = true;
                self.touched.push(a.block.clone());
                if was.says(left) {
                    self.wait_again(&a.expired);
                    return Ok(());
                }
            }
            Change::Words { was, left } => self.take_words_back(a, was, left, settled)?,
            Change::Suggestion { was, left, anchor } => {
                let id = a
                    .suggestion
                    .as_ref()
                    .ok_or_else(|| Error::not_found(Thing::Suggestion, &a.block))?;
                let (thread, status) = self
                    .document
                    .suggestion(id)
                    .map(|(t, s)| (t.id.clone(), s.status))
                    .ok_or_else(|| Error::not_found(Thing::Suggestion, id))?;
                if status != SuggestionStatus::Accepted {
                    return Err(over("the suggestion"));
                }
                self.take_words_back(a, was, left, settled)?;
                let t = self.thread_mut(&thread)?;
                if t.block() == a.block {
                    t.anchor = anchor.clone();
                }
                // `finish` makes it stale when its block is not the one it was made for.
                let mine = t.suggestions.iter_mut().filter(|s| &s.id == id);
                mine.for_each(|s| s.status = SuggestionStatus::Proposed);
            }
        }
        self.wait_again(&a.expired);
        for b in &mut self.document.blocks {
            if !b.depends_on.contains(&a.block) {
                continue;
            }
            let owes = !settled.contains(&b.id);
            if owes && !b.rewrite {
                self.marked_rewrite.push(b.id.clone());
            }
            b.rewrite = owes;
        }
        self.text_changed = true;
        Ok(())
    }

    /// Suggestions the action made stale wait for the person again; [`Changes::finish`] keeps
    /// stale the ones whose block is another one still.
    fn wait_again(&mut self, expired: &[SuggestionId]) {
        let all = self.document.threads.iter_mut().flat_map(|t| &mut t.suggestions);
        for s in all.filter(|s| expired.contains(&s.id) && s.status == SuggestionStatus::Stale) {
            s.status = SuggestionStatus::Proposed;
        }
    }

    /// The block says what it said, as far as the action changed it.
    fn take_words_back(&mut self, a: &Action, was: &Words, left: &Words, settled: &[String]) -> Result<()> {
        let id = &a.block;
        let b = self.block_mut(id)?;
        let untouched = Words::of(b).same(left);
        let heading = match () {
            () if was.heading == left.heading => b.heading.clone(),
            () if b.heading == left.heading => was.heading.clone(),
            () => return Err(over("the heading")),
        };
        let mut content = match (&was.content, &left.content, &b.content) {
            (_, left, now) if left.same(now) => was.content.clone(),
            (Content::Text { text: was }, Content::Text { text: left }, Content::Text { text: now }) => Content::Text {
                text: take_back(was, left, now).ok_or_else(|| over("the same words"))?,
            },
            _ => return Err(over("the same words")),
        };
        // A question asked meanwhile may have given an option its id.
        super::parts::keep_option_ids(b.content.decision(), &mut content);
        b.heading = heading;
        b.content = content;
        if untouched {
            b.author = was.author;
        }
        // The mark a restore put there goes with it.
        b.rewrite = was.rewrite || b.rewrite && !settled.contains(id);
        b.seen = true;
        self.touched.push(id.clone());
        Ok(())
    }
}

/// The content that reads as `words` in a block that has `now`. The answer keeps its confirmation
/// only where neither it nor its question changes: an old one never comes back.
fn content(words: &Passage, now: &Content) -> Content {
    let q = match &words.body {
        Body::Text(text) => return Content::Text { text: text.clone() },
        Body::Decision(q) => q,
    };
    let named = |c: &Option<Choice>| match c {
        Some(Choice::Option(label)) => {
            let mut at = (0..q.options.len()).filter(|&i| q.options[i].label == *label);
            // CM's labels may repeat: which one it was cannot be told.
            at.next().filter(|_| at.next().is_none())
        }
        _ => None,
    };
    let mut d = Decision {
        question: q.question.clone(),
        options: q.options.clone(),
        chosen: named(&q.choice),
        own: match &q.choice {
            Some(Choice::Own(own)) => Some(own.clone()),
            _ => None,
        },
        recommended: named(&q.recommended),
        reason: q.reason.clone(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: None,
        product: false,
    };
    if let Some(now) = now.decision() {
        (d.waits, d.product) = (now.waits, now.product);
        let same = d.question_version() == now.question_version() && Question::of(now).choice == q.choice;
        if same {
            d.chosen = now.chosen;
            (d.decided_by, d.confirmed_at) = (now.decided_by, now.confirmed_at);
            return Content::Decision(d);
        }
    }
    if d.answered() {
        d.decided_by = Author::Person;
    }
    Content::Decision(d)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::nothing_since("a\nb\nc", "a\nB\nc", "a\nB\nc", Some("a\nb\nc"))]
    #[case::a_line_apart_after("a\nb\nc\nd", "a\nB\nc\nd", "a\nB\nc\nD\ne", Some("a\nb\nc\nD\ne"))]
    #[case::a_line_apart_before("a\nb\nc", "a\nb\nC", "x\ny\nb\nC", Some("x\ny\nb\nc"))]
    #[case::the_same_line("a\nb", "a\nB", "a\nB2", None)]
    #[case::the_next_line("a\nb\nc", "a\nB\nc", "a\nB\nC", None)]
    #[case::words_put_in("a\nb", "a\nx\nb", "a\nx\nb\n\nd", Some("a\nb\n\nd"))]
    #[case::words_taken_out("a\nx\nb\nc", "a\nb\nc", "a\nb\nC", Some("a\nx\nb\nC"))]
    #[case::all_of_it("a", "b", "c", None)]
    fn only_a_change_that_stands_apart_is_kept(
        #[case] was: &str,
        #[case] left: &str,
        #[case] now: &str,
        #[case] want: Option<&str>,
    ) {
        assert_eq!(take_back(was, left, now).as_deref(), want);
    }
}
