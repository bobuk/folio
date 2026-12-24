//! What the window over the file shows of its images.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;

use folio::window::media::ProjectImages;
use folio_core::Policy;
use folio_ui::{Lang, MemoryHost, limits};
use rstest::rstest;
use rune::Key;

use super::project::Seen;
use super::*;
use crate::common::window::Win;

const SIZE: (f32, f32) = (900.0, 800.0);

const RED: [u8; 3] = [220, 30, 30];

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    rune::encode_jpeg_rgb8(w, h, &RED.repeat((w * h) as usize), 90).unwrap()
}

/// The first of two frames is red, the second blue; 1 × 1.
const GIF: &[u8] = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xdc\x1e\x1e\x00\x00\xff\
    \x21\xf9\x04\x00\x0a\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x44\x01\x00\
    \x21\xf9\x04\x00\x0a\x00\x00\x00\x2c\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02\x4c\x01\x00\x3b";

const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="60" height="30"><rect width="60" height="30" fill="#dc1e1e"/></svg>"##;

/// A document of one block.
fn page(words: &str) -> String {
    format!("---\nfolio: 1\n---\n\n## Look {{#look}}\n\n{words}\n")
}

/// The window over a document of `words` and the file `name` beside it.
fn over(words: &str, name: &str, bytes: &[u8]) -> (tempfile::TempDir, Win) {
    let d = nested(Some(".git"));
    put(&d, &format!("outer/project/docs/deep/{name}"), bytes);
    std::fs::write(plan(&d), page(words)).unwrap();
    let w = Win::of_file(&plan(&d), SIZE);
    (d, w)
}

/// The key of the only image of the document, by what is asked about it.
fn image(w: &Win, end: &str) -> Option<String> {
    let els = w.rt.elements();
    let mut keys = els.into_iter().filter_map(|e| e.key);
    keys.find(|k| k.starts_with("media-") && k.ends_with(&format!("-p0-{end}")))
}

/// The colour in the middle of an element.
fn middle(w: &mut Win, key: &str) -> [u8; 3] {
    let p = w.rt.capture_subtree_pixels(key).unwrap();
    let (width, height) = p.size();
    let at = ((height / 2 * width + width / 2) * 4) as usize;
    p.rgba()[at..at + 3].try_into().unwrap()
}

fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a.iter().zip(b).all(|(a, b)| a.abs_diff(b) < 8)
}

#[rstest]
#[case("a.png", png(60, 30, RED), [60.0, 30.0])]
#[case("a.jpg", jpeg(60, 30), [60.0, 30.0])]
#[case("a.webp", rune::encode_webp_lossless(60, 30, &[220, 30, 30, 255].repeat(1800)).unwrap(), [60.0, 30.0])]
#[case("a.gif", GIF.to_vec(), [1.0, 1.0])]
#[case("a.svg", SVG.as_bytes().to_vec(), [60.0, 30.0])]
#[case("no-ending", png(2000, 500, RED), [0.0, 4.0])]
fn each_format_shows_in_the_column_in_its_shape(#[case] name: &str, #[case] bytes: Vec<u8>, #[case] size: [f32; 2]) {
    let (_d, mut w) = over(&format!("![A]({name})\n"), name, &bytes);
    let key = image(&w, "open").expect("no picture");
    let ([x, _, wide, high], [cx, _, cw, _]) = (w.rect(&key), w.rect("column"));
    assert!(x >= cx && x + wide <= cx + cw + 0.5, "out of the column");
    match size {
        [0.0, ratio] => assert!((wide / high - ratio).abs() < 0.05 && wide > 400.0),
        _ => assert_eq!([wide, high], size),
    }
    if wide > 1.0 {
        let color = middle(&mut w, &key);
        assert!(near(color, RED), "{color:?}");
    }
}

#[rstest]
#[case("![A plan](https://example.com/a.png)", "image_network", "A plan")]
#[case("![](https://example.com/a.png)", "image_network", "https://example.com/a.png")]
#[case("![A plan](//server/a.png)", "image_network", "A plan")]
#[case("![A plan](data:image/png;base64,AAAA)", "image_scheme", "A plan")]
#[case("![A plan](../../../secret.png)", "image_outside", "A plan")]
#[case("![](gone.png)", "image_missing", "gone.png")]
#[case("![A plan](cut.png)", "image_broken", "A plan")]
#[case("![A plan](words.txt)", "image_kind", "A plan")]
#[case("![A plan](heavy.png)", "image_large", "A plan")]
#[case("![A plan](wide.png)", "image_large", "A plan")]
fn an_image_that_is_not_shown_says_why_and_stays_a_link(#[case] words: &str, #[case] why: &str, #[case] link: &str) {
    let d = nested(Some(".git"));
    let at = |name: &str| format!("outer/project/docs/deep/{name}");
    put(&d, "outer/secret.png", &png(4, 4, RED));
    put(&d, &at("cut.png"), &png(64, 64, RED)[..60]);
    put(&d, &at("words.txt"), b"Words.");
    // One byte over the limit; no disk is filled for it.
    let heavy = std::fs::File::create(d.path().join(at("heavy.png"))).unwrap();
    heavy.set_len(limits::IMAGE_BYTES + 1).unwrap();
    let mut wide = png(8, 8, RED);
    wide[16..20].copy_from_slice(&(limits::IMAGE_SIDE + 1).to_be_bytes());
    put(&d, &at("wide.png"), &wide);
    std::fs::write(plan(&d), page(words)).unwrap();
    let w = Win::of_file(&plan(&d), SIZE);
    assert!(image(&w, "open").is_none());
    let said = w.says(&image(&w, "why").expect("no reason"));
    assert_eq!(said, folio_ui::texts::t(Lang::En, why));
    assert_eq!(w.says(&image(&w, "link").expect("no link")), link);
}

/// A picture that wants others: by the network, from the disk, by a style and by an entity.
#[rstest]
#[case::without_an_entity("")]
#[case::with_an_entity("<!DOCTYPE svg [<!ENTITY more SYSTEM \"file://WHOLE\">]>")]
fn an_svg_gets_nothing_it_refers_to(#[case] doctype: &str) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let to = listener.local_addr().unwrap();
    let d = nested(Some(".git"));
    let folder = d.path().join("outer/project/docs/deep");
    let blue = png(60, 30, [0, 0, 255]);
    put(&d, "outer/project/docs/deep/blue.png", &blue);
    let whole = folder.join("blue.png");
    let whole = whole.display();
    let doctype = doctype.replace("WHOLE", &whole.to_string());
    let svg = format!(
        r##"<?xml version="1.0"?>
<?xml-stylesheet href="http://{to}/a.css"?>
{doctype}
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="60" height="30">
<style>@import url("http://{to}/b.css"); @font-face {{ font-family: F; src: url("http://{to}/f.woff"); }}</style>
<script href="http://{to}/a.js">fetch("http://{to}/c")</script>
<rect width="60" height="30" fill="#dc1e1e"/>
<image href="http://{to}/a.png" width="60" height="30"/>
<image xlink:href="blue.png" width="60" height="30"/>
<image href="{whole}" width="60" height="30"/>
<image href="file://{whole}" width="60" height="30"/>
<use href="http://{to}/d.svg#x"/>
<text font-family="F" x="1" y="1">x</text>
</svg>"##
    );
    put(&d, "outer/project/docs/deep/a.svg", svg.as_bytes());
    let words = format!("![S](a.svg)\n\n![N](http://{to}/n.png)\n\n![M](//{to}/n.png)\n");
    let seen = Arc::new(Seen::default());
    let images = Arc::new(ProjectImages::over(&plan(&d), seen.clone()));
    let doc = folio_core::markdown::parse(&words).doc;
    let host = MemoryHost::new(doc, Policy::standalone()).with_images(images);
    let mut w = Win::open(host, SIZE);
    // It is drawn with none of them; one with an entity may be refused as a whole.
    if doctype.is_empty() || image(&w, "open").is_some() {
        let key = image(&w, "open").expect("no picture");
        let color = middle(&mut w, &key);
        assert!(near(color, RED), "another file is in it: {color:?}");
    } else {
        assert!(image(&w, "why").is_some());
    }
    let read: Vec<PathBuf> = seen.read.lock().unwrap().clone();
    assert!(
        !read.is_empty() && read.iter().all(|p| p.ends_with("a.svg")),
        "{read:?}"
    );
    let came = listener.accept().map_err(|e| e.kind());
    assert!(
        matches!(came, Err(std::io::ErrorKind::WouldBlock)),
        "somebody asked the network"
    );
}

#[test]
fn a_file_written_anew_shows_anew() {
    let (d, mut w) = over("![A](a.png)\n", "a.png", &png(60, 30, RED));
    let key = image(&w, "open").unwrap();
    assert!(near(middle(&mut w, &key), RED));
    put(&d, "outer/project/docs/deep/a.png", &png(80, 20, [30, 30, 220]));
    w.frames(140);
    w.rest();
    assert_eq!(w.rect(&key)[2..], [80.0, 20.0]);
    assert!(near(middle(&mut w, &key), [30, 30, 220]));
}

#[test]
fn a_picture_keeps_its_shape_in_a_narrow_window_and_opens_over_it() {
    let words = format!("{}![A](a.png)\n\n{}", "Words.\n\n".repeat(20), "Words.\n\n".repeat(40));
    let (_d, mut w) = over(&words, "a.png", &png(1200, 400, RED));
    for width in [900.0, 560.0] {
        w.rt.set_viewport((width, 800.0), 1.0);
        w.rest();
        w.rt.wheel(width / 2.0, 400.0, if width > 600.0 { -400.0 } else { 0.0 });
        w.rest();
        let key = image(&w, "open").unwrap();
        let [x, _, wide, high] = w.rect(&key);
        assert!(x + wide <= width && (wide / high - 3.0).abs() < 0.05);
        let at = w.offset();
        assert!(at > 0.0);
        w.press(&key);
        assert!(w.has("media-zoom"), "it did not open at {width}");
        w.press("image-preview-zoom-in");
        w.press("image-preview-close");
        // It fades out.
        w.frames(60);
        assert!(!w.has("media-zoom"));
        w.press(&key);
        w.key(Key::Escape, false);
        w.frames(60);
        assert!(!w.has("media-zoom"));
        assert_eq!(w.offset(), at);
    }
}
