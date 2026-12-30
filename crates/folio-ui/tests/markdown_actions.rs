//! Ordinary Markdown in the window (SPEC §3.1, §9.1): what a host that has it adds (a list becomes a
//! decision with the person's consent, lost choices, a clean copy) and that a host of before,
//! which knows nothing of it, gets the window it had.

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use common::{NARROW, SIZE, Win, open_over, text_of};
use folio_core::markdown::{Notes, Parsed, clean_copy, parse_plain};
use folio_core::{Changes, Content, Document, Error, Kind, Op, Policy, apply};
use folio_ui::{AgentStatus, Checklist, Host, Include, LostChoice, MemoryHost, Notify, Snapshot, sample};
use rstest::rstest;
use rune::{FileDialogKind, Key, Mods};

const LISTS: &str =
    "# Trip\n\nWe leave soon.\n\n## Fruit\n\nWhich one?\n\n- [x] Apples\n- [ ] Pears\n\n## End\n\nThat is all.\n";

/// A host of one ordinary text in memory. Clones share it.
#[derive(Clone)]
struct Paper(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    src: String,
    notes: Notes,
    /// Why nothing can be written now.
    broken: Option<String>,
    agreed: Vec<(Checklist, Option<usize>)>,
    copies: Vec<(PathBuf, String)>,
    watchers: Vec<Notify>,
}

impl State {
    fn parsed(&self) -> Parsed {
        parse_plain(&self.src, &self.notes)
    }

    fn keep(&mut self, notes: Notes) -> Result<(), String> {
        match &self.broken {
            Some(why) => Err(why.clone()),
            None => {
                self.notes = notes;
                Ok(())
            }
        }
    }
}

impl Paper {
    fn new(src: &str) -> Paper {
        Paper(Arc::new(Mutex::new(State {
            src: src.into(),
            ..State::default()
        })))
    }

    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap())
    }

    /// Another program writes the text.
    fn edit(&self, src: &str) {
        self.with(|s| s.src = src.into());
        self.tell();
    }

    fn tell(&self) {
        let all = self.with(|s| s.watchers.clone());
        all.iter().for_each(|w| w());
    }

    fn document(&self) -> Document {
        self.with(|s| s.parsed().doc)
    }
}

impl Host for Paper {
    fn snapshot(&self) -> Snapshot {
        let document = self.document();
        Snapshot {
            readiness: document.readiness(&Policy::standalone()),
            document,
            agent: AgentStatus::default(),
            conflict: None,
        }
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.with(|s| {
            let p = s.parsed();
            let c = apply(&p.doc, op, &Policy::standalone())?;
            let notes = p.notes(&c.document)?;
            s.keep(notes)
                .map_err(|message| Error::Refused { rule: "disk", message })?;
            Ok(c)
        })
    }

    fn watch(&self, notify: Notify) {
        self.with(|s| s.watchers.push(notify));
    }

    fn text_edits(&self) -> bool {
        false
    }

    fn checklists(&self) -> Vec<Checklist> {
        self.with(|s| s.parsed().checklists())
    }

    fn make_decision(&self, list: &Checklist, pick: Option<usize>) -> Result<(), String> {
        self.with(|s| {
            s.agreed.push((list.clone(), pick));
            let p = s.parsed();
            let (notes, _) = p.agree(&p.doc, list).map_err(|e| e.to_string())?;
            s.keep(notes)
        })
    }

    fn lost_choices(&self) -> Vec<LostChoice> {
        self.with(|s| s.parsed().lost_choices())
    }

    fn clean_copy(&self) -> Option<PathBuf> {
        Some("/docs/trip.clean.md".into())
    }

    fn save_clean_copy(&self, to: &Path, with: Include) -> Result<(), String> {
        self.with(|s| match &s.broken {
            Some(why) => Err(why.clone()),
            None => {
                let text = clean_copy(&s.parsed(), with);
                s.copies.push((to.to_owned(), text));
                Ok(())
            }
        })
    }
}

fn open(p: &Paper) -> Win {
    let unused = MemoryHost::new(Document::default(), Policy::standalone());
    open_over(p.clone(), unused, None, SIZE)
}

/// The key of the block with this heading.
fn block(p: &Paper, heading: &str) -> String {
    let d = p.document();
    let b = d.blocks.iter().find(|b| b.heading.as_deref() == Some(heading));
    b.unwrap_or_else(|| panic!("no block `{heading}`")).id.clone()
}

fn decisions(p: &Paper) -> Vec<Option<usize>> {
    let d = p.document();
    let all = d.blocks.iter().filter_map(|b| match &b.content {
        Content::Decision(d) => Some(d.chosen),
        _ => None,
    });
    all.collect()
}

#[test]
fn a_list_of_boxes_is_text_with_an_offer_until_the_person_agrees() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    let fruit = block(&p, "Fruit");
    let offer = format!("decide-{fruit}-0");
    assert_eq!(w.words(&offer), text_of("decide"));
    assert!(decisions(&p).is_empty());
    assert!(!w.disabled("done"), "a list of text does not hold Done");
    w.press(&offer);
    assert!(w.has("decide-panel"));
    assert_eq!(w.words("decide-option-0"), "[x] Apples");
    assert_eq!(w.words("decide-option-1"), "[ ] Pears");
    assert_eq!(w.words("decide-note"), text_of("decide_marked"));
    assert!(p.with(|s| s.agreed.is_empty() && s.notes == Notes::default()));
}

#[rstest]
#[case::button(false)]
#[case::escape(true)]
fn after_no_consent_the_list_stays_text(#[case] escape: bool) {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    let offer = format!("decide-{}-0", block(&p, "Fruit"));
    w.press(&offer);
    if escape {
        w.rt.update(|_, tx| tx.focus("decide-cancel", true));
        w.settle();
        w.key(Key::Escape, Mods::default());
    } else {
        w.press("decide-cancel");
    }
    assert!(!w.has("decide-panel"));
    assert!(w.has(&offer), "it is offered again");
    assert!(p.with(|s| s.agreed.is_empty() && s.notes == Notes::default()));
    assert!(!w.disabled("done"));
}

#[test]
fn consent_makes_the_list_a_decision() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    let offer = format!("decide-{}-0", block(&p, "Fruit"));
    w.press(&offer);
    w.press("decide-agree");
    let list = p.with(|s| s.agreed.clone());
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].1, None,
        "one mark needs no other choice: the host takes it from the list"
    );
    assert_eq!(list[0].0.marked(), [0]);
    assert!(!w.has("decide-panel") && !w.has(&offer));
    assert_eq!(decisions(&p).len(), 1);
}

#[test]
fn with_no_mark_the_window_says_that_the_decision_will_wait() {
    let p = Paper::new(&LISTS.replace("[x]", "[ ]"));
    let mut w = open(&p);
    w.press(&format!("decide-{}-0", block(&p, "Fruit")));
    assert_eq!(w.words("decide-note"), text_of("decide_none"));
    w.press("decide-agree");
    assert_eq!(decisions(&p), [None]);
    assert!(w.disabled("done"), "now it holds Done");
}

#[test]
fn of_several_marks_the_person_chooses_one_before_they_agree() {
    let p = Paper::new(&LISTS.replace("[ ]", "[x]"));
    let mut w = open(&p);
    w.press(&format!("decide-{}-0", block(&p, "Fruit")));
    assert_eq!(w.words("decide-note"), text_of("decide_many"));
    assert!(w.disabled("decide-agree"));
    w.press("decide-agree");
    assert!(p.with(|s| s.agreed.is_empty()));
    w.press("decide-option-1");
    assert!(!w.disabled("decide-agree"));
    w.press("decide-agree");
    assert_eq!(p.with(|s| s.agreed[0].1), Some(1));
}

#[test]
fn a_consent_that_cannot_be_saved_leaves_the_list_as_text_and_says_why() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    w.press(&format!("decide-{}-0", block(&p, "Fruit")));
    p.with(|s| s.broken = Some("the disk is full".into()));
    w.press("decide-agree");
    assert!(w.words("decide-error").contains("the disk is full"));
    assert!(decisions(&p).is_empty());
    p.with(|s| s.broken = None);
    w.press("decide-agree");
    assert_eq!(decisions(&p).len(), 1);
}

#[test]
fn a_question_about_a_list_goes_when_the_list_changes() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    w.press(&format!("decide-{}-0", block(&p, "Fruit")));
    p.edit(&LISTS.replace("Pears", "Plums"));
    w.settle();
    w.settle();
    assert!(!w.has("decide-panel"));
    assert_eq!(w.words("page-error"), text_of("decide_changed"));
}

#[test]
fn each_list_of_a_block_has_its_own_offer() {
    let two = "## Fruit\n\nFirst:\n\n- [ ] a\n- [ ] b\n\nSecond:\n\n- [ ] c\n- [ ] d\n";
    let p = Paper::new(two);
    let mut w = open(&p);
    let fruit = block(&p, "Fruit");
    assert!(w.words(&format!("decide-{fruit}-0")).contains("First"));
    assert!(w.words(&format!("decide-{fruit}-1")).contains("Second"));
    w.press(&format!("decide-{fruit}-1"));
    assert_eq!(w.words("decide-option-0"), "[ ] c");
}

#[test]
fn a_double_click_opens_no_editor_on_text_that_is_not_folios() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    let end = block(&p, "End");
    w.double_press(&format!("md-{end}"));
    assert!(!w.has("edit-field"));
}

#[test]
fn a_question_that_cannot_be_saved_does_not_show_as_asked() {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    p.with(|s| s.broken = Some("the disk is full".into()));
    w.press(&format!("ask-{}", block(&p, "End")));
    w.type_text("Really?");
    w.cmd(Key::Enter);
    assert!(w.words("page-error").contains("the disk is full"));
    assert!(p.document().threads.is_empty());
    assert!(!w.has("thread-t1"));
    assert!(w.has("ask-field"), "the words stay to send again");
}

#[rstest]
#[case::gone(LISTS.split("- [x]").next().unwrap(), "lost_missing")]
#[case::twice(
    "# Trip\n\nWe leave soon.\n\n## Fruit\n\nA.\n\n- [x] Apples\n- [ ] Pears\n\nB.\n\n- [x] Apples\n- [ ] Pears\n",
    "lost_ambiguous"
)]
fn a_choice_with_no_certain_list_stands_at_the_end_with_the_reason(#[case] after: &str, #[case] why: &'static str) {
    let p = Paper::new(LISTS);
    let mut w = open(&p);
    assert!(!w.has("lost"));
    w.press(&format!("decide-{}-0", block(&p, "Fruit")));
    w.press("decide-agree");
    let d = p.document();
    let id = d.blocks.iter().find(|b| b.content.decision().is_some()).unwrap();
    let id = id.id.clone();
    p.with(|s| s.notes.decisions[0].chosen = Some(1));
    p.edit(after);
    w.settle();
    w.settle();
    assert_eq!(w.words(&format!("lost-why-{id}")), text_of(why));
    assert_eq!(w.words(&format!("lost-chosen-{id}-1")), "b Pears");
}

#[rstest]
#[case::open(false)]
#[case::closed(true)]
fn the_discussion_of_a_gone_block_stays_on_the_page(#[case] closed: bool) {
    let p = Paper::new(LISTS);
    let ask = Kind::Ask {
        thread: None,
        block: block(&p, "End"),
        range: None,
        text: "Really?".into(),
        kind: Default::default(),
    };
    p.apply(Op::person(ask)).unwrap();
    let thread = p.document().threads[0].id.clone();
    if closed {
        p.apply(Op::person(Kind::CloseThread { thread: thread.clone() }))
            .unwrap();
    }
    let mut w = open(&p);
    p.edit(LISTS.split("## End").next().unwrap());
    w.settle();
    w.settle();
    assert!(w.has("lost"));
    assert!(w.has(&format!("thread-{thread}")));
}

/// Opens the panel and the system's dialog.
fn choosing(p: &Paper, toggles: &[&str]) -> Win {
    let mut w = open(p);
    w.press("clean-copy");
    toggles.iter().for_each(|t| w.press(t));
    w.press("copy-choose");
    w
}

#[rstest]
fn a_clean_copy_goes_to_the_chosen_file_with_what_the_person_wants(
    #[values(false, true)] options: bool,
    #[values(false, true)] discussion: bool,
) {
    let p = Paper::new(LISTS);
    let mut toggles = Vec::new();
    toggles.extend(options.then_some("copy-options"));
    toggles.extend(discussion.then_some("copy-discussion"));
    let mut w = choosing(&p, &toggles);
    let (kind, asked) = w.rt.file_dialog().expect("a dialog");
    assert_eq!(kind, FileDialogKind::Save);
    assert_eq!(asked.directory.as_deref(), Some(Path::new("/docs")));
    assert_eq!(asked.file_name.as_deref(), Some("trip.clean.md"));
    assert!(
        p.with(|s| s.copies.is_empty()),
        "nothing is written before the person chose"
    );
    w.rt.resolve_file_dialog(Some("/docs/mine.md".into())).unwrap();
    w.settle();
    w.settle();
    let want = p.with(|s| clean_copy(&s.parsed(), Include { options, discussion }));
    assert_eq!(p.with(|s| s.copies.clone()), [(PathBuf::from("/docs/mine.md"), want)]);
    assert!(w.words("copy-saved").contains("/docs/mine.md"));
}

#[test]
fn a_cancelled_dialog_saves_nothing_and_says_nothing() {
    let p = Paper::new(LISTS);
    let mut w = choosing(&p, &[]);
    w.rt.resolve_file_dialog(None).unwrap();
    w.settle();
    w.settle();
    assert!(p.with(|s| s.copies.is_empty()));
    assert!(w.has("copy-panel") && !w.has("copy-saved") && !w.has("copy-error"));
    w.press("copy-choose");
    assert!(w.rt.file_dialog().is_some(), "the person may choose again");
}

#[test]
fn a_copy_that_cannot_be_saved_says_why() {
    let p = Paper::new(LISTS);
    let mut w = choosing(&p, &[]);
    p.with(|s| s.broken = Some("it is there already".into()));
    w.rt.resolve_file_dialog(Some("/docs/mine.md".into())).unwrap();
    w.settle();
    w.settle();
    assert!(w.words("copy-error").contains("it is there already"));
    assert!(!w.has("copy-saved"));
}

/// A host of before: it answers only what every host must.
struct Legacy(MemoryHost);

impl Host for Legacy {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }
}

#[test]
fn a_host_of_before_has_none_of_the_new_parts() {
    let list = parse_plain(LISTS, &Notes::default()).doc;
    let host = MemoryHost::new(list, Policy::standalone());
    let mut w = open_over(Legacy(host.clone()), host, None, SIZE);
    let new = ["decide-", "clean-copy", "copy-", "lost"];
    let els = w.rt.elements();
    let keys = els.iter().filter_map(|e| e.key.as_deref());
    let added: Vec<&str> = keys.filter(|k| new.iter().any(|n| k.starts_with(n))).collect();
    assert_eq!(added, Vec::<&str>::new());
    let text = w.host.document().blocks[0].id.clone();
    w.double_press(&format!("md-{text}"));
    assert!(w.has("edit-field"), "its text is edited as before");
}

/// Every element of the window: its key, its words and its box.
fn layout(host: impl Host, inner: MemoryHost, size: (f32, f32)) -> Vec<(Option<String>, Option<String>, [f32; 4])> {
    let w = open_over(host, inner, None, size);
    let els = w.rt.elements().into_iter();
    els.map(|e| (e.key, e.text, e.rect)).collect()
}

/// [`Legacy`], with the defaults of the new questions said out loud.
struct Plain(MemoryHost);

impl Host for Plain {
    fn snapshot(&self) -> Snapshot {
        self.0.snapshot()
    }

    fn apply(&self, op: Op) -> Result<Changes, Error> {
        self.0.apply(op)
    }

    fn watch(&self, notify: Notify) {
        self.0.watch(notify);
    }

    fn text_edits(&self) -> bool {
        true
    }

    fn checklists(&self) -> Vec<Checklist> {
        Vec::new()
    }

    fn lost_choices(&self) -> Vec<LostChoice> {
        Vec::new()
    }

    fn clean_copy(&self) -> Option<PathBuf> {
        None
    }
}

#[rstest]
#[case::tall(SIZE)]
#[case::narrow(NARROW)]
fn the_layout_of_a_host_of_before_is_the_one_with_nothing_new(#[case] size: (f32, f32)) {
    let host = || MemoryHost::new(sample::document(), Policy::standalone());
    let (a, b) = (host(), host());
    assert_eq!(layout(Legacy(a.clone()), a, size), layout(Plain(b.clone()), b, size));
}
