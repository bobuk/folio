//! A desk that writes down what it is told, and a window over it.

use std::sync::{Arc, Mutex, MutexGuard};

use folio_core::{Block, Content, Document, Kind, MessageId, MessageKind, Op, Policy, SuggestionId, ThreadId};
use folio_ui::{
    Host, MemoryHost, Notification, NotificationDesk, NotificationMode, NotificationTarget, NotificationTrouble,
    Notify, Options, PickWork, Waits, Window,
};
use rune::{App, Env, Runtime};

use crate::common::{beside, clock, text_block};

#[derive(Default)]
pub struct Said {
    pub mode: NotificationMode,
    pub kept: bool,
    pub sent: Vec<Notification>,
    pub waits: Vec<Waits>,
    pub pressed: Option<Vec<NotificationTarget>>,
    pub trouble: Option<NotificationTrouble>,
    pub settings: usize,
    pub closed: usize,
    watchers: Vec<Notify>,
}

/// Clones share one record.
#[derive(Clone)]
pub struct Desk(Arc<Mutex<Said>>);

impl Desk {
    pub fn new(mode: NotificationMode) -> Desk {
        Desk(Arc::new(Mutex::new(Said {
            mode,
            kept: true,
            ..Said::default()
        })))
    }

    pub fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap()
    }

    /// Changes something of the system's, and tells the window.
    pub fn change(&self, f: impl FnOnce(&mut Said)) {
        f(&mut self.said());
        let all = self.said().watchers.clone();
        all.iter().for_each(|w| w());
    }

    pub fn press(&self, targets: &[&str]) {
        let targets = targets.iter().map(|t| t.parse().unwrap()).collect();
        self.change(|s| s.pressed = Some(targets));
    }

    /// The places of each notification so far.
    pub fn sent(&self) -> Vec<Vec<String>> {
        let all = self.said();
        let of = |n: &Notification| n.targets.iter().map(ToString::to_string).collect();
        all.sent.iter().map(of).collect()
    }

    /// How many different things wait, as the window said last.
    pub fn count(&self) -> usize {
        self.said()
            .waits
            .last()
            .map_or(0, |w| w.decisions.len() + w.threads.len())
    }
}

impl NotificationDesk for Desk {
    fn mode(&self) -> NotificationMode {
        self.said().mode
    }

    fn set_mode(&self, mode: NotificationMode) -> Result<(), String> {
        let mut s = self.said();
        if !s.kept {
            return Err("the disk is full".into());
        }
        s.mode = mode;
        Ok(())
    }

    fn deliver(&self, n: &Notification) {
        self.said().sent.push(n.clone());
    }

    fn waits(&self, waits: &Waits) {
        self.said().waits.push(waits.clone());
    }

    fn watch(&self, notify: Notify) {
        self.said().watchers.push(notify);
    }

    fn pressed(&self) -> Option<Vec<NotificationTarget>> {
        self.said().pressed.take()
    }

    fn trouble(&self) -> Option<NotificationTrouble> {
        self.said().trouble
    }

    fn has_settings(&self) -> bool {
        true
    }

    fn open_settings(&self) {
        self.said().settings += 1;
    }

    fn close(&self) {
        self.said().closed += 1;
    }
}

/// The page is higher than this window: a place far down has to be scrolled to.
pub const LOW: (f32, f32) = (900.0, 420.0);
pub const HIGH: (f32, f32) = (900.0, 2600.0);

/// A window behind the others, over a host with a desk.
pub struct Away {
    pub rt: Runtime<Window>,
    pub host: MemoryHost,
    pub desk: Desk,
}

/// Paragraphs, a decision `store` the agent made, and two blocks that depend on it.
pub fn plan() -> Document {
    let long = (1..30).map(|n| format!("Step {n} of the plan.")).collect::<Vec<_>>();
    let mut d = beside::texts(&[("goal", "Notes stay on this computer."), ("steps", &long.join("\n\n"))]);
    d.meta.title = Some("Notes".into());
    d.blocks.push(beside::decision());
    for id in ["schema", "backup"] {
        let depends_on = vec!["store".to_owned()];
        d.blocks.push(Block {
            depends_on,
            ..text_block(id, "It follows the store.")
        });
    }
    d
}

/// The block `id` as a decision with nothing chosen.
pub fn open_decision(id: &str) -> Block {
    let mut b = beside::decision();
    if let Content::Decision(d) = &mut b.content {
        (d.chosen, d.question) = (None, format!("What about {id}?"));
    }
    Block { id: id.into(), ..b }
}

impl Away {
    pub fn over(doc: Document, mode: NotificationMode) -> Away {
        Away::with(|h| h, doc, mode, HIGH)
    }

    pub fn of(mode: NotificationMode) -> Away {
        Away::over(plan(), mode)
    }

    pub fn with(
        more: impl FnOnce(MemoryHost) -> MemoryHost,
        doc: Document,
        mode: NotificationMode,
        size: (f32, f32),
    ) -> Away {
        let desk = Desk::new(mode);
        let host = MemoryHost::new(doc, Policy::standalone())
            .with_navigation()
            .with_threads_beside()
            .with_notifications(Arc::new(desk.clone()));
        let host = more(host);
        Away::open(host, desk, Options::default(), size)
    }

    pub fn open(host: MemoryHost, desk: Desk, options: Options, size: (f32, f32)) -> Away {
        let h = host.clone();
        let mut rt = App::new(folio_ui::spec())
            .on_focus(folio_ui::on_focus)
            .init(move || Window::with_clock(h, options, clock))
            .headless_runtime(size, Env::new(true, 1.0));
        rt.window_focus(false);
        rt.frame(0.0);
        rt.frame(0.0);
        Away { rt, host, desk }
    }

    /// A frame `seconds` after the last one.
    pub fn after(&mut self, seconds: f64) {
        self.rt.frame(seconds);
    }

    /// Lets a batch that is open go out.
    pub fn flush(&mut self) {
        self.after(0.0);
        self.after(2.0);
    }

    pub fn agent(&self, kind: Kind) {
        self.host.apply(Op::agent(kind)).unwrap();
    }

    pub fn person(&self, kind: Kind) {
        self.host.apply(Op::person(kind)).unwrap();
    }

    pub fn ask(&self, block: &str) -> ThreadId {
        beside::ask(&self.host, block, None)
    }

    pub fn answer(&self, t: &ThreadId) -> MessageId {
        self.agent(Kind::Answer {
            thread: t.clone(),
            to: None,
            text: "A private answer of the agent".into(),
        });
        let d = self.host.document();
        d.thread(t).unwrap().messages.last().unwrap().id.clone()
    }

    pub fn suggest(&self, t: &ThreadId) -> SuggestionId {
        let d = self.host.document();
        let block = d.thread(t).unwrap().block().to_owned();
        self.agent(Kind::Suggest {
            thread: t.clone(),
            id: None,
            to: None,
            base: d.block(&block).unwrap().content_version(),
            text: "Another wording".into(),
        });
        let d = self.host.document();
        d.thread(t).unwrap().suggestions.last().unwrap().id.clone()
    }

    pub fn instruct(&self, t: &ThreadId) {
        self.person(Kind::Reply {
            thread: t.clone(),
            text: "Make it shorter".into(),
            kind: MessageKind::Instruction,
        });
    }

    pub fn pick(&self, block: &str, option: usize) {
        self.person(Kind::Pick {
            block: block.into(),
            option,
            base: None,
        });
    }

    pub fn revise(&self, block: &str, text: &str) {
        beside::revise(&self.host, block, text);
    }

    /// Changes the document as an agent's file would come, and tells the window.
    pub fn edit(&self, f: impl FnOnce(&mut Document)) {
        let mut d = self.host.document();
        f(&mut d);
        self.host.set_document(d);
    }

    /// The agent adds a decision that waits, at the end.
    pub fn new_decision(&self, id: &str) {
        self.edit(|d| {
            d.blocks.push(Block {
                seen: false,
                ..open_decision(id)
            })
        });
    }

    /// The agent's work on the choice made at `at`.
    pub fn work(&self, block: &str, at: i64, completed: Option<i64>, needs: &[&str]) {
        let pick = PickWork {
            at,
            acked: Some(at + 1),
            completed,
            needs: needs.iter().map(|n| (*n).to_owned()).collect(),
            ..PickWork::default()
        };
        self.host.set_agent(|a| {
            a.picks.insert(block.into(), pick);
        });
    }

    pub fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    pub fn click(&mut self, key: &str) {
        self.after(1.0);
        let (x, y) = self.rt.find(key).unwrap_or_else(|| panic!("no element `{key}`"));
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.after(1.0);
    }
}
