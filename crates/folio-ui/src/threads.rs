//! A thread under its block (SPEC §7): the quote, the messages, what the agent does about it
//! now, its suggestions as a diff with «Принять» and «Отклонить», and a reply field. A closed
//! thread is folded to one line.

use folio_core::{
    Author, Kind, Message, MessageId, PartKind, Resolution, Suggestion, SuggestionStatus, Thread, ThreadId,
};
use rune::{El, Key, Span, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize, MarkdownStyle};

use crate::instructions;
use crate::look::{Look, field};
use crate::motion::{Effect, see, wave::Coming};
use crate::navigation::place;
use crate::say::{markdown, text};
use crate::search::{self, Field};
use crate::status::{self, Live};
use crate::suggest::{self, Gate, Piece};
use crate::texts::{self, Lang};
use crate::unfinished::{self, Place};
use crate::win::Window;
use crate::{agent, beside, call, reattach, selection};

/// How a question or an answer comes: from the side of the words it is about.
const COME: [f32; 2] = [-8.0, 0.0];

pub fn thread(s: &Window, t: &Thread, look: Look) -> El {
    let k = look.k;
    if t.closed() && !s.unfolded.contains(&t.id) {
        return place(s, folded(s, t, look), look);
    }
    let fresh = s.fresh(t);
    let (ty, space) = (&look.page.text, &look.page.space);
    let mut surface = look.page.thread;
    if fresh {
        surface.border = look.accent;
    }
    if s.beside.lit(&t.id) {
        surface.fill = look.accent.alpha(0.12);
    }
    let key = see::thread_key(&t.id);
    if let Some(color) = s.motion.light(Effect::Arrive, &key, look.accent) {
        surface.fill = color;
    }
    let c = col().key(format!("thread-{}", t.id)).w_full().gap(space.lines);
    let mut c = surface.on(c).selection_group(true);
    // A comment on more words than its place holds shows all of them above its first message.
    if t.messages.first().is_none_or(|m| m.selected.is_none()) {
        let quote = if t.anchor.is_whole_block() {
            look.tr("whole_block")
        } else {
            format!("«{}»", t.anchor.quote)
        };
        c = c.child(text(quote).font(ty.note).color(k.c.text_muted).wrap());
    }
    c = match reattach::offer(s, t, look) {
        Some(offer) => c.child(offer),
        None => c.children(part(s, t, look)),
    };
    let inherited: Vec<&MessageId> = t.inherited().map(|m| &m.id).collect();
    for m in &t.messages {
        let marks = search::marks(s, &Field::Message(m.id.clone()));
        let key = see::message_key(&m.id);
        let coming = s.motion.coming(&key, &m.text, look);
        let words = message(key.clone(), who(m, look.lang), &m.text, marks, coming, look);
        // The messages of a thread that comes are there with it.
        let words = match s.motion.at(Effect::Reveal, &see::thread_key(&t.id)) {
            Some(_) => words,
            None => s.motion.come(Effect::Reveal, &key, words, COME),
        };
        if let Some(quoted) = &m.selected {
            c = c.child(selection::quoted(s, quoted, format!("quoted-{}", m.id), look));
        }
        c = c.child(if s.instructions() && m.author == Author::Person {
            instructions::sent(s, m, inherited.contains(&&m.id), words, look)
        } else {
            place(s, words, look)
        });
    }
    for sg in &t.suggestions {
        c = c.child(place(s, suggestion(s, t, sg, look), look));
    }
    // The agent writes nothing in a done document: a question there is in no queue of its.
    let live = status::live(t, &s.snap.agent, s.opened, s.now).filter(|_| !s.edits_done());
    if let Some(l) = live {
        let color = if l == Live::NotListening {
            look.holds
        } else {
            k.c.text_faint
        };
        let (key, works) = (see::live_key(&t.id), matches!(l, Live::Answering(_)));
        let words = live_words(l, "answering", look);
        let words = text(words).font(ty.note).color(color).wrap().shrink().key(key.clone());
        let words = s.motion.come(Effect::Note, &key, words, [0.0, agent::NOTE]);
        c = c.child(match works {
            true => row()
                .key(format!("answering-{}", t.id))
                .w_full()
                .gap(space.inline)
                .items_center()
                .child(s.motion.pen(&format!("pen-{}", t.id), look))
                .child(words),
            false => words,
        });
    }
    if t.awaits_answer() || t.open_instructions().next().is_some() {
        c = c.children(call::at_thread(s, &t.id, look));
    }
    // Last: the buttons before it keep their paths, so a press that lights the card stays a press.
    let c = c.child(reply(s, t, look)).children(beside::lit(s, &t.id));
    let c = s.motion.come(Effect::Reveal, &see::thread_key(&t.id), c, COME);
    place(s, c, look)
}

/// The part of a decision the quote is in, or why it is not found there now. Nothing for a
/// thread on the words of a block.
fn part(s: &Window, t: &Thread, look: Look) -> Option<El> {
    let at = t.anchor.part.as_ref()?;
    let block = s.snap.document.block(t.block())?;
    let found = s.snap.document.find(&t.anchor).resolution();
    let (words, color) = match found {
        Resolution::Ambiguous { count } => (look.tf("why_ambiguous", &[("n", &count.to_string())]), look.holds),
        Resolution::Orphaned => (look.tr("part_orphaned"), look.holds),
        _ => {
            let options = block
                .content
                .decision()
                .map(|d| d.options.as_slice())
                .unwrap_or_default();
            let option = options.iter().find(|o| o.id.is_some() && o.id == at.option);
            let what = option.map(|o| o.label.as_str()).unwrap_or_default();
            let key = match at.kind {
                PartKind::OptionLabel => "part_option_label",
                PartKind::OptionText => "part_option_text",
                PartKind::Own => "part_own",
                PartKind::Reason => "part_reason",
                PartKind::Question | PartKind::Unknown => "part_question",
            };
            (look.tf(key, &[("what", what)]), look.k.c.text_faint)
        }
    };
    Some(
        text(words)
            .font(look.page.text.note)
            .color(color)
            .wrap()
            .key(format!("part-of-{}", t.id)),
    )
}

/// The Markdown a message is drawn from, and how many of its first bytes are the name: CM's
/// thread line, «Кто: слова». Before several paragraphs (a list, code) the name stands above.
pub(crate) fn drawn(who: &str, words: &str) -> (String, usize) {
    let words = words.trim();
    if words.contains('\n') || words.starts_with(['-', '*', '#', '>', '`', '|', '+']) {
        return (words.to_owned(), 0);
    }
    (format!("{who}: {words}"), who.len() + 2)
}

pub(crate) fn who(m: &Message, lang: Lang) -> &'static str {
    let key = match m.author {
        Author::Person => "you",
        Author::Agent => "agent",
        Author::Daemon => "daemon",
    };
    texts::t(lang, key)
}

/// What the agent does about a message; `busy` is the key of the words when it works on it.
pub fn live_words(l: Live, busy: &str, look: Look) -> String {
    match l {
        Live::Queued => look.tr("queued"),
        Live::Answering(note) if note.is_empty() => look.tr(busy),
        Live::Answering(note) => format!("{} · {note}", look.tr(busy)),
        Live::NotListening => look.tr("not_listening"),
    }
}

/// A message as CM's thread line, «Кто: слова» (Markdown), with the `marks` of the search.
/// `coming`: how its words come in now.
pub fn message(key: String, who: &str, words: &str, marks: search::Marks, coming: Option<Coming>, look: Look) -> El {
    let k = look.k;
    let style = MarkdownStyle::from_kit(k)
        .body_font(look.page.text.small)
        .text(k.c.text_base);
    let (words, name) = drawn(who, words);
    let md = markdown(words).style(style).highlights(marks);
    let md = match coming {
        Some(c) => c.on(md),
        None => md,
    };
    // Its words are in the one selection of its thread.
    let md = crate::links::wire(md, look.accent)
        .build(k)
        .w_full()
        .selection_group(false);
    if name > 0 {
        return md.key(key);
    }
    col()
        .key(key)
        .w_full()
        .gap(look.page.space.tight)
        .child(text(format!("{who}:")).font(look.page.text.small).color(k.c.text_base))
        .child(md)
}

fn folded(s: &Window, t: &Thread, look: Look) -> El {
    let k = look.k;
    let id = t.id.clone();
    let quote = if t.anchor.is_whole_block() {
        look.tr("whole_block")
    } else {
        format!("«{}»", t.anchor.quote)
    };
    let ty = &look.page.text;
    look.page
        .folded
        .on(row()
            .key(format!("thread-{}", t.id))
            .w_full()
            .gap(look.page.space.apart))
        .selection_group(true)
        .cursor(rune::Cursor::Pointer)
        .child(
            text(look.tf("closed", &[("n", &t.messages.len().to_string())]))
                .font(ty.note_strong)
                .color(k.c.text_muted),
        )
        .children(s.instructions().then(|| instructions::folded(t, look)).flatten())
        .child(text(quote).font(ty.note).color(k.c.text_faint).truncate().shrink())
        .on_press(move |s: &mut Window| {
            s.unfolded.insert(id.clone());
        })
}

/// The words it takes out and puts in, and the buttons, or why they do not work.
fn suggestion(s: &Window, t: &Thread, sg: &Suggestion, look: Look) -> El {
    let k = look.k;
    let doc = &s.snap.document;
    let (line, pieces) = suggest::diff(&suggest::replaced(doc, t), &sg.text);
    let spans: Vec<Span> = pieces
        .iter()
        .filter(|(_, p)| *p != Piece::Same)
        .map(|(r, p)| Span::new(r.start, r.end).color(if *p == Piece::Gone { look.gone } else { look.new }))
        .collect();
    let strikes = pieces
        .iter()
        .filter(|(_, p)| *p == Piece::Gone)
        .map(|(r, _)| (r.start, r.end, None));
    let hits = s.hits_in(&Field::Suggestion(sg.id.clone())).into_iter();
    let hits = hits.map(|(at, on)| (at.into_iter().flat_map(|r| suggest::in_line(&pieces, r)).collect(), on));
    let (ty, space) = (&look.page.text, &look.page.space);
    let c = look
        .page
        .suggestion
        .on(col().key(format!("suggestion-{}", sg.id)).w_full().gap(space.block))
        .child(text(look.tr("suggestion")).font(ty.note_strong).color(k.c.text_strong))
        .child(search::paint_at(
            text(line)
                .font(ty.small)
                .color(k.c.text_base)
                .wrap()
                .spans(spans)
                .strikes(strikes)
                .key(format!("diff-{}", sg.id)),
            hits.collect(),
            k,
        ));
    let gate = suggest::gate(doc, t, sg);
    if let Gate::Decided(status) = gate {
        let key = match status {
            SuggestionStatus::Accepted => "accepted",
            _ => "rejected",
        };
        return c.child(text(look.tr(key)).font(ty.note).color(k.c.text_muted));
    }
    let why = match gate {
        Gate::Ambiguous(n) => Some(look.tf("why_ambiguous", &[("n", &n.to_string())])),
        Gate::Orphaned => Some(look.tr("why_orphaned")),
        Gate::Stale => Some(look.tr("why_stale")),
        _ => None,
    };
    let (id, id2) = (sg.id.clone(), sg.id.clone());
    let mut buttons = row().gap(space.inline).items_center().child(
        Button::new(look.tr("accept"))
            .variant(ButtonVariant::Neutral)
            .control_size(ControlSize::Small)
            .disabled(!gate.open())
            .on_press(move |s: &mut Window| s.accept(&id))
            .build(k)
            .key(format!("accept-{}", sg.id)),
    );
    buttons = buttons.child(
        Button::new(look.tr("reject"))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut Window| {
                s.op(
                    Kind::Reject {
                        suggestion: id2.clone(),
                    },
                    None,
                );
            })
            .build(k)
            .key(format!("reject-{}", sg.id)),
    );
    if let Some(why) = why {
        buttons = buttons.child(
            text(why)
                .font(ty.note)
                .color(look.holds)
                .wrap()
                .shrink()
                .key(format!("why-{}", sg.id)),
        );
    }
    c.child(buttons)
}

/// The reply field (⌘Enter sends, ⌘⇧I changes the kind), «Ответить», and «Закрыть» or «Открыть».
fn reply(s: &Window, t: &Thread, look: Look) -> El {
    let k = look.k;
    let id = t.id.clone();
    let mut r = col().w_full().gap(look.page.space.block);
    if !t.closed() {
        let empty = rune::TextEdit::new("");
        let edit = s.replies.get(&t.id).unwrap_or(&empty);
        let (a, b, c, d) = (id.clone(), id.clone(), id.clone(), id.clone());
        r = r.child(
            field(edit, look.page.text.small, look.tr("reply_label"), look)
                .key(format!("reply-{}", t.id))
                .w_full()
                .label(look.tr("reply_label"))
                .on_edit(move |s: &mut Window| s.field(Some(&a)))
                .on_submit(move |s: &mut Window, _| s.send_reply(&b))
                .on_input_key(move |s: &mut Window, key, _| {
                    send_on_cmd_enter(s, &c, key) || s.field_shortcut(Some(&d), key)
                }),
        );
    }
    if !t.closed() {
        r = r.children(selection::reply_words(s, &t.id, look));
    }
    let mut buttons = row().gap(look.page.space.inline);
    if !t.closed() {
        let a = id.clone();
        buttons = buttons.child(
            Button::new(look.tr("reply"))
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .on_press(move |s: &mut Window| s.send_reply(&a))
                .build(k)
                .key(format!("send-reply-{}", t.id)),
        );
        buttons = buttons.children(instructions::field_kind(s, Some(&t.id), look));
        let place = Place::Reply(id.clone());
        if s.kept.find(&place).is_some() {
            buttons = buttons.child(unfinished::drop_button(&place, format!("drop-reply-{}", t.id), look));
        }
    }
    let (key, kind) = if t.closed() {
        ("reopen_thread", Kind::ReopenThread { thread: id.clone() })
    } else {
        ("close_thread", Kind::CloseThread { thread: id.clone() })
    };
    let folded = id.clone();
    buttons = buttons.child(
        Button::new(look.tr(key))
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .on_press(move |s: &mut Window| {
                s.op(kind.clone(), None);
                // Last: the reload unfolds a thread that closes over a match of the search.
                s.unfolded.remove(&folded);
            })
            .build(k)
            .key(format!("{key}-{}", t.id)),
    );
    r.child(buttons)
}

fn send_on_cmd_enter(s: &mut Window, id: &ThreadId, key: &rune::KeyEvent) -> bool {
    if key.key == Key::Enter && key.mods.cmd {
        s.send_reply(id);
        return true;
    }
    false
}
