//! The tasks on the page: each with its number, state, full words, sources, decisions,
//! instructions and what it comes after; and the person's changes in place. A removal shows the
//! links it takes before it does.

use folio_core::tasks::{Edit, EditError, Preview, RelatedInstruction, Task, TaskId, TaskState, TaskView};
use folio_core::{ContentVersion, InstructionState};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, row};
use rune_kit::{Button, ButtonVariant, Markdown, MarkdownStyle};

use super::{Tasks, line, name, names, problem_words, state_words, title};
use crate::call::small;
use crate::look::{Look, field, main_button};
use crate::say::text;
use crate::win::Window;

/// The title and the words of a task being written.
pub(super) struct Words {
    task: TaskId,
    base: ContentVersion,
    /// What the fields opened with.
    start: (String, String),
    title: TextEdit,
    text: TextEdit,
}

impl Words {
    /// The change the fields hold; `None`: they are as they opened.
    pub(super) fn edit(&self) -> Option<Edit> {
        let (title, description) = (&self.title.text, &self.text.text);
        ((title, description) != (&self.start.0, &self.start.1)).then(|| Edit::Words {
            task: self.task.clone(),
            base: self.base,
            title: title.clone(),
            description: description.clone(),
        })
    }
}

/// What the person chooses for a task from a list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    Decisions,
    After,
    /// The task it goes into.
    Merge,
}

pub(super) fn error_words(e: &EditError, look: Look) -> String {
    match e {
        EditError::Kept(why) => why.clone(),
        EditError::Address(url) => look.tf(e.rule(), &[("what", url)]),
        _ => look.tr(e.rule()),
    }
}

impl Window {
    fn task(&self, id: &TaskId) -> Option<Task> {
        Some(self.task_preview()?.task(id)?.task.clone())
    }

    pub(super) fn edit_task(&mut self, id: &TaskId, tx: &mut Tx) {
        if !self.save_task() {
            return;
        }
        let task = self.task(id);
        if let (Some(t), Some(task)) = (&mut self.tasks, task) {
            t.picking = None;
            t.editor = Some(Words {
                base: task.version,
                title: TextEdit::new(task.title.clone()),
                text: TextEdit::new(task.description.clone()),
                start: (task.title, task.description),
                task: task.id,
            });
            tx.focus("task-title-field", false);
        }
    }

    /// Keeps the words being written and closes the fields. When the task changed meanwhile, the
    /// words stay, and the next save goes over the new ones. True when nothing is left open.
    pub(crate) fn save_task(&mut self) -> bool {
        let Some(t) = &mut self.tasks else { return true };
        let Some(w) = &t.editor else { return true };
        let task = w.task.clone();
        let Some(edit) = w.edit() else {
            t.editor = None;
            return true;
        };
        if self.change_task(edit) {
            if let Some(t) = &mut self.tasks {
                t.editor = None;
            }
            return true;
        }
        let now = self.task(&task).map(|t| t.version);
        if let (Some(w), Some(now)) = (self.tasks.as_mut().and_then(|t| t.editor.as_mut()), now) {
            w.base = now;
        }
        false
    }

    /// Keeps the words when the page goes away: there is no second press to write them over a
    /// newer version.
    pub(super) fn keep_task(&mut self) {
        if !self.save_task() {
            self.save_task();
        }
    }

    fn drop_words(&mut self) {
        if let Some(t) = &mut self.tasks {
            (t.editor, t.error) = (None, None);
        }
    }

    fn task_field(&mut self, title: bool) -> &mut TextEdit {
        match self.tasks.as_mut().and_then(|t| t.editor.as_mut()) {
            Some(w) if title => &mut w.title,
            Some(w) => &mut w.text,
            None => &mut self.scratch,
        }
    }

    /// Opens the list to choose from, or closes it.
    fn pick_for(&mut self, id: &TaskId, what: Pick) {
        if !self.save_task() {
            return;
        }
        if let Some(t) = &mut self.tasks {
            let same = t.picking.as_ref() == Some(&(id.clone(), what));
            t.picking = (!same).then(|| (id.clone(), what));
            t.removing = None;
        }
    }

    fn toggle_decision(&mut self, id: &TaskId, block: &str) {
        let Some(task) = self.task(id) else { return };
        let mut decisions = task.decisions;
        match decisions.iter().position(|d| d == block) {
            Some(n) => drop(decisions.remove(n)),
            None => decisions.push(block.to_owned()),
        }
        self.change_task(Edit::Decisions {
            task: id.clone(),
            base: task.version,
            decisions,
        });
    }

    fn toggle_after(&mut self, id: &TaskId, other: &TaskId) {
        let Some(task) = self.task(id) else { return };
        let mut after = task.depends_on;
        match after.iter().position(|d| d == other) {
            Some(n) => drop(after.remove(n)),
            None => after.push(other.clone()),
        }
        self.change_task(Edit::After {
            task: id.clone(),
            base: task.version,
            after,
        });
    }

    /// Takes away the dependencies that lead nowhere.
    fn drop_missing(&mut self, id: &TaskId) {
        let Some(task) = self.task(id) else { return };
        self.change_task(Edit::After {
            task: task.id,
            base: task.version,
            after: task.depends_on,
        });
    }

    fn merge_task(&mut self, from: &TaskId, into: &TaskId) {
        let edit = Edit::Merge {
            into: into.clone(),
            from: from.clone(),
        };
        if self.change_task(edit)
            && let Some(t) = &mut self.tasks
        {
            t.picking = None;
        }
    }

    /// Shows what a removal takes along; the next press removes.
    fn ask_remove(&mut self, id: &TaskId) {
        if !self.save_task() {
            return;
        }
        if let Some(t) = &mut self.tasks {
            let links = t.preview().map(|p| p.followers(id)).unwrap_or_default();
            t.picking = None;
            t.removing = Some((id.clone(), links));
        }
    }

    fn remove_task(&mut self) {
        let asked = self.tasks.as_mut().and_then(|t| t.removing.take());
        if let Some((task, links)) = asked {
            self.change_task(Edit::Remove { task, links });
        }
    }

    fn keep_removed(&mut self) {
        if let Some(t) = &mut self.tasks {
            t.removing = None;
        }
    }
}

/// A list of things with a name each, in one part of a card.
fn part(label: &str, look: Look) -> El {
    let label = text(look.tr(label))
        .font(look.page.text.note_strong)
        .color(look.k.c.text_muted);
    col().w_full().gap(look.page.space.tight).child(label)
}

fn words(src: &str, look: Look) -> El {
    let style = MarkdownStyle::from_kit(look.k)
        .body_font(look.page.text.body)
        .text(look.k.c.text_base);
    Markdown::new(src.to_owned()).style(style).build(look.k).w_full()
}

fn instruction(i: &RelatedInstruction, look: Look) -> El {
    let state = look.tr(match i.state {
        InstructionState::Open => "state_open",
        InstructionState::Completed => "state_completed",
        InstructionState::NotPerformed => "state_not_performed",
        InstructionState::Withdrawn => "state_withdrawn",
    });
    let quote = match i.quote.trim() {
        "" => String::new(),
        q => format!("«{q}» "),
    };
    let mut c = col().w_full().gap(look.page.space.tight);
    let color = if i.remaining {
        look.k.c.text_base
    } else {
        look.k.c.text_muted
    };
    c = c.child(line(format!("{quote}{} · {state}", i.text.trim()), color, look));
    if let Some(r) = &i.report {
        c = c.child(line(r.text.clone(), look.k.c.text_muted, look));
    }
    c
}

/// Where the words come from, as the person knows it.
fn sources(t: &Task, look: Look) -> El {
    let mut c = part("task_sources", look);
    for s in &t.sources {
        let block = s
            .heading
            .clone()
            .map_or_else(|| format!("#{}", s.block), |h| format!("«{h}» #{}", s.block));
        let place = match (&s.message, s.item) {
            (Some(m), _) => format!("{block} · {m}"),
            (None, Some(n)) => look.tf("task_item", &[("what", &block), ("n", &n.to_string())]),
            (None, None) => block,
        };
        c = c.child(line(place, look.k.c.text_muted, look));
        if !s.around.is_empty() {
            c = c.child(line(s.around.clone(), look.k.c.text_muted, look));
        }
    }
    c
}

fn decision_words(p: &Preview, block: &str) -> String {
    let d = p.decisions.iter().find(|d| d.block == block);
    d.map_or_else(
        || block.to_owned(),
        |d| format!("{} → {}", d.question.trim(), d.answer.trim()),
    )
}

/// A decision with the whole answer, as Markdown.
fn decision(p: &Preview, block: &str, look: Look) -> El {
    let Some(d) = p.decisions.iter().find(|d| d.block == block) else {
        return line(block.to_owned(), look.holds, look);
    };
    col()
        .w_full()
        .gap(look.page.space.tight)
        .child(line(d.question.trim().to_owned(), look.k.c.text_muted, look))
        .child(words(&d.answer, look))
}

fn fields(w: &Words, look: Look) -> El {
    let (ty, space) = (&look.page.text, &look.page.space);
    let on_key = |s: &mut Window, key: &KeyEvent, _: &mut Tx| {
        if key.key == Key::Enter && key.mods.cmd {
            s.save_task();
            return true;
        }
        if key.key == Key::Escape {
            s.drop_words();
            return true;
        }
        false
    };
    let save = main_button(format!("{} ⌘↵", look.tr("save")), look)
        .on_press(|s: &mut Window| {
            s.save_task();
        })
        .build(look.k)
        .key("task-save");
    let cancel = Button::new(look.tr("cancel"))
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut Window| s.drop_words())
        .build(look.k)
        .key("task-cancel");
    col()
        .key("task-editor")
        .w_full()
        .gap(space.block)
        .child(
            field(&w.title, ty.body, look.tr("task_title"), look)
                .key("task-title-field")
                .w_full()
                .label(look.tr("task_title"))
                .on_edit(|s: &mut Window| s.task_field(true))
                .on_input_key(on_key),
        )
        .child(
            field(&w.text, ty.body, look.tr("task_text"), look)
                .key("task-text-field")
                .w_full()
                .min_h(96.0)
                .label(look.tr("task_text"))
                .on_edit(|s: &mut Window| s.task_field(false))
                .on_input_key(on_key),
        )
        .child(row().gap(space.inline).child(save).child(cancel))
}

/// The list the person chooses from under a task.
fn choices(p: &Preview, t: &Task, what: Pick, look: Look) -> El {
    let label = match what {
        Pick::Decisions => "task_pick_decisions",
        Pick::After => "task_pick_after",
        Pick::Merge => "task_pick_merge",
    };
    let mut c = part(label, look).key("task-choices");
    let mark = |on: bool, words: String| format!("{} {words}", if on { "☑" } else { "☐" });
    let others = p.tasks.iter().filter(|o| o.task.id != t.id);
    match what {
        Pick::Decisions => {
            for d in &p.decisions {
                let (id, block) = (t.id.clone(), d.block.clone());
                let label = mark(t.decisions.contains(&d.block), decision_words(p, &d.block));
                let key = format!("task-decision-{}", d.block);
                c = c.child(small(label, key, look, move |s| s.toggle_decision(&id, &block)));
            }
        }
        Pick::After => {
            for o in others {
                let (id, other) = (t.id.clone(), o.task.id.clone());
                let label = mark(t.depends_on.contains(&other), name(p, &other));
                let key = format!("task-after-{other}");
                c = c.child(small(label, key, look, move |s| s.toggle_after(&id, &other)));
            }
        }
        Pick::Merge => {
            for o in others {
                let (id, other) = (t.id.clone(), o.task.id.clone());
                let key = format!("task-into-{other}");
                c = c.child(small(name(p, &other), key, look, move |s| s.merge_task(&id, &other)));
            }
        }
    }
    c
}

/// What a removal takes along, before it does.
fn removal(p: &Preview, links: &[TaskId], look: Look) -> El {
    let words = match links {
        [] => look.tr("task_remove_alone"),
        links => look.tf("task_remove_links", &[("what", &names(p, links))]),
    };
    let (yes, no) = (look.tr("task_remove_yes"), look.tr("cancel"));
    col()
        .key("task-removal")
        .w_full()
        .gap(look.page.space.tight)
        .child(line(words, look.holds, look).key("task-links"))
        .child(
            row()
                .gap(look.page.space.inline)
                .child(small(yes, "task-remove-yes".into(), look, |s| s.remove_task()))
                .child(small(no, "task-remove-no".into(), look, |s| s.keep_removed())),
        )
}

fn card(s: &Tasks, p: &Preview, n: usize, v: &TaskView, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let t = &v.task;
    let id = &t.id;
    let there = matches!(v.state, TaskState::Created { .. });
    let muted = !t.selected && !there;
    let mut head = row().w_full().gap(space.inline).items_center().child(
        text(format!("{}. {}", n + 1, t.title))
            .font(ty.block)
            .color(if muted { k.c.text_muted } else { k.c.text_strong })
            .wrap()
            .grow(1.0)
            .min_w(0.0)
            .key(format!("task-name-{id}")),
    );
    if let TaskState::Created { made, .. } = &v.state
        && let Some(link) = made.link.clone()
    {
        head = head.child(
            Button::new(made.name.clone())
                .variant(ButtonVariant::Ghost)
                .help(link.clone())
                .on_press(move |s: &mut Window, tx: &mut Tx| s.follow_task(&link, tx))
                .build(k)
                .key(format!("task-link-{id}")),
        );
    }
    let mut c = look
        .page
        .tldr
        .on(col().key(format!("task-{id}")).w_full().gap(space.block));
    c = c.child(head);
    let state = state_words(p, &v.state, look);
    if !state.is_empty() {
        let color = match v.state {
            TaskState::Created { .. } | TaskState::Sending => look.accent,
            _ => look.holds,
        };
        c = c.child(line(state, color, look).key(format!("task-state-{id}")));
    }
    if let Some(w) = s.editor.as_ref().filter(|w| &w.task == id) {
        return c.child(fields(w, look));
    }
    c = c.child(words(&t.description, look).key(format!("task-words-{id}")));
    if !t.decisions.is_empty() {
        let all = t.decisions.iter().map(|d| decision(p, d, look));
        c = c.child(
            part("task_decisions", look)
                .children(all)
                .key(format!("task-decisions-{id}")),
        );
    }
    if !t.instructions.is_empty() {
        let all = t.instructions.iter().map(|i| instruction(i, look));
        c = c.child(
            part("task_instructions", look)
                .children(all)
                .key(format!("task-orders-{id}")),
        );
    }
    if !t.depends_on.is_empty() {
        let all = t.depends_on.iter().map(|d| line(name(p, d), k.c.text_base, look));
        c = c.child(part("task_after", look).children(all).key(format!("task-before-{id}")));
    }
    c = c.child(sources(t, look).key(format!("task-sources-{id}")));
    let mine = |x: &&folio_core::tasks::Problem| {
        use folio_core::tasks::Problem::*;
        match x {
            Cycle { tasks } => tasks.contains(id),
            Dangling { task, .. } | Unselected { task, .. } => task == id,
        }
    };
    for (n, x) in p.problems.iter().filter(mine).enumerate() {
        c = c.child(line(problem_words(p, x, look), look.holds, look).key(format!("task-problem-{id}-{n}")));
    }
    let act = |label: &str, key: &str, press: fn(&mut Window, &TaskId)| {
        let id = id.clone();
        small(look.tr(label), format!("task-{key}-{id}"), look, move |s| press(s, &id))
    };
    let mut buttons = row().w_full().gap(space.inline).items_center().flex_wrap();
    if !there {
        let on = t.selected;
        let task = id.clone();
        let label = look.tr(if on { "task_leave" } else { "task_take" });
        buttons = buttons.child(small(label, format!("task-select-{id}"), look, move |s| {
            s.change_task(Edit::Select {
                task: task.clone(),
                selected: !on,
            });
        }));
    }
    let task = id.clone();
    buttons = buttons
        .child(
            Button::new(look.tr("own_edit"))
                .variant(ButtonVariant::Ghost)
                .control_size(rune_kit::ControlSize::Small)
                .on_press(move |s: &mut Window, tx: &mut Tx| s.edit_task(&task, tx))
                .build(k)
                .key(format!("task-edit-{id}")),
        )
        .child(act("task_decisions", "decide", |s, id| s.pick_for(id, Pick::Decisions)))
        .child(act("task_after", "order", |s, id| s.pick_for(id, Pick::After)));
    if !t.missing.is_empty() {
        buttons = buttons.child(act("task_drop_missing", "unlink", |s, id| s.drop_missing(id)));
    }
    if !there && !matches!(v.state, TaskState::Unresolved { .. } | TaskState::Sending) {
        buttons = buttons
            .child(act("task_merge", "merge", |s, id| s.pick_for(id, Pick::Merge)))
            .child(act("task_remove", "remove", |s, id| s.ask_remove(id)));
    }
    c = c.child(buttons);
    if let Some((_, what)) = s.picking.as_ref().filter(|(of, _)| of == id) {
        c = c.child(choices(p, t, *what, look));
    }
    if let Some((_, links)) = s.removing.as_ref().filter(|(of, _)| of == id) {
        c = c.child(removal(p, links, look));
    }
    c
}

/// The tasks, in the order they are made.
pub(super) fn list(_: &Window, t: &Tasks, p: &Preview, look: Look) -> El {
    let mut c = col().key("tasks-list").w_full().gap(look.page.space.blocks);
    if p.tasks.is_empty() {
        c = c.child(line(look.tr("tasks_empty"), look.k.c.text_muted, look).key("tasks-empty"));
    }
    c.children(p.tasks.iter().enumerate().map(|(n, v)| card(t, p, n, v, look)))
}

/// What belongs to no task: decisions, instructions, removed tasks, and tasks that were created
/// from words that left the document.
pub(super) fn apart(p: &Preview, look: Look) -> Vec<El> {
    let (k, space) = (look.k, &look.page.space);
    let section = |key: &str, label: &str| {
        col()
            .key(key.to_owned())
            .w_full()
            .gap(space.section)
            .child(title(look.tr(label), look))
    };
    let mut out = Vec::new();
    if !p.unmatched_decisions.is_empty() {
        let all = p.unmatched_decisions.iter().map(|d| decision(p, d, look));
        out.push(section("tasks-decisions", "tasks_decisions").children(all));
    }
    if !p.unmatched_instructions.is_empty() {
        let one = |i: &RelatedInstruction| {
            let message = i.message.clone();
            let take = small(look.tr("task_make"), format!("task-make-{message}"), look, move |s| {
                s.change_task(Edit::Take {
                    message: message.clone(),
                });
            });
            col()
                .w_full()
                .gap(space.tight)
                .child(instruction(i, look))
                .child(row().child(take))
        };
        out.push(section("tasks-orders", "tasks_instructions").children(p.unmatched_instructions.iter().map(one)));
    }
    if !p.removed.is_empty() {
        let one = |t: &Task| {
            let id = t.id.clone();
            let back = small(look.tr("task_restore"), format!("task-restore-{id}"), look, move |s| {
                s.change_task(Edit::Restore { task: id.clone() });
            });
            let words = line(t.title.clone(), k.c.text_muted, look).grow(1.0);
            row().w_full().gap(space.inline).items_center().child(words).child(back)
        };
        out.push(section("tasks-removed", "tasks_removed").children(p.removed.iter().map(one)));
    }
    if !p.earlier.is_empty() {
        let one = |e: &folio_core::tasks::preview::Earlier| {
            let words = format!("{} · {}", e.title, state_words(p, &e.state, look));
            line(words, k.c.text_muted, look).key(format!("task-earlier-{}", e.id))
        };
        out.push(section("tasks-earlier", "tasks_earlier").children(p.earlier.iter().map(one)));
    }
    out
}
