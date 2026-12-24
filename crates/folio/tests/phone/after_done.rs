//! What the person does after they pressed Done: it takes that Done back, and nothing of it waits
//! behind a Done that is not wanted any more.

use folio::host::{DocFile, EventKind};

use crate::browser::{Person, block, key};
use crate::conflicts::{away, back, chosen, held, queue, reads};
use crate::world::{document, engines, events, names, person, pick, until, world};

/// Every decision is made and with folio; Done can be pressed.
fn decided(doc: &DocFile, p: &Person) {
    for id in ["place", "food", "invitation", "rain"] {
        person(doc, pick(id, 0));
    }
    can_finish(p);
}

fn can_finish(p: &Person) {
    p.sees(&format!("{}:enabled", key("done")));
}

fn is_done(p: &Person) {
    p.sees_state(&format!("{}[data-state=done]", key("holds")));
}

fn finished(doc: &DocFile) -> usize {
    events(doc).iter().filter(|e| e.event == EventKind::Done).count()
}

pub fn a_change_takes_it_back() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        decided(&doc, &p);
        away(&p);
        p.press_key("done");
        p.sees_text(&key("holds"), "Done goes to the computer");
        p.choose("rain", 2);
        // The choice is there in the place of Done, and Done can be pressed on it.
        can_finish(&p);
        p.waiting(1);
        assert_eq!(queue(&p)[0]["op"]["do"], "pick");
        p.press_key("done");
        p.waiting(2);
        p.press(&block("bring", &key("ask-block")));
        p.send("ask:bring", "Is there a tap?");
        can_finish(&p);
        p.waiting(2);
        back(&p);
        p.delivered();
        assert_eq!(names(&doc)[4..], ["pick", "question"], "and no Done");
        assert!(!document(&doc).done());
        assert_eq!(chosen(&doc, "rain"), (Some(2), None));
        assert_eq!(p.count(&held("done")), 0, "nothing failed");

        p.press_key("done");
        is_done(&p);
        assert_eq!(finished(&doc), 1);
        assert_eq!(chosen(&doc, "rain"), (Some(2), None));
    });
}

/// Done was on its way when the connection went, and folio never got it.
pub fn one_that_did_not_arrive() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        decided(&doc, &p);
        // Written down as sent, and held on the way.
        p.hold_the_act();
        p.press_key("done");
        p.keeps("it is sent", |k| k["actions"][0]["state"] == "sent");
        p.held();
        away(&p);
        p.choose("rain", 2);
        p.waiting(2);
        back(&p);
        p.delivered();
        assert_eq!(names(&doc)[4..], ["pick"], "that Done is not sent once more");
        assert!(!document(&doc).done());
        p.press_key("done");
        is_done(&p);
        assert_eq!(finished(&doc), 1);
        assert_eq!(chosen(&doc, "rain"), (Some(2), None));
    });
}

/// folio got it, and the answer was lost: the document is finished, and the person hears that the
/// choice came too late.
pub fn one_that_arrived() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        decided(&doc, &p);
        p.hold_the_answer();
        p.press_key("done");
        until("it is finished", || document(&doc).done());
        p.held();
        away(&p);
        p.choose("rain", 2);
        p.waiting(2);
        back(&p);
        is_done(&p);
        p.sees(&block("rain", &held("pick")));
        assert_eq!(chosen(&doc, "rain"), (Some(0), None));
        assert_eq!(finished(&doc), 1);
        assert_eq!(queue(&p).len(), 1, "the choice is kept until they drop it");
    });
}

pub fn nothing_waits_behind_a_held_one() {
    let w = world();
    engines(|b, size| {
        let (doc, p) = reads(&w, b, size);
        decided(&doc, &p);
        for (n, hide) in [false, true].into_iter().enumerate() {
            away(&p);
            p.press_key("done");
            person(&doc, pick("rain", 1 + n));
            back(&p);
            p.sees_text(&held("done"), "a decision changed");
            if hide {
                p.press(&format!("{} {}", held("done"), key("drop")));
                p.no_more(&held("done"));
            }
            let had = names(&doc).len();
            p.choose("food", 1 + n);
            until("the choice came", || names(&doc).len() == had + 1);
            p.delivered();
            p.no_more(&held("done"));
            assert_eq!(chosen(&doc, "food"), (Some(1 + n), None));
            assert!(!document(&doc).done());
            can_finish(&p);
        }
        // The choice was behind a Done that had left, and folio refuses that Done.
        p.hold_the_act();
        p.press_key("done");
        p.keeps("it is sent", |k| k["actions"][0]["state"] == "sent");
        p.held();
        person(&doc, pick("rain", 0));
        let had = names(&doc).len();
        p.choose("food", 0);
        p.waiting(2);
        p.route("open");
        until("the choice came", || names(&doc).len() == had + 1);
        p.delivered();
        assert_eq!(chosen(&doc, "food"), (Some(0), None));
        assert_eq!(finished(&doc), 0);
        can_finish(&p);
    });
}
