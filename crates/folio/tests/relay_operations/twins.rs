//! Two copies of a document, one under the window and one under a device.

use folio::host::{self, DocFile, Paths};
use folio_core::{Content, Kind, Op, SuggestionId, ThreadId};
use folio_ui::edit::Writes;
use rune::{Key, TextEdit};
use serde_json::{Value, json};

use crate::common::folio;
use crate::common::window::Win;
use crate::relay_common::{Desk, NOW, Phone, desk};

pub struct Twins {
    pub d: Desk,
    /// The window's and the device's.
    pub files: [DocFile; 2],
    pub id: String,
    pub phone: Phone,
    acts: usize,
}

fn agent(kind: Kind) -> Op {
    Op::agent(kind)
}

fn person(kind: Kind) -> Op {
    Op::person(kind)
}

fn thread() -> ThreadId {
    ThreadId::from_number(1).unwrap()
}

fn suggestion() -> SuggestionId {
    "s0001".parse().unwrap()
}

fn ask() -> Op {
    person(Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: "Is every one needed?".into(),
        kind: Default::default(),
    })
}

fn base(doc: &DocFile, block: &str) -> folio_core::ContentVersion {
    host::document(doc).unwrap().block(block).unwrap().content_version()
}

fn suggest(doc: &DocFile) {
    host::apply(doc, ask(), NOW).unwrap();
    let kind = Kind::Suggest {
        thread: thread(),
        id: None,
        to: None,
        base: base(doc, "goal"),
        text: "Keep the good ones.".into(),
    };
    host::apply(doc, agent(kind), NOW).unwrap();
}

/// Times go: the window lives by the clock of this computer.
fn untimed(text: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in text.chars().chain(['\n']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        out.push_str(if digits.len() >= 7 { "TIME" } else { &digits });
        digits.clear();
        out.push(c);
    }
    out
}

/// Everything folio keeps about the document.
fn kept(doc: &DocFile) -> Vec<(String, String)> {
    let p = Paths::of(doc);
    let files = [
        ("document", p.file.clone()),
        ("annotations", p.annotations()),
        ("base", p.base()),
        ("changes", p.changes()),
        ("history", p.history()),
        ("events", p.events()),
        ("status", p.status()),
    ];
    let read = |p: &std::path::Path| untimed(&std::fs::read_to_string(p).unwrap_or_default());
    let mut all: Vec<_> = files.iter().map(|(n, p)| (n.to_string(), read(p))).collect();
    all.extend(p.conflicts().iter().map(|p| ("a copy put aside".into(), read(p))));
    all
}

/// Both copies as `setup` leaves them.
pub fn twins(setup: impl Fn(&DocFile)) -> Twins {
    let d = desk();
    // One name in two folders: what is printed about them is the same.
    let files = ["window", "device"].map(|dir| {
        std::fs::create_dir(d.computer.path().join(dir)).unwrap();
        let doc = d.file(&format!("{dir}/plan.md"), "apple");
        setup(&doc);
        doc
    });
    assert_eq!(kept(&files[0]), kept(&files[1]));
    let id = d.share.enable(&files[1], NOW).unwrap().id;
    let phone = d.device(&files[1]);
    Twins {
        d,
        files,
        id,
        phone,
        acts: 0,
    }
}

impl Twins {
    pub fn window(&self) -> Win {
        Win::of_file(&self.files[0], (980.0, 1400.0))
    }

    /// The device does `op`; its status and answer.
    fn act(&mut self, op: Value) -> (u16, Value) {
        self.acts += 1;
        let id = format!("action-{:02}", self.acts);
        self.d.act(&self.phone, &self.id, &id, op)
    }

    pub fn done(&mut self, op: Value) -> Value {
        let (status, body) = self.act(op);
        assert_eq!(status, 200, "{body}");
        body
    }

    pub fn refused(&mut self, op: Value, status: u16, rule: &str) -> Value {
        let (s, body) = self.act(op);
        assert_eq!((s, &body["rule"]), (status, &json!(rule)), "{body}");
        body
    }

    pub fn base(&self, block: &str) -> Value {
        self.d.version(&self.phone, &self.id, block)
    }

    /// Somebody else writes to both copies at once.
    pub fn both(&self, f: impl Fn(&DocFile)) {
        self.files.iter().for_each(f);
    }

    /// Nothing tells the copies apart: not the files, not folio's own, not what the agent reads
    /// next. `w`: the window that did it, and shows it.
    pub fn same(&self, w: &Win) {
        for (a, b) in kept(&self.files[0]).into_iter().zip(kept(&self.files[1])) {
            assert_eq!(a, b);
        }
        let [a, b] = self.files.each_ref().map(|f| f.paths_count());
        assert_eq!(a, b, "copies put aside");
        let (status, now) = self.d.get(&self.phone, &format!("/documents/{}", self.id));
        assert_eq!(status, 200);
        let shown = &w.rt.state.snap;
        assert_eq!(now["readiness"], json!(shown.readiness));
        assert_eq!(
            untimed(&now["document"]["blocks"].to_string()),
            untimed(&json!(shown.document.blocks).to_string())
        );
        for args in [
            &["pending", "plan.md", "--json"][..],
            &["wait", "plan.md", "--timeout", "0", "--json"],
            &["result", "plan.md", "--json"],
        ] {
            let [a, b] = self.files.each_ref().map(|f| {
                let r = folio(f.parent().unwrap(), args, None);
                (r.code, untimed(&r.out))
            });
            assert_eq!(a, b, "{args:?}");
        }
    }
}

trait Copies {
    fn paths_count(&self) -> usize;
}

impl Copies for DocFile {
    fn paths_count(&self) -> usize {
        Paths::of(self).conflicts().len()
    }
}

fn threads(doc: &DocFile) -> usize {
    host::document(doc).unwrap().threads.len()
}

pub fn a_question() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.rt.update(|s, tx| {
        s.ask_block("goal", tx);
        *s.field(None) = TextEdit::new("  why?  ");
        s.send_ask();
    });
    w.rest();
    let r = t.done(json!({ "do": "ask", "block": "goal", "text": "  why?  " }));
    assert_eq!(
        (&r["changed"], &r["events"][0]["event"]),
        (&json!(true), &json!("question"))
    );
    assert_eq!(threads(&t.files[1]), 1);
    t.same(&w);
}

pub fn an_instruction_on_words() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.select("md-goal", "apple", "apple");
    w.key(Key::Tab, false);
    w.type_text("make it plums");
    w.rt.update(|s, _| {
        assert!(s.toggle_field(None));
        s.send_ask();
    });
    w.rest();
    let at = "Keep every ".chars().count();
    let base = t.base("goal");
    let range = json!({ "start": at, "end": at + 5 });
    let op = json!({ "do": "ask", "block": "goal", "range": range, "base": base, "text": "make it plums", "kind": "instruction" });
    let r = t.done(op);
    assert_eq!(r["events"][0]["event"], "instruction");
    let doc = host::document(&t.files[1]).unwrap();
    assert_eq!(doc.threads[0].anchor.quote, "apple");
    t.same(&w);
}

pub fn a_question_on_a_part() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.select("part-option_text-0-store", "one", "file");
    w.key(Key::Tab, false);
    w.type_text("only one?");
    w.key(Key::Enter, true);
    let doc = t.d.get(&t.phone, &format!("/documents/{}", t.id)).1;
    let option = doc["document"]["blocks"][1]["options"][0].clone();
    let option = if option.is_null() { find_option(&doc) } else { option };
    let seen = option["text"].as_str().unwrap().to_string();
    let at = seen.find("one file").unwrap();
    let words =
        json!({ "part": "option_text", "option": option, "seen": seen, "range": { "start": at, "end": at + 8 } });
    t.done(json!({ "do": "ask_part", "block": "store", "words": words, "text": "only one?" }));
    let doc = host::document(&t.files[1]).unwrap();
    assert_eq!(doc.threads[0].anchor.quote, "one file");
    t.same(&w);
}

/// The first option of the first decision, wherever the model's JSON has it.
fn find_option(v: &Value) -> Value {
    match v {
        Value::Object(o) => match o.get("options") {
            Some(Value::Array(all)) => all[0].clone(),
            _ => o.values().map(find_option).find(|v| !v.is_null()).unwrap_or_default(),
        },
        Value::Array(a) => a.iter().map(find_option).find(|v| !v.is_null()).unwrap_or_default(),
        _ => Value::Null,
    }
}

pub fn a_reply_and_a_kind() {
    let mut t = twins(|f| {
        host::apply(f, ask(), NOW).unwrap();
        let (thread, text) = (thread(), "All of them.".into());
        host::apply(f, agent(Kind::Answer { thread, to: None, text }), NOW).unwrap();
    });
    let mut w = t.window();
    w.rt.update(|s, _| {
        *s.field(Some(&thread())) = TextEdit::new("then sort them");
        s.send_reply(&thread());
        assert!(s.toggle_message(&"t0001.3".parse().unwrap()));
    });
    w.rest();
    t.done(json!({ "do": "reply", "thread": "t0001", "text": "then sort them" }));
    let r = t.done(json!({ "do": "set_kind", "message": "t0001.3", "kind": "instruction" }));
    assert_eq!(r["events"][0]["event"], "kind_changed");
    t.same(&w);
}

/// Words of two blocks, and words of an answer: the device gives them as the window does.
pub fn comments_on_selected_words() {
    let mut t = twins(|f| {
        host::apply(f, ask(), NOW).unwrap();
        let (thread, text) = (thread(), "All of them.".into());
        host::apply(f, agent(Kind::Answer { thread, to: None, text }), NOW).unwrap();
    });
    let mut w = t.window();
    let quoting = |text: &str, blocks: &[&str], of: Option<&str>, say: Kind| Kind::Quoting {
        selected: folio_core::Selected {
            text: text.into(),
            blocks: blocks.iter().map(|b| b.to_string()).collect(),
            of: of.map(|m| m.parse().unwrap()),
        },
        say: Box::new(say),
    };
    let both = "first words\n\nand the last";
    let question = Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: "together?".into(),
        kind: folio_core::MessageKind::Question,
    };
    let reply = Kind::Reply {
        thread: thread(),
        text: "really?".into(),
        kind: folio_core::MessageKind::Question,
    };
    host::apply(
        &t.files[0],
        person(quoting(both, &["goal", "store"], None, question)),
        NOW,
    )
    .unwrap();
    host::apply(&t.files[0], person(quoting("All", &[], Some("t0001.2"), reply)), NOW).unwrap();
    w.rest();
    let selected = json!({ "text": both, "blocks": ["goal", "store"] });
    t.done(json!({ "do": "ask", "block": "goal", "text": "together?", "selected": selected }));
    let words = json!({ "text": "All", "of": "t0001.2" });
    t.done(json!({ "do": "reply", "thread": "t0001", "text": "really?", "selected": words }));
    t.same(&w);
}

fn pick(t: &mut Twins, option: usize) -> Value {
    let base = t.base("store");
    t.done(json!({ "do": "pick", "block": "store", "option": option, "base": base }))
}

pub fn a_choice() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.rt.update(|s, _| s.pick("store", 1));
    w.rest();
    assert_eq!(pick(&mut t, 1)["events"][0]["event"], "pick");
    assert!(
        host::document(&t.files[1]).unwrap().block("steps").unwrap().rewrite,
        "its follower owes a rewrite"
    );
    t.same(&w);
}

pub fn the_same_choice_again() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.rt.update(|s, _| {
        s.pick("store", 1);
        s.pick("store", 1);
    });
    w.rest();
    pick(&mut t, 1);
    let again = pick(&mut t, 1);
    assert_eq!(again, json!({ "changed": false, "events": [], "kept_aside": false }));
    t.same(&w);
}

pub fn a_choice_confirmed() {
    let mut t = twins(|f| {
        let kind = Kind::Pick {
            block: "store".into(),
            option: 0,
            base: None,
        };
        host::apply(f, agent(kind), NOW).unwrap();
    });
    let mut w = t.window();
    w.rt.update(|s, _| s.pick("store", 0));
    w.rest();
    assert_eq!(pick(&mut t, 0)["changed"], true);
    t.same(&w);
}

pub fn write(w: &mut Win, block: &'static str, writes: Writes, text: &'static str) {
    w.rt.update(move |s, tx| {
        assert!(s.open_editor(block, writes, tx));
        *s.editor_field() = TextEdit::new(text);
    });
}

pub fn save(w: &mut Win) {
    w.rt.update(|s, _| s.save_editor());
    w.rest();
}

pub fn an_own_answer() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    write(&mut w, "store", Writes::Own, "On paper");
    save(&mut w);
    let base = t.base("store");
    t.done(json!({ "do": "own", "block": "store", "text": "On paper", "base": base }));
    t.same(&w);
}

fn edit(base: &Value) -> Value {
    json!({ "do": "edit", "block": "goal", "text": "Keep some.", "base": base })
}

pub fn an_edit() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    write(&mut w, "goal", Writes::Text, "Keep some.");
    save(&mut w);
    let base = t.base("goal");
    assert_eq!(t.done(edit(&base))["events"][0]["event"], "edited");
    t.same(&w);
}

fn accept(t: &Twins) -> Value {
    json!({ "do": "accept", "suggestion": "s0001", "base": t.base("goal") })
}

pub fn a_suggestion_accepted() {
    let mut t = twins(suggest);
    let mut w = t.window();
    w.rt.update(|s, _| s.accept(&suggestion()));
    w.rest();
    let op = accept(&t);
    t.done(op);
    let text = host::document(&t.files[1]).unwrap().block("goal").unwrap().text();
    assert_eq!(text, "Keep the good ones.");
    t.same(&w);
}

pub fn a_suggestion_rejected() {
    let mut t = twins(suggest);
    let mut w = t.window();
    w.rt.update(|s, _| {
        assert!(s.op(
            Kind::Reject {
                suggestion: suggestion()
            },
            None
        ))
    });
    w.rest();
    t.done(json!({ "do": "reject", "suggestion": "s0001" }));
    t.same(&w);
}

pub fn a_thread_closed_and_open() {
    let mut t = twins(|f| drop(host::apply(f, ask(), NOW).unwrap()));
    let mut w = t.window();
    w.rt.update(|s, _| {
        assert!(s.op(Kind::CloseThread { thread: thread() }, None));
        assert!(s.op(Kind::ReopenThread { thread: thread() }, None));
    });
    w.rest();
    t.done(json!({ "do": "close", "thread": "t0001" }));
    t.done(json!({ "do": "reopen_thread", "thread": "t0001" }));
    t.same(&w);
}

fn decided(f: &DocFile) {
    let kind = Kind::Pick {
        block: "store".into(),
        option: 0,
        base: None,
    };
    host::apply(f, person(kind), NOW).unwrap();
    let kind = Kind::Revise {
        block: "steps".into(),
        base: base(f, "steps"),
        content: Content::Text {
            text: "Write it all.".into(),
        },
        depends_on: None,
        heading: None,
    };
    host::apply(f, agent(kind), NOW).unwrap();
}

pub fn done_and_open_again() {
    let mut t = twins(decided);
    let mut w = t.window();
    w.rt.update(|s, _| s.done());
    w.rest();
    assert_eq!(t.done(json!({ "do": "done" }))["events"][0]["event"], "done");
    assert!(host::document(&t.files[1]).unwrap().done());
    t.same(&w);
    // A done document takes nothing but to be opened again.
    let base = t.base("goal");
    t.refused(edit(&base), 422, "done");
    w.rt.update(|s, _| assert!(s.op(Kind::Reopen, None)));
    w.rest();
    t.done(json!({ "do": "reopen" }));
    t.same(&w);
}

pub fn done_too_early() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    w.rt.update(|s, _| s.done());
    w.rest();
    let (status, body) = t.act(json!({ "do": "done" }));
    assert_eq!(status, 422, "{body}");
    assert!(!host::document(&t.files[1]).unwrap().done());
    t.same(&w);
}

/// The agent writes while the person types.
pub fn a_stale_version() {
    let mut t = twins(|_| ());
    let mut w = t.window();
    write(&mut w, "goal", Writes::Text, "Keep some.");
    let old = t.base("goal");
    t.both(|f| {
        let kind = Kind::Revise {
            block: "goal".into(),
            base: base(f, "goal"),
            content: Content::Text {
                text: "Keep none.".into(),
            },
            depends_on: None,
            heading: None,
        };
        host::apply(f, agent(kind), NOW).unwrap();
    });
    save(&mut w);
    let body = t.refused(edit(&old), 409, "stale");
    assert_eq!(body["current"], t.base("goal"), "the version to redo it on");
    assert_eq!(
        w.rt.state.editor.as_ref().unwrap().edit.text,
        "Keep some.",
        "the words stay in the window"
    );
    t.same(&w);
}

pub fn a_stale_suggestion() {
    let mut t = twins(suggest);
    let op = accept(&t);
    t.both(|f| {
        let text = std::fs::read_to_string(&**f).unwrap();
        std::fs::write(&**f, text.replace("Keep every", "Keep each")).unwrap();
    });
    let mut w = t.window();
    w.rt.update(|s, _| s.accept(&suggestion()));
    w.rest();
    t.refused(op, 409, "stale");
    t.same(&w);
}

fn by_hand(f: &DocFile, from: &str, to: &str) {
    let text = std::fs::read_to_string(&**f).unwrap();
    assert!(text.contains(from));
    std::fs::write(&**f, text.replace(from, to)).unwrap();
}

pub fn an_edit_elsewhere() {
    let mut t = twins(|f| drop(host::apply(f, ask(), NOW).unwrap()));
    let mut w = t.window();
    write(&mut w, "goal", Writes::Text, "Keep some.");
    let old = t.base("goal");
    t.both(|f| by_hand(f, "Then the writer.", "Then the printer."));
    save(&mut w);
    t.done(edit(&old));
    let text = std::fs::read_to_string(&*t.files[1]).unwrap();
    assert!(
        text.contains("Keep some.") && text.contains("Then the printer."),
        "{text}"
    );
    t.same(&w);
}

pub fn an_edit_of_the_same_words() {
    let mut t = twins(|f| drop(host::apply(f, ask(), NOW).unwrap()));
    let mut w = t.window();
    write(&mut w, "goal", Writes::Text, "Keep some.");
    let old = t.base("goal");
    t.both(|f| by_hand(f, "Keep every", "Keep each"));
    save(&mut w);
    t.refused(edit(&old), 409, "clash");
    let text = std::fs::read_to_string(&*t.files[1]).unwrap();
    assert!(text.contains("Keep each apple") && !text.contains("Keep some."));
    assert_eq!(t.files[1].paths_count(), 1, "the device's words are not lost");
    t.same(&w);
}
