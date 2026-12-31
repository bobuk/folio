//! The host of the motion scenes, all in memory. A pretend agent changes its document when a scene
//! says so; no real one is started.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use super::document::*;
use folio_core::{Block, Changes, CharRange, Content, Error, Kind, MessageId, MessageKind, Op, Policy};
use folio_ui::sample::media;
use folio_ui::win::now_secs;
use folio_ui::{
    Applied, Host, ImageFile, ImageFiles, MemoryHost, Motion, Notify, PickWork, Reason, Rewriting, Snapshot,
};

/// The picture of the document, made here: no file is read.
struct Pictures;

impl ImageFiles for Pictures {
    fn read(&self, _: &str, _: u64) -> Result<ImageFile, Reason> {
        let bytes = media::image(0);
        Ok(ImageFile { bytes, stamp: 1 })
    }

    fn stamp(&self, _: &str) -> Option<u64> {
        Some(1)
    }
}

/// The host of the scenes, which can also refuse and fail.
pub struct Stage {
    pub memory: MemoryHost,
    /// The next acceptance of a suggestion is refused.
    pub refuses: AtomicBool,
    /// Done cannot be saved.
    pub fails: AtomicBool,
    /// Each scene is a new one: what an older one still had to do is dropped.
    scene: AtomicU64,
}

impl Stage {
    pub fn new() -> Arc<Stage> {
        let memory = MemoryHost::new(document(), Policy::standalone())
            .with_threads_beside()
            .with_navigation()
            .with_decision_parts()
            .with_code_media()
            .with_instructions()
            .with_images(Arc::new(Pictures))
            .with_document_path("/made-up/shelter.md");
        Arc::new(Stage {
            memory,
            refuses: AtomicBool::new(false),
            fails: AtomicBool::new(false),
            scene: AtomicU64::new(0),
        })
    }

    /// A new scene that does each step after its pause, in milliseconds.
    fn play(self: &Arc<Stage>, steps: Vec<(u64, Step)>) {
        let scene = self.scene.fetch_add(1, Ordering::SeqCst) + 1;
        let stage = self.clone();
        std::thread::spawn(move || {
            for (pause, step) in steps {
                std::thread::sleep(Duration::from_millis(pause));
                if stage.scene.load(Ordering::SeqCst) != scene {
                    return;
                }
                step(&stage);
            }
        });
    }

    fn act(&self, op: Op) -> bool {
        self.memory.apply(op).is_ok()
    }

    /// The agent has nothing to do; its program may still listen.
    fn quiet(&self, listens: bool) {
        self.scene.fetch_add(1, Ordering::SeqCst);
        self.memory.set_agent(|a| {
            *a = Default::default();
            if listens {
                a.last_seen = Some(now_secs());
                a.since = a.last_seen;
            }
        });
    }

    pub fn start_over(&self) {
        self.quiet(false);
        self.refuses.store(false, Ordering::SeqCst);
        self.fails.store(false, Ordering::SeqCst);
        self.memory.set_document(document());
    }

    fn revise(&self, id: &str, text: &str) {
        let d = self.memory.document();
        let Some(b) = d.block(id) else { return };
        let (block, base) = (id.to_owned(), b.content_version());
        self.act(Op::agent(Kind::Revise {
            block,
            base,
            content: Content::Text { text: text.into() },
            depends_on: None,
            heading: None,
        }));
    }

    /// The agent rewrites the block above what the person reads.
    pub fn above(&self, long: bool) {
        self.revise(ABOVE, if long { ROOF_LONG } else { ROOF });
    }

    pub fn choose_next(&self) {
        let d = self.memory.document();
        let Some(c) = d.block(COLOUR).and_then(|b| b.content.decision()) else {
            return;
        };
        let option = c.chosen.map_or(0, |i| (i + 1) % c.options.len());
        self.pick(COLOUR, option);
    }

    fn pick(&self, block: &str, option: usize) {
        self.act(Op::person(Kind::Pick {
            block: block.into(),
            option,
            base: None,
        }));
    }

    /// The person asks about words of `block`; where the question is.
    fn ask(&self, block: &str, quote: &str, text: &str) -> Option<MessageId> {
        let d = self.memory.document();
        let Content::Text { text: words } = &d.block(block)?.content else {
            return None;
        };
        let at = words.find(quote)?;
        let start = words[..at].chars().count();
        self.act(Op::person(Kind::Ask {
            thread: None,
            block: block.into(),
            range: Some(CharRange {
                start,
                end: start + quote.chars().count(),
            }),
            text: text.into(),
            kind: MessageKind::Question,
        }));
        let d = self.memory.document();
        Some(d.threads.last()?.messages.last()?.id.clone())
    }

    /// The question that waits for the agent, or a new one.
    fn question(&self) -> Option<MessageId> {
        let d = self.memory.document();
        let waits = d.threads.iter().rev().find_map(|t| t.waiting_question());
        waits.map(|m| m.id.clone()).or_else(|| self.ask_about_words())
    }

    pub fn ask_about_words(&self) -> Option<MessageId> {
        self.ask(READ, ASKED, "Does it stay on in summer too?")
    }

    fn answer(&self, to: MessageId, long: bool) {
        self.memory.set_agent(|a| {
            a.working.remove(&to);
        });
        self.act(Op::agent(Kind::Answer {
            thread: to.thread.clone(),
            to: Some(to),
            text: if long { LONG } else { SHORT }.into(),
        }));
    }

    /// The agent answers the question that waits, at once.
    pub fn answer_now(&self, long: bool) {
        self.scene.fetch_add(1, Ordering::SeqCst);
        if let Some(q) = self.question() {
            self.answer(q, long);
        }
    }

    /// The agent works on the question for a while, says what it does, and answers.
    pub fn works_on_the_question(self: &Arc<Stage>, long: bool) {
        self.quiet(true);
        let Some(q) = self.question() else { return };
        let says = |note: &'static str| -> Step {
            let q = q.clone();
            Box::new(move |s| s.memory.working(q.clone(), note, now_secs()))
        };
        self.play(vec![
            (300, says("looks for the lamp in the plan")),
            (3500, says("reads what the house pays for light")),
            (3500, says("writes the answer")),
            (3500, Box::new(move |s| s.answer(q, long))),
        ]);
    }

    /// `STEPS` must be written anew because of the colour; with `note` the agent does it, since `at`.
    fn writes(&self, note: Option<(&str, i64)>) {
        let mut d = self.memory.document();
        if let Some(b) = d.blocks.iter_mut().find(|b| b.id == STEPS) {
            b.rewrite = true;
        }
        self.memory.set_document(d);
        self.memory.set_agent(|a| {
            let now = now_secs();
            let work = note.map(|(note, at)| Rewriting {
                blocks: vec![STEPS.into()],
                note: note.into(),
                at,
            });
            let seen = work.as_ref().map_or(now, |w| w.at);
            a.last_seen = Some(now);
            a.active = Some(seen);
            a.picks.insert(
                COLOUR.into(),
                PickWork {
                    at: seen,
                    acked: Some(seen),
                    work,
                    completed: None,
                    needs: vec![STEPS.into()],
                },
            );
        });
    }

    /// The agent rewrites the steps for a while, says what it does, and is done.
    pub fn works_on_the_block(self: &Arc<Stage>) {
        self.quiet(true);
        let d = self.memory.document();
        let text = match d.block(STEPS).map(|b| &b.content) {
            Some(Content::Text { text }) if text == PLAN_NEW => PLAN,
            _ => PLAN_NEW,
        };
        let says = |note: &'static str| -> Step { Box::new(move |s| s.writes(Some((note, now_secs())))) };
        self.play(vec![
            (0, says("puts the steps in a new order")),
            (3500, says("checks the days of the bins")),
            (3500, says("writes the steps")),
            (
                3500,
                Box::new(move |s| {
                    s.memory.set_agent(|a| a.picks.clear());
                    s.revise(STEPS, text);
                }),
            ),
        ]);
    }

    /// The steps are marked to be written anew, and nobody writes them.
    pub fn only_marked(&self) {
        self.quiet(true);
        self.writes(None);
    }

    /// The agent said that it writes, and then nothing for ten minutes.
    pub fn went_silent(&self) {
        self.quiet(false);
        self.writes(Some(("puts the steps in a new order", now_secs() - 600)));
    }

    pub fn only_listens(&self) {
        self.quiet(true);
    }

    /// The agent offers other words for a part of the cost.
    pub fn suggest(&self) {
        let mut d = self.memory.document();
        d.threads.retain(|t| t.block() != COST);
        self.memory.set_document(d);
        self.revise(COST, &cost());
        let Some(q) = self.ask(COST, OLD, "How long is that in days?") else {
            return;
        };
        let d = self.memory.document();
        let Some(base) = d.block(COST).map(|b| b.content_version()) else {
            return;
        };
        self.act(Op::agent(Kind::Suggest {
            thread: q.thread.clone(),
            id: None,
            to: Some(q),
            base,
            text: NEW.into(),
        }));
    }

    /// One of the open decisions is made: the last of them, so the page stays as it is.
    pub fn one_less(&self) {
        let d = self.memory.document();
        if let Some(b) = d.blocks.iter().rev().find(|b| open(b)) {
            self.pick(&b.id, 0);
        }
    }

    /// The decision that was made last is open again.
    pub fn one_more(&self) {
        let fresh = document();
        let mut d = self.memory.document();
        let made = |b: &Block| b.content.decision().is_some() && !open(b);
        let last = d.blocks.iter().position(|b| made(b) && b.id != COLOUR);
        if let Some(i) = last.or_else(|| d.blocks.iter().position(made))
            && let Some(was) = fresh.block(&d.blocks[i].id)
        {
            d.blocks[i].content = was.content.clone();
        }
        self.memory.set_document(d);
    }

    /// Everything is decided but the last of it.
    pub fn all_but_one(&self) {
        let mut waits = self.waiting();
        waits.pop();
        waits.iter().for_each(|id| self.pick(id, 0));
    }

    fn waiting(&self) -> Vec<String> {
        let d = self.memory.document();
        let waits = d.blocks.iter().filter(|b| open(b));
        waits.map(|b| b.id.clone()).collect()
    }
}

/// The decision waits for the person.
fn open(b: &Block) -> bool {
    b.content
        .decision()
        .is_some_and(|d| d.chosen.is_none() && d.own.is_none())
}

type Step = Box<dyn FnOnce(&Stage) + Send>;

/// The stage as the window sees it.
pub struct OnStage(pub Arc<Stage>);

impl OnStage {
    /// What the stage was told to refuse.
    fn check(&self, op: &Op) -> Result<(), Error> {
        let (on, rule, message) = match op.kind {
            Kind::Accept { .. } => (
                self.0.refuses.swap(false, Ordering::SeqCst),
                "conflict",
                "The words changed since they were offered; nothing is written.",
            ),
            Kind::Done { .. } => (
                self.0.fails.load(Ordering::SeqCst),
                "unsaved",
                "The document cannot be saved: the disk is full.",
            ),
            _ => return Ok(()),
        };
        let message = message.into();
        if on {
            Err(Error::Refused { rule, message })
        } else {
            Ok(())
        }
    }
}

impl Host for OnStage {
    fn snapshot(&self) -> Snapshot {
        self.0.memory.snapshot()
    }
    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.check(&op)?;
        self.0.memory.apply(op)
    }
    fn act(&self, op: Op) -> Result<Applied, Error> {
        self.check(&op)?;
        Host::act(&self.0.memory, op)
    }
    fn watch(&self, notify: Notify) {
        self.0.memory.watch(notify);
    }
    fn motion(&self) -> Motion {
        self.0.memory.motion()
    }
    fn decision_parts(&self) -> bool {
        true
    }
    fn wide_quotes(&self) -> bool {
        true
    }
    fn code_media(&self) -> bool {
        true
    }
    fn image_files(&self) -> Option<Arc<dyn ImageFiles>> {
        self.0.memory.image_files()
    }
    fn threads_beside(&self) -> bool {
        true
    }
    fn document_path(&self) -> Option<PathBuf> {
        self.0.memory.document_path()
    }
    fn outline(&self) -> bool {
        true
    }
    fn search(&self) -> bool {
        true
    }
    fn attention(&self) -> bool {
        true
    }
    fn instructions(&self) -> bool {
        true
    }
}
