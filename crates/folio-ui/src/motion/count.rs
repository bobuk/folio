//! A number that changes (SPEC §7.2): only the digits that differ move, down when it grows less and
//! up when it grows; the words around it and the other digits stand.

use rune::{Color, El, TextStyle, Transition, col, row};

use crate::say::text;

/// The digits of `was` and `now` one over the other, from the left, with the room of the longer
/// number before the shorter one.
fn digits(was: usize, now: usize) -> Vec<(Option<char>, Option<char>)> {
    let (was, now): (Vec<char>, Vec<char>) = (was.to_string().chars().collect(), now.to_string().chars().collect());
    let len = was.len().max(now.len());
    let at = |all: &[char], i: usize| (i + all.len()).checked_sub(len).map(|i| all[i]);
    (0..len).map(|i| (at(&was, i), at(&now, i))).collect()
}

/// `words`, which have `now` in them, on the way from `was`.
pub(crate) fn rolling(words: &str, was: usize, now: usize, part: f32, font: TextStyle, ink: Color) -> El {
    let said = |t: &str| text(t).font(font).color(ink);
    let number = now.to_string();
    let Some((before, after)) = words.split_once(&number) else {
        return said(words);
    };
    let line = font.line_px();
    // Down: the new digit comes from above, and the old one goes below.
    let way = if now < was { 1.0 } else { -1.0 };
    let mut out = row().key("count").items_center().child(said(before));
    for (i, (old, new)) in digits(was, now).into_iter().enumerate() {
        let one = |c: Option<char>| said(&c.map(String::from).unwrap_or_default());
        if old == new {
            out = out.child(one(new));
            continue;
        }
        let gone = one(old)
            .key(format!("count-old-{i}"))
            .offset(0.0, way * line * part)
            .opacity(1.0 - part);
        let slot = col()
            .key(format!("count-{i}"))
            .h(line)
            .clip_y()
            .transition(Transition::none());
        out = out.child(if new.is_some() {
            let new = one(new)
                .key(format!("count-new-{i}"))
                .offset(0.0, -way * line * (1.0 - part))
                .opacity(part);
            slot.child(new).child(gone.absolute(0.0, 0.0))
        } else {
            // No digit comes: the one that goes keeps its room to the end, or it covers the next.
            slot.child(gone)
        });
    }
    out.child(said(after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_digits_stand_and_a_shorter_number_keeps_its_right_end() {
        let d = |a, b| digits(a, b).into_iter().map(|(x, y)| x != y).collect::<Vec<_>>();
        assert_eq!(d(12, 11), [false, true]);
        assert_eq!(d(20, 10), [true, false]);
        assert_eq!(digits(10, 9), [(Some('1'), None), (Some('0'), Some('9'))]);
    }
}
