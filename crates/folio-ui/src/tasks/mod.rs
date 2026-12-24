//! The preview of the tasks of a finished document (SPEC §9): a page of its own over the
//! document, after Done and from the footer. Only a host that has a [`TaskDesk`] has it
//! ([`crate::Host::tasks`]).
//!
//! The window shows and asks; the host keeps, looks and sends. Opening, closing and Esc change
//! nothing outside. The one way to a creation is a press on its button, on the very words the
//! window shows ([`folio_core::tasks::Approval`]).

mod destination;
mod edit;

use std::path::PathBuf;
use std::sync::Arc;

use folio_core::tasks::{Approval, Destination, Edit, EditError, Preview, Problem, Refusal, TaskId, TaskState};
use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant};

use crate::call::small;
use crate::host::Notify;
use crate::look::Look;
use crate::texts;
use crate::win::Window;
use destination::Kind;

/// What the desk does right now, apart from the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskWork {
    /// It looks at the destination.
    Checking,
    Sending,
}

/// The host's side of the preview. The window asks for the preview when it opens and after every
/// notify. What takes time (a look at a destination, a creation) starts and returns at once.
pub trait TaskDesk: Send + Sync + 'static {
    /// The tasks as they are kept now; an error says why there are none.
    fn preview(&self) -> Result<Preview, String>;
    /// Keeps `notify` and calls it when the preview, the work or a refusal changed.
    fn watch(&self, notify: Notify);
    fn work(&self) -> Option<TaskWork> {
        None
    }
    /// Why the last creation or look stopped.
    fn refused(&self) -> Option<Refusal> {
        None
    }
    /// Keeps one change of the person.
    fn edit(&self, edit: &Edit) -> Result<(), EditError>;
    /// Takes the destination and looks at it; it only reads there.
    fn choose(&self, to: &Destination) -> Result<(), EditError>;
    /// Creates the tasks the person approved. Only their press leads here.
    fn create(&self, approval: &Approval);
    /// The file of a link that is no web address.
    fn place(&self, link: &str) -> Option<PathBuf> {
        let _ = link;
        None
    }
}

/// The preview in the window.
pub(crate) struct Tasks {
    desk: Arc<dyn TaskDesk>,
    open: bool,
    /// The person closed it: it does not open by itself again.
    left: bool,
    view: Result<Preview, String>,
    work: Option<TaskWork>,
    refused: Option<Refusal>,
    /// Why the last change was not kept.
    error: Option<EditError>,
    editor: Option<edit::Words>,
    /// What is being chosen for a task.
    picking: Option<(TaskId, edit::Pick)>,
    /// A removal with the links the person sees.
    removing: Option<(TaskId, Vec<TaskId>)>,
    /// The exact words are open.
    exact: bool,
    /// The person is asked about a repository others can read, on these very words.
    confirm: Option<Approval>,
    /// The words changed while they were asked.
    moved: bool,
    kind: Option<Kind>,
    place: TextEdit,
    link: Option<TextEdit>,
}

impl Tasks {
    pub fn of(desk: Arc<dyn TaskDesk>) -> Tasks {
        Tasks {
            desk,
            open: false,
            left: false,
            view: Err(String::new()),
            work: None,
            refused: None,
            error: None,
            editor: None,
            picking: None,
            removing: None,
            exact: false,
            confirm: None,
            moved: false,
            kind: None,
            place: TextEdit::new(""),
            link: None,
        }
    }

    pub fn watch(&self, notify: Notify) {
        self.desk.watch(notify);
    }

    fn preview(&self) -> Option<&Preview> {
        self.view.as_ref().ok()
    }

    /// The preview as the host has it now. A confirmation of other words is no confirmation, and
    /// a removal of other links is asked again.
    fn read(&mut self) {
        self.view = self.desk.preview();
        self.work = self.desk.work();
        self.refused = self.desk.refused();
        let view = self.view.as_ref().ok();
        let same = |a: &Approval| {
            let p = view?;
            (p.words == a.words && p.destination.as_ref() == Some(&a.destination)).then_some(())
        };
        if self.confirm.as_ref().is_some_and(|a| same(a).is_none()) {
            self.confirm = None;
            self.moved = true;
        }
        let gone = |id: &TaskId| view.is_none_or(|p| p.task(id).is_none());
        if let Some((id, links)) = &self.removing
            && (gone(id) || view.is_some_and(|p| p.followers(id) != *links))
        {
            self.removing = None;
        }
        if self.picking.as_ref().is_some_and(|(id, _)| gone(id)) {
            self.picking = None;
        }
        if self.kind.is_none() {
            let to = view.and_then(|p| p.destination.clone());
            self.kind = to.as_ref().map(Kind::of);
            self.place = TextEdit::new(to.map(|d| destination::place_of(&d)).unwrap_or_default());
        }
    }
}

/// A window closed by its button keeps the words being written, as ⌘W does.
impl Drop for Tasks {
    fn drop(&mut self) {
        if let Some(edit) = self.editor.as_ref().and_then(edit::Words::edit) {
            let _ = self.desk.edit(&edit);
        }
    }
}

impl Window {
    /// The preview is on the page.
    pub fn tasks_open(&self) -> bool {
        self.tasks.as_ref().is_some_and(|t| t.open)
    }

    /// The preview as the window shows it; `None` where the host has none.
    pub fn task_preview(&self) -> Option<&Preview> {
        self.tasks.as_ref()?.preview()
    }

    /// Opens with the preview, for a finished document (`folio tasks FILE`).
    pub fn with_tasks_open(mut self) -> Window {
        self.open_tasks();
        self
    }

    /// Opens the preview of a finished document. It creates nothing.
    pub fn open_tasks(&mut self) {
        let done = self.snap.document.done();
        if let Some(t) = self.tasks.as_mut().filter(|_| done) {
            t.open = true;
            t.read();
        }
    }

    /// Closes it, with the words being edited kept. It creates nothing.
    pub fn close_tasks(&mut self) {
        self.keep_task();
        if let Some(t) = &mut self.tasks {
            (t.open, t.left) = (false, true);
            (t.editor, t.picking, t.removing, t.confirm) = (None, None, None, None);
        }
    }

    /// After a snapshot: the preview follows it. It opens by itself when the document becomes
    /// done, and ends when the document is open again.
    pub(crate) fn follow_tasks(&mut self, was_done: bool) {
        let done = self.snap.document.done();
        let first = done && (!was_done || self.options.close_on_done);
        let Some(t) = &mut self.tasks else { return };
        if !done {
            (t.open, t.left) = (false, false);
            (t.editor, t.picking, t.removing, t.confirm) = (None, None, None, None);
            return;
        }
        t.open |= first && !t.left;
        if t.open {
            t.read();
        }
    }

    /// The window of a review has nothing more to show: the document is done, and the person
    /// left the preview or the host has none.
    pub(crate) fn review_is_over(&self) -> bool {
        self.options.close_on_done && self.snap.document.done() && self.tasks.as_ref().is_none_or(|t| t.left && !t.open)
    }

    /// Sends one change to the host; a refusal shows on the page.
    fn change_task(&mut self, edit: Edit) -> bool {
        let Some(t) = &mut self.tasks else { return false };
        let out = t.desk.edit(&edit);
        t.moved = false;
        t.error = out.err();
        t.read();
        t.error.is_none()
    }

    /// The press on the button. Where others can read the words it asks first, with all of them.
    pub(crate) fn create_tasks(&mut self) {
        self.save_task();
        let Some(t) = &mut self.tasks else { return };
        if t.editor.is_some() || t.work.is_some() {
            return;
        }
        let Some(p) = t.preview().filter(|p| p.ready()) else {
            return;
        };
        let Some(destination) = p.destination.clone() else {
            return;
        };
        let approval = Approval {
            destination,
            words: p.words,
            publish: false,
        };
        let exposed = p.report.as_ref().is_some_and(|r| r.exposed());
        t.moved = false;
        if exposed {
            t.confirm = Some(approval);
            return;
        }
        t.desk.create(&approval);
        t.read();
    }

    /// The press on the second button, under the repository and the exact words.
    pub(crate) fn publish_tasks(&mut self) {
        let Some(t) = &mut self.tasks else { return };
        if let Some(a) = t.confirm.take().filter(|_| t.work.is_none()) {
            t.desk.create(&Approval { publish: true, ..a });
            t.read();
        }
    }

    pub(crate) fn cancel_tasks(&mut self) {
        if let Some(t) = &mut self.tasks {
            t.confirm = None;
        }
    }

    /// Opens what a link of a created task leads to.
    fn follow_task(&mut self, link: &str, tx: &mut Tx) {
        if link.starts_with("https://") || link.starts_with("http://") {
            let _ = tx.open_url(link);
        } else if let Some(path) = self.tasks.as_ref().and_then(|t| t.desk.place(link)) {
            let _ = tx.open_path(path);
        }
    }

    /// The keys while the preview is on the page: Esc closes the top thing. The keys of the
    /// document under it do nothing; none creates anything.
    pub(crate) fn tasks_key(&mut self, ev: &KeyEvent) -> bool {
        let Some(t) = self.tasks.as_mut().filter(|t| t.open) else {
            return false;
        };
        if ev.is_command('w') {
            self.keep_task();
            return false;
        }
        if ev.key != Key::Escape {
            return ev.is_command('d');
        }
        if t.confirm.take().is_none()
            && t.removing.take().is_none()
            && t.picking.take().is_none()
            && t.editor.take().is_none()
            && t.link.take().is_none()
        {
            self.close_tasks();
        }
        true
    }
}

/// How the person knows a task: its number on the page and its title.
fn name(p: &Preview, id: &TaskId) -> String {
    match p.tasks.iter().position(|t| &t.task.id == id) {
        Some(n) => format!("{}. {}", n + 1, p.tasks[n].task.title),
        None => id.to_string(),
    }
}

fn names(p: &Preview, ids: &[TaskId]) -> String {
    ids.iter().map(|id| name(p, id)).collect::<Vec<_>>().join(", ")
}

fn problem_words(p: &Preview, what: &Problem, look: Look) -> String {
    match what {
        Problem::Cycle { tasks } => look.tf("task_cycle", &[("what", &names(p, tasks))]),
        Problem::Dangling { task, missing } => look.tf("task_dangling", &[("task", &name(p, task)), ("what", missing)]),
        Problem::Unselected { task, after } => look.tf(
            "task_unselected",
            &[("task", &name(p, task)), ("what", &name(p, after))],
        ),
    }
}

pub(crate) fn state_words(p: &Preview, s: &TaskState, look: Look) -> String {
    match s {
        TaskState::New => String::new(),
        TaskState::Blocked { by } => look.tf("state_blocked", &[("what", &names(p, by))]),
        TaskState::Sending => look.tr("state_sending"),
        TaskState::Created { made, changed } => {
            let mut words = look.tf("state_created", &[("what", &made.name)]);
            if *changed {
                words = format!("{words} · {}", look.tr("state_changed"));
            }
            if let Some(w) = &made.warning {
                words = format!("{words} · {w}");
            }
            words
        }
        TaskState::Failed { error } => look.tf("state_failed", &[("what", error)]),
        TaskState::Unresolved { error } => look.tf("state_unresolved", &[("what", error.as_deref().unwrap_or("—"))]),
    }
}

/// Words of the page: small, in `color`, wrapped.
fn line(words: impl Into<String>, color: rune::Color, look: Look) -> El {
    text(words.into())
        .font(look.page.text.small)
        .color(color)
        .wrap()
        .min_w(0.0)
}

fn title(words: String, look: Look) -> El {
    text(words)
        .font(look.page.text.section)
        .color(look.k.c.text_strong)
        .wrap()
}

/// The page of the preview, in place of the document's.
pub(crate) fn page(s: &Window, look: Look) -> Option<El> {
    let t = s.tasks.as_ref().filter(|t| t.open)?;
    let (k, space) = (look.k, &look.page.space);
    let mut c = col()
        .key("tasks-column")
        .grow(1.0)
        .min_w(0.0)
        .max_w(space.column_width)
        .gap(space.parts)
        .child(
            col()
                .w_full()
                .gap(space.head)
                .child(
                    text(look.tr("tasks_title"))
                        .font(look.page.text.title)
                        .color(k.c.text_strong)
                        .key("tasks-title"),
                )
                .child(line(look.tr("tasks_note"), k.c.text_muted, look)),
        );
    if let Some(e) = &t.error {
        let words = look.tf("error", &[("what", &edit::error_words(e, look))]);
        c = c.child(line(words, look.holds, look).key("tasks-error"));
    }
    match &t.view {
        Err(why) => c = c.child(line(look.tf("error", &[("what", why)]), look.holds, look).key("tasks-none")),
        Ok(p) if t.confirm.is_some() => c = c.child(destination::confirm(p, look)),
        Ok(p) => {
            c = c.child(edit::list(s, t, p, look));
            c = c.children(edit::apart(p, look));
            c = c.child(destination::section(t, p, look));
        }
    }
    Some(
        col()
            .key("tasks")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .fill(k.c.bg_base)
            .scroll(ScrollSpec::default())
            .child(row().w_full().padding(space.page).items_start().child(c)),
    )
}

/// The footer of the preview: what holds the creation, and its button.
pub(crate) fn footer(s: &Window, look: Look) -> Option<El> {
    let t = s.tasks.as_ref().filter(|t| t.open)?;
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let bar = row()
        .key("tasks-footer")
        .w_full()
        .gap(space.footer)
        .px(space.page)
        .py(space.footer)
        .items_center()
        .fill(k.c.bg_base)
        .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak);
    if t.confirm.is_some() {
        return Some(destination::confirm_buttons(bar, t, look));
    }
    let mut why = col().key("tasks-holds").grow(1.0).min_w(0.0).gap(space.tight);
    let held = t.preview().map(|p| destination::holds(t, p, look)).unwrap_or_default();
    for (n, (words, warn)) in held.into_iter().enumerate() {
        let color = if warn { look.holds } else { k.c.text_muted };
        why = why.child(
            text(words)
                .font(ty.small)
                .color(color)
                .wrap()
                .key(format!("tasks-hold-{n}")),
        );
    }
    let close = Button::new(look.tr("tasks_close"))
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut Window| s.close_tasks())
        .build(k)
        .key("tasks-close");
    Some(
        bar.child(why)
            .child(el().w(0.0))
            .child(close)
            .children(destination::create_button(t, look)),
    )
}

/// The way to the preview from the footer of a finished document.
pub(crate) fn button(s: &Window, look: Look) -> Option<El> {
    s.tasks.as_ref()?;
    Some(small(
        texts::t(look.lang, "tasks_open").to_owned(),
        "tasks-open".into(),
        look,
        |s| s.open_tasks(),
    ))
}
