//! The motion of the window (SPEC §7.2), scene by scene: `-- --motion`.
//!
//! The document, its host and the agent are made up and live in memory ([`stage`]). Over the footer
//! stands a strip with the scenes. Take one: its buttons play it, as often as you like, and its
//! words say what to look at. F1 hides the strip and shows it again; F2 plays the first button of
//! the scene, also with the strip hidden. The window itself works as always: choose, ask, open the
//! outline, press the picture, change its size, hide it, and turn on Reduce Motion in the system.

mod document;
mod stage;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use folio_ui::{Look, Motion, Options, Parts, Window};
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};
use stage::{OnStage, Stage};

/// What a button does.
type Play = fn(&Arc<Stage>);

struct Scene {
    name: &'static str,
    /// The block to have on the page: the one after what moves, for the strip covers the last lines.
    at: &'static str,
    /// What to look at.
    look: &'static str,
    plays: &'static [(&'static str, Play)],
}

const SCENES: &[Scene] = &[
    Scene {
        name: "Rewrite above",
        at: "place",
        look: "Read «Where it stands», or select words in it, with «The roof» above. The block changes its height, \
               is lit once and its new words come in a wave; the words you read stay where they are.",
        plays: &[("Longer", |s| s.above(true)), ("Shorter", |s| s.above(false))],
    },
    Scene {
        name: "Choice",
        at: "cost",
        look: "Press an option of «The colour»: the press shows at once, then the light moves to it, its circle \
               fills and the dot of what waits fades. A double click or a drag still selects words.",
        plays: &[("Next option", |s| s.choose_next())],
    },
    Scene {
        name: "Question",
        at: "colour",
        look: "The question comes beside its words; make the window narrow, and it comes under them. Select words \
               and ask your own: you can type from the first moment, and an answer does not take what you typed.",
        plays: &[
            ("Ask", |s| {
                s.ask_about_words();
            }),
            ("Short answer", |s| s.answer_now(false)),
            ("Long answer", |s| s.answer_now(true)),
        ],
    },
    Scene {
        name: "Suggestion",
        at: "picture",
        look: "Offer other words for «What it costs», then accept them at the question: the old words go and the \
               new ones take their place. A refused acceptance keeps the words and says why.",
        plays: &[
            ("Offer words", |s| s.suggest()),
            ("Refuse the next one", |s| {
                s.suggest();
                s.refuses.store(true, Ordering::SeqCst);
            }),
        ],
    },
    Scene {
        name: "Outline",
        at: "place",
        look: "Open the outline in the bar above and go to a far block: the page glides there and lights it. Turn \
               the wheel on the way: the page is yours at once. Try it wider and narrower than 1140 points.",
        plays: &[],
    },
    Scene {
        name: "Done",
        at: "place",
        look: "Only the digits that change roll, and down when less is left. With nothing left, Done fills. The \
               first press right after that is not taken. Done that is saved lets the window go: start the demo again.",
        plays: &[
            ("One less", |s| s.one_less()),
            ("One more", |s| s.one_more()),
            ("All but one", |s| s.all_but_one()),
            ("Saving fails", |s| s.fails.store(true, Ordering::SeqCst)),
            ("Saving works", |s| s.fails.store(false, Ordering::SeqCst)),
        ],
    },
    Scene {
        name: "Agent answers",
        at: "colour",
        look: "A pen writes at the question and in the line below while the work is fresh, and what the agent says \
               changes softly. Then the answer comes in one wave, as long for a line as for a page. Hide the window \
               meanwhile: it comes back with what is true then.",
        plays: &[
            ("Short answer", |s| s.works_on_the_question(false)),
            ("Long answer", |s| s.works_on_the_question(true)),
            ("Only listens", |s| s.only_listens()),
        ],
    },
    Scene {
        name: "Agent rewrites",
        at: "picture",
        look: "«The steps» go pale, a light runs along them and the pen writes at the heading; then the new words \
               come. The last two have no pen: nobody writes there now.",
        plays: &[
            ("Rewrites the steps", |s| s.works_on_the_block()),
            ("Only marked", |s| s.only_marked()),
            ("Went silent", |s| s.went_silent()),
        ],
    },
    Scene {
        name: "How much",
        at: "picture",
        look: "What the host says: all of it, soft (everything in its place, no travel), or still. Reduce Motion of \
               the system is above it. Press the picture of «How it looks»: it opens by the same rule.",
        plays: &[
            ("Lively", |s| s.memory.set_motion(Motion::Lively)),
            ("Soft", |s| s.memory.set_motion(Motion::Soft)),
            ("Still", |s| s.memory.set_motion(Motion::Still)),
        ],
    },
];

thread_local! {
    /// Where the footer begins, from the bottom of the window: the strip stands on it.
    static FOOTER: Cell<f32> = const { Cell::new(60.0) };
}

fn view(s: &Window, cx: &mut Cx<Window>) -> El {
    let (_, height) = cx.window_size();
    if let Some(top) = cx.layout_with("footer", |r| r[1]) {
        FOOTER.set(height - top);
    }
    (folio_ui::spec().view)(s, cx)
}

struct Strip {
    stage: Arc<Stage>,
    scene: Rc<Cell<usize>>,
    hidden: Cell<bool>,
}

fn button(words: &'static str, on: bool, look: Look, press: impl Fn(&mut Tx) + 'static) -> El {
    let variant = if on {
        ButtonVariant::Neutral
    } else {
        ButtonVariant::Ghost
    };
    let b = Button::new(words).variant(variant).control_size(ControlSize::Small);
    b.on_press(move |_: &mut Window, tx: &mut Tx| press(tx)).build(look.k)
}

impl Parts for Strip {
    fn overlay(&self, s: &Window, look: Look) -> Option<El> {
        if self.hidden.get() {
            return None;
        }
        let (k, ty) = (look.k, &look.page.text);
        let line = |key: &str| {
            let r = row().key(key.to_owned()).w_full().flex_wrap();
            r.gap(4.0).items_center()
        };
        let now = self.scene.get();
        let scenes = SCENES.iter().enumerate().map(|(i, one)| {
            let scene = self.scene.clone();
            let take = move |tx: &mut Tx| {
                scene.set(i);
                folio_ui::scroll_to(tx, SCENES[i].at);
            };
            button(one.name, i == now, look, take).key(format!("scene-{i}"))
        });
        let plays = SCENES[now].plays.iter().enumerate().map(|(i, &(words, play))| {
            let stage = self.stage.clone();
            button(words, true, look, move |_| play(&stage)).key(format!("play-{i}"))
        });
        let stage = self.stage.clone();
        let again = button("Start over", false, look, move |_| stage.start_over()).key("start-over");
        let said = format!("Now: {:?}. F1 hides this strip, F2 plays the first button.", s.motion());
        let said = text(said).font(ty.note).color(k.c.text_muted);
        let what = text(SCENES[now].look).font(ty.note).color(k.c.text_base);
        let strip = col()
            .key("scenes")
            .pin(Some(0.0), None, Some(0.0), Some(FOOTER.get()))
            .px(look.page.space.page)
            .py(8.0)
            .gap(6.0)
            .fill(k.c.bg_base)
            .border_sides([0.5, 0.0, 0.0, 0.0], k.c.border_weak)
            .child(line("scene-names").children(scenes))
            .child(what.wrap().w_full().key("scene-look"))
            .child(line("scene-plays").children(plays).child(again).child(said));
        Some(strip)
    }

    fn on_key(&self, _: &mut Window, ev: &KeyEvent, _: &mut Tx) -> bool {
        match ev.key {
            Key::Function(1) => self.hidden.set(!self.hidden.get()),
            Key::Function(2) => {
                if let Some((_, play)) = SCENES[self.scene.get()].plays.first() {
                    play(&self.stage);
                }
            }
            _ => return false,
        }
        true
    }
}

pub fn window(options: Options) -> Window {
    let stage = Stage::new();
    let strip = Strip {
        stage: stage.clone(),
        scene: Rc::default(),
        hidden: Cell::new(false),
    };
    Window::new(OnStage(stage), options).with_parts(strip)
}

pub fn spec() -> AppSpec<Window> {
    AppSpec {
        size: (1280.0, 900.0),
        view,
        ..folio_ui::spec()
    }
}

/// Rune reads its own flags (`--snap`, `--size`) from the rest of the arguments.
pub fn run(options: Options, rune_args: Vec<String>) {
    App::new(spec()).args(rune_args).init(move || window(options)).run();
}
