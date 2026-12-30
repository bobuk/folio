//! What stays when a document window closes after Done (SPEC §7): a small panel in the corner of
//! the screen with the title and one way back. It goes away by itself after [`STAY`]; the document
//! stays done. The window only says that it is time for the panel ([`CompletionDesk`]); the host
//! shows it apart from the window and opens the document again.

use std::sync::Arc;

use folio_look::Saved;
use rune::{Align, App, AppSpec, Cx, El, OverlayHandle, OverlaySpec, ScreenEdge, Tx, col, row};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::icons;
use crate::look::{Look, LookChoice};
use crate::panels::sign;
use crate::say::text;
use crate::texts::{self, Lang};

/// How long the panel stays, in seconds.
pub const STAY: f64 = 10.0;
/// Its width, and the room it has to grow for a reason.
const SIZE: (f32, f32) = (380.0, 160.0);
/// From the corner of the screen.
const CORNER: f32 = 20.0;

/// What the panel's button does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum After {
    /// «Открыть снова»: the document goes back to work, and its window opens.
    Reopen,
    /// «Открыть документ»: the window opens on the done document, which stays done.
    Open,
}

/// A document the person finished in its window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completed {
    pub title: Option<String>,
    pub lang: Lang,
    pub after: After,
}

/// Shows the panel. The window calls it once, after Done is written and just before it closes, so
/// the panel must not need the window: a host shows it from another process, or from an app that
/// lives on. What goes wrong there does not undo Done.
pub trait CompletionDesk: Send + Sync + 'static {
    fn show(&self, what: Completed);
}

/// Opens the document again as [`After`] says; an error says why it did not open.
pub type OpenAgain = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

/// Called once when the panel goes away. The panel itself never ends the app it is in.
pub type OnEnd = Arc<dyn Fn() + Send + Sync>;

/// The state of the panel.
pub struct CompletionPanel {
    what: Completed,
    look: (LookChoice, Saved),
    open: OpenAgain,
    on_end: Option<OnEnd>,
    /// When it goes away, on Rune's clock; `None` before its first frame and with an error.
    due: Option<f64>,
    /// The pointer is over it: it does not go away from under the hand.
    held: bool,
    error: Option<String>,
    over: bool,
}

impl CompletionPanel {
    pub fn new(what: Completed, look: (LookChoice, Saved), open: OpenAgain) -> CompletionPanel {
        CompletionPanel {
            what,
            look,
            open,
            on_end: None,
            due: None,
            held: false,
            error: None,
            over: false,
        }
    }

    /// The state of a panel that shows nothing yet: what a host's app gives to its overlay before
    /// the first [`show_in`].
    pub fn idle() -> CompletionPanel {
        let what = Completed {
            title: None,
            lang: Lang::default(),
            after: After::Open,
        };
        let mut panel = CompletionPanel::new(what, Default::default(), Arc::new(|| Ok(())));
        panel.over = true;
        panel
    }

    /// `f` takes the panel's surface away. A handler or a poll cannot do it: Rune hears a quit or
    /// a close of an overlay only with the next event of its window.
    pub fn on_end(mut self, f: OnEnd) -> CompletionPanel {
        self.on_end = Some(f);
        self
    }

    /// It went away: the time is over, the document is open again, or the person closed it.
    pub fn over(&self) -> bool {
        self.over
    }

    /// Why the document did not open.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Before each frame. An error stays until the person has read it and closes the panel.
    pub fn poll(&mut self, tx: &mut Tx) -> bool {
        if self.over || self.error.is_some() {
            return false;
        }
        let now = tx.clock();
        if self.held {
            self.due = None;
            return false;
        }
        let due = *self.due.get_or_insert(now + STAY);
        if now < due {
            tx.wake_at(due);
            return false;
        }
        self.end();
        true
    }

    fn end(&mut self) {
        self.over = true;
        if let Some(f) = self.on_end.take() {
            f();
        }
    }

    fn press(&mut self) {
        if self.over {
            return;
        }
        match (self.open)() {
            Ok(()) => self.end(),
            Err(why) => self.error = Some(why),
        }
    }

    fn words(&self) -> (&'static str, &'static str) {
        match self.what.after {
            After::Reopen => ("completed", "reopen"),
            After::Open => ("completed_accepted", "completed_open"),
        }
    }
}

fn view(s: &CompletionPanel, cx: &mut Cx<CompletionPanel>) -> El {
    if s.over {
        return col();
    }
    let (theme, mode, size) = s.look.0.over(&s.look.1);
    let look = Look::new(theme, mode.dark(cx.system_dark()), size, s.what.lang);
    let (k, ty) = (look.k, &look.page.text);
    let (done, action) = s.words();
    let title = s.what.title.clone().unwrap_or_else(|| look.tr("untitled"));
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .child(
            text(look.tr(done))
                .font(ty.small_strong)
                .color(k.c.text_strong)
                .key("completed-done"),
        )
        .child(
            text(title)
                .font(ty.small)
                .color(k.c.text_base)
                .max_lines(2)
                .key("completed-title"),
        );
    let button = Button::new(look.tr(action))
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut CompletionPanel, _: &mut Tx| s.press())
        .build(k)
        .key("completed-action");
    let close = sign(
        "completed-close",
        &icons::CLOSE,
        look.tr("close_panel"),
        look,
        |s: &mut CompletionPanel, _: &mut Tx| s.end(),
    );
    let error = s.error.as_ref().map(|why| {
        text(texts::tf(s.what.lang, "completed_error", &[("what", why)]))
            .font(ty.small)
            .color(look.holds)
            .wrap()
            .max_lines(4)
            .key("completed-error")
    });
    let card = col()
        .key("completed")
        .w_full()
        .gap(6.0)
        .px(14.0)
        .py(12.0)
        .radius(12.0)
        .fill(k.c.surface_raised_base)
        .border(1.0, k.c.border_weak)
        .role("status")
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(words)
                .child(button)
                .child(close),
        )
        .children(error)
        .on_hover_change(|s: &mut CompletionPanel, over, _: &mut Tx| s.held = over);
    // At the bottom of its own surface, so a reason makes it grow up from the corner.
    col().w_full().h_full().justify_end().child(card)
}

/// The panel as an app of its own, which a test draws headless.
pub fn spec() -> AppSpec<CompletionPanel> {
    AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        poll: Some(|s, _, tx| s.poll(tx)),
        ..AppSpec::without_init("folio", SIZE, view)
    }
}

/// The panel for a host that has an app of its own: it gives this and [`CompletionPanel::idle`] to
/// `App::overlay`, and calls [`show_in`] each time a document is finished.
pub fn overlay() -> OverlaySpec<CompletionPanel> {
    let mut spec = OverlaySpec::new("folio-done", SIZE, view);
    spec.edge = ScreenEdge::Bottom;
    spec.margin = CORNER;
    spec.align = Align::End;
    spec.inset = CORNER;
    spec.interactive = true;
    spec.poll = Some(|s, _, tx| s.poll(tx));
    spec
}

/// Shows `panel` in the overlay a host made of [`overlay`], in place of the one before. When it goes
/// away only the overlay is hidden; the host's app goes on.
pub fn show_in(overlay: &OverlayHandle<CompletionPanel>, panel: CompletionPanel) {
    let surface = overlay.clone();
    let panel = panel.on_end(Arc::new(move || surface.hide()));
    overlay.update(move |s, _| *s = panel);
    overlay.show();
}

/// Shows the panel over the other apps and runs until it goes away. It takes no focus, and has no
/// window and no icon in the Dock. Call it on the main thread of a process of its own.
pub fn run_completion(what: Completed, look: (LookChoice, Saved), open: OpenAgain) {
    let bare = AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        ..AppSpec::new("folio", SIZE, || (), |_, _| col())
    };
    let mut app = App::new(bare).args(Vec::new()).accessory().windowless();
    let process = app.handle();
    let panel = CompletionPanel::new(what, look, open).on_end(Arc::new(move || process.quit()));
    app.overlay(overlay(), panel).show();
    app.run();
}
