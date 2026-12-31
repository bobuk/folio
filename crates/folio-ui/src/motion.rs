//! How the window moves (SPEC §7.2). One policy for all of it: what the host wants ([`Motion`],
//! [`crate::Host::motion`]), and the system's Reduce Motion over that. A transition is a track: it
//! goes from what is on the screen to where it ends in a time of its own, and another action takes
//! it from there. The view reads the tracks at the time of the last poll, so what moves is laid out
//! by an ordinary draw and the page keeps its place with the one anchor it has.
//!
//! While something moves the window asks for the next frame, and for none when all is at rest.
//!
//! [`see`]: what is new since the last draw; [`pen`]: the pen of an agent at work; [`wave`]:
//! finished words that come in one wave; [`count`]: the digits of a number.

pub(crate) mod count;
pub(crate) mod pen;
pub(crate) mod see;
pub(crate) mod wave;

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use rune::{Color, Cx, Easing, El, ScrollPos, ScrollSource, Transition, Tx, el};

use crate::win::Window;

/// How much a host lets the window move ([`crate::Host::motion`]). The system's Reduce Motion is
/// [`Motion::Still`] whatever the host says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Motion {
    /// Everything moves.
    #[default]
    Lively,
    /// Things appear and fade in their places: nothing changes its size or travels.
    Soft,
    /// Nothing moves: the window shows at once how everything ends.
    Still,
}

/// What comes in and what changes its size: fast at first, then slower.
pub(crate) const OUT: Easing = Easing::cubic(0.16, 1.0, 0.3, 1.0);
/// What goes from one place to another.
pub(crate) const MOVE: Easing = Easing::cubic(0.3, 0.85, 0.25, 1.0);
/// The page on its way to a place.
pub(crate) const TRAVEL: Easing = Easing::cubic(0.25, 1.0, 0.5, 1.0);

/// One transition of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Effect {
    /// A block the agent rewrote gets its new height.
    Height,
    /// The same block is lit once.
    Flash,
    /// The box of the current answer goes to another option.
    Choice,
    /// The circle of an option fills, or empties.
    Circle,
    /// The mark of what waited goes.
    Dot,
    /// A question, an answer or the field of a question comes.
    Reveal,
    /// Accepted words come in place of the old ones.
    Accept,
    /// The outline opens.
    Outline,
    /// The place the page went to is lit; the way there is a part of its time.
    Arrive,
    /// Done gets its colour.
    Fill,
    /// The window goes after Done.
    Leave,
    /// The digits of what is left.
    Count,
    /// Another note of the agent.
    Note,
    /// The old words of a block the agent rewrites grow pale.
    Dim,
    /// Finished words come in one wave.
    Wave,
}

/// A page nobody moved by hand for so many seconds stands still.
const STILL: f64 = 0.1;
/// The page goes to a place in so many seconds.
pub(crate) const JOURNEY: f32 = 0.22;

impl Effect {
    /// Its whole time, in seconds.
    pub const fn secs(self) -> f64 {
        match self {
            Effect::Height => 0.2,
            Effect::Flash | Effect::Arrive => 0.32,
            Effect::Choice | Effect::Circle | Effect::Dot | Effect::Count | Effect::Note => 0.15,
            Effect::Reveal => 0.17,
            Effect::Accept | Effect::Outline => 0.18,
            Effect::Fill => 0.24,
            Effect::Leave | Effect::Dim => 0.16,
            Effect::Wave => wave::SECS,
        }
    }

    const fn curve(self) -> Easing {
        match self {
            Effect::Choice => MOVE,
            // Its words have curves of their own.
            Effect::Wave | Effect::Flash | Effect::Arrive => Easing::Linear,
            _ => OUT,
        }
    }

    /// It changes a place or a size, which [`Motion::Soft`] does at once.
    const fn travels(self) -> bool {
        matches!(self, Effect::Height | Effect::Choice | Effect::Count)
    }
}

/// A value on its way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Track {
    from: f32,
    to: f32,
    start: f64,
    secs: f64,
    curve: Easing,
}

impl Track {
    pub fn new(effect: Effect, from: f32, to: f32, now: f64) -> Track {
        Track {
            from,
            to,
            start: now,
            secs: effect.secs(),
            curve: effect.curve(),
        }
    }

    /// Where it is at `now`.
    pub fn at(&self, now: f64) -> f32 {
        if self.over(now) {
            return self.to;
        }
        let part = ((now - self.start) / self.secs).clamp(0.0, 1.0) as f32;
        self.from + (self.to - self.from) * self.curve.eval(part)
    }

    pub fn over(&self, now: f64) -> bool {
        now - self.start >= self.secs
    }

    /// It goes to `to` from where it is on the screen.
    pub fn turn(&mut self, to: f32, now: f64) {
        (self.from, self.to, self.start) = (self.at(now), to, now);
    }
}

/// Everything that moves in one window.
#[derive(Default)]
pub(crate) struct Motions {
    /// What the host and the system let it do, as the last draw saw.
    mode: Cell<Motion>,
    /// The time of the last poll, on Rune's clock; the events of its frame come after it.
    now: Cell<f64>,
    tracks: RefCell<BTreeMap<(Effect, String), Track>>,
    /// Counts what started after a poll: the view asks for a frame for it.
    started: Cell<u64>,
    asked: Cell<u64>,
    /// The next snapshot is no answer to an op of the person here.
    pub theirs: Cell<bool>,
    /// When the person last moved the page by hand.
    rolled: Cell<Option<f64>>,
    /// How far the page is scrolled.
    down: Cell<f32>,
    /// Nobody saw what changed since the last draw: the next one starts nothing.
    unseen: Cell<bool>,
    pub pens: pen::Pens,
    pub seen: see::Seen,
    waves: wave::Waves,
}

impl Motions {
    pub fn mode(&self) -> Motion {
        self.mode.get()
    }

    pub fn still(&self) -> bool {
        self.mode() == Motion::Still
    }

    /// Starts `effect` at `key` from the beginning. A new one takes the place of the one that runs.
    pub fn start(&self, effect: Effect, key: impl Into<String>) {
        self.put(effect, key.into(), |now| Track::new(effect, 0.0, 1.0, now));
    }

    /// Takes `effect` at `key` to `to`: from where it is when it runs, else from the other end.
    pub fn turn(&self, effect: Effect, key: impl Into<String>, to: f32) {
        let key = key.into();
        let old = self.tracks.borrow().get(&(effect, key.clone())).copied();
        self.put(effect, key, |now| match old {
            Some(mut t) => {
                t.turn(to, now);
                t
            }
            None => Track::new(effect, 1.0 - to, to, now),
        });
    }

    fn put(&self, effect: Effect, key: String, track: impl FnOnce(f64) -> Track) {
        if self.still() || self.mode() == Motion::Soft && effect.travels() {
            return;
        }
        self.tracks.borrow_mut().insert((effect, key), track(self.now.get()));
        self.started.set(self.started.get() + 1);
    }

    /// Where `effect` at `key` is; `None` at rest.
    pub fn at(&self, effect: Effect, key: &str) -> Option<f32> {
        let tracks = self.tracks.borrow();
        let now = self.now.get();
        let track = tracks.get(&(effect, key.to_owned()))?;
        (!track.over(now)).then(|| track.at(now))
    }

    /// Ends `effect` everywhere at once. True when there was any.
    pub fn stop(&self, effect: Effect) -> bool {
        let mut tracks = self.tracks.borrow_mut();
        let had = tracks.len();
        tracks.retain(|(e, _), _| *e != effect);
        tracks.len() < had
    }

    /// Ends `effect` at `key` at once.
    fn stop_at(&self, effect: Effect, key: &str) {
        self.tracks.borrow_mut().remove(&(effect, key.to_owned()));
    }

    /// Everything is as it ends.
    fn settle(&self) {
        self.tracks.borrow_mut().clear();
    }

    /// The first thing of a poll: the events of this frame start at `now`.
    pub fn tick(&self, now: f64) {
        self.now.set(now);
    }

    /// Asks for the next frame for what started after the poll of this one.
    fn ask(&self) -> Option<El> {
        let started = self.started.get();
        let new = self.asked.replace(started) != started;
        // It stays while things move: only a new one is mounted.
        if !new && self.tracks.borrow().is_empty() {
            return None;
        }
        let mark = el().key(format!("motion-{started}")).size(0.0, 0.0);
        let mark = mark.transition(Transition::none()).inert().a11y_hidden();
        Some(mark.on_mount(|_: &mut Window, tx: &mut Tx| {
            tx.wake_at(tx.clock());
        }))
    }

    /// `e` as it comes in: from pale to full, and `rise` points up or down to its place.
    pub fn come(&self, effect: Effect, key: &str, e: El, rise: [f32; 2]) -> El {
        let Some(part) = self.at(effect, key) else { return e };
        let away = if self.mode() == Motion::Lively { 1.0 - part } else { 0.0 };
        // What is inside comes with it, and not once more by Rune's own fade of new elements.
        e.instant_changes()
            .transition(Transition::none())
            .opacity(part.max(0.02))
            .offset(rise[0] * away, rise[1] * away)
    }

    /// The light on a place: full on the way to it, then it goes.
    pub fn light(&self, effect: Effect, key: &str, color: Color) -> Option<Color> {
        let part = self.at(effect, key)?;
        let on = match effect {
            // The page is on its way for the first part of the time.
            Effect::Arrive => 1.0 - ((part - 0.5) / 0.5).max(0.0),
            _ => 1.0 - part,
        };
        Some(color.alpha(0.2 * on))
    }
}

/// Before the view: what may move in this draw. What is under the root lands at once in a still
/// window, the kit's own parts too.
pub(crate) fn begin(s: &Window, cx: &mut Cx<Window>) {
    let mode = match cx.system_reduced_motion() {
        true => Motion::Still,
        false => s.host.motion(),
    };
    let m = &s.motion;
    if m.mode.replace(mode) != mode {
        // The pen of work that goes on starts, or stops, with this draw.
        m.started.set(m.started.get() + 1);
    }
    m.pens.begin();
    if mode == Motion::Still {
        m.settle();
        cx.reduced_motion(true);
        cx.default_transition(Transition::none());
    }
}

/// `root` as it is drawn: it asks for a frame while something moves, and goes after Done.
pub(crate) fn end(s: &Window, root: El) -> El {
    let root = match s.motion.still() {
        true => root.instant_changes(),
        false => root,
    };
    let root = root.children(s.motion.ask());
    let Some(part) = s.motion.at(Effect::Leave, "") else {
        return root;
    };
    let size = if s.motion.mode() == Motion::Lively {
        0.015 * part
    } else {
        0.0
    };
    root.opacity(1.0 - part).scale(1.0 - size)
}

impl Window {
    /// How the window moves now: the host's wish under the system's Reduce Motion. For the parts of
    /// a host, so that they move as the window does.
    pub fn motion(&self) -> Motion {
        self.motion.mode()
    }

    /// The page scrolled. By hand it moves at once, and what moves it otherwise gives way.
    pub(crate) fn rolled(&mut self, pos: ScrollPos, tx: &mut Tx) {
        self.motion.down.set(pos.offset[1]);
        if !matches!(pos.source, ScrollSource::None | ScrollSource::Programmatic) {
            self.motion.rolled.set(Some(tx.clock()));
        }
        if self.media.on {
            self.page_moved(pos, tx);
        } else if self.nav.can.any() || self.changes.on {
            self.scrolled(pos, tx);
        } else {
            tx.live_only();
        }
    }

    /// While heights change, the words the person reads stay where they are. The page has an anchor
    /// for that ([`El::scroll_anchor`]), but it takes a new place only on a page that stood still
    /// for two frames: here it is told the place for each frame.
    fn hold(&self, tx: &mut Tx) {
        let m = &self.motion;
        let grows = |(e, _): &(Effect, String)| matches!(e, Effect::Height | Effect::Accept);
        let goes = |(e, _): &(Effect, String)| matches!(e, Effect::Arrive);
        let by_hand = m.rolled.get().is_some_and(|at| m.now.get() - at < STILL);
        let tracks = m.tracks.borrow();
        if tracks.keys().any(grows)
            && !by_hand
            && !tracks.keys().any(goes)
            && let Some(key) = m.seen.reading()
        {
            tx.keep_on_screen(key);
        }
    }

    /// The last thing of a poll: takes away what is over, moves the pens, and asks for the next
    /// frame while something moves. True when the view must be drawn.
    pub(crate) fn poll_motion(&mut self, tx: &mut Tx) -> bool {
        let m = &self.motion;
        if !tx.window_visible() {
            m.settle();
            m.unseen.set(true);
            return false;
        }
        let back = m.unseen.get();
        let now = m.now.get();
        let moved = !m.tracks.borrow().is_empty();
        self.hold(tx);
        m.tracks.borrow_mut().retain(|_, t| !t.over(now));
        if !m.tracks.borrow().is_empty() {
            tx.wake_at(now);
        }
        if let Some(next) = m.pens.draw(now, m.still()) {
            tx.wake_at(next);
        }
        moved || back
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    const FINITE: [Effect; 14] = [
        Effect::Height,
        Effect::Flash,
        Effect::Choice,
        Effect::Circle,
        Effect::Dot,
        Effect::Reveal,
        Effect::Accept,
        Effect::Outline,
        Effect::Arrive,
        Effect::Fill,
        Effect::Leave,
        Effect::Count,
        Effect::Note,
        Effect::Dim,
    ];

    #[rstest]
    #[case(Effect::Height, 200)]
    #[case(Effect::Choice, 150)]
    #[case(Effect::Reveal, 170)]
    #[case(Effect::Accept, 180)]
    #[case(Effect::Outline, 180)]
    #[case(Effect::Fill, 240)]
    #[case(Effect::Leave, 160)]
    #[case(Effect::Count, 150)]
    #[case(Effect::Note, 150)]
    fn a_transition_takes_its_own_time(#[case] effect: Effect, #[case] ms: u32) {
        let t = Track::new(effect, 0.0, 1.0, 5.0);
        let end = 5.0 + f64::from(ms) / 1000.0;
        assert!(!t.over(end - 0.002) && t.over(end + 1e-6));
        assert!(t.at(end - 0.002) < 1.0);
        assert_eq!((t.at(5.0), t.at(end + 1e-6)), (0.0, 1.0));
    }

    #[test]
    fn a_transition_ends_within_320_ms_and_never_goes_past_its_end_or_back() {
        for effect in FINITE {
            assert!(effect.secs() <= 0.32, "{effect:?}");
            let t = Track::new(effect, 0.0, 1.0, 0.0);
            let mut was = 0.0;
            for step in 0..=320 {
                let at = t.at(f64::from(step) / 1000.0);
                assert!(
                    (was - 1e-4..=1.0).contains(&at),
                    "{effect:?} at {step} ms: {was} → {at}"
                );
                was = at;
            }
            assert_eq!(was, 1.0, "{effect:?}");
        }
        assert!(f64::from(JOURNEY) < Effect::Arrive.secs());
    }

    #[test]
    fn another_action_takes_a_transition_from_where_it_is() {
        let m = Motions::default();
        m.tick(1.0);
        m.turn(Effect::Outline, "a", 1.0);
        assert_eq!(m.at(Effect::Outline, "a"), Some(0.0));
        m.tick(1.05);
        let seen = m.at(Effect::Outline, "a").unwrap();
        assert!(seen > 0.3 && seen < 1.0, "{seen}");
        m.turn(Effect::Outline, "a", 0.0);
        assert_eq!(m.at(Effect::Outline, "a"), Some(seen), "nothing jumps");
        m.tick(1.05 + 0.179);
        assert!(m.at(Effect::Outline, "a").unwrap() < 0.01);
        m.tick(1.05 + 0.181);
        assert_eq!(
            m.at(Effect::Outline, "a"),
            None,
            "the whole time counts from the second action"
        );
    }

    #[test]
    fn a_stopped_transition_is_at_its_end_and_the_others_go_on() {
        let m = Motions::default();
        m.start(Effect::Arrive, "a");
        m.start(Effect::Reveal, "a");
        assert!(m.stop(Effect::Arrive));
        assert!(!m.stop(Effect::Arrive), "there is none any more");
        assert_eq!(m.at(Effect::Arrive, "a"), None);
        assert!(m.at(Effect::Reveal, "a").is_some());
    }

    #[test]
    fn a_soft_window_fades_and_does_not_travel_and_a_still_one_does_neither() {
        let m = Motions::default();
        m.mode.set(Motion::Soft);
        m.start(Effect::Height, "a");
        m.start(Effect::Reveal, "a");
        assert_eq!(m.at(Effect::Height, "a"), None);
        assert!(m.at(Effect::Reveal, "a").is_some());
        m.settle();
        let started = m.started.get();
        assert_eq!(started, 1, "the next frame moves it");
        m.mode.set(Motion::Still);
        FINITE.into_iter().chain([Effect::Wave]).for_each(|e| m.start(e, "a"));
        assert!(m.tracks.borrow().is_empty());
        assert_eq!(m.started.get(), started, "nothing asks for a frame");
    }
}
