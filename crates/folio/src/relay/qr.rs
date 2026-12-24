//! A pairing code as a picture: dark modules of a QR code, for the window and the terminal.

use qrcodegen::{QrCode, QrCodeEcc};

/// The light frame a reader needs around the code, in modules.
pub const QUIET: usize = 4;

/// Rows of modules, true where dark, with no frame. `None`: the text is too long for one.
pub fn modules(text: &str) -> Option<Vec<Vec<bool>>> {
    let qr = QrCode::encode_text(text, QrCodeEcc::Low).ok()?;
    let side = 0..qr.size();
    Some(
        side.clone()
            .map(|y| side.clone().map(|x| qr.get_module(x, y)).collect())
            .collect(),
    )
}

/// The code in half blocks, two rows in a line, with its frame. The colours are set, so it reads
/// on a dark terminal and on a light one.
pub fn terminal(modules: &[Vec<bool>]) -> String {
    let side = modules.len() + 2 * QUIET;
    let dark = |x: usize, y: usize| {
        let at = |v: usize| v.checked_sub(QUIET);
        let row = at(y).and_then(|y| modules.get(y));
        row.zip(at(x)).and_then(|(r, x)| r.get(x)).copied().unwrap_or(false)
    };
    let mut out = String::new();
    for y in (0..side).step_by(2) {
        out.push_str("\x1b[30;107m");
        for x in 0..side {
            out.push(match (dark(x, y), dark(x, y + 1)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        out.push_str("\x1b[0m\n");
    }
    out
}
