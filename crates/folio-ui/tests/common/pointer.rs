//! The pointer on drawn words, for the tests of selections and of threads beside their words.

use super::Win;

/// Pointer work on words: they are found as drawn, then pressed where they are.
impl Win {
    /// The point in the window where byte `at` of the drawn text at `path` is.
    pub fn spot(&self, path: &str, rect: [f32; 4], at: usize) -> (f32, f32) {
        let [x, y, w, h] = rect;
        let mut py = y + 5.0;
        while py < y + h {
            let row = (0..w as usize * 2).map(|i| x + i as f32 / 2.0);
            let mut hits = row.filter(|&px| self.rt.text_offset_at(path, px, py) == Some(at));
            if let Some(first) = hits.next() {
                let last = hits.last().unwrap_or(first);
                return (f32::midpoint(first, last), py);
            }
            py += 5.0;
        }
        panic!("byte {at} of `{path}` is not drawn")
    }

    /// The `n`th drawn text of the part keyed `part` with `words` in it: path, box, its words.
    pub fn drawn(&self, part: &str, words: &str, n: usize) -> (String, [f32; 4], String) {
        let of = |e: &rune::ElementInfo| e.path.split('/').any(|p| p == part);
        let els = self.rt.elements();
        let texts = els.iter().filter(|e| of(e));
        let mut texts = texts.filter_map(|e| Some((e.path.clone(), e.rect, e.text.clone()?)));
        texts
            .by_ref()
            .filter(|(_, _, t)| t.contains(words))
            .nth(n)
            .unwrap_or_else(|| panic!("no text {n} with «{words}» in `{part}`"))
    }

    /// Where the `n`th drawn text of `part` has `words`: the points of its start and its end.
    pub fn ends(&self, part: &str, words: &str, n: usize) -> ((f32, f32), (f32, f32)) {
        let (path, rect, text) = self.drawn(part, words, n);
        let at = text.find(words).unwrap();
        (self.spot(&path, rect, at), self.spot(&path, rect, at + words.len()))
    }

    /// The middle of `words`.
    pub fn middle(&self, part: &str, words: &str, n: usize) -> (f32, f32) {
        let ((x, y), (to, _)) = self.ends(part, words, n);
        (f32::midpoint(x, to), y)
    }

    pub fn click_at(&mut self, (x, y): (f32, f32)) {
        self.settle();
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        // The first frame takes the wake-up the click asked for, the next one is after it.
        self.settle();
        self.settle();
    }

    /// Presses the right button there; the titles of the menu that opens.
    pub fn menu_at(&mut self, (x, y): (f32, f32)) -> Vec<String> {
        self.rt.pointer_move(x, y);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.menu_titles()
    }

    /// The titles of the open menu.
    pub fn menu_titles(&self) -> Vec<String> {
        let menu = self.rt.popup_menu();
        let entries = menu.iter().flat_map(|m| m.entries.iter());
        let title = |e: &rune::PopupEntry| match e {
            rune::PopupEntry::Item(i) => Some(i.title.clone()),
            _ => None,
        };
        entries.filter_map(title).collect()
    }

    pub fn double_click_at(&mut self, (x, y): (f32, f32)) {
        self.settle();
        self.rt.pointer_move(x, y);
        for _ in 0..2 {
            self.rt.pointer_down(x, y);
            self.rt.pointer_up(x, y);
            self.rt.frame(0.05);
        }
        self.settle();
        self.settle();
    }

    /// Presses at `from`, moves to `to` in steps, lets go there.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.settle();
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        for i in 1..=8 {
            let k = i as f32 / 8.0;
            self.rt
                .pointer_move(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            self.rt.frame(0.02);
        }
        self.rt.pointer_up(to.0, to.1);
        self.settle();
        self.settle();
    }

    /// Drags over `words` of a part.
    pub fn drag_words(&mut self, part: &str, words: &str, n: usize) {
        let (from, to) = self.ends(part, words, n);
        self.drag(from, to);
    }

    /// Drags over `words` of a part and presses «Прокомментировать», where it is offered.
    pub fn pick_words(&mut self, part: &str, words: &str, n: usize) {
        self.drag_words(part, words, n);
        if self.has("selection-comment") {
            self.comment();
        }
    }

    /// Presses «Прокомментировать» at the selected words.
    pub fn comment(&mut self) {
        self.click("selection-comment");
    }

    /// Goes from the picked words into the field of their question, and types.
    pub fn write(&mut self, words: &str) {
        if self.focused().is_none() {
            self.key(rune::Key::Tab, rune::Mods::default());
        }
        self.type_text(words);
    }
}
