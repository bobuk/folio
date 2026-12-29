//! What the person typed and did not send moves with the event log and the status, and no word
//! is lost: not when both places have some, not when the log of the other place is in use.

use std::path::PathBuf;

use folio::host::store::Service;
use folio_core::Anchor;
use serde_json::{Value, json};

use super::*;

/// The file with one input for each (block, text), as the window writes it.
pub fn words(all: &[(&str, &str)]) -> String {
    let items: Vec<Value> = all.iter().map(|(b, t)| item(b, t)).collect();
    serde_json::to_string_pretty(&json!({"folio_unfinished": 1, "items": items})).unwrap()
}

fn item(block: &str, text: &str) -> Value {
    let base = parse(DOC).doc.block("goal").unwrap().content_version();
    json!({"place": {"edit": block}, "text": text, "base": base, "name": "Goal", "source": "", "start": ""})
}

/// The (block, text) of a file, sorted.
fn said(path: PathBuf) -> Vec<(String, String)> {
    let all: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut out: Vec<_> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (&i["place"]["edit"], &i["text"]))
        .map(|(b, t)| (b.as_str().unwrap().to_string(), t.as_str().unwrap().to_string()))
        .collect();
    out.sort();
    out
}

fn pairs(all: &[(&str, &str)]) -> Vec<(String, String)> {
    all.iter().map(|(b, t)| (b.to_string(), t.to_string())).collect()
}

fn in_use(w: &World) -> PathBuf {
    Paths::of(&w.doc).place(Service::Unfinished)
}

/// An older window that began again after the move wrote `text` next to the document.
fn wrote_again(w: &World, text: &str) {
    std::fs::create_dir_all(w.old.at("x").parent().unwrap()).unwrap();
    std::fs::write(w.old.lock(), "").unwrap();
    std::fs::write(w.old.at("unfinished.json"), text).unwrap();
}

/// Also a kind of file that a later version adds: the move asks [`Service::ALL`].
#[test]
fn every_service_file_moves_byte_for_byte() {
    let d = sandbox();
    let doc = d.doc("plan.md");
    std::fs::write(&doc, DOC).unwrap();
    let (old, own) = (Paths::adjacent(&doc), Paths::own(&doc));
    std::fs::create_dir(&old.dir).unwrap();
    let bytes = |s: Service| format!("{} \u{1f375}\r\n not to be parsed", s.name());
    for s in Service::ALL {
        std::fs::write(old.place(s), bytes(s)).unwrap();
    }
    assert_eq!(names(&old.dir).len(), Service::ALL.len(), "two of them share a place");
    settle(&doc, LATER);
    for s in Service::ALL {
        assert_eq!(std::fs::read_to_string(own.place(s)).unwrap(), bytes(s));
    }
    assert_eq!(names(&d.path()), ["plan.md"]);
}

/// A document with no event, no lock and a neighbour of the same stem.
#[test]
fn words_alone_move_too() {
    let d = sandbox();
    let (doc, other) = (d.doc("plan.md"), d.doc("plan.txt"));
    for f in [&doc, &other] {
        std::fs::write(f, DOC).unwrap();
        std::fs::create_dir_all(d.path().join(".folio")).unwrap();
        std::fs::write(
            Files::of(f).at("unfinished.json"),
            words(&[("goal", f.to_str().unwrap())]),
        )
        .unwrap();
    }
    std::fs::write(format!("{}.lock", other.display()), "").unwrap();
    settle(&doc, LATER);
    settle(&other, LATER);
    for f in [&doc, &other] {
        let path = Paths::of(f).place(Service::Unfinished);
        assert_eq!(said(path), pairs(&[("goal", f.to_str().unwrap())]));
    }
    assert_eq!(names(&d.path()), ["plan.md", "plan.txt"]);
}

/// Words next to the document when folio has words of its own (`OWN`).
const OWN: [(&str, &str); 2] = [("goal", "mine"), ("store", "both")];

#[rstest]
#[case::other_places(&[("steps", "theirs")], &[("goal", "mine"), ("steps", "theirs"), ("store", "both")], false)]
#[case::the_same_words(&[("store", "both")], &OWN, false)]
#[case::none(&[], &OWN, false)]
#[case::one_place_twice(&[("goal", "theirs"), ("steps", "new")], &[("goal", "mine"), ("steps", "new"), ("store", "both")], true)]
fn words_of_two_places_come_together(#[case] old: &[(&str, &str)], #[case] want: &[(&str, &str)], #[case] aside: bool) {
    let w = world();
    settle(&w.doc, LATER);
    std::fs::write(in_use(&w), words(&OWN)).unwrap();
    wrote_again(&w, &words(old));
    settle(&w.doc, LATER + 200);
    assert_eq!(said(in_use(&w)), pairs(want));
    assert_eq!(names(&w.d.path()), ["plan.md"]);
    let kept = Record::read(&w.doc).kept(&w.doc);
    assert_eq!(kept.len(), usize::from(aside));
    if let Some(dir) = kept.first() {
        assert_eq!(
            said(dir.join("unfinished.json")),
            pairs(old),
            "the other words are lost"
        );
        let said = store::notes(&w.doc, LATER + 201).unwrap();
        assert!(said[0].contains(dir.to_str().unwrap()), "{said:?}");
    }
    assert_eq!(ids(&events::of(&w.doc)), [1, 2]);
    assert_eq!(status::of(&w.doc).delivered, Some(2));
}

/// The older window had the words of the move and went on from them: some sent, some new.
#[test]
fn words_that_only_the_old_window_changed_are_the_ones_in_use() {
    let w = world();
    settle(&w.doc, LATER);
    wrote_again(&w, &words(&[("steps", "typed since")]));
    settle(&w.doc, LATER + 200);
    assert_eq!(
        said(in_use(&w)),
        pairs(&[("steps", "typed since")]),
        "sent words came back"
    );
    assert_eq!(Record::read(&w.doc).divergent, Vec::<String>::new());
}

#[test]
fn words_stay_when_the_log_of_the_other_place_is_in_use() {
    let w = world();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    std::fs::write(in_use(&w), words(&[("store", "only here")])).unwrap();
    // The old log went on, with no words beside it.
    restore(&w.old, &was);
    std::fs::remove_file(w.old.at("unfinished.json")).unwrap();
    assert_eq!(w.old.write(ask("steps", "how long?"), LATER + 1), [3]);
    settle(&w.doc, LATER + 200);
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3], "the old log is the longer one");
    assert_eq!(said(in_use(&w)), pairs(&[("store", "only here")]));
}

/// The record that says where the files are is gone, and both places have words.
#[test]
fn a_first_move_onto_words_that_are_there_already_keeps_both() {
    let w = world();
    let was = left(&w.old);
    settle(&w.doc, LATER);
    std::fs::write(in_use(&w), words(&[("goal", "newer"), ("steps", "own")])).unwrap();
    host::apply(&w.doc, ask("steps", "how long?"), LATER).unwrap();
    std::fs::remove_file(w.doc.state().join("record.json")).unwrap();
    restore(&w.old, &was);
    settle(&w.doc, LATER + 200);
    assert_eq!(ids(&events::of(&w.doc)), [1, 2, 3]);
    assert_eq!(said(in_use(&w)), pairs(&[("goal", "newer"), ("steps", "own")]));
    let kept = Record::read(&w.doc).kept(&w.doc);
    assert_eq!(
        said(kept[0].join("unfinished.json")),
        pairs(&[("goal", "  not yet…\n")])
    );
}

/// Two questions that hold to one block are two inputs: one on all of it, one on its heading.
#[test]
fn questions_at_one_place_on_other_words_are_both_kept() {
    let ask = |text: &str, selected: Option<&str>| {
        let mut i = item("goal", text);
        i["place"] = json!({ "ask": Anchor::whole("goal") });
        if let Some(words) = selected {
            i["selected"] = json!({ "text": words, "blocks": ["goal"] });
        }
        i
    };
    let file = |i: Value| json!({ "folio_unfinished": 1, "items": [i] }).to_string();
    let w = world();
    settle(&w.doc, LATER);
    std::fs::write(in_use(&w), file(ask("on all", None))).unwrap();
    wrote_again(&w, &file(ask("on the heading", Some("Goal"))));
    settle(&w.doc, LATER + 200);
    let all: Value = serde_json::from_slice(&std::fs::read(in_use(&w)).unwrap()).unwrap();
    assert_eq!(
        all["items"],
        json!([ask("on all", None), ask("on the heading", Some("Goal"))])
    );
    assert_eq!(Record::read(&w.doc).divergent, Vec::<String>::new());
}

/// Cut, or of a newer folio: nobody but its writer knows what is in it.
#[rstest]
#[case::cut(&words(&OWN)[..40])]
#[case::newer(&words(&OWN).replace("d\": 1", "d\": 2"))]
fn words_folio_cannot_read_are_kept_as_they_are(#[case] text: &str, #[values(false, true)] own: bool) {
    let w = world();
    settle(&w.doc, LATER);
    let fine = words(&[("steps", "fine")]);
    let (here, there) = if own {
        (text, fine.as_str())
    } else {
        (fine.as_str(), text)
    };
    std::fs::write(in_use(&w), here).unwrap();
    wrote_again(&w, there);
    settle(&w.doc, LATER + 200);
    assert_eq!(std::fs::read_to_string(in_use(&w)).unwrap(), here);
    let kept = Record::read(&w.doc).kept(&w.doc);
    let aside = std::fs::read_to_string(kept[0].join("unfinished.json")).unwrap();
    assert_eq!(aside, there);
}

#[cfg(feature = "window")]
mod window {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use folio::host::unfinished::Shelf;
    use folio::window::FileHost;
    use folio_ui::{Host, Place, Unfinished};

    use super::*;

    fn typed(block: &str, text: &str) -> Unfinished {
        Unfinished {
            place: Place::Edit(block.into()),
            text: text.into(),
            base: parse(DOC).doc.block("goal").unwrap().content_version(),
            name: "Goal".into(),
            source: String::new(),
            start: String::new(),
            kind: Default::default(),
        }
    }

    /// One window over the whole move: it types beside an old window, and goes on after it.
    #[test]
    fn a_window_keeps_its_words_through_the_move() {
        let w = world();
        let old = Old::start(&w.doc);
        assert!(settle(&w.doc, T + 5_000).is_adjacent());
        let host = FileHost::new(&w.doc);
        assert_eq!(host.unfinished().unwrap().unwrap(), [typed("goal", "  not yet…\n")]);
        host.keep_unfinished(&typed("steps", "beside the old one")).unwrap();
        assert_eq!(
            said(w.old.at("unfinished.json")).len(),
            2,
            "the old window does not have it"
        );
        old.end();
        // Far on from the clock of the files.
        settle(&w.doc, host::now() + 500);
        assert_eq!(names(&w.d.path()), ["plan.md"]);
        host.discard_unfinished(&Place::Edit("goal".into())).unwrap();
        host.keep_unfinished(&typed("store", "after it")).unwrap();
        let all = [typed("steps", "beside the old one"), typed("store", "after it")];
        assert_eq!(host.unfinished().unwrap().unwrap(), all);
        assert_eq!(names(&w.d.path()), ["plan.md"], "typing began the old files again");
        assert_eq!(ids(&events::of(&w.doc)), [1, 2]);
    }

    static LOOKS: AtomicUsize = AtomicUsize::new(0);

    /// To ask for them takes long on some systems, and this happens at each key.
    #[test]
    fn typing_does_not_ask_for_the_processes_again() {
        let w = world();
        let home = w.d.home().with_processes(|| {
            LOOKS.fetch_add(1, Ordering::SeqCst);
            Err("no list here".into())
        });
        let doc = home.doc(&w.doc).unwrap();
        assert!(settle(&doc, T + 9_000).is_adjacent());
        let before = LOOKS.load(Ordering::SeqCst);
        for n in 0..5 {
            Shelf::of(&doc).keep(&typed("steps", &n.to_string())).unwrap();
        }
        assert_eq!(LOOKS.load(Ordering::SeqCst), before);
        assert_eq!(
            said(w.old.at("unfinished.json")),
            pairs(&[("goal", "  not yet…\n"), ("steps", "4")])
        );
    }
}
