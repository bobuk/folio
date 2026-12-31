//! The sign that the agent works now (SPEC §7.2): a pen that writes a line over its pale trail, again
//! and again, and at a block it rewrites a light that goes down the left edge. Only fresh work of
//! the agent has one ([`crate::status`]). They are live values: a frame of them draws the pen and
//! builds nothing else.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::OnceLock;

use rune::{Color, Easing, El, IntersectionEntry, IntersectionSpec, LineCap, Live, Path, Shape, Transition, Tx, el};

use super::Motions;
use crate::look::Look;

/// One line of the pen, and one way of the light, in seconds.
pub(crate) const LINE: f64 = 1.5;
pub(crate) const LIGHT: f64 = 1.3;
/// Between two frames of them.
const FRAME: f64 = 1.0 / 60.0;
const HAND: Easing = Easing::cubic(0.45, 0.1, 0.4, 1.0);

const SIZE: [f32; 2] = [34.0, 14.0];
const INK: f32 = 1.5;
const NIB: f32 = 1.9;
/// The part of the edge the light takes.
const LIT: f32 = 0.4;
const EDGE: f32 = 3.0;

/// A few letters of no word: two arches, a loop and a tail.
fn line() -> &'static Path {
    static LINE: OnceLock<Path> = OnceLock::new();
    LINE.get_or_init(|| {
        Path::new()
            .move_to([2.5, 10.5])
            .cubic_to([3.5, 6.5], [5.5, 3.5], [6.8, 4.6])
            .cubic_to([7.9, 5.6], [5.6, 10.2], [7.2, 10.6])
            .cubic_to([8.9, 11.0], [10.0, 4.4], [12.0, 4.9])
            .cubic_to([13.6, 5.4], [11.2, 10.2], [13.0, 10.6])
            .cubic_to([15.4, 11.1], [19.6, 7.2], [18.6, 4.4])
            .cubic_to([17.8, 2.4], [14.9, 5.4], [16.2, 8.6])
            .cubic_to([17.4, 11.6], [21.4, 11.2], [23.4, 8.2])
            .cubic_to([24.8, 6.2], [26.2, 6.4], [26.0, 8.4])
            .cubic_to([25.8, 10.6], [28.4, 10.8], [31.5, 8.4])
    })
}

/// How far the line is, how full its ink is and how full the nib is.
fn hand(part: f64) -> [f32; 3] {
    let part = part as f32;
    let gone = |to: f32| 1.0 - ((part - 0.74) / (to - 0.74)).clamp(0.0, 1.0);
    [HAND.eval((part / 0.74).min(1.0)), gone(0.94), gone(0.82)]
}

/// One pen, at one place.
#[derive(Clone)]
struct Pen {
    /// When its first line began; none before the first poll that sees it.
    start: Option<f64>,
    /// The last view drew it.
    drawn: bool,
    trim: Live<[f32; 2]>,
    ink: Live<f32>,
    nib: Live<[f32; 2]>,
    nib_ink: Live<f32>,
    light: Live<[f32; 2]>,
    /// The height of the edge the light goes along.
    high: Rc<Cell<f32>>,
    /// The pen and the edge are on the screen: scrolled away, they ask for no frames.
    sight: [Rc<Cell<bool>>; 2],
}

impl Pen {
    fn new() -> Pen {
        let pen = Pen {
            start: None,
            drawn: true,
            trim: Live::new([0.0, 1.0]),
            ink: Live::new(1.0),
            nib: Live::new([0.0; 2]),
            nib_ink: Live::new(1.0),
            light: Live::new([0.0; 2]),
            high: Rc::default(),
            sight: Default::default(),
        };
        pen.rest();
        pen
    }

    fn seen(&self) -> bool {
        self.sight.iter().any(|s| s.get())
    }

    fn put(&self, [line, ink, nib]: [f32; 3]) {
        self.trim.set([0.0, line]);
        self.ink.set(ink);
        self.nib_ink.set(nib);
        let way = self::line();
        if let Some(p) = way.sample_at(way.length() * line) {
            self.nib.set(p.point);
        }
    }

    /// The whole line with the nib at its end, and no light.
    fn rest(&self) {
        self.put([1.0, 1.0, 1.0]);
        self.light.set([0.0, -10_000.0]);
    }

    fn draw(&self, past: f64) {
        self.put(hand((past / LINE).fract()));
        let high = self.high.get();
        let part = HAND.eval((past / LIGHT).fract() as f32);
        self.light.set([0.0, high * (part * (1.0 + LIT) - LIT)]);
    }
}

#[derive(Default)]
pub(crate) struct Pens(RefCell<BTreeMap<String, Pen>>);

impl Pens {
    /// Before a view: it draws the pens there are now.
    pub fn begin(&self) {
        self.0.borrow_mut().values_mut().for_each(|p| p.drawn = false);
    }

    /// Moves the pens the last view drew to `now` and forgets the rest; gives the time of the next
    /// frame while there is one that moves.
    pub fn draw(&self, now: f64, still: bool) -> Option<f64> {
        let mut all = self.0.borrow_mut();
        all.retain(|_, p| p.drawn);
        for p in all.values_mut() {
            match still {
                true => p.rest(),
                // Nobody sees it: it is where its time puts it when it comes on the screen.
                false if !p.seen() => {}
                false => {
                    let start = *p.start.get_or_insert(now);
                    p.draw(now - start);
                }
            }
        }
        (!still && all.values().any(Pen::seen)).then_some(now + FRAME)
    }

    fn take(&self, key: &str) -> (Pen, bool) {
        let mut all = self.0.borrow_mut();
        let new = !all.contains_key(key);
        let pen = all.entry(key.to_owned()).or_insert_with(Pen::new);
        pen.drawn = true;
        (pen.clone(), new)
    }
}

/// `e` tells when it comes on the screen and leaves it.
fn sighted(e: El, sight: &Rc<Cell<bool>>) -> El {
    let sight = sight.clone();
    let spec = IntersectionSpec::default();
    e.on_intersection_any(spec, move |now: IntersectionEntry, tx: &mut Tx| {
        if sight.replace(now.is_intersecting) == now.is_intersecting {
            return tx.live_only();
        }
        tx.wake_at(tx.clock());
    })
}

impl Motions {
    fn take_pen(&self, key: &str) -> Pen {
        let (pen, new) = self.pens.take(key);
        if new {
            self.started.set(self.started.get() + 1);
        }
        pen
    }

    /// The pen at `key`: it begins its line as it comes.
    pub fn pen(&self, key: &str, look: Look) -> El {
        let pen = self.take_pen(key);
        let layer = || el().absolute(0.0, 0.0).size(SIZE[0], SIZE[1]);
        let line = |color: Color| Shape::new().stroke_path(line(), INK, LineCap::Round, color);
        let nib = el()
            .key(format!("{key}-nib"))
            .absolute(-NIB, -NIB)
            .size(2.0 * NIB, 2.0 * NIB)
            .radius(NIB)
            .fill(look.accent);
        sighted(el(), &pen.sight[0])
            .key(key)
            .size(SIZE[0], SIZE[1])
            .min_w(SIZE[0])
            .transition(Transition::none())
            .inert()
            .a11y_hidden()
            .child(layer().shape(line(look.accent.alpha(0.25))))
            .child(
                layer()
                    .key(format!("{key}-ink"))
                    .shape(line(look.accent))
                    .live_trim(&pen.trim)
                    .live_opacity(&pen.ink),
            )
            .child(nib.live_offset(&pen.nib).live_opacity(&pen.nib_ink))
    }

    /// The edge of a block the agent rewrites, `high` points of it, with the light of the pen at
    /// `key`. `part`: how much of it is there already.
    pub fn stripe(&self, key: &str, name: String, high: f32, part: f32, look: Look) -> El {
        let pen = self.take_pen(key);
        pen.high.set(high);
        let light = el()
            .key(format!("{name}-light"))
            .absolute(0.0, 0.0)
            .size(EDGE, high * LIT)
            .radius(EDGE / 2.0)
            .fill(look.accent)
            .live_offset(&pen.light);
        sighted(el(), &pen.sight[1])
            .key(name)
            .pin(Some(0.0), Some(0.0), None, Some(0.0))
            .w(EDGE)
            .clip_rounded(EDGE / 2.0)
            .fill(look.accent.alpha(0.22))
            .opacity(part)
            .transition(Transition::none())
            .inert()
            .a11y_hidden()
            .child(light)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pen_writes_a_line_then_its_ink_goes_and_it_begins_again() {
        assert_eq!(hand(0.0), [0.0, 1.0, 1.0]);
        let [half, ..] = hand(0.37);
        assert!(half > 0.3 && half < 1.0, "{half}");
        assert_eq!(hand(0.74), [1.0, 1.0, 1.0]);
        let [line, ink, nib] = hand(0.84);
        assert!(
            line == 1.0 && ink > 0.0 && ink < 1.0 && nib == 0.0,
            "the nib goes first: {ink}"
        );
        assert_eq!(hand(0.95)[1], 0.0);
    }

    #[test]
    fn a_pen_asks_for_frames_only_while_it_is_drawn_and_may_move() {
        let pens = Pens::default();
        assert_eq!(pens.draw(1.0, false), None, "there is no pen");
        let (pen, new) = pens.take("a");
        assert!(new);
        assert_eq!(pens.draw(4.0, false), None, "it is not on the screen");
        pen.sight[0].set(true);
        assert!(pens.draw(5.0, false).is_some());
        assert_eq!(pen.trim.get(), [0.0, 0.0], "a new place begins a new line");
        pens.draw(5.0 + LINE * 0.8, false);
        assert_eq!(pen.trim.get(), [0.0, 1.0]);
        assert_eq!(pens.draw(6.0, true), None, "a still pen stands");
        assert_eq!((pen.trim.get(), pen.ink.get()), ([0.0, 1.0], 1.0));
        pens.begin();
        assert_eq!(pens.draw(7.0, false), None, "the view drew no pen");
        assert!(pens.take("a").1, "it is forgotten");
    }
}
