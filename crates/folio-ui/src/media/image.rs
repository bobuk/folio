//! The images of the words (SPEC §7): what an address may name, and a picture made of the bytes
//! its host read. Nothing here opens a file or an address: the host does, through [`ImageFiles`],
//! and only for an address [`local`] lets through.

use std::sync::Arc;

use rune::{ImageLimits, Pixels, RasterFormat, SvgRasterOptions};
use rune::{probe_raster_with_format, raster_rgba_contain, svg_rgba_with_options};

use super::{Picture, Reason};

/// The largest file, in bytes.
pub const MAX_FILE: u64 = 20 * 1024 * 1024;
/// The longest side of the image in a file, and all its pixels.
pub const MAX_SOURCE_SIDE: u32 = 16_384;
pub const MAX_SOURCE_PIXELS: u64 = 50_000_000;
/// The longest side of what is kept decoded, and all its pixels: larger ones are made smaller.
pub const MAX_SIDE: u32 = 4096;
pub const MAX_PIXELS: u64 = 12_000_000;

/// A file as the host read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageFile {
    pub bytes: Vec<u8>,
    /// Another number when the file changed.
    pub stamp: u64,
}

/// The images of a document, read by its host. The window calls both on another thread.
pub trait ImageFiles: Send + Sync {
    /// The file an address of the document names, of `limit` bytes at most. The host reads only
    /// files of the project the document is in; for anything else it says why not, and has not
    /// read it.
    fn read(&self, address: &str, limit: u64) -> Result<ImageFile, Reason>;
    /// The stamp of the file as it is now; `None` when there is none to read.
    fn stamp(&self, address: &str) -> Option<u64>;
}

/// The path an address names, when it is one of a file on this computer: `images/a%20b.png` is
/// `images/a b.png`. What follows `?` or `#` is no part of it. It looks at the words only.
pub fn local(address: &str) -> Result<String, Reason> {
    let address = address.trim();
    allowed(address)?;
    let path = address.split(['?', '#']).next().unwrap_or("");
    let path = unescaped(path).ok_or(Reason::ImageMissing)?;
    allowed(&path)?;
    if path.is_empty() || path.contains('\0') {
        return Err(Reason::ImageMissing);
    }
    Ok(path)
}

/// Neither an address on the network nor one with a scheme.
fn allowed(address: &str) -> Result<(), Reason> {
    let mut first = address.chars();
    let slash = |c: Option<char>| matches!(c, Some('/' | '\\'));
    if slash(first.next()) && slash(first.next()) {
        return Err(Reason::ImageNetwork);
    }
    let Some((scheme, _)) = address.split_once(':') else {
        return Ok(());
    };
    let named = scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    // `C:\a.png` is a path on Windows.
    if !named || (cfg!(windows) && scheme.len() == 1) {
        return Ok(());
    }
    let network = ["http", "https", "ftp", "ftps", "ws", "wss", "sftp", "smb"];
    Err(match network.iter().any(|n| n.eq_ignore_ascii_case(scheme)) {
        true => Reason::ImageNetwork,
        false => Reason::ImageScheme,
    })
}

/// `%20` and the like as their characters; `None` when they are none.
fn unescaped(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut rest = path.bytes();
    while let Some(b) = rest.next() {
        let hex = |b: Option<u8>| char::from(b?).to_digit(16);
        out.push(match b {
            b'%' => {
                let mut ahead = rest.clone();
                match (hex(ahead.next()), hex(ahead.next())) {
                    (Some(a), Some(b)) => {
                        rest = ahead;
                        (a * 16 + b) as u8
                    }
                    // A `%` of the name itself.
                    _ => b'%',
                }
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}

/// The picture in `bytes`, `width` pixels wide at most. Of a moving one it is the first frame. It
/// takes long: not for the window's thread.
pub fn decode(bytes: &[u8], width: u32) -> Result<Picture, Reason> {
    if bytes.len() as u64 > MAX_FILE {
        return Err(Reason::ImageLarge);
    }
    if is_svg(bytes) {
        return svg(bytes, width);
    }
    let source = ImageLimits::new()
        .with_max_source_side(u32::MAX)
        .with_max_source_pixels(u64::MAX)
        .with_max_source_alloc(u64::MAX);
    let Ok((info, format)) = probe_raster_with_format(bytes, source) else {
        return Err(match known(bytes) {
            true => Reason::ImageBroken,
            false => Reason::ImageKind,
        });
    };
    if !matches!(
        format,
        RasterFormat::Png | RasterFormat::Jpeg | RasterFormat::Webp | RasterFormat::Gif
    ) {
        return Err(Reason::ImageKind);
    }
    let [w, h] = info.upright_size.unwrap_or(info.encoded_size);
    if w.max(h) > MAX_SOURCE_SIDE || u64::from(w) * u64::from(h) > MAX_SOURCE_PIXELS {
        return Err(Reason::ImageLarge);
    }
    let limits = ImageLimits::new()
        .with_max_side(MAX_SIDE)
        .with_max_pixels(MAX_PIXELS)
        .with_max_source_side(MAX_SOURCE_SIDE)
        .with_max_source_pixels(MAX_SOURCE_PIXELS)
        .with_max_source_alloc(MAX_SOURCE_PIXELS * 4)
        .with_first_frame_only(true);
    let (tw, th) = fitted(w, h, width);
    let (pw, ph, rgba) = raster_rgba_contain(bytes, tw, th, limits).map_err(|_| Reason::ImageBroken)?;
    // A file whose head gives the sides turned gets its picture right all the same.
    let size = match (pw > ph) == (w > h) {
        true => [w as f32, h as f32],
        false => [h as f32, w as f32],
    };
    Ok(Picture {
        whole: pw >= size[0] as u32,
        bytes: rgba.len(),
        pixels: Pixels::from_rgba(pw, ph, rgba),
        size,
        said: String::new(),
        made: Arc::default(),
    })
}

/// The box for a `w` × `h` image, `width` wide at most and within the limits of what is kept.
fn fitted(w: u32, h: u32, width: u32) -> (u32, u32) {
    let (fw, fh) = (f64::from(w), f64::from(h));
    let room = (MAX_PIXELS as f64 / (fw * fh)).sqrt();
    let side = f64::from(MAX_SIDE) / fw.max(fh);
    let k = (f64::from(width.max(1)) / fw).min(side).min(room).min(1.0);
    let part = |v: f64| ((v * k).floor() as u32).max(1);
    (part(fw), part(fh))
}

/// The first bytes are of a format this module reads: the file is damaged, not unknown.
fn known(bytes: &[u8]) -> bool {
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12).is_none_or(|b| b == b"WEBP");
    webp || [&b"\x89PNG"[..], b"\xff\xd8", b"GIF8"]
        .iter()
        .any(|m| bytes.starts_with(m))
}

/// The text of an SVG file (a packed one, `.svgz`, is not read).
fn is_svg(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(4096)];
    let head = String::from_utf8_lossy(head);
    head.trim_start_matches('\u{feff}').trim_start().starts_with('<') && head.contains("<svg")
}

/// An SVG file: Rune draws it with no script and opens nothing it refers to. Its text is in
/// folio's own font.
fn svg(bytes: &[u8], width: u32) -> Result<Picture, Reason> {
    let draw = |side: u32| {
        let limits = ImageLimits::new().with_max_side(MAX_SIDE).with_max_pixels(MAX_PIXELS);
        let options = SvgRasterOptions::new(side)
            .font_bytes(super::mermaid::font().clone())
            .fallback_family(super::mermaid::FAMILY)
            .limits(limits);
        svg_rgba_with_options(bytes, &options).map_err(|_| Reason::ImageBroken)
    };
    // With no side it is twice its own size, or as much of it as the limits let.
    let (w, h, rgba) = draw(0).or_else(|_| draw(2048))?;
    let size = [w as f32 / 2.0, h as f32 / 2.0];
    let (tw, th) = fitted(w, h, width);
    let small = tw < w;
    let (w, h, rgba) = if small { draw(tw.max(th))? } else { (w, h, rgba) };
    Ok(Picture {
        whole: !small,
        bytes: rgba.len(),
        pixels: Pixels::from_rgba(w, h, rgba),
        size,
        said: String::new(),
        made: Arc::default(),
    })
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case("images/a.png", "images/a.png")]
    #[case("../a%20b.png", "../a b.png")]
    #[case("./%D1%81%D1%85%D0%B5%D0%BC%D0%B0.png#top", "./схема.png")]
    #[case("a.png?raw=true", "a.png")]
    #[case("100%.png", "100%.png")]
    #[case("notes/12:30.png", "notes/12:30.png")]
    fn an_address_of_a_file_is_its_path(#[case] address: &str, #[case] path: &str) {
        assert_eq!(local(address).as_deref(), Ok(path));
    }

    #[rstest]
    #[case("https://example.com/a.png", Reason::ImageNetwork)]
    #[case("HTTP://example.com/a.png", Reason::ImageNetwork)]
    #[case("//example.com/a.png", Reason::ImageNetwork)]
    #[case("\\\\server\\share\\a.png", Reason::ImageNetwork)]
    #[case("/\\server/a.png", Reason::ImageNetwork)]
    #[case("%2F%2Fserver/a.png", Reason::ImageNetwork)]
    #[case("https%3A//example.com/a.png", Reason::ImageNetwork)]
    #[case("file:///etc/hosts", Reason::ImageScheme)]
    #[case("data:image/png;base64,AAAA", Reason::ImageScheme)]
    #[case("javascript:alert(1)", Reason::ImageScheme)]
    #[case("", Reason::ImageMissing)]
    #[case("a%00.png", Reason::ImageMissing)]
    fn an_address_of_anything_else_is_refused(#[case] address: &str, #[case] why: Reason) {
        assert_eq!(local(address), Err(why));
    }

    fn png(w: u32, h: u32) -> Vec<u8> {
        rune::encode_png_rgba8(w, h, &[200, 100, 50, 255].repeat((w * h) as usize)).unwrap()
    }

    #[test]
    fn a_picture_is_no_larger_than_its_place_and_keeps_its_shape() {
        let p = decode(&png(300, 150), 100).unwrap();
        assert_eq!((p.size, p.pixels.size(), p.whole), ([300.0, 150.0], (100, 50), false));
        assert_eq!(p.bytes, 100 * 50 * 4);
        let p = decode(&png(30, 15), 100).unwrap();
        assert_eq!((p.pixels.size(), p.whole), ((30, 15), true));
    }

    #[test]
    fn a_very_long_picture_stays_within_the_limits() {
        let (w, h) = fitted(1000, 16_000, 1000);
        assert!(h <= MAX_SIDE && u64::from(w) * u64::from(h) <= MAX_PIXELS);
        let (w, h) = fitted(7000, 7000, 7000);
        assert!(w == h && u64::from(w) * u64::from(h) <= MAX_PIXELS);
    }

    #[test]
    fn a_damaged_file_an_unknown_one_and_a_large_one_say_which() {
        let mut cut = png(64, 64);
        cut.truncate(60);
        assert_eq!(decode(&cut, 100).unwrap_err(), Reason::ImageBroken);
        assert_eq!(decode(b"\x89PNG\r\n\x1a\nxx", 100).unwrap_err(), Reason::ImageBroken);
        assert_eq!(decode(b"BM not a picture", 100).unwrap_err(), Reason::ImageKind);
        assert_eq!(decode(b"words", 100).unwrap_err(), Reason::ImageKind);
        assert_eq!(decode(b"<svg><unclosed", 100).unwrap_err(), Reason::ImageBroken);
        // The head says 60000 × 60000; nothing of that size is made.
        let mut head = png(8, 8);
        head[16..20].copy_from_slice(&60_000u32.to_be_bytes());
        head[20..24].copy_from_slice(&60_000u32.to_be_bytes());
        assert_eq!(decode(&head, 100).unwrap_err(), Reason::ImageLarge);
    }

    /// The first of two frames is red, the second blue.
    const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\xff\
        \x21\xf9\x04\x00\x0a\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\
        \x21\xf9\x04\x00\x0a\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x4c\x01\x00\x3b";

    #[test]
    fn each_format_is_read_and_a_moving_one_gives_its_first_frame() {
        let rgba = [200u8, 100, 50, 255].repeat(16);
        let webp = rune::encode_webp_lossless(4, 4, &rgba).unwrap();
        assert_eq!(decode(&webp, 100).unwrap().size, [4.0, 4.0]);
        let gif = decode(GIF, 100).unwrap();
        assert_eq!(gif.pixels.to_rgba().unwrap().2, [255, 0, 0, 255]);
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="#f00"/></svg>"##;
        let p = decode(svg, 40).unwrap();
        assert_eq!((p.size, p.pixels.size()), ([40.0, 20.0], (40, 20)));
        assert_eq!(p.pixels.to_rgba().unwrap().2[..4], [255, 0, 0, 255]);
    }
}
