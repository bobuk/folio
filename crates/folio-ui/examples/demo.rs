//! The window over a document in memory, to try it before the CLI wires it:
//! `cargo run -p folio-ui --example demo` (headless picture: `-- --snap demo.png`, with
//! `--theme dark` for the system's dark look).
//!
//! The look: `FOLIO_THEME=nord` (a built-in theme's key), `FOLIO_MODE=light|dark|system`,
//! `FOLIO_SIZE=13|15|17|20`; with none, CM's defaults. `FOLIO_SAMPLE=cm` shows CM.app's fake
//! Draft instead of folio's sample, to put the two windows side by side.
//!
//! `cargo run -p folio-ui --example demo -- --motion` shows what moves in the window, scene by
//! scene, over a document of its own ([`motion`]): a strip over the footer has the buttons and says
//! what to look at. The variables of the look work there too.
//!
//! A pretend agent answers: it says it works on every waiting question and open instruction,
//! then answers it, or reports on it, a few seconds later.

#[path = "demo/motion.rs"]
mod motion;

use std::time::Duration;

use folio_core::{Kind, MessageKind, Op, Policy, Report, ReportOutcome};
use folio_ui::{Host, Lang, LookChoice, MemoryHost, Mode, Options, ThemeId, sample, win::now_secs};

fn agent(host: MemoryHost) {
    loop {
        let now = now_secs();
        host.agent_seen(now);
        let doc = host.document();
        let status = host.snapshot().agent;
        let questions = doc.threads.iter().filter_map(|t| t.waiting_question());
        for q in questions.chain(doc.open_instructions().map(|(_, m)| m)) {
            match status.working.get(&q.id) {
                None => host.working(q.id.clone(), "читает SPEC.md", now),
                Some(w) if now - w.at >= 4 => {
                    let kind = match q.kind {
                        Some(MessageKind::Instruction) => Kind::Report {
                            message: q.id.clone(),
                            activation: q.activation().unwrap_or(1),
                            report: Report {
                                outcome: ReportOutcome::Completed,
                                text: "Сделано понарошку.".into(),
                            },
                        },
                        _ => Kind::Answer {
                            thread: q.id.thread.clone(),
                            to: Some(q.id.clone()),
                            text: format!("Ответ на «{}»: так задумано в SPEC §7.", q.text),
                        },
                    };
                    let _ = host.apply(Op::agent(kind));
                }
                Some(_) => {}
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

/// The look from `FOLIO_THEME`, `FOLIO_MODE` and `FOLIO_SIZE`.
fn look() -> LookChoice {
    let var = |k: &str| std::env::var(k).ok();
    LookChoice {
        theme: var("FOLIO_THEME").and_then(|k| ThemeId::ALL.into_iter().find(|t| t.key() == k)),
        mode: var("FOLIO_MODE").and_then(|m| Mode::of_key(&m)),
        size: var("FOLIO_SIZE").and_then(|n| n.parse().ok()),
    }
}

fn main() {
    let (ours, rune_args): (Vec<_>, Vec<_>) = std::env::args().skip(1).partition(|a| a == "--motion");
    if !ours.is_empty() {
        let options = Options {
            lang: Lang::En,
            look: look(),
            ..Options::default()
        };
        return motion::run(options, rune_args);
    }
    let host = match std::env::var("FOLIO_SAMPLE").as_deref() {
        Ok("cm") => MemoryHost::new(sample::cm_draft(), Policy::cm()),
        _ => MemoryHost::new(sample::document(), Policy::standalone()),
    };
    let host = host.with_instructions();
    let busy = host.clone();
    std::thread::spawn(move || agent(busy));
    let options = Options {
        look: look(),
        ..Options::default()
    };
    folio_ui::run(host, options);
}
