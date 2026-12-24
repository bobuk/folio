//! A large document with highlighted code, Mermaid diagrams and images (1000 blocks: 100 with
//! code, 50 with a diagram, 50 with an image). It is made anew in a temporary folder, the same
//! at each run:
//!
//! ```sh
//! cargo run --release -p folio --example folio_code_media              # opens the window
//! cargo run --release -p folio --example folio_code_media -- --measure # prints the times
//! ```
//!
//! `--measure` opens no window: it times the first frame and the frames of a scroll through the
//! document, slow and fast. Other flags are Rune's (`--size 960x860`, `--theme dark`; in a debug
//! build also `--snap OUT.png`).

use std::path::{Path, PathBuf};
use std::time::Instant;

use folio::host::home::Platform;
use folio::host::{DocFile, Home};
use folio::window::FileHost;
use folio_ui::sample::media;
use folio_ui::{Lang, Options, Window};
use rune::{App, Env, Runtime};

/// Writes the document and its images into `dir`; the path of the document.
pub fn write(dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir.join("images"))?;
    for n in 0..media::FILES {
        std::fs::write(dir.join(media::image_name(n)), media::image(n))?;
    }
    let file = dir.join("code-media.md");
    std::fs::write(&file, folio_core::markdown::render_new(&media::document()))?;
    Ok(file)
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = tempfile::tempdir()?;
    // folio's own files go with it: the person's list never hears of it.
    let home = Home::new(&dir.path().join("home"), None, Platform::HERE);
    let file = home
        .and_then(|h| h.doc(&write(dir.path())?))
        .map_err(std::io::Error::other)?;
    let options = Options {
        lang: Lang::En,
        ..Options::default()
    };
    if args.iter().any(|a| a == "--measure") {
        measure(&file, options);
    } else {
        folio_ui::run_with_args(FileHost::new(&file), options, args);
    }
    Ok(())
}

const SIZE: (f32, f32) = (960.0, 860.0);

/// How many frames each measured scroll has.
const FRAMES: usize = 200;
/// How far a frame goes when a person reads on, and when they look for something: the second
/// goes through most of the document.
const READS: f32 = 40.0;
const LOOKS: f32 = 1000.0;

fn measure(file: &DocFile, options: Options) {
    let host = FileHost::new(file);
    let start = Instant::now();
    let mut rt = App::new(folio_ui::spec())
        .init(move || Window::new(host, options))
        .headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    println!("first display: {:.1} ms", ms(start));
    report("the view built again", rebuild(&mut rt));
    report("slow scroll down", scroll(&mut rt, -READS));
    report("fast scroll down", scroll(&mut rt, -LOOKS));
    report("fast scroll back up", scroll(&mut rt, LOOKS));
}

/// The frames after a change of the window's state, as after an answer of the agent.
fn rebuild(rt: &mut Runtime<Window>) -> Vec<f64> {
    let one = |_| {
        let start = Instant::now();
        rt.update(|_, _| {});
        rt.frame(1.0 / 60.0);
        ms(start)
    };
    (0..20).map(one).collect()
}

fn scroll(rt: &mut Runtime<Window>, step: f32) -> Vec<f64> {
    let mut times = Vec::with_capacity(FRAMES);
    for _ in 0..FRAMES {
        let start = Instant::now();
        rt.wheel(SIZE.0 / 2.0, SIZE.1 / 2.0, step);
        rt.frame(1.0 / 60.0);
        times.push(ms(start));
    }
    times
}

fn report(what: &str, mut times: Vec<f64>) {
    times.sort_by(f64::total_cmp);
    let at = |part: f64| times[((times.len() - 1) as f64 * part) as usize];
    println!(
        "{what}: median {:.1} ms, 95% {:.1} ms, longest {:.1} ms",
        at(0.5),
        at(0.95),
        at(1.0)
    );
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}
