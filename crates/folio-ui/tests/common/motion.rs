//! What a test asks about what moves, frame by frame, on the clock it holds.

use super::Win;

/// One frame of a screen, in seconds.
pub const FRAME: f64 = 1.0 / 60.0;

impl Win {
    pub fn frames(&mut self, n: usize) {
        (0..n).for_each(|_| {
            self.rt.frame(FRAME);
        });
    }

    /// The frames of about `ms` milliseconds.
    pub fn ms(&mut self, ms: usize) {
        self.frames(ms * 60 / 1000);
    }

    /// How much of an element shows: 1 at rest.
    pub fn shown(&self, key: &str) -> f32 {
        let found = self.rt.presented(key);
        found.unwrap_or_else(|| panic!("no element `{key}`")).1
    }

    /// Where an element is on the screen, with all that moves it.
    pub fn drawn_at(&self, key: &str) -> [f32; 4] {
        self.rt.presented(key).unwrap_or_else(|| panic!("no element `{key}`")).0
    }

    /// The window wants a frame at once, and not a tick of its statuses in some seconds.
    pub fn wants_frames(&self) -> bool {
        self.rt.next_wake().is_some_and(|d| d.as_secs_f64() < 0.1)
    }

    /// Nothing moves: the window wants no frame of its own. A tick of its statuses may be near, and
    /// goes by here.
    pub fn rests(&mut self) -> bool {
        (0..8).any(|_| {
            self.frames(1);
            !self.wants_frames()
        })
    }

    pub fn pixels(&mut self, key: &str) -> Vec<u8> {
        self.rt.capture_subtree_pixels(key).unwrap().rgba().to_vec()
    }
}
