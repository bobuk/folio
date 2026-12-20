//! The window over a document in memory, to try it before the CLI wires it:
//! `cargo run -p folio-ui --example demo` (headless picture: `-- --snap demo.png`).
//!
//! A pretend agent answers: it says it works on every waiting question, then answers it a few
//! seconds later.

use std::time::Duration;

use folio_core::{Kind, Op, Policy};
use folio_ui::{Host, MemoryHost, Options, sample, win::now_secs};

fn agent(host: MemoryHost) {
    loop {
        let now = now_secs();
        host.agent_seen(now);
        let doc = host.document();
        let status = host.snapshot().agent;
        for t in doc.open_threads() {
            let Some(q) = t.messages.last() else { continue };
            match status.working.get(&q.id) {
                None => host.working(q.id.clone(), "читает SPEC.md", now),
                Some(w) if now - w.at >= 4 => {
                    let answer = Op::agent(Kind::Answer {
                        thread: t.id.clone(),
                        to: Some(q.id.clone()),
                        text: format!("Ответ на «{}»: так задумано в SPEC §7.", q.text),
                    });
                    let _ = host.apply(answer);
                }
                Some(_) => {}
            }
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn main() {
    let host = MemoryHost::new(sample::document(), Policy::standalone());
    let busy = host.clone();
    std::thread::spawn(move || agent(busy));
    folio_ui::run(host, Options::default());
}
