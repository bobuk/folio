//! Where the tasks go: the three kinds side by side, what the look at the chosen one found, the
//! address of the document for others, the exact words that go out, and the question before
//! others can read them.

use folio_core::tasks::{Destination, Edit, Payload, Preview, Relations, Unavailable, Visibility};
use rune::{El, TextEdit, col, row};
use rune_kit::{Button, ButtonVariant};

use super::{TaskWork, Tasks, line, problem_words, title};
use crate::call::small;
use crate::look::{Look, field, main_button};
use crate::say::text;
use crate::win::Window;

/// A kind of destination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Cm,
    GitHub,
    Markdown,
}

const ALL: [(Kind, &str, &str); 3] = [
    (Kind::Cm, "dest-cm", "dest_cm"),
    (Kind::GitHub, "dest-github", "dest_github"),
    (Kind::Markdown, "dest-markdown", "dest_markdown"),
];

impl Kind {
    pub fn of(d: &Destination) -> Kind {
        match d {
            Destination::Cm { .. } => Kind::Cm,
            Destination::GitHub { .. } => Kind::GitHub,
            Destination::Markdown { .. } => Kind::Markdown,
        }
    }

    fn at(self, place: String) -> Destination {
        match self {
            Kind::Cm => Destination::Cm { project: place },
            Kind::GitHub => Destination::GitHub { repository: place },
            Kind::Markdown => Destination::Markdown { file: place },
        }
    }

    /// The words that ask for the project, the repository or the file.
    fn asks(self) -> &'static str {
        match self {
            Kind::Cm => "dest_ask_cm",
            Kind::GitHub => "dest_ask_github",
            Kind::Markdown => "dest_ask_markdown",
        }
    }
}

/// The project, the repository or the file of a destination.
pub(super) fn place_of(d: &Destination) -> String {
    let (Destination::Cm { project: what }
    | Destination::GitHub { repository: what }
    | Destination::Markdown { file: what }) = d;
    what.clone()
}

impl Window {
    /// Shows a kind, and lets the host look whether it is there. It sends nothing.
    fn choose_kind(&mut self, kind: Kind) {
        let Some(t) = &mut self.tasks else { return };
        if t.kind == Some(kind) {
            return;
        }
        t.kind = Some(kind);
        t.place = TextEdit::new("");
        self.choose_place();
    }

    fn choose_named(&mut self, place: String) {
        if let Some(t) = &mut self.tasks {
            t.place = TextEdit::new(place);
        }
        self.choose_place();
    }

    /// Takes what the field says as the destination.
    fn choose_place(&mut self) {
        let Some(t) = &mut self.tasks else { return };
        let Some(kind) = t.kind else { return };
        let to = kind.at(t.place.text.trim().to_owned());
        t.moved = false;
        t.error = t.desk.choose(&to).err();
        t.read();
    }

    fn place_field(&mut self) -> &mut TextEdit {
        match self.tasks.as_mut() {
            Some(t) => &mut t.place,
            None => &mut self.scratch,
        }
    }

    fn link_field(&mut self) -> &mut TextEdit {
        match self.tasks.as_mut().and_then(|t| t.link.as_mut()) {
            Some(e) => e,
            None => &mut self.scratch,
        }
    }

    fn open_link_field(&mut self) {
        if let Some(t) = &mut self.tasks {
            let now = t.preview().and_then(|p| p.link.clone()).unwrap_or_default();
            t.link = Some(TextEdit::new(now));
        }
    }

    fn save_link(&mut self) {
        let Some(e) = self.tasks.as_ref().and_then(|t| t.link.as_ref()) else {
            return;
        };
        let url = Some(e.text.trim().to_owned()).filter(|u| !u.is_empty());
        if self.change_task(Edit::Link { url })
            && let Some(t) = &mut self.tasks
        {
            t.link = None;
        }
    }
}

fn unavailable_words(why: &Unavailable, look: Look) -> String {
    let with = |key, what: &String| look.tf(key, &[("what", what)]);
    match why {
        Unavailable::Blank => look.tr("dest_blank"),
        Unavailable::Missing(p) => with("dest_missing", p),
        Unavailable::Old(p) => with("dest_old", p),
        Unavailable::Project(p) => with("dest_no_project", p),
        Unavailable::Repository(p) => with("dest_no_repository", p),
        // The host names the reason by a key of the words.
        Unavailable::File(key) => look.tr(key),
        Unavailable::Failed(p) => with("dest_failed", p),
    }
}

/// What the look found, beside the destination.
fn found(t: &Tasks, p: &Preview, look: Look) -> Vec<El> {
    let k = look.k;
    if t.work == Some(TaskWork::Checking) {
        return vec![line(look.tr("dest_checking"), k.c.text_muted, look).key("dest-checking")];
    }
    let Some(r) = p.report.as_ref().filter(|_| p.destination.is_some()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(why) = &r.unavailable {
        out.push(line(unavailable_words(why, look), look.holds, look).key("dest-why"));
    } else {
        let key = match r.relations {
            Relations::Native => "dest_native",
            Relations::TextOldCommand => "dest_text_command",
            Relations::TextRepository => "dest_text_repository",
            Relations::Text => "dest_text",
        };
        out.push(line(look.tr(key), k.c.text_muted, look).key("dest-relations"));
    }
    if let Some(v) = r.visibility {
        let (key, warn) = match v {
            Visibility::Public => ("dest_public", true),
            Visibility::Unknown => ("dest_unknown", true),
            Visibility::Private => ("dest_private", false),
            Visibility::Internal => ("dest_internal", false),
        };
        let color = if warn { look.holds } else { k.c.text_muted };
        out.push(line(look.tr(key), color, look).key("dest-visibility"));
    }
    out
}

/// The part of the page about where the tasks go.
pub(super) fn section(t: &Tasks, p: &Preview, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let mut kinds = row().w_full().gap(space.inline).items_center();
    for (kind, key, words) in ALL {
        let on = t.kind == Some(kind);
        kinds = kinds.child(
            Button::new(look.tr(words))
                .variant(if on {
                    ButtonVariant::Neutral
                } else {
                    ButtonVariant::Ghost
                })
                .on_press(move |s: &mut Window| s.choose_kind(kind))
                .build(k)
                .key(key)
                .a11y_selected(on),
        );
    }
    let mut c = col()
        .key("tasks-destination")
        .w_full()
        .gap(space.section)
        .child(title(look.tr("tasks_destination"), look))
        .child(kinds);
    if let Some(kind) = t.kind {
        c = c.child(
            row()
                .w_full()
                .gap(space.inline)
                .items_center()
                .child(
                    field(&t.place, ty.body, look.tr(kind.asks()), look)
                        .key("dest-field")
                        .grow(1.0)
                        .min_w(0.0)
                        .label(look.tr(kind.asks()))
                        .on_edit(|s: &mut Window| s.place_field())
                        .on_input_key(|s: &mut Window, key, _| {
                            let enter = key.key == rune::Key::Enter;
                            if enter {
                                s.choose_place();
                            }
                            enter
                        }),
                )
                .child(small(look.tr("dest_check"), "dest-check".into(), look, |s| {
                    s.choose_place()
                })),
        );
        c = c.children(found(t, p, look));
        let there = p.report.as_ref().map(|r| r.choices.as_slice()).unwrap_or_default();
        if !there.is_empty() && kind == Kind::Cm {
            let one = |slug: &String| {
                let to = slug.clone();
                small(slug.clone(), format!("dest-project-{slug}"), look, move |s| {
                    s.choose_named(to.clone())
                })
            };
            c = c.child(
                row()
                    .w_full()
                    .gap(space.inline)
                    .flex_wrap()
                    .children(there.iter().map(one)),
            );
        }
    }
    c.child(link(t, p, look)).child(exact(t, p, look))
}

/// The address of the document for those who read the tasks.
fn link(t: &Tasks, p: &Preview, look: Look) -> El {
    let (k, space) = (look.k, &look.page.space);
    let mut c = col().key("tasks-link").w_full().gap(space.tight);
    let Some(e) = &t.link else {
        let words = p.link.clone().unwrap_or_else(|| look.tr("tasks_no_link"));
        let label = look.tr(if p.link.is_some() { "own_edit" } else { "tasks_add_link" });
        return c
            .child(line(words, k.c.text_muted, look).key("tasks-link-now"))
            .child(row().child(small(label, "tasks-link-open".into(), look, |s| s.open_link_field())));
    };
    c = c.child(
        field(e, look.page.text.body, "https://", look)
            .key("tasks-link-field")
            .w_full()
            .label(look.tr("tasks_add_link"))
            .on_edit(|s: &mut Window| s.link_field())
            .on_input_key(|s: &mut Window, key, _| {
                let enter = key.key == rune::Key::Enter;
                if enter {
                    s.save_link();
                }
                enter
            }),
    );
    c.child(row().child(small(look.tr("save"), "tasks-link-save".into(), look, |s| {
        s.save_link()
    })))
}

/// The words of one task as they go out, to the letter.
fn payload(o: &Payload, native: bool, look: Look) -> El {
    let (k, ty, space) = (look.k, &look.page.text, &look.page.space);
    let id = &o.task;
    let plain = |words: &str, key: String| {
        text(words)
            .font(ty.small)
            .color(k.c.text_base)
            .wrap()
            .selectable(true)
            .key(key)
    };
    let mut c = look
        .page
        .suggestion
        .on(col().key(format!("out-{id}")).w_full().gap(space.block));
    c = c.child(plain(&o.title, format!("out-title-{id}")).font(ty.small_strong));
    c = c.child(plain(&o.body, format!("out-body-{id}")));
    if native && !o.after.is_empty() {
        let after: Vec<&str> = o.after.iter().map(|r| r.title.as_str()).collect();
        let words = look.tf("out_after", &[("what", &after.join(", "))]);
        c = c.child(plain(&words, format!("out-after-{id}")));
    }
    c
}

fn native(p: &Preview) -> bool {
    p.report.as_ref().is_some_and(|r| r.relations == Relations::Native)
}

/// The exact words, when the person asks for them.
fn exact(t: &Tasks, p: &Preview, look: Look) -> El {
    let label = look.tr(if t.exact { "out_hide" } else { "out_show" });
    let mut c = col().key("tasks-exact").w_full().gap(look.page.space.section);
    c = c.child(row().child(small(label, "tasks-exact-open".into(), look, |s| {
        if let Some(t) = &mut s.tasks {
            t.exact = !t.exact;
        }
    })));
    if t.exact {
        c = c.children(p.outgoing.iter().map(|o| payload(o, native(p), look)));
    }
    c
}

/// The question before others can read the words: the repository and all of what goes there.
pub(super) fn confirm(p: &Preview, look: Look) -> El {
    let (k, space) = (look.k, &look.page.space);
    let repository = p.destination.as_ref().map(place_of).unwrap_or_default();
    let unknown = p.report.as_ref().and_then(|r| r.visibility) == Some(Visibility::Unknown);
    let key = if unknown { "publish_unknown" } else { "publish_public" };
    col()
        .key("tasks-confirm")
        .w_full()
        .gap(space.section)
        .child(title(look.tf("publish_title", &[("what", &repository)]), look).key("confirm-place"))
        .child(line(look.tr(key), look.holds, look).key("confirm-why"))
        .child(line(look.tr("publish_words"), k.c.text_base, look))
        .children(p.outgoing.iter().map(|o| payload(o, native(p), look)))
}

pub(super) fn confirm_buttons(bar: El, t: &Tasks, look: Look) -> El {
    let k = look.k;
    let to = t.confirm.as_ref().map(|a| place_of(&a.destination)).unwrap_or_default();
    let n = t.preview().map_or(0, |p| p.outgoing.len()).to_string();
    let publish = main_button(look.tf("publish_yes", &[("n", &n), ("what", &to)]), look)
        .on_press(|s: &mut Window| s.publish_tasks())
        .build(k)
        .key("tasks-publish");
    let cancel = Button::new(look.tr("cancel"))
        .variant(ButtonVariant::Ghost)
        .on_press(|s: &mut Window| s.cancel_tasks())
        .build(k)
        .key("tasks-cancel");
    bar.child(rune::el().grow(1.0)).child(cancel).child(publish)
}

/// What the footer says: why nothing can be created, or what the press does. True: it holds.
pub(super) fn holds(t: &Tasks, p: &Preview, look: Look) -> Vec<(String, bool)> {
    if t.work == Some(TaskWork::Sending) {
        return vec![(look.tr("tasks_sending"), false)];
    }
    let mut out = Vec::new();
    if t.moved {
        out.push((look.tr("send_changed"), true));
    }
    if let Some(r) = &t.refused {
        let words = match r {
            folio_core::tasks::Refusal::Unavailable(why) => unavailable_words(why, look),
            folio_core::tasks::Refusal::Kept(why) => look.tf("error", &[("what", why)]),
            r => look.tr(r.rule()),
        };
        out.push((words, true));
    }
    out.extend(p.problems.iter().map(|x| (problem_words(p, x, look), true)));
    if p.outgoing.is_empty() {
        out.push((look.tr("send_nothing"), false));
    } else if p.destination.is_none() {
        out.push((look.tr("send_nowhere"), false));
    } else if p.ready() && out.is_empty() {
        let to = p.destination.as_ref().map(place_of).unwrap_or_default();
        let n = p.outgoing.len().to_string();
        out.push((look.tf("tasks_ready", &[("n", &n), ("what", &to)]), false));
    }
    out
}

pub(super) fn create_button(t: &Tasks, look: Look) -> Option<El> {
    let p = t.preview()?;
    let open = p.ready() && t.work.is_none();
    let n = p.outgoing.len().to_string();
    Some(
        main_button(look.tf("tasks_create", &[("n", &n)]), look)
            .disabled(!open)
            .on_press(|s: &mut Window| s.create_tasks())
            .build(look.k)
            .key("tasks-create"),
    )
}
