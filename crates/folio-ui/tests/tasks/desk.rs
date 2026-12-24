//! A desk in memory: the record and the preview of folio-core, and creations a test ends.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};

use folio_core::tasks::preview::words_of;
use folio_core::tasks::send::{Sent, SentState};
use folio_core::tasks::{
    Approval, Destination, Edit, EditError, Made, Preview, Record, Refusal, Relations, Report, TaskId, Unavailable,
    Visibility,
};
use folio_ui::{MemoryHost, Notify, TaskDesk, TaskWork};

use crate::common::Win;

struct Inner {
    record: Record,
    created: Vec<Approval>,
    edits: usize,
    work: Option<TaskWork>,
    refused: Option<Refusal>,
    watchers: Vec<Notify>,
    /// What a look at each destination finds.
    found: fn(&Destination) -> Report,
}

pub struct FakeDesk {
    host: MemoryHost,
    inner: Mutex<Inner>,
}

fn there(to: &Destination) -> Report {
    match to {
        d if d.blank() => Report {
            choices: vec!["notes".into()],
            ..Report::not(Unavailable::Blank)
        },
        Destination::Cm { .. } => Report::ready(Relations::Native),
        Destination::GitHub { repository } => Report {
            visibility: Some(match repository.as_str() {
                "acme/open" => Visibility::Public,
                "acme/odd" => Visibility::Unknown,
                _ => Visibility::Private,
            }),
            ..Report::ready(Relations::TextOldCommand)
        },
        Destination::Markdown { .. } => Report::ready(Relations::Text),
    }
}

impl FakeDesk {
    pub fn over(host: &MemoryHost) -> Arc<FakeDesk> {
        Arc::new(FakeDesk {
            host: host.clone(),
            inner: Mutex::new(Inner {
                record: Record::new("0123456789abcdef".into()),
                created: Vec::new(),
                edits: 0,
                work: None,
                refused: None,
                watchers: Vec::new(),
                found: there,
            }),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap()
    }

    /// How many creations were asked for.
    pub fn created(&self) -> usize {
        self.lock().created.len()
    }

    pub fn approval(&self) -> Approval {
        self.lock().created.last().unwrap().clone()
    }

    pub fn edits(&self) -> usize {
        self.lock().edits
    }

    pub fn now(&self) -> Preview {
        self.preview().unwrap()
    }

    /// The task a key of the window names, also when it went into another one.
    pub fn task(&self, id: &str) -> TaskId {
        let p = self.now();
        let all = p.tasks.iter().map(|v| &v.task).chain(&p.removed);
        let mut ids = all.flat_map(|t| t.covers().cloned());
        ids.find(|i| i.as_str() == id).unwrap()
    }

    /// Looks find this from now on.
    pub fn finds(&self, found: fn(&Destination) -> Report) {
        self.lock().found = found;
    }

    /// Something changes away from the window, and the window hears of it.
    pub fn meanwhile(&self, f: impl FnOnce(&mut Record)) {
        f(&mut self.lock().record);
        self.tell();
    }

    pub fn working(&self, work: Option<TaskWork>) {
        self.lock().work = work;
        self.tell();
    }

    /// The creation comes to this end for the task with this title.
    pub fn ends(&self, title: &str, state: SentState) {
        let p = self.now();
        let out = p.outgoing.iter().find(|o| o.title == title).unwrap();
        let sent = Sent {
            state,
            at: 5,
            title: title.into(),
            merged: vec![],
            words: words_of(out),
        };
        let key = p.destination.as_ref().unwrap().key();
        let task = out.task.clone();
        self.meanwhile(|r| {
            r.sent.entry(key).or_default().insert(task, sent);
        });
    }

    fn tell(&self) {
        let all = self.lock().watchers.clone();
        all.iter().for_each(|w| w());
    }
}

pub fn made(n: &str) -> SentState {
    SentState::Created(Made {
        id: n.into(),
        name: format!("#{n}"),
        link: Some(format!("https://git.example/{n}")),
        warning: None,
    })
}

impl TaskDesk for FakeDesk {
    fn preview(&self) -> Result<Preview, String> {
        Ok(Preview::of(&self.host.document(), &self.lock().record, &[], false))
    }

    fn watch(&self, notify: Notify) {
        self.lock().watchers.push(notify);
    }

    fn work(&self) -> Option<TaskWork> {
        self.lock().work
    }

    fn refused(&self) -> Option<Refusal> {
        self.lock().refused.clone()
    }

    fn edit(&self, edit: &Edit) -> Result<(), EditError> {
        let doc = self.host.document();
        let mut now = self.lock();
        let edits = now.record.edits.with(&doc, edit, |t| now.record.may_exist(t))?;
        now.record.edits = edits;
        now.edits += 1;
        Ok(())
    }

    fn choose(&self, to: &Destination) -> Result<(), EditError> {
        let mut now = self.lock();
        now.record.report = Some((now.found)(to));
        now.record.destination = Some(to.clone());
        Ok(())
    }

    fn create(&self, approval: &Approval) {
        self.lock().created.push(approval.clone());
    }

    fn place(&self, link: &str) -> Option<PathBuf> {
        Some(PathBuf::from("/tmp").join(link))
    }
}

impl Win {
    /// The window asked to be closed since the last call.
    pub fn closes(&mut self) -> bool {
        self.rt.take_shell_request() == Some(rune::el::Shell::Close)
    }

    /// The tasks on the page, from the top.
    pub fn ids(&self) -> Vec<String> {
        let els = self.rt.elements();
        let names = els.iter().filter_map(|e| e.key.as_deref()?.strip_prefix("task-name-"));
        names.map(str::to_owned).collect()
    }

    /// The task with this title.
    pub fn id(&self, title: &str) -> String {
        let of = |id: &String| self.words(&format!("task-name-{id}")).ends_with(title);
        self.ids()
            .into_iter()
            .find(of)
            .unwrap_or_else(|| panic!("no «{title}»"))
    }

    /// Puts `text` in place of what is in the field, as the person does.
    pub fn retype(&mut self, field: &str, text: &str) {
        self.press(field);
        self.cmd(rune::Key::Command('a'));
        self.type_text(text);
    }

    /// Takes a destination by its name.
    pub fn go_to(&mut self, kind: &str, place: &str) {
        self.press(kind);
        self.retype("dest-field", place);
        self.press("dest-check");
    }
}
