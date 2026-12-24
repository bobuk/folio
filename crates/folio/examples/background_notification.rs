//! A document to try the notifications on (SPEC §7.1):
//!
//! ```sh
//! cargo run -p folio --example background_notification
//! ```
//!
//! It opens a plan of nobody with one decision that waits and one question of the person. Minimize
//! the window: three seconds later a pretend agent answers the question and asks for one more
//! decision. That is one notification. A press on it leads to the new decision, and the badge
//! counts three places: two decisions and the answer.
//!
//! No agent and no network is there. The document and all of folio's own files about it are in the
//! folder `background_notification-files` beside the example, made anew at each run; the person's list
//! and choices stay as they are. For the system the example is folio, so the permission is folio's.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use folio::host::home::Platform;
use folio::host::{self, DocFile, Home};
use folio::notifications::{self, APP_ID, WindowNotifications};
use folio::window::FileHost;
use folio_core::markdown::render_new;
use folio_core::{
    Attrs, Author, Block, Content, Decision, DecisionOption, Document, Kind, MessageKind, NewBlock, Op, Policy,
    ThreadId, WaitReason, apply,
};
use folio_ui::{NotificationDesk, Options, Parts, Window};

const FOLDER: &str = "background_notification-files";

/// Where a press on the notification leads.
#[allow(dead_code)]
pub const TARGET: &str = "decision:reminder";
/// What the badge shows before the agent did anything, and after.
#[allow(dead_code)]
pub const BADGE: [usize; 2] = [1, 3];

fn decision(question: &str, options: [&str; 2]) -> Content {
    let option = |label: &str| DecisionOption {
        id: None,
        label: label.into(),
        text: format!("We take this one: {}.", label.to_lowercase()),
    };
    Content::Decision(Decision {
        question: question.into(),
        options: options.map(option).to_vec(),
        chosen: None,
        own: None,
        recommended: Some(0),
        reason: "It is less work for everybody.".into(),
        decided_by: Author::Agent,
        confirmed_at: None,
        waits: Some(WaitReason::Scope),
        product: false,
    })
}

fn block(id: &str, heading: &str, content: Content) -> Block {
    Block {
        id: id.into(),
        section: None,
        heading: Some(heading.into()),
        attrs: Attrs::default(),
        author: Author::Agent,
        depends_on: Vec::new(),
        rewrite: false,
        seen: true,
        content,
    }
}

/// A plan for a reading club, long enough to scroll, with a question of the person.
pub fn document() -> Document {
    let text = |t: &str| Content::Text { text: t.into() };
    let weeks: Vec<String> = (1..=24)
        .map(|n| format!("Week {n}: two chapters and a short talk."))
        .collect();
    let mut d = Document::default();
    d.meta.title = Some("Reading club".into());
    d.blocks = vec![
        block("goal", "Goal", text("Twelve people read one book in six months.")),
        block(
            "place",
            "Place",
            decision("Where does the club meet?", ["In the library", "In the park"]),
        ),
        block("weeks", "Weeks", text(&weeks.join("\n\n"))),
    ];
    let ask = Kind::Ask {
        thread: None,
        block: "goal".into(),
        range: None,
        text: "What happens when somebody misses a week?".into(),
        kind: MessageKind::Question,
    };
    let asked = apply(&d, Op::person(ask), &Policy::standalone());
    asked.expect("the question fits the document").document
}

/// Writes the document into `dir`, with a home of its own there.
pub fn prepare(dir: &Path) -> io::Result<DocFile> {
    std::fs::create_dir_all(dir)?;
    let home = Home::new(&dir.join("home"), None, Platform::HERE).map_err(io::Error::other)?;
    let file = dir.join("reading-club.md");
    std::fs::write(&file, render_new(&document()))?;
    home.doc(&file).map_err(io::Error::other)
}

/// What the pretend agent does: an answer, and a decision for the person.
pub fn agent(file: &DocFile) -> host::Result<()> {
    let say = |kind| host::apply(file, Op::agent(kind), host::now()).map(|_| ());
    say(Kind::Answer {
        thread: ThreadId::from_number(1).expect("an id"),
        to: None,
        text: "The talk at the start of the next week is a summary, so nobody falls behind.".into(),
    })?;
    say(Kind::Add {
        after: Some("weeks".into()),
        block: NewBlock {
            id: "reminder".into(),
            section: None,
            heading: Some("Reminder".into()),
            attrs: Attrs::default(),
            depends_on: Vec::new(),
            content: decision("How do people hear of the next meeting?", ["By mail", "By phone"]),
        },
    })
}

/// Starts the agent once the window is out of sight.
struct Agent {
    file: DocFile,
    started: AtomicBool,
}

impl Parts for Agent {
    fn poll(&self, _: &mut Window, _: bool, tx: &mut rune::Tx) -> bool {
        if !tx.window_visible() && !self.started.swap(true, Ordering::SeqCst) {
            let file = self.file.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                if let Err(e) = agent(&file) {
                    eprintln!("background_notification: {e}");
                }
            });
        }
        false
    }
}

/// The folder of the example: beside the program, also when that runs from the bundle in it.
fn folder(program: &Path) -> Option<PathBuf> {
    let inside = program.ancestors().find(|p| p.ends_with(FOLDER) && p.is_dir());
    inside
        .map(Path::to_path_buf)
        .or_else(|| Some(program.parent()?.join(FOLDER)))
}

fn main() -> io::Result<()> {
    let program = std::env::current_exe()?.canonicalize()?;
    let dir = folder(&program).ok_or_else(|| io::Error::other("the program is in no folder"))?;
    std::fs::create_dir_all(&dir)?;
    #[cfg(target_os = "macos")]
    notifications::macos::bundle::enter(&dir.join("app"), APP_ID);
    #[cfg(target_os = "linux")]
    notifications::linux::name_windows();
    // What the last run left: its document, and folio's files about it.
    let _ = std::fs::remove_dir_all(dir.join("home"));
    let file = prepare(&dir)?;
    println!(
        "Minimize the window. Three seconds later {APP_ID} sends one notification; a press on it leads to «Reminder», and the badge is {}.",
        BADGE[1]
    );
    let nobody = |_: &Path| Err(io::Error::other("the example is over"));
    let desk = notifications::platform().map(|p| WindowNotifications::new(&file, p, Arc::new(nobody), host::now));
    let mut window = FileHost::new(&file);
    if let Some(desk) = &desk {
        window = window.with_notifications(Arc::new(desk.clone()));
    }
    let started = AtomicBool::new(false);
    let options = Options {
        lang: folio::lang(),
        ..Options::default()
    };
    folio_ui::run_with_parts(window, options, Agent { file, started });
    if let Some(desk) = desk {
        desk.close();
    }
    Ok(())
}
