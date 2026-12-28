//! Who may open what. The page asks folio for its rights before it sends anything, and what it
//! may not open any more is not kept.

use folio::host::DocFile;
use folio::host::share::helper::Link;
use folio::window::FileHost;
use rqrr::PreparedImage;
use serde_json::{Value, json};

use crate::browser::{Browser, Engine, Person, Size, block, field, input, key};
use crate::common::window::Win;
use crate::example;
use crate::world::{World, ask, document, engines, enter, names, person, read, retext, served, until, world};

/// The picture as a photo of the screen: a bitmap file, in hex.
fn photo(rgba: &[u8], width: usize) -> String {
    let height = rgba.len() / 4 / width;
    let mut file = b"BM".to_vec();
    let mut put = |n: u32| file.extend(n.to_le_bytes());
    put(54 + (width * height * 4) as u32);
    put(0);
    put(54);
    put(40);
    put(width as u32);
    put((-(height as i32)) as u32);
    // One plane, 32 bits for a pixel, not packed.
    put(1 | 32 << 16);
    (0..6).for_each(|_| put(0));
    file.extend(rgba.chunks(4).flat_map(|p| [p[2], p[1], p[0], 255]));
    file.iter().map(|b| format!("{b:02x}")).collect()
}

/// The window, with its code on the screen.
fn window(w: &World, doc: &DocFile) -> Win {
    let mut win = Win::open(FileHost::new(doc).with_share(w.computer.share.clone()), (980.0, 1200.0));
    win.press("share");
    win.press("share-invite");
    win
}

fn device(p: &Person) -> String {
    p.kept()["computers"][0]["device"].as_str().unwrap().to_string()
}

/// Nothing of documents, input, queues and keys is left.
fn nothing_is_kept(p: &Person) {
    p.keeps("all is erased", |k| {
        ["computers", "documents", "actions", "drafts", "places"]
            .iter()
            .all(|s| k[*s] == json!([]))
    });
}

pub fn a_code_of_the_window() {
    let w = world();
    let doc = w.shared("picnic.md", &example::text());
    w.shared(
        "other.md",
        "---\nfolio: 1\ntitle: Not for the phone\n---\n\n## One {#one}\n\nWords.\n",
    );
    engines(|b, size| {
        let p = b.person("reader", size, &w.url);
        // Before the pairing there is a form and nothing of any document.
        p.sees(&key("code"));
        assert!(!p.has(&key("documents")) && !p.has("[data-document]"));
        assert_eq!(p.kept()["documents"], json!([]));
        p.fill(&key("code"), "folio1:not-a-code");
        p.press_key("enter");
        p.sees("[data-key=pair-state][data-state=pair_wrong]");

        let mut win = window(&w, &doc);
        let shown = win.rect("share-qr")[2] as usize;
        let picture = win.pixels("share-qr");
        let grey = |x: usize, y: usize| picture[(y * shown + x) * 4];
        let mut img = PreparedImage::prepare_from_greyscale(shown, picture.len() / 4 / shown, grey);
        let code = img.detect_grids()[0].decode().unwrap().1;
        p.tell(
            "upload",
            json!({ "at": key("photo"), "hex": photo(&[255; 64 * 64 * 4], 64) }),
        );
        p.sees("[data-key=pair-state][data-state=pair_no_code]");
        p.tell("upload", json!({ "at": key("photo"), "hex": photo(&picture, shown) }));
        p.sees(&block("goal", ".text"));
        p.online();

        // A code is for one browser, once.
        let late = b.person("late", size, &w.url);
        late.fill(&key("code"), &code);
        late.press_key("enter");
        late.sees("[data-key=pair-state][data-state=pair_refused]");
        assert!(!late.has("[data-block]") && !late.has("[data-document]"));

        // Only what was granted, and the window is not needed for it.
        drop(win);
        p.press_key("home");
        p.sees("[data-document]");
        assert_eq!(p.count("[data-document]"), 1);
        assert!(!p.text("body").contains("Not for the phone"));
        p.press("[data-document]");
        let words = format!("From {}", b.engine.name());
        p.press(&block("bring", &key("ask-block")));
        p.send("ask:bring", &words);
        until("the helper goes on", || read(&doc).contains(&words));
        // The browser is the same one after a reload: its key stays.
        let me = device(&p);
        p.reload();
        p.sees(&block("goal", ".text"));
        p.online();
        assert_eq!(device(&p), me);
        assert_eq!(p.errors(), [""; 0]);
    });
}

/// The browser is let in, and the first connection after that gets no answer. The next one does, and
/// the document of the code opens by itself then too.
pub fn a_code_with_a_slow_connection() {
    let w = world();
    w.shared("picnic.md", &example::text());
    engines(|b, size| {
        let p = b.person("reader", size, &w.url);
        // The first is the pairing itself.
        p.no_answer_to(2);
        w.enter(&p, "picnic.md");
        p.sees(&block("goal", ".text"));
        assert_eq!(p.errors(), [""; 0]);
    });
}

/// Two browsers, one of them taken out while it is away with work it did not send.
pub fn one_browser_out() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let one = w.reader(b, "one", size, &name);
        let two = w.reader(b, "two", size, &name);
        one.installed();
        one.route("cut");
        one.offline();
        one.choose("place", 1);
        one.press(&block("bring", &key("ask-block")));
        one.fill(&input("ask:bring"), "Never sent");
        one.written("ask:bring");
        one.waiting(1);
        w.computer.ok(&["revoke", &device(&one)]);
        // It cannot know yet: the copy is still there, also after a reload.
        one.reload();
        one.sees_text(&block("goal", ".text"), "Twelve people");
        one.waiting(1);

        one.route("open");
        one.sees(&key("gone"));
        nothing_is_kept(&one);
        assert!(!one.has("[data-block]"));
        one.shot("access-gone", false);
        assert_eq!(names(&doc), [""; 0], "nothing was sent before it knew");
        // Nothing comes back with the page, and nothing new is asked for.
        one.reload();
        one.sees(&key("code"));
        assert!(!one.has("[data-document]") && !one.text("body").contains("picnic"));

        two.choose("place", 2);
        until("the other browser goes on", || names(&doc) == ["pick"]);
        two.delivered();
        assert_eq!(two.kept()["documents"].as_array().unwrap().len(), 1);
    });
}

/// It is taken out while the document is open before the person.
pub fn a_browser_out_while_it_reads() {
    let w = world();
    engines(|b, size| {
        let name = format!("{}.md", b.engine.name());
        let doc = w.shared(&name, &example::text());
        let one = w.reader(b, "one", size, &name);
        let tab = one.other_tab("second", &format!("{}#{}", w.url, w.id(&doc)));
        tab.sees(&block("goal", ".text"));
        w.computer.ok(&["revoke", &device(&one)]);
        one.sees(&key("gone"));
        tab.sees(&key("gone"));
        nothing_is_kept(&one);
        retext(&doc, "goal", "Twelve", "Thirteen");
        assert!(!one.has("[data-block]") && !tab.has("[data-block]"));
        // A new invitation lets it in again, as a new device.
        w.enter(&one, &name);
        one.sees_text(&block("goal", ".text"), "Thirteen");
    });
}

/// One document is not shared any more; the same browsers keep what they have of the other.
pub fn a_document_that_is_off() {
    let w = world();
    engines(|b, size| {
        let (off, on) = (
            format!("{}-off.md", b.engine.name()),
            format!("{}-on.md", b.engine.name()),
        );
        let docs = [&off, &on].map(|n| w.shared(n, &example::text()));
        let ids = docs.each_ref().map(|d| w.id(d));
        let [one, two] = ["one", "two"].map(|who| {
            let p = w.reader(b, who, size, &off);
            p.press_key("home");
            w.enter(&p, &on);
            p
        });
        one.route("cut");
        one.offline();
        one.choose("food", 1);
        one.press(&block("bring", &key("ask-block")));
        one.fill(&input("ask:bring"), "This one stays");
        one.written("ask:bring");
        one.press_key("home");
        one.press(&format!("[data-document=\"{}\"]", ids[0]));
        one.choose("rain", 1);
        one.waiting(1);
        two.press_key("home");
        two.press(&format!("[data-document=\"{}\"]", ids[0]));
        two.online();
        w.computer.ok(&["off", &off]);
        two.sees(&key("gone"));
        one.route("open");
        one.sees(&key("gone"));
        for p in [&one, &two] {
            p.sees(&format!("[data-document=\"{}\"]", ids[1]));
            assert_eq!(p.count("[data-document]"), 1);
            let kept = p.keeps("the document is erased", |k| !k.to_string().contains(&ids[0]));
            assert_eq!(kept["computers"].as_array().unwrap().len(), 1, "the other right stays");
        }
        until("the queue of the other is delivered", || names(&docs[1]) == ["pick"]);
        assert_eq!(names(&docs[0]), [""; 0]);
        one.press(&format!("[data-document=\"{}\"]", ids[1]));
        assert_eq!(one.value(&input("ask:bring")), "This one stays");
        // On again is another document for devices: an old browser has no way to it.
        w.computer.ok(&["on", &off]);
        two.reload();
        two.sees("[data-document]");
        assert_eq!(two.count("[data-document]"), 1);
    });
}

/// The last document is off, so the helper ends. A browser that was away learns of it as soon as
/// something is shared again, and until then it is only away.
pub fn the_last_document_is_off() {
    let w = world();
    let doc = w.shared("last.md", &example::text());
    let b = Browser::start(Engine::Chromium);
    let p = w.reader(&b, "reader", Size::Narrow, "last.md");
    p.installed();
    p.route("cut");
    p.offline();
    p.choose("place", 0);
    p.waiting(1);
    w.computer.ok(&["off", "last.md"]);
    w.computer.stopped();
    p.route("open");
    p.reload();
    p.waiting(1);
    w.shared("next.md", &example::text());
    w.computer.linked(Link::Connected);
    p.sees(&key("gone"));
    nothing_is_kept(&p);
    assert_eq!(names(&doc), [""; 0]);
}

/// One browser at two computers: what one of them takes away is its own.
pub fn two_computers() {
    let w = world();
    let doc = w.shared("picnic.md", &example::text());
    engines(|b, size| {
        let p = b.person("reader", size, &w.url);
        enter(&p, &w.code("picnic.md"));
        // Two computers of one browser have two keys: neither can know the other by it.
        let other = world();
        other.shared("their.md", &example::text());
        p.press_key("home");
        other.enter(&p, "their.md");
        let kept: Value = p.kept();
        let computers = kept["computers"].as_array().unwrap();
        assert_eq!(computers.len(), 2);
        assert_ne!(computers[0]["priv"], computers[1]["priv"]);
        let theirs = other.computer.share.state().unwrap().devices[0].id.clone();
        other.computer.ok(&["revoke", &theirs]);
        p.sees(&key("gone"));
        p.keeps("the first computer stays", |k| {
            k["computers"].as_array().unwrap().len() == 1 && k["documents"].as_array().unwrap().len() == 1
        });
        p.press("[data-document]");
        p.sees(&block("goal", ".text"));
        let had = document(&doc).threads.len();
        person(&doc, ask(&doc, "bring", None, "From the window"));
        assert!(document(&doc).threads.len() > had);
        p.sees_text(&block("bring", ".message"), "From the window");
    });
}

/// The computer goes to another service, and a new code in the open tab takes the browser there: with
/// its key, with what waits, and in its other tab too. Nothing is loaded again.
pub fn another_address() {
    engines(|b, size| {
        let mut w = world();
        let doc = w.shared("picnic.md", &example::text());
        let p = w.reader(b, "reader", size, "picnic.md");
        let tab = p.other_tab("second", &format!("{}#{}", w.url, w.id(&doc)));
        tab.sees(&block("goal", ".text"));
        tab.online();
        let before = p.kept()["computers"][0].clone();

        // The old service ends, so nobody is at the old address any more.
        let (service, wire) = served();
        w.service = service;
        w.computer.linked(Link::Lost);
        for t in [&p, &tab] {
            t.offline();
        }
        tab.choose("place", 1);
        tab.press(&block("bring", &key("ask-block")));
        tab.fill(&input("ask:bring"), "Not finished yet");
        tab.written("ask:bring");
        tab.waiting(1);
        retext(&doc, "goal", "Twelve", "Thirteen");
        let new = format!("ws://127.0.0.1:{}", wire.port);
        w.computer.ok(&["address", &new]);
        w.computer.linked(Link::Connected);
        let lines = || {
            p.asked()
                .iter()
                .filter(|a| a.starts_with(&format!("WS {new}/")))
                .count()
        };
        assert_eq!(lines(), 0);

        p.press_key("home");
        w.enter(&p, "picnic.md");
        for t in [&p, &tab] {
            t.online();
            t.sees_text(&block("goal", ".text"), "Thirteen");
        }
        tab.delivered();
        assert_eq!(names(&doc), ["pick"], "what waited came once");
        assert_eq!(tab.value(&input("ask:bring")), "Not finished yet");
        // Both go on hearing what is new.
        retext(&doc, "goal", "Thirteen", "Fourteen");
        for t in [&p, &tab] {
            t.sees_text(&block("goal", ".text"), "Fourteen");
        }
        tab.press(&field("ask:bring", &key("send")));
        until("the question came", || names(&doc) == ["pick", "question"]);

        // The same browser, as the page and the computer know it.
        let kept = p.kept();
        let after = &kept["computers"][0];
        assert_eq!(kept["computers"].as_array().unwrap().len(), 1);
        assert_eq!((&after["relay"], &after["priv"]), (&json!(new), &before["priv"]));
        assert_ne!(after["relay"], before["relay"]);
        assert_eq!(w.computer.share.state().unwrap().devices.len(), 1);

        // One line for the pairing and one for each tab. A code of the same address adds its own only.
        assert_eq!(lines(), 3);
        w.shared("other.md", &example::text());
        p.press_key("home");
        w.enter(&p, "other.md");
        assert_eq!(lines(), 4, "the connection stays");
        assert_eq!(p.errors(), [""; 0]);
    });
}
